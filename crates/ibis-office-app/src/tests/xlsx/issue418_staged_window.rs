// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #418 (tasks/doc/test-design/issue-418.md, D1 and D2): a window opens a workbook reading only the sheet it opens at; the
//! others stand in as empty sheets of their names (`Sheet::unread`) and are read after the first frame, a sheet at a time, and before
//! anything looks at them: shown, edited, saved, a command or a press outside the sheet. One entrance (`BaseEditor::confirm_rows`, whose
//! body is `confirm_sheets`); each way in is tried here, and what is read is the workbook read whole.
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Presentation, ShapeKind, SlideId};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue418_a_window_reads_only_the_sheet_it_opens_at", only_the_sheet_opened),
        ("xlsx::issue418_every_way_in_reads_a_sheet_not_read", every_way_in),
        ("xlsx::issue418_the_rest_is_read_after_the_first_frame", rest_after_the_first_frame),
        ("xlsx::issue418_reading_a_later_sheet_does_not_redraw_the_sheet_shown", no_redraw_while_reading),
        ("xlsx::issue418_saved_with_no_edit_the_workbook_is_the_file", saved_unedited),
        ("xlsx::issue418_reading_has_one_entrance", one_entrance),
    ]
}

fn book() -> std::path::PathBuf {
    crate::shell::scenario::repo_root().join("test/benchmark/coffee-chain-sales-report.xlsx")
}

fn open(file: &std::path::Path) -> Scenario {
    let mut s = Scenario::open_loading(file.to_str().unwrap());
    s.size(1200., 720.);
    s
}

fn unread(s: &mut Scenario) -> Vec<bool> {
    s.with(|e, _| e.presentation().slides.iter().map(ibis_formats::is_unread).collect())
}

fn pages(s: &mut Scenario) -> Vec<SlideId> {
    s.with(|e, _| e.presentation().slides.iter().map(|p| p.id).collect())
}

/// The cells of each sheet (what reading gives; the rows a window fits, and the ids of the shapes, numbered in the order read, aside).
fn cells(p: &Presentation) -> Vec<ibis_doc_model::sheet::Cells> {
    p.slides
        .iter()
        .map(|slide| slide.shapes.iter().find_map(|s| match &s.kind { ShapeKind::Sheet(sheet) => Some(sheet.cells.clone()), _ => None }).unwrap_or_default())
        .collect()
}

fn whole(file: &std::path::Path) -> Presentation {
    ibis_formats::read(&std::fs::read(file).unwrap()).unwrap()
}

fn assert_read_whole(s: &mut Scenario, file: &std::path::Path, way: &str) {
    assert!(unread(s).iter().all(|u| !u), "{way}: every sheet read");
    let mine = s.with(|e, _| cells(e.presentation()));
    assert!(mine == cells(&whole(file)), "{way}: the cells are the workbook read whole");
}

/// At opening only the sheet the file shows is read; the others stand in with their names.
fn only_the_sheet_opened() {
    let file = book();
    let mut s = open(&file);
    let left = unread(&mut s);
    let whole = whole(&file);
    let wb = whole.workbook.as_deref().unwrap();
    let active = wb.sheets.get(wb.active_tab).and_then(|s| s.slide).and_then(|id| whole.slides.iter().position(|p| p.id == id)).unwrap_or(0);
    assert!(!left[active], "the sheet opened at is read");
    assert_eq!(left.iter().filter(|u| **u).count(), left.len() - 1, "the others are not: {left:?}");
    let names: Vec<Option<String>> = s.with(|e, _| e.presentation().slides.iter().map(|p| p.name.clone()).collect());
    assert_eq!(names, whole.slides.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), "they stand in with their names (the tabs)");
}

