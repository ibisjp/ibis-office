// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #331: the browser's view-only document (`?view=1`, the host's `readOnly` / `setReadOnly`) shows no formatting marks, whatever the user's settings
//! (the state comes first; the settings are not rewritten); the buttons that switch the marks are there and work (off at first), and what is pressed in a view-only window is never saved. Test design:
//! `tasks/doc/test-design/issue-331-view-no-marks.md` (M01, M02, M04, M07, M10, M14 and the test that nothing is saved; M06 is `scenario_issue262.rs` unchanged).
use crate::shell::scenario::Scenario;
use crate::ext::*;
use crate::shell::settings_dialog::DOCX_MARKS;
use std::rc::Rc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue331_view_only_shows_no_marks", view_only_shows_no_marks),
        ("docx::issue331_each_item_is_off_in_view_only", each_item_is_off),
        ("docx::issue331_host_read_only_shows_no_marks_and_switching_back_restores_them", host_read_only),
        ("docx::issue331_saved_settings_do_not_decide_a_view_only_window", settings_do_not_decide),
        ("docx::issue331_the_switches_work_in_view_only_and_are_never_saved", switches_work_in_view_only),
        ("docx::issue331_t03_every_way_in_shows_no_marks", every_way_in),
        ("docx::issue331_t04_ways_in_that_overlap_and_the_one_answer", ways_overlap),
        ("docx::issue331_t08_other_formats_of_the_document_screen_show_no_marks_when_read_only", other_formats),
        ("docx::issue331_t13_a_file_with_the_read_only_attribute_is_edited_and_shows_its_marks", file_attribute),
    ]
}

/// The settings, UI language and the embed options put back when the test ends (a failed assertion too).
struct Restore {
    language: crate::shell::i18n::Language,
}
impl Restore {
    fn new() -> Self {
        let language = crate::shell::i18n::language();
        crate::shell::i18n::show(crate::shell::i18n::Language::Japanese);
        set_all(None);
        crate::shell::embed::set_embed_options(false, false, false, true, true);
        Self { language }
    }
}
impl Drop for Restore {
    fn drop(&mut self) {
        set_all(None);
        crate::shell::i18n::show(self.language);
        crate::shell::embed::set_embed_options(false, false, false, true, true);
        crate::shell::host::uninstall();
    }
}

fn set_all(value: Option<&str>) {
    for (key, _, _) in DOCX_MARKS {
        match value {
            Some(v) => crate::shell::settings::set(key, v),
            None => crate::shell::settings::remove(key),
        }
    }
}

fn view(on: bool) {
    crate::shell::embed::set_embed_options(false, false, on, true, true);
}

/// The pixels within `tolerance` of the mark colour, in the document's area only (the chrome has light blue too).
fn mark_pixels(path: &std::path::Path) -> usize {
    let c = crate::prefs::MARK_COLOR;
    let want = [(c >> 16) as i32 & 0xff, (c >> 8) as i32 & 0xff, c as i32 & 0xff];
    let image = image::open(path).expect("the screenshot").to_rgba8();
    let (w, h) = image.dimensions();
    let (top, bottom) = (h * 7 / 40, h - h / 16);
    (top..bottom).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| {
        let p = image.get_pixel(x, y);
        (0..3).all(|i| (p.0[i] as i32 - want[i]).abs() <= 24)
    }).count()
}

fn pixels(s: &mut Scenario, label: &str) -> usize {
    s.settle();
    mark_pixels(&s.screenshot(label))
}

fn open() -> Scenario {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    // Tall enough for spaces, tabs, and paragraph marks to stay inside the viewport at both 72 and 96 px/in (#431).
    s.size(1200., 1100.);
    s
}

/// M01: `?view=1`: the marks of the edit state (spaces, tabs, paragraph marks, line breaks) are not drawn.
fn view_only_shows_no_marks() {
    let _restore = Restore::new();
    let edit = {
        let mut s = open();
        pixels(&mut s, "331-edit")
    };
    assert!(edit >= 20, "the edit state paints the marks ({edit} pixels)");
    view(true);
    let mut s = open();
    let shown = pixels(&mut s, "331-view");
    assert!(shown < 3, "no mark colour in a view-only window ({shown} pixels against {edit} in the edit state)");
}

