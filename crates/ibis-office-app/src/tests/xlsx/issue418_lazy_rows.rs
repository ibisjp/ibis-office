// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #418 (tasks/doc/test-design/issue-418.md, the commander's (A)): a workbook opens with only the sheet it opens at fitted to
//! its rows; the others are fitted after the first frame, a sheet at a time, and before anything shows, prints, exports, saves, edits or
//! hands them to a program (MCP). One entrance (`BaseEditor::confirm_rows` → `row_fit::confirm_rows`); each way in is tried here on a sheet
//! not yet fitted, and the rows it then has are the ones the workbook fitted all at once has.
use crate::shell::embed::{LoadNotice, take_load_notices};
use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;
use ibis_doc_model::{ShapeKind, SlideId};
use ibis_doc_service::{Limits, LiveHost, LivePolicy};
use serde_json::json;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue418_only_the_sheet_opened_is_fitted_at_opening", only_the_opened_sheet),
        ("xlsx::issue418_every_way_in_fits_a_sheet_left_for_later", every_way_in),
        ("xlsx::issue418_the_rest_is_fitted_after_the_first_frame_and_told", rest_after_the_first_frame),
        ("xlsx::issue418_fitting_later_is_not_an_edit", not_an_edit),
        ("xlsx::issue418_one_entrance_and_no_way_around_it", one_entrance),
    ]
}