/// Each way in, on a fresh window.
fn every_way_in() {
    let file = book();
    // Going to a sheet reads that one only.
    {
        let mut s = open(&file);
        let at = pages(&mut s).len() - 1;
        let last = pages(&mut s)[at];
        s.update(|e, w, cx| e.select_slide(last, w, cx));
        s.settle();
        let left = unread(&mut s);
        assert!(!left[at], "shown: the sheet is read");
        assert!(left.iter().filter(|u| !**u).count() <= 2, "shown: and only it (with the one opened at)");
        let mine = s.with(|e, _| cells(e.presentation()));
        assert!(mine[at] == cells(&whole(&file))[at], "shown: as the workbook read whole has it");
    }
    type Way = fn(&mut Scenario);
    let ways: [(&str, Way); 6] = [
        ("a command (Ctrl+F)", |s| s.key("cmd-f")),
        ("an edit", |s| {
            s.update(|e, _, cx| e.execute(vec![ibis_doc_model::Command::SetMarkAsFinal { mark_as_final: false }], cx));
        }),
        ("a press on the bar", |s| s.click((40., 12.))),
        ("saved", |s| {
            let to = crate::shell::scenario::repo_root().join("target/issue418-scenarios/staged-saved.xlsx");
            s.save_as(to.to_str().unwrap());
        }),
        ("exported to PDF", |s| s.update(|e, w, cx| e.export_pdf(w, cx))),
        ("read by a program (MCP)", |s| {
            let id = s.with_app(|cx| ibis_office_shell::live_access::list(cx).first().map(|w| w.id.clone())).expect("the window is listed");
            let _ = s.with_app(|cx| ibis_office_shell::live_access::begin_save(cx, &id, "copy.xlsx").map(|_| ()));
            s.with_app(|cx| ibis_office_shell::live_access::end_save(cx, &id));
        }),
    ];
    for (way, run) in ways {
        let mut s = open(&file);
        assert!(unread(&mut s).iter().any(|u| *u), "{way}: sheets not read before");
        run(&mut s);
        s.settle();
        assert_read_whole(&mut s, &file, way);
    }
}

/// After the first frame the rest is read a sheet at a time, then fitted; the workbook is then the one read whole.
fn rest_after_the_first_frame() {
    let file = book();
    let mut s = open(&file);
    s.settle();
    assert!(unread(&mut s).iter().any(|u| *u), "nothing more is read before the first frame");
    s.update(|_, w, cx| w.simulate_next_frame(cx));
    for _ in 0..200 {
        s.wait(2);
        if s.with(|e, _| e.rows_unconfirmed()) == 0 {
            break;
        }
    }
    assert_eq!(s.with(|e, _| e.rows_unconfirmed()), 0, "all read and fitted");
    assert_read_whole(&mut s, &file, "after the first frame");
    assert!(!s.with(|e, _| e.document.is_dirty()), "reading is not an edit");
}

/// The sheets read after the first frame change nothing the window shows (the sheet shown is the same): no frame is drawn for each of them.
fn no_redraw_while_reading() {
    let file = book();
    let mut s = open(&file);
    s.settle();
    s.update_without_settling(|_, w, cx| w.simulate_next_frame(cx));
    let before = ibis_office_base::picture_cache::frame();
    let sheets = unread(&mut s).iter().filter(|u| **u).count();
    for _ in 0..400 {
        s.frames_on_request(16);
        if s.with(|e, _| e.rows_unconfirmed()) == 0 {
            break;
        }
    }
    assert_eq!(s.with(|e, _| e.rows_unconfirmed()), 0, "all read");
    let frames = ibis_office_base::picture_cache::frame() - before;
    eprintln!("no_redraw: {frames} frames for {sheets} sheets");
    assert!(frames * 4 <= sheets as u64, "{frames} frames were drawn while {sheets} sheets were read");
}

/// Saved with no edit (the save reads the rest first), the workbook's parts are the file's.
fn saved_unedited() {
    let file = book();
    let mut s = open(&file);
    let to = crate::shell::scenario::repo_root().join("target/issue418-scenarios/staged-unedited.xlsx");
    let saved = s.save_as(to.to_str().unwrap());
    let original = std::fs::read(&file).unwrap();
    let saved = std::fs::read(saved).unwrap();
    let sheets = (1..).map(|n| format!("xl/worksheets/sheet{n}.xml")).take_while(|p| ibis_formats::test_files::part_text(&original, p).is_some());
    let parts: Vec<String> = sheets.chain(["xl/workbook.xml".to_string(), "xl/sharedStrings.xml".to_string()]).collect();
    assert!(parts.len() > 20, "{parts:?}");
    for part in parts {
        assert_eq!(ibis_formats::test_files::part_text(&saved, &part), ibis_formats::test_files::part_text(&original, &part), "{part} is as it was");
    }
}