/// M02: each of the seven items, switched on alone, paints nothing in a view-only window (and some of them paint in the edit state: the test is not empty).
fn each_item_is_off() {
    let _restore = Restore::new();
    let mut painting_in_edit = 0;
    for (key, _, _) in DOCX_MARKS.iter() {
        set_all(Some("0"));
        crate::shell::settings::set(key, "1");
        view(false);
        let edit = {
            let mut s = open();
            pixels(&mut s, "331-item-edit")
        };
        if edit >= 3 {
            painting_in_edit += 1;
        }
        view(true);
        let mut s = open();
        let shown = pixels(&mut s, "331-item-view");
        assert!(shown < 3, "{key}: {shown} mark pixels in a view-only window ({edit} in the edit state)");
    }
    assert!(painting_in_edit >= 3, "at least the spaces, the tabs and the paragraph marks paint in the edit state ({painting_in_edit} items did)");
}

/// M04: a document the host gave read-only shows no marks; `setReadOnly(false)` brings them back as the settings say; five switches in a row.
fn host_read_only() {
    use crate::shell::host::{self, HostCapabilities, HostOptions, MemoryHost};
    let _restore = Restore::new();
    host::install(Rc::new(MemoryHost::new()), HostCapabilities::all(), HostOptions::default());
    let bytes = std::fs::read(crate::shell::scenario::fixture("test/editing/docx-report.docx")).expect("the document");
    let mut s = Scenario::start_view();
    s.size(1200., 800.);
    let load = |s: &mut Scenario, read_only: bool| {
        let bytes = bytes.clone();
        s.update(move |e, w, cx| e.host_load("docx-report.docx".into(), bytes, "v1".into(), None, read_only, None, true, w, cx).expect("the host's document opens"));
    };
    load(&mut s, true);
    let read_only = pixels(&mut s, "331-host-ro");
    assert!(read_only < 3, "a read-only document of the host shows no marks ({read_only} pixels)");
    for round in 0..5 {
        s.update(|e, w, cx| e.host_set_read_only(false, None, w, cx));
        let writable = pixels(&mut s, "331-host-rw");
        assert!(writable >= 20, "round {round}: back to editing, the marks are there as the settings say ({writable} pixels)");
        s.update(|e, w, cx| e.host_set_read_only(true, None, w, cx));
        let again = pixels(&mut s, "331-host-ro-again");
        assert!(again < 3, "round {round}: read-only again, no marks ({again} pixels)");
    }
    // A document the host gave writable, then switched to read-only.
    load(&mut s, false);
    assert!(pixels(&mut s, "331-host-loaded-rw") >= 20);
    s.update(|e, w, cx| e.host_set_read_only(true, None, w, cx));
    assert!(pixels(&mut s, "331-host-switched") < 3, "switched to read-only: no marks");
}

/// M07: every setting on does not show marks in a view-only window; every setting off stays off when editing is back (the settings are not rewritten).
fn settings_do_not_decide() {
    let _restore = Restore::new();
    set_all(Some("1"));
    view(true);
    let mut s = open();
    assert!(pixels(&mut s, "331-all-on-view") < 3, "the settings say yes, the state says no");
    let kept: Vec<Option<String>> = DOCX_MARKS.iter().map(|(key, _, _)| crate::shell::settings::get(key)).collect();
    assert!(kept.iter().all(|v| v.as_deref() == Some("1")), "the view-only window did not rewrite the settings: {kept:?}");
    drop(s);
    set_all(Some("0"));
    view(false);
    let mut s = open();
    assert!(pixels(&mut s, "331-all-off-edit") < 3, "every setting off: none when editing");
}