/// The second sheet's wrapped text in a narrow column, rows stored at 15 pt (no `customHeight`): Excel fits them to their lines when it
/// opens the file. The first sheet ("Data") is the one the file opens at.
fn fixture() -> std::path::PathBuf {
    let folder = crate::shell::scenario::repo_root().join("target/issue418-scenarios");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("lazy-rows.xlsx");
    let base = std::fs::read(crate::shell::scenario::fixture("test/editing/issue100-names-dst.xlsx")).unwrap();
    let styles = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<fonts count="1"><font><sz val="11"/><name val="Calibri"/><family val="2"/></font></fonts>"#,
        r#"<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>"#,
        r#"<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>"#,
        r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
        r#"<cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0" applyAlignment="1"><alignment wrapText="1"/></xf></cellXfs>"#,
        r#"<cellStyles count="1"><cellStyle name="Normal" xfId="0" builtinId="0"/></cellStyles></styleSheet>"#
    );
    let mut rows = String::new();
    for r in 1..=6 {
        rows.push_str(&format!(r#"<row r="{r}" ht="15"><c r="A{r}" s="1" t="inlineStr"><is><t>Row {r}: words that wrap onto several lines in a narrow column</t></is></c></row>"#));
    }
    let sheet2 = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="1" width="10" customWidth="1"/></cols><sheetData>{rows}</sheetData></worksheet>"#
    );
    let bytes = ibis_formats::test_files::xlsx_with_styles(&base, styles);
    let bytes = ibis_formats::test_files::with_part_text(&bytes, "xl/worksheets/sheet2.xml", &sheet2);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn pages(s: &mut Scenario) -> Vec<SlideId> {
    s.with(|e, _| e.presentation().slides.iter().map(|p| p.id).collect())
}

/// The rows of the sheet on page `at` and whether it is still left for later.
fn rows(s: &mut Scenario, at: usize) -> (Vec<i64>, bool) {
    s.with(|e, _| {
        let slide = &e.presentation().slides[at];
        slide.shapes.iter().find_map(|shape| match &shape.kind {
            // (A sheet not read yet, #418 D1, is left for later too: its rows are fitted when it is read.)
            ShapeKind::Sheet(sheet) => Some((sheet.rows.iter().take(6).copied().collect(), *sheet.rows_unconfirmed || *sheet.unread)),
            _ => None,
        })
        .unwrap()
    })
}

/// The rows of the sheet on page `at` as the workbook fitted all at once has them (`row_fit::fit_measured_rows`, what opening did before).
fn fitted_at_once(s: &mut Scenario, file: &std::path::Path, at: usize) -> Vec<i64> {
    let mut whole = ibis_formats::read(&std::fs::read(file).unwrap()).unwrap();
    s.with(|e, _| crate::xlsx::row_fit::fit_measured_rows(&mut whole, &e.resources));
    whole.slides[at].shapes.iter().find_map(|shape| match &shape.kind {
        ShapeKind::Sheet(sheet) => Some(sheet.rows.iter().take(6).copied().collect()),
        _ => None,
    })
    .unwrap()
}

fn open(file: &std::path::Path) -> Scenario {
    let mut s = Scenario::open_loading(file.to_str().unwrap());
    s.size(1200., 720.);
    s
}

/// At opening the first sheet is fitted and the second is not: its rows are the file's (15 pt), to be fitted later.
fn only_the_opened_sheet() {
    let file = fixture();
    let mut s = open(&file);
    let stored = 15 * ibis_doc_model::EMU_PER_POINT;
    let (second, left) = rows(&mut s, 1);
    assert!(left, "the second sheet is left for later");
    assert!(second.iter().all(|&h| h == stored), "its rows are the file's: {second:?}");
    assert!(!rows(&mut s, 0).1, "the sheet opened at is fitted");
    let whole = fitted_at_once(&mut s, &file, 1);
    assert!(whole.iter().all(|&h| h > stored), "the fixture's rows grow when fitted (else this test proves nothing): {whole:?}");
}

/// Each way in, on a fresh window: the second sheet's rows are fitted, as the workbook fitted at once has them.
fn every_way_in() {
    let file = fixture();
    type Way = fn(&mut Scenario, SlideId);
    let ways: [(&str, Way); 11] = [
        ("shown (the tab)", |s, second| s.update(|e, w, cx| e.select_slide(second, w, cx))),
        ("shown (Ctrl+PageDown)", |s, _| s.key("ctrl-pagedown")),
        ("the group (Ctrl+click on the tab)", |s, second| s.update(|e, w, cx| e.sheet_tab_click(second, true, false, w, cx))),
        ("a command", |s, _| {
            s.update(|e, _, cx| e.execute(vec![ibis_doc_model::Command::SetMarkAsFinal { mark_as_final: false }], cx));
        }),
        ("saved", |s, _| {
            let to = crate::shell::scenario::repo_root().join("target/issue418-scenarios/saved.xlsx");
            s.save_as(to.to_str().unwrap());
        }),
        ("exported to PDF", |s, _| s.update(|e, w, cx| e.export_pdf(w, cx))),
        ("printed", |s, _| s.update(|e, w, cx| e.print(w, cx))),
        ("undone", |s, _| s.key("cmd-z")),
        ("redone", |s, _| s.key("cmd-shift-z")),
        ("read by a program (MCP)", |s, _| {
            let id = s.with_app(|cx| ibis_office_shell::live_access::list(cx).first().map(|w| w.id.clone())).expect("the window is listed");
            let mut host = LiveHost::new("test", None);
            let policy = LivePolicy { allow_dirs: Vec::new(), read_only: false, limits: Limits::default() };
            s.with_app(|cx| host.call(&mut crate::live_windows::AppWindows(cx), policy, "xlsx_get_cells", &json!({ "document_id": id, "sheet": "Sheet2", "range": "A1:A2" })))
                .expect("the call through the link");
        }),
        ("saved by a program (MCP)", |s, _| {
            let id = s.with_app(|cx| ibis_office_shell::live_access::list(cx).first().map(|w| w.id.clone())).expect("the window is listed");
            let _ = s.with_app(|cx| ibis_office_shell::live_access::begin_save(cx, &id, "copy.xlsx").map(|_| ()));
            s.with_app(|cx| ibis_office_shell::live_access::end_save(cx, &id));
        }),
    ];
    for (way, run) in ways {
        let mut s = open(&file);
        assert!(rows(&mut s, 1).1, "{way}: left for later before");
        let second = pages(&mut s)[1];
        run(&mut s, second);
        s.settle();
        let (got, left) = rows(&mut s, 1);
        assert!(!left, "{way}: the second sheet is fitted");
        assert_eq!(got, fitted_at_once(&mut s, &file, 1), "{way}: as the workbook fitted all at once has it");
        drop(s);
    }
}

/// After the first frame the rest is fitted a sheet at a time, each step told to the page that embeds the editor: rendered once, then the
/// sheets done (1 of 2, then 2 of 2, never going down), then completed once; the window draws between the steps.
fn rest_after_the_first_frame() {
    let file = fixture();
    take_load_notices();
    let mut s = open(&file);
    s.settle();
    assert!(rows(&mut s, 1).1, "nothing is fitted before the first frame");
    s.update(|_, w, cx| w.simulate_next_frame(cx));
    for _ in 0..20 {
        s.wait(2);
    }
    let (got, left) = rows(&mut s, 1);
    assert!(!left, "the second sheet is fitted after the first frame");
    assert_eq!(got, fitted_at_once(&mut s, &file, 1));
    let notices: Vec<LoadNotice> = take_load_notices().into_iter().map(|(n, ..)| n).collect();
    assert_eq!(notices.first(), Some(&LoadNotice::Rendered), "{notices:?}");
    assert_eq!(notices.last(), Some(&LoadNotice::Completed), "{notices:?}");
    let progress: Vec<(usize, usize)> = notices.iter().filter_map(|n| match n { LoadNotice::Progress { done, total } => Some((*done, *total)), _ => None }).collect();
    assert_eq!(progress, vec![(1, 2), (2, 2)], "a sheet at a time: {notices:?}");
}

/// Fitting later does not make the workbook unsaved and is not an undo step.
fn not_an_edit() {
    let file = fixture();
    let mut s = open(&file);
    let steps = s.with(|e, _| e.document.undo_len());
    let second = pages(&mut s)[1];
    s.update(|e, w, cx| e.select_slide(second, w, cx));
    s.settle();
    assert!(!rows(&mut s, 1).1);
    assert!(!s.with(|e, _| e.document.is_dirty()), "the workbook is not unsaved");
    assert_eq!(s.with(|e, _| e.document.undo_len()), steps, "no undo step");
    // Saved with no edit, the file is the file it was (the sheets fitted later are fitted on the baseline too).
    let to = crate::shell::scenario::repo_root().join("target/issue418-scenarios/unedited.xlsx");
    let saved = s.save_as(to.to_str().unwrap());
    let original = std::fs::read(&file).unwrap();
    let saved = std::fs::read(saved).unwrap();
    for part in ["xl/worksheets/sheet1.xml", "xl/worksheets/sheet2.xml"] {
        assert_eq!(ibis_formats::test_files::part_text(&saved, part), ibis_formats::test_files::part_text(&original, part), "{part} is as it was");
    }
}

/// The rule: `Sheet::rows_unconfirmed` is cleared only by `row_fit::confirm_rows`; a window opens with `fit_rows_on_open` (the whole
/// workbook is fitted at once only where no window is: the measuring tools); and every way in named in the doc comment of
/// `BaseEditor::confirm_rows` calls it before it goes on.
fn one_entrance() {
    let root = crate::shell::scenario::repo_root();
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    let mut clearing = Vec::new();
    let mut fitting_at_once = Vec::new();
    let mut stack = vec![root.join("crates")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|x| x == "rs") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
                if rel.contains("/tests/") {
                    continue;
                }
                if text.contains("rows_unconfirmed = false") {
                    clearing.push(rel.clone());
                }
                if text.contains("fit_measured_rows(") {
                    fitting_at_once.push(rel);
                }
            }
        }
    }
    assert_eq!(clearing, vec!["crates/ibis-office-xlsx/src/row_fit.rs".to_string()], "only `confirm_rows` clears the mark");
    fitting_at_once.sort();
    assert_eq!(fitting_at_once, vec!["crates/ibis-office-app/src/export.rs".to_string(), "crates/ibis-office-xlsx/src/row_fit.rs".to_string()], "a window does not fit every sheet at opening");
    // The body of `fn name` in `text` (to the next function at the same indent).
    fn body<'a>(text: &'a str, name: &str) -> &'a str {
        let at = text.find(&format!("fn {name}(")).unwrap_or_else(|| panic!("fn {name}"));
        let rest = &text[at..];
        let end = ["\n    pub fn ", "\n    pub(crate) fn ", "\n    fn ", "\npub fn "].iter().filter_map(|m| rest[1..].find(m)).min().unwrap_or(rest.len() - 1);
        &rest[..end + 1]
    }
    for (file, names) in [
        ("crates/ibis-office-shell/src/editor.rs", &["set_current_slide", "execute", "undo", "redo"][..]),
        ("crates/ibis-office-shell/src/save.rs", &["commit_pending_edit", "save_to", "save_to_then"][..]),
        ("crates/ibis-office-shell/src/live_access.rs", &["take", "begin_save"][..]),
        ("crates/ibis-office-xlsx/src/sheet_group.rs", &["set_group"][..]),
        ("crates/ibis-office-shell/src/file_actions.rs", &["print", "print_now", "export_pdf"][..]),
    ] {
        let text = read(file);
        for name in names {
            let body = body(&text, name);
            assert!(body.contains("confirm_rows(") || body.contains("commit_pending_edit("), "{file}: `{name}` confirms the rows first (itself or through `commit_pending_edit`)");
        }
    }
    assert!(read("crates/ibis-office-xlsx/src/lib.rs").contains("row_fit::fit_rows_on_open(presentation, resources)"), "a window opens with `fit_rows_on_open`");
}