/// The rule: the rest of a workbook is touched only by the entrance (`BaseEditor::confirm_sheets`, the body of `confirm_rows`) and the
/// steps after the first frame; every way of opening a file in a window hands the rest to the window; every command and every press
/// goes through `read_before_input`; and only the reader makes a sheet read.
fn one_entrance() {
    let root = crate::shell::scenario::repo_root();
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    let mut touching = Vec::new();
    let mut unread_written = Vec::new();
    let mut staged_openers = Vec::new();
    let mut stack = vec![root.join("crates")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                if rel.contains("/tests/") || rel.starts_with("crates/ibis-formats/") {
                    continue;
                }
                if text.replace("set_book_rest", "").contains("book_rest") {
                    touching.push(rel.clone());
                }
                if text.contains(".unread =") || text.contains("unread = true") {
                    unread_written.push(rel.clone());
                }
                if text.contains("read_file_staged(") || text.contains("open_any_staged(") {
                    staged_openers.push((rel, text));
                }
            }
        }
    }
    touching.sort();
    assert_eq!(
        touching,
        vec![
            "crates/ibis-office-shell/src/editor.rs".to_string(),
            "crates/ibis-office-shell/src/tab_document.rs".to_string(),
        ],
        "only the editor (and its per-tab TabDocument storage) holds the rest"
    );
    let tab_doc = read("crates/ibis-office-shell/src/tab_document.rs");
    assert!(!tab_doc.contains("read_sheets(") && !tab_doc.contains("book_rest.as_mut("), "tab_document.rs only stores book_rest and never reads from it");
    assert!(unread_written.is_empty(), "only the reader marks a sheet not read: {unread_written:?}");
    for (file, text) in &staged_openers {
        if file.ends_with("read_file.rs") || file.ends_with("fixed_layout.rs") || file.ends_with("ibis-office-app/src/lib.rs") {
            continue;
        }
        assert!(text.contains("set_book_rest("), "{file}: a window that reads a workbook a sheet at a time takes its rest");
    }
    let editor = read("crates/ibis-office-shell/src/editor.rs");
    fn body<'a>(text: &'a str, name: &str) -> &'a str {
        let at = text.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("fn {name}"));
        let rest = &text[at..];
        let end = ["\n    pub fn ", "\n    pub(crate) fn ", "\n    fn ", "\npub fn "].iter().filter_map(|m| rest[1..].find(m)).min().unwrap_or(rest.len() - 1);
        &rest[..end + 1]
    }
    // `read_sheets` (the reading) is called by the entrance only; the steps after the first frame read through `confirm_next_page`.
    let callers: Vec<&str> = ["confirm_sheets", "confirm_next_page", "read_before_input", "confirm_rows", "set_current_slide", "execute"]
        .into_iter()
        .filter(|name| body(&editor, name).contains("read_sheets("))
        .collect();
    assert_eq!(callers, vec!["confirm_sheets"], "the reading has one entrance");
    assert_eq!(editor.matches("self.read_sheets(").count(), 3, "called only by `confirm_sheets` (its three cases)");
    assert!(body(&editor, "confirm_rows").contains("self.confirm_sheets("), "`confirm_rows` is `confirm_sheets`");
    assert!(body(&editor, "read_before_input").contains("self.confirm_sheets(Confirm::Read)"), "a command or a press reads the rest first");
    assert!(editor.contains("this.read_before_input(None, Some(event.position));"), "every press goes through `read_before_input`");
    assert!(read("crates/ibis-office-shell/src/dialog.rs").contains("this.read_before_input(Some(name), None);"), "every command goes through `read_before_input`");
}