/// M10 and M14 (as the user decided on 2026-11-29): in a view-only window the ¶ button and the menu's 編集記号 are there and work (they are not disabled): off at first, on when pressed (all the marks show),
/// off when pressed again; the items of the marks' submenu work the same; and what is pressed is never written to the settings. In the edit state they work as before, and the ¶ button's pressed state
/// follows the window.
fn switches_work_in_view_only() {
    let _restore = Restore::new();
    view(false);
    {
        let mut s = open();
        let button = s.toolbar_state("formatting-marks").expect("the ¶ button");
        assert!(button.enabled && !button.on, "editing: the ¶ button works and is off at first");
        s.toolbar("formatting-marks");
        assert!(s.toolbar_state("formatting-marks").is_some_and(|b| b.on), "pressed: on");
    }
    // Nothing of the settings may change in a view-only window: the keys of the marks, and the settings file.
    set_all(Some("1"));
    let before: Vec<Option<String>> = DOCX_MARKS.iter().map(|(key, _, _)| crate::shell::settings::get(key)).collect();
    view(true);
    let mut s = open();
    let button = s.toolbar_state("formatting-marks").expect("the ¶ button is there");
    assert!(button.enabled && !button.on, "view-only: the ¶ button works and is off at first");
    assert_eq!(s.menu_state("docx.formatting-marks"), Some((true, false)), "the menu line works and is not checked");
    for id in ["docx.view.marks.spaces", "docx.view.marks.tabs", "docx.view.marks.paragraph", "docx.view.marks.line-breaks", "docx.view.marks.hidden", "docx.view.marks.optional-hyphens", "docx.view.marks.anchors"] {
        let state = s.menu_state(id).unwrap_or_else(|| panic!("{id} is in the menu"));
        assert!(state.0 && !state.1, "{id} works in a view-only window and is not checked at first: {state:?}");
    }
    assert!(pixels(&mut s, "331-view-off") < 3, "off at first");
    s.toolbar("formatting-marks");
    assert!(s.toolbar_state("formatting-marks").is_some_and(|b| b.on), "the ¶ button is pressed");
    let on = pixels(&mut s, "331-view-on");
    assert!(on >= 20, "pressed, the marks show in a view-only window ({on} pixels)");
    s.toolbar("formatting-marks");
    assert!(pixels(&mut s, "331-view-off-again") < 3, "pressed again: off");
    // An item of the submenu alone.
    s.menu("docx.view.marks.paragraph");
    let paragraph = pixels(&mut s, "331-view-paragraph");
    assert!(paragraph >= 3 && paragraph < on, "the paragraph marks alone ({paragraph} between 3 and {on})");
    assert_eq!(s.menu_state("docx.view.marks.paragraph").map(|m| m.1), Some(true), "its check shows it");
    // Not written anywhere.
    let after: Vec<Option<String>> = DOCX_MARKS.iter().map(|(key, _, _)| crate::shell::settings::get(key)).collect();
    assert_eq!(before, after, "the settings of the marks are as they were");
    // The code that switches the marks (the prefs, and the toggles from ¶ to 隠し文字) does not write the settings at all.
    let editing = include_str!("../editing.rs");
    let from = editing.find("fn toggle_formatting_marks").expect("the ¶ toggle");
    let to = editing[from..].find("fn toggle_show_hidden_text").expect("the last toggle") + from + 600;
    for source in [include_str!("../prefs.rs"), &editing[from..to.min(editing.len())]] {
        assert!(!source.contains("settings::set(") && !source.contains("settings::remove("), "the marks' switches write no setting");
    }
    // A window that is not view-only any more: the editing window's own state (the settings say all on, the ¶ button off), not the view's.
    view(false);
    s.settle();
    assert!(s.toolbar_state("formatting-marks").is_some_and(|b| b.enabled && !b.on), "editing again: the ¶ button is off, as before the view");
}

/// A way into a state that cannot be edited: its name, how it is put on, how it is taken off (the editing marks come back).
type Way = (&'static str, fn(&mut Scenario), fn(&mut Scenario));

fn ways() -> Vec<Way> {
    use ibis_doc_model::{DocumentProtection, FlowCommand};
    let ways: Vec<Way> = vec![
        ("--read-only (E3)", |s| s.update(|e, _, _| e.read_only = true), |s| s.update(|e, _, _| e.read_only = false)),
        ("marked as final (E9)", |s| s.update(|e, _, cx| e.set_mark_as_final(true, cx)), |s| s.update(|e, _, cx| e.set_mark_as_final(false, cx))),
        ("recommended read-only (E10)", |s| s.update(|e, w, _| e.set_read_only_bar(true, w)), |s| s.update(|e, w, cx| e.lift_read_only_bar(w, cx))),
        ("read-only protection (E11)", |s| s.update(|e, _, cx| { e.run_flow(vec![FlowCommand::SetDocumentProtection(DocumentProtection::ReadOnly)], cx); }), |s| s.update(|e, _, cx| { e.run_flow(vec![FlowCommand::SetDocumentProtection(DocumentProtection::None)], cx); })),
        ("reading mode (E12)", |s| s.update(|e, w, cx| e.set_read_mode(true, w, cx)), |s| s.update(|e, w, cx| e.set_read_mode(false, w, cx))),
    ];
    // #460 (the C plan): E10 is the bar of a document opened set to 「常に読み取り専用で開く」 (the shell's, until ［編集する］).
    ways
}

/// T03: each way in (the ones a document window has: E3, E9, E10, E11, E12) shows no marks, and the marks are back when it is taken off; the editing state shows them. T01/T02: the answer is
/// `is_view_only_window`, the same one the ¶ button and the menu go by (`marks_state`).
fn every_way_in() {
    let _restore = Restore::new();
    view(false);
    let mut s = open();
    let edit = pixels(&mut s, "331-t03-edit");
    assert!(edit >= 20, "the edit state paints the marks ({edit})");
    for (name, on, off) in ways() {
        on(&mut s);
        assert!(s.with(|e, _| e.is_view_only_window()), "{name}: the window is a view-only one");
        let shown = pixels(&mut s, "331-t03-way");
        assert!(shown < 3, "{name}: no marks ({shown} pixels against {edit})");
        off(&mut s);
        assert!(!s.with(|e, _| e.is_view_only_window()), "{name}: taken off, the window is editable");
        let back = pixels(&mut s, "331-t03-back");
        assert!(back >= 20, "{name}: taken off, the marks are back as the settings say ({back} pixels)");
    }
}

/// T04, T18: two ways at once show no marks, and one taken off keeps them hidden while the other stays; a document that takes comments or forms only can be edited (marks as the settings say).
fn ways_overlap() {
    use ibis_doc_model::{DocumentProtection, FlowCommand};
    let _restore = Restore::new();
    view(false);
    let mut s = open();
    let all = ways();
    for (name_a, on_a, off_a) in &all {
        for (name_b, on_b, off_b) in &all {
            if name_a >= name_b {
                continue;
            }
            on_a(&mut s);
            on_b(&mut s);
            assert!(s.with(|e, _| e.is_view_only_window()), "{name_a} + {name_b}: view-only");
            off_a(&mut s);
            assert!(s.with(|e, _| e.is_view_only_window()), "{name_a} off, {name_b} still on: still view-only");
            off_b(&mut s);
            assert!(!s.with(|e, _| e.is_view_only_window()), "both off: editable ({name_a}, {name_b})");
        }
    }
    for prot in [DocumentProtection::Comments, DocumentProtection::Forms] {
        s.update(|e, _, cx| { e.run_flow(vec![FlowCommand::SetDocumentProtection(prot)], cx); });
        assert!(!s.with(|e, _| e.is_view_only_window()), "{prot:?} can be edited: the marks stay");
    }
    // The answer is one: the marks' state follows it at once.
    s.update(|e, _, cx| { e.run_flow(vec![FlowCommand::SetDocumentProtection(DocumentProtection::None)], cx); });
    let editable = s.with(|e, _| e.marks_state());
    s.update(|e, _, _| e.read_only = true);
    let viewing = s.with(|e, _| e.marks_state());
    assert!(editable.0 || editable.1 != crate::prefs::FormattingMarksOptions::NONE, "an editable window has its marks on: {editable:?}");
    assert!(!viewing.0 && viewing.1 == crate::prefs::FormattingMarksOptions::NONE, "the same window read-only has none: {viewing:?}");
}

/// T13 (E13): a file with the read-only attribute is opened editable (Word, Excel and PowerPoint do: measured 2026-12-01, `scripts/corpus/k0331_office_readonly_attr_win.ps1`), so it shows its marks like any
/// editable window (it was hidden while editing stayed possible: the marks said "cannot edit" and the window could); Save asks another name (`issue331_attr_*`).
fn file_attribute() {
    let _restore = Restore::new();
    view(false);
    let mut s = open();
    assert!(!s.with(|e, _| e.file_read_only || e.is_view_only_window()), "a writable file shows its marks");
    let file = s.with(|e, _| e.path.clone()).expect("the file the window has");
    let mut perms = std::fs::metadata(&file).expect("meta").permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&file, perms.clone()).expect("the attribute");
    // The window takes the file's attribute when the file is set (opened, or saved as).
    s.update(|e, _, _| e.set_file_path(Some(file.clone())));
    let state = s.with(|e, _| (e.file_read_only, e.is_view_only_window(), e.is_uneditable()));
    let shown = pixels(&mut s, "331-t13-attr");
    perms.set_readonly(false);
    let _ = std::fs::set_permissions(&file, perms);
    assert_eq!(state, (true, false, false), "the attribute does not hide the marks and does not stop editing");
    assert!(shown >= 20, "a file with the attribute shows its marks as an editable window does ({shown} pixels)");
}

/// T08 (W5): the formats the document screen opens as a document (Markdown, the old .doc) show no marks when `--read-only` and show them when editing; they are one editor, so the one answer serves all
/// (the fixtures of the other formats - odt, rtf, hwp, jtd - are not in the tree: the rule test says it is one answer).
fn other_formats() {
    let _restore = Restore::new();
    view(false);
    let mut painted = 0;
    for path in ["test/editing/save-as-sample.md", "test/editing/docgrid-h-20x25.doc", "test/editing/docx-report.docx"] {
        let mut s = Scenario::open(path);
        s.size(1200., 800.);
        let edit = pixels(&mut s, "331-t08-edit");
        if edit >= 20 {
            painted += 1;
        }
        s.update(|e, _, _| e.read_only = true);
        let shown = pixels(&mut s, "331-t08-ro");
        assert!(shown < 3, "{path}: no marks when read-only ({shown} pixels against {edit} when editing)");
    }
    assert!(painted >= 2, "at least two of the formats paint marks when editing, so that the test is not empty ({painted})");
}
