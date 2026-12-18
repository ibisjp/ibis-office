// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0284 (`tasks/doc/test-design/K0284-marp-save-loss.md`): a Marp deck saved as its Markdown after edits the Markdown cannot say (a title moved, centred,
//! a shape added) asks first — .pptx として保存 (Enter), Markdown に保存 (the edits lost), キャンセル (Escape) — from every way a save starts (⌘S,
//! 名前を付けて保存, the close button's 保存, quitting); the host's automatic save does not write it and says so in the information bar; the automatic
//! recovery copy is a .pptx. An edit the Markdown can say (a text, a theme, the slides' order) is saved as before, without a word.
use super::Scenario;
use crate::shell::actions::{Save, SaveAs};
use crate::shell::scenario::button_probe;
use ibis_doc_model::marp::MarpRole;
use ibis_doc_model::text::{ParagraphFormat, TextAlign};
use ibis_doc_model::{Command, Presentation, Shape, ShapeId, SlideId};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0284_t01_a_title_moved_asks_before_saving", t01 as fn()),
        ("shell::k0284_t02_a_title_resized_asks_before_saving", t02),
        ("shell::k0284_t03_a_title_centred_asks_before_saving", t03),
        ("shell::k0284_t04_a_size_and_a_colour_on_two_slides_are_both_named", t04),
        ("shell::k0284_t05_a_shape_added_asks_before_saving", t05),
        ("shell::k0284_t06_a_shape_removed_asks_as_the_markdown_read_back_says", t06),
        ("shell::k0284_t07_a_text_typed_is_saved_without_a_question", t07),
        ("shell::k0284_t09_nothing_changed_is_saved_as_it_was", t09),
        ("shell::k0284_t10_slides_reordered_or_an_edit_undone_are_saved_without_a_question", t10),
        ("shell::k0284_t11_a_text_and_a_move_name_the_move_only", t11),
        ("shell::k0284_t12_cancel_and_escape_leave_the_file_and_the_edit", t12),
        ("shell::k0284_t13_t30_markdown_chosen_writes_it_and_leaves_the_other_slides", t13),
        ("shell::k0284_t14_pptx_chosen_saves_a_pptx_that_keeps_the_move", t14),
        ("shell::k0284_t15_enter_chooses_the_pptx", t15),
        ("shell::k0284_t17_the_same_losses_are_not_asked_twice_new_ones_are", t17),
        ("shell::k0284_t18_t19_save_as_md_asks_save_as_pptx_does_not", t18_t19),
        ("shell::k0284_t20_t21_the_close_and_quit_save_asks_and_cancel_keeps_the_window", t20_t21),
        ("shell::k0284_t22_the_recovery_copy_is_a_pptx_that_keeps_the_move", t22),
        ("shell::k0284_t23_the_host_auto_save_does_not_write_and_says_so", t23),
        ("shell::k0284_t29_twenty_slides_moved_list_eight_and_the_rest_counted", t29),
        ("shell::k0284_t31_an_empty_deck_one_slide_and_the_last_slide", t31),
    ]
}

const DIR: &str = "test/editing/issue404";

fn text(key: &str) -> String {
    crate::shell::i18n::text(key).to_string()
}

fn open(name: &str) -> (Scenario, std::path::PathBuf, Vec<u8>) {
    let mut s = Scenario::open(&format!("{DIR}/{name}"));
    let file = s_path(&mut s);
    let bytes = std::fs::read(&file).unwrap();
    (s, file, bytes)
}

fn s_path(s: &mut Scenario) -> std::path::PathBuf {
    s.with(|e, _| e.path.clone()).expect("the file has a path")
}

fn deck(s: &mut Scenario) -> Presentation {
    s.with(|e, _| e.presentation().clone())
}

/// The slide (0-based) `slide`'s id and its shape of `role`.
fn shape_of(s: &mut Scenario, slide: usize, role: MarpRole) -> (SlideId, Shape) {
    let p = deck(s);
    let sl = &p.slides[slide];
    let origin = p.marp.as_ref().expect("a Marp deck");
    let roles = &origin.slides.iter().find(|o| o.id == sl.id).unwrap().roles;
    let shape = sl.shapes.iter().find(|sh| roles.iter().any(|(id, r)| *id == sh.id && *r == role)).cloned().unwrap_or_else(|| panic!("slide {} has a {role:?}", slide + 1));
    (sl.id, shape)
}

fn run(s: &mut Scenario, commands: Vec<Command>) {
    s.update(|e, _, cx| e.run(commands, cx));
    s.settle();
}

fn move_title(s: &mut Scenario, slide: usize, dx: i64) {
    let (id, shape) = shape_of(s, slide, MarpRole::Title);
    let mut frame = shape.frame;
    frame.x += dx;
    run(s, vec![Command::SetFrame { slide: id, frames: vec![(shape.id, frame)], with_attached: false }]);
}

fn align_title(s: &mut Scenario, slide: usize, align: TextAlign) {
    let (id, shape) = shape_of(s, slide, MarpRole::Title);
    let len = shape.text_body().map(|b| b.text().chars().count()).unwrap_or(0);
    run(s, vec![Command::SetParagraphFormat { slide: id, shape: shape.id, start: 0, end: len, format: ParagraphFormat { align: Some(align), ..Default::default() } }]);
}

fn ctrl_s(s: &mut Scenario) {
    s.update(|e, w, cx| e.save(&Save, w, cx));
    s.settle();
}

fn asked(s: &mut Scenario) -> Option<String> {
    s.with(|e, _| if e.ask_open() { e.ask_message().map(|m| m.to_string()) } else { None })
}

fn line(slide: usize) -> String {
    crate::shell::i18n::format("shell.marp-loss.line", &[("slide", &slide), ("what", &"")]).trim_end().to_string()
}

/// Wait until `done` (a save goes on another thread).
fn wait_for(s: &mut Scenario, mut done: impl FnMut(&mut Scenario) -> bool) {
    for _ in 0..200 {
        s.settle();
        if done(s) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
}

/// The Markdown's slides (split at the `---` lines after the front matter).
fn slides_of(markdown: &str) -> Vec<String> {
    markdown.replace("\r\n", "\n").split("\n---\n").map(str::to_string).collect()
}

fn t01() {
    let (mut s, file, before) = open("basic.md");
    move_title(&mut s, 1, 360_000);
    ctrl_s(&mut s);
    let message = asked(&mut s).expect("T01: the question opens before writing");
    assert!(message.contains(&line(2)), "T01: names slide 2: {message}");
    assert!(message.contains(&text("shell.marp-loss.position")), "T01: names the position: {message}");
    // T32 on the real window: the words, the list and the advice are lines of their own (no `\n` shown as it is).
    assert!(!message.contains("\\n") && message.lines().count() >= 3, "T01: three lines: {message}");
    assert_eq!(std::fs::read(&file).unwrap(), before, "T01: the file is not written yet");
}

fn t02() {
    let (mut s, file, before) = open("basic.md");
    let (id, shape) = shape_of(&mut s, 1, MarpRole::Title);
    let mut frame = shape.frame;
    frame.width -= 360_000;
    run(&mut s, vec![Command::SetFrame { slide: id, frames: vec![(shape.id, frame)], with_attached: false }]);
    ctrl_s(&mut s);
    let message = asked(&mut s).expect("T02: asked");
    assert!(message.contains(&line(2)) && message.contains(&text("shell.marp-loss.position")), "T02: {message}");
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

fn t03() {
    let (mut s, file, before) = open("basic.md");
    align_title(&mut s, 2, TextAlign::Center);
    ctrl_s(&mut s);
    let message = asked(&mut s).expect("T03: asked");
    assert!(message.contains(&line(3)) && message.contains(&text("shell.marp-loss.text-format")), "T03: {message}");
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

fn t04() {
    let (mut s, file, before) = open("basic.md");
    // The size of slide 3's title, the colour of slide 4's.
    for (slide, size) in [(2usize, true), (3, false)] {
        let (id, shape) = shape_of(&mut s, slide, MarpRole::Title);
        let mut body = shape.text_body().cloned().expect("a text");
        for run in body.paragraphs.iter_mut().flat_map(|p| p.runs.iter_mut()) {
            if size {
                run.style.font_size = Some(run.style.font_size.unwrap_or(3200) + 1200);
            } else {
                run.style.color = Some(ibis_doc_model::Rgb::from_rgb(0xc0, 0x10, 0x10));
                run.style.color_theme = None;
            }
        }
        run(&mut s, vec![Command::SetTextBody { slide: id, shape: shape.id, body }]);
    }
    ctrl_s(&mut s);
    let message = asked(&mut s).expect("T04: asked");
    assert!(message.contains(&line(3)) && message.contains(&line(4)), "T04: both slides: {message}");
    assert!(message.contains(&text("shell.marp-loss.text-format")), "T04: {message}");
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

fn t05() {
    let (mut s, file, before) = open("basic.md");
    let p = deck(&mut s);
    let slide = p.slides[1].id;
    let frame = p.slides[1].shapes[0].frame;
    run(&mut s, vec![Command::InsertShape { slide, shapes: vec![(p.slides[1].shapes.len(), Shape::text_box(ShapeId(900_001), frame, "足した図形"))] }]);
    ctrl_s(&mut s);
    let message = asked(&mut s).expect("T05: asked");
    assert!(message.contains(&line(2)) && message.contains(&text("shell.marp-loss.shapes")), "T05: {message}");
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

fn t06() {
    let (mut s, file, before) = open("basic.md");
    let (id, shape) = shape_of(&mut s, 2, MarpRole::Title);
    run(&mut s, vec![Command::DeleteShape { slide: id, shapes: vec![shape.id], with_attached: false }]);
    // Whether the Markdown read back is the deck as it is now decides it (the design leaves it so).
    let lost = s.with(|e, _| !ibis_formats::marp::loss::losses(e.presentation(), e.path.as_deref().and_then(|p| p.parent())).is_empty());
    ctrl_s(&mut s);
    if lost {
        assert!(asked(&mut s).is_some(), "T06: the read-back differs, so it asks");
        assert_eq!(std::fs::read(&file).unwrap(), before);
    } else {
        assert!(asked(&mut s).is_none(), "T06: the read-back is the same, so it saves");
        wait_for(&mut s, |s| s.with(|e, _| !e.is_dirty()));
        assert!(!s.with(|e, _| e.is_dirty()));
    }
}

fn t07() {
    let (mut s, file, _) = open("basic.md");
    let (id, shape) = shape_of(&mut s, 0, MarpRole::Title);
    run(&mut s, vec![Command::SetText { slide: id, shape: shape.id, text: "架空の新製品の紹介（改）".into() }]);
    ctrl_s(&mut s);
    assert!(asked(&mut s).is_none(), "T07: a text is said by the Markdown: no question");
    wait_for(&mut s, |s| s.with(|e, _| !e.is_dirty()));
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.contains("# 架空の新製品の紹介（改）"), "T07: the new text is written: {written}");
    s.reload_saved();
    let (_, title) = shape_of(&mut s, 0, MarpRole::Title);
    assert!(title.text_body().unwrap().text().contains("（改）"), "T07: read again, the new text");
}

fn t09() {
    let (mut s, file, before) = open("basic.md");
    ctrl_s(&mut s);
    assert!(asked(&mut s).is_none(), "T09: nothing changed: no question");
    s.wait(300);
    s.settle();
    assert_eq!(std::fs::read(&file).unwrap(), before, "T09: the bytes are the same");
}

fn t10() {
    // E13: a slide moved (the Markdown says the order).
    let (mut s, file, _) = open("basic.md");
    let id = deck(&mut s).slides[4].id;
    run(&mut s, vec![Command::MoveSlide { slide: id, index: 3 }]);
    ctrl_s(&mut s);
    assert!(asked(&mut s).is_none(), "T10: the slides' order is said by the Markdown: no question");
    wait_for(&mut s, |s| s.with(|e, _| !e.is_dirty()));
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(written.find("## 数字の比べ").unwrap() < written.find("## 手順とコード").unwrap(), "T10: written in the new order");
    drop(s);
    // E15: a move undone.
    let (mut s, _, _) = open("basic.md");
    move_title(&mut s, 1, 360_000);
    s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
    s.settle();
    ctrl_s(&mut s);
    assert!(asked(&mut s).is_none(), "T10: a move undone: no question");
}

fn t11() {
    let (mut s, _, _) = open("basic.md");
    let (id, shape) = shape_of(&mut s, 1, MarpRole::Title);
    run(&mut s, vec![Command::SetText { slide: id, shape: shape.id, text: "第 1 部 なぜ作ったのか".into() }]);
    move_title(&mut s, 1, 360_000);
    ctrl_s(&mut s);
    let message = asked(&mut s).expect("T11: asked");
    assert!(message.contains(&text("shell.marp-loss.position")), "T11: the move: {message}");
    assert!(!message.contains(&text("shell.marp-loss.text-format")), "T11: not the text: {message}");
}

fn t12() {
    let (mut s, file, before) = open("basic.md");
    move_title(&mut s, 1, 360_000);
    let moved = shape_of(&mut s, 1, MarpRole::Title).1.frame;
    // The button キャンセル.
    ctrl_s(&mut s);
    assert!(asked(&mut s).is_some());
    s.update(|e, _, cx| e.answer_ask(false, cx));
    s.wait(200);
    s.settle();
    assert_eq!(std::fs::read(&file).unwrap(), before, "T12: キャンセル: the file as it was");
    assert!(s.with(|e, _| e.is_dirty()), "T12: still edited");
    assert_eq!(shape_of(&mut s, 1, MarpRole::Title).1.frame, moved, "T12: the move stays");
    // Escape.
    ctrl_s(&mut s);
    assert!(asked(&mut s).is_some());
    s.key("escape");
    s.wait(200);
    s.settle();
    assert!(asked(&mut s).is_none(), "T12/T16: Escape closes the question");
    assert_eq!(std::fs::read(&file).unwrap(), before, "T12: Escape: the file as it was");
    s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
    s.settle();
    assert_ne!(shape_of(&mut s, 1, MarpRole::Title).1.frame, moved, "T12: undone");
}

fn t13() {
    let (mut s, file, before) = open("basic.md");
    align_title(&mut s, 2, TextAlign::Center);
    ctrl_s(&mut s);
    assert!(asked(&mut s).is_some());
    s.update(|e, _, cx| e.answer_ask_alt(cx));
    wait_for(&mut s, |s| s.with(|e, _| !e.is_dirty()));
    assert!(!s.with(|e, _| e.is_dirty()), "T13: written, no edits left");
    let written = std::fs::read_to_string(&file).unwrap();
    assert_ne!(written.as_bytes(), before.as_slice(), "T13: the Markdown is written");
    // T30: the other slides' lines are as they were (slide 3 is written again from its text).
    let (a, b) = (slides_of(&String::from_utf8(before).unwrap()), slides_of(&written));
    assert_eq!(a.len(), b.len());
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        // (The front matter is slide 1's first part; slide 3 is the fourth part.)
        if i != 3 {
            assert_eq!(x, y, "T30: part {i} as it was");
        }
    }
    s.reload_saved();
    let (_, title) = shape_of(&mut s, 2, MarpRole::Title);
    assert_ne!(title.text_body().unwrap().paragraphs[0].align, Some(TextAlign::Center), "T13: read again, the centring is lost");
}

fn pptx_chosen(enter: bool, label: &str) {
    let (mut s, file, before) = open("basic.md");
    move_title(&mut s, 1, 360_000);
    let moved = shape_of(&mut s, 1, MarpRole::Title).1.frame;
    let target = s.dir().join("basic.pptx");
    let _ = std::fs::remove_file(&target);
    button_probe::answer_paths_with(Some(target.clone()));
    ctrl_s(&mut s);
    assert!(asked(&mut s).is_some(), "{label}: asked");
    if enter {
        s.key("enter");
    } else {
        s.update(|e, _, cx| e.answer_ask(true, cx));
    }
    wait_for(&mut s, |s| target.exists() && s.with(|e, _| !e.is_dirty()));
    button_probe::answer_paths_with(None);
    assert_eq!(button_probe::suggested_name().as_deref(), Some("basic.pptx"), "{label}: 名前を付けて保存 suggests the .pptx");
    assert!(target.exists(), "{label}: the .pptx is written");
    assert_eq!(std::fs::read(&file).unwrap(), before, "{label}: the .md as it was");
    let back = ibis_odf::read(&std::fs::read(&target).unwrap()).unwrap();
    assert!(back.slides[1].shapes.iter().any(|sh| sh.frame.x == moved.x && sh.frame.y == moved.y), "{label}: the .pptx keeps the move");
    assert_eq!(s.with(|e, _| e.path.clone()).as_deref(), Some(target.as_path()), "{label}/Q3: the document is the .pptx now");
}

fn t14() {
    pptx_chosen(false, "T14");
}

fn t15() {
    pptx_chosen(true, "T15");
}

fn t17() {
    let (mut s, file, _) = open("basic.md");
    align_title(&mut s, 2, TextAlign::Center);
    ctrl_s(&mut s);
    s.update(|e, _, cx| e.answer_ask_alt(cx));
    wait_for(&mut s, |s| s.with(|e, _| !e.is_dirty()));
    let first = std::fs::read(&file).unwrap();
    // The same again (the centring is the deck's still, then a text): not asked.
    align_title(&mut s, 2, TextAlign::Center);
    let (id, shape) = shape_of(&mut s, 0, MarpRole::Title);
    run(&mut s, vec![Command::SetText { slide: id, shape: shape.id, text: "架空の新製品".into() }]);
    ctrl_s(&mut s);
    assert!(asked(&mut s).is_none(), "T17: the same losses as accepted: not asked again");
    wait_for(&mut s, |s| s.with(|e, _| !e.is_dirty()));
    assert_ne!(std::fs::read(&file).unwrap(), first, "T17: written");
    // A new one: asked.
    move_title(&mut s, 1, 360_000);
    ctrl_s(&mut s);
    let message = asked(&mut s).expect("T17: a new loss is asked");
    assert!(message.contains(&line(2)), "T17: {message}");
}

fn t18_t19() {
    let (mut s, _, _) = open("basic.md");
    move_title(&mut s, 1, 360_000);
    let other = s.dir().join("other.md");
    let _ = std::fs::remove_file(&other);
    button_probe::answer_paths_with(Some(other.clone()));
    s.update(|e, w, cx| e.save_as(&SaveAs, w, cx));
    s.wait(200);
    s.settle();
    button_probe::answer_paths_with(None);
    assert!(asked(&mut s).is_some(), "T18: 名前を付けて保存 as .md asks");
    s.update(|e, _, cx| e.answer_ask(false, cx));
    s.settle();
    assert!(!other.exists(), "T18: キャンセル: other.md is not made");
    // T19: as a .pptx: no question.
    let pptx = s.dir().join("other.pptx");
    let _ = std::fs::remove_file(&pptx);
    button_probe::answer_paths_with(Some(pptx.clone()));
    s.update(|e, w, cx| e.save_as(&SaveAs, w, cx));
    wait_for(&mut s, |s| pptx.exists() && s.with(|e, _| !e.is_dirty()));
    button_probe::answer_paths_with(None);
    assert!(asked(&mut s).is_none(), "T19: no question for a .pptx");
    assert!(pptx.exists(), "T19: written");
}

fn t20_t21() {
    // T20: the close button, 保存.
    let (mut s, file, before) = open("basic.md");
    move_title(&mut s, 1, 360_000);
    assert!(!s.press_close_button(), "T20: the edited window asks to save");
    s.settle();
    assert!(s.with(|e, _| e.save_confirm_dialog_open));
    s.update(|e, w, cx| e.confirm_save_and_close(w, cx));
    s.settle();
    assert!(asked(&mut s).is_some(), "T20: 保存 asks what the Markdown loses");
    s.update(|e, _, cx| e.answer_ask(false, cx));
    s.settle();
    assert_eq!(s.window_count(), 1, "T20: キャンセル: the window stays");
    assert_eq!(std::fs::read(&file).unwrap(), before, "T20: the file as it was");
    assert!(s.with(|e, _| e.is_dirty()));
    // T21: quitting, 保存: the same, and キャンセル stops the quit.
    assert!(!s.with_app(|app| app.should_quit()), "T21: quitting asks");
    s.settle();
    assert!(s.with(|e, _| e.save_confirm_dialog_open));
    s.update(|e, w, cx| e.confirm_save_and_close(w, cx));
    s.settle();
    assert!(asked(&mut s).is_some(), "T21: 保存 asks what the Markdown loses");
    s.update(|e, _, cx| e.answer_ask(false, cx));
    s.settle();
    assert_eq!(s.window_count(), 1, "T21: キャンセル: the window stays");
    assert_eq!(std::fs::read(&file).unwrap(), before);
    // T20: 閉じる (the file closes, the window stays), 保存, .pptx として保存: the .pptx is written and the file closes after it.
    let target = s.dir().join("basic.pptx");
    let _ = std::fs::remove_file(&target);
    s.update(|e, _, cx| e.ask_to_save(false, cx));
    s.update(|e, w, cx| e.confirm_save_and_close(w, cx));
    s.settle();
    assert!(asked(&mut s).is_some(), "T20: 保存 asks");
    button_probe::answer_paths_with(Some(target.clone()));
    s.update(|e, _, cx| e.answer_ask(true, cx));
    wait_for(&mut s, |s| target.exists() && s.with(|e, _| !e.has_document));
    button_probe::answer_paths_with(None);
    assert!(target.exists(), "T20: the .pptx is written");
    assert!(!s.with(|e, _| e.has_document), "T20: and the file closes after it, as 保存 does");
    assert_eq!(std::fs::read(&file).unwrap(), before, "T20: the .md as it was");
}

fn t22() {
    let (mut s, file, before) = open("basic.md");
    move_title(&mut s, 1, 360_000);
    let moved = shape_of(&mut s, 1, MarpRole::Title).1.frame;
    let copy = s.update(|e, _, _| e.write_autorecover_snapshot()).expect("T22: the copy is written");
    assert_eq!(copy.extension().and_then(|e| e.to_str()), Some("pptx"), "T22: the copy is a .pptx: {}", copy.display());
    let back = ibis_odf::read(&std::fs::read(&copy).unwrap()).unwrap();
    assert!(back.slides[1].shapes.iter().any(|sh| sh.frame.x == moved.x && sh.frame.y == moved.y), "T22: it keeps the move");
    assert_eq!(std::fs::read(&file).unwrap(), before, "T22: the .md as it was");
    s.update(|e, _, _| e.cleanup_active_autorecover_file());
}

fn t23() {
    use crate::shell::host::{self, HostCapabilities, HostEvent, HostOptions, MemoryHost, SaveTrigger};
    use std::rc::Rc;
    struct HostGuard;
    impl Drop for HostGuard {
        fn drop(&mut self) {
            host::uninstall();
        }
    }
    let _guard = HostGuard;
    let host = MemoryHost::new();
    let folder = host.add_folder(None, "Slides", true);
    let bytes = std::fs::read(crate::shell::scenario::fixture(&format!("{DIR}/basic.md"))).expect("basic.md");
    let file = host.add_file(Some(&folder), "basic.md", &bytes);
    host::install(Rc::new(host.clone()), HostCapabilities::all(), HostOptions { auto_save_seconds: Some(5), ..HostOptions::default() });
    host.set_current(Some(&file));
    let mut s = Scenario::start_view();
    let version = host.version_of(&file).expect("version");
    s.update(|e, w, cx| e.host_load("basic.md".into(), bytes.clone(), version.clone(), Some(folder.clone()), false, None, true, w, cx).expect("host load"));
    s.settle();
    move_title(&mut s, 1, 360_000);
    let base = s.with(|e, _| e.host.last_auto_save_ms);
    let fired = s.update(|e, w, cx| e.host_auto_save_tick(base + 10_000, w, cx));
    s.wait(300);
    s.settle();
    assert!(!fired, "T23: not written");
    assert!(s.with(|e, _| e.is_dirty()), "T23: still edited");
    assert!(!host.events().contains(&HostEvent::Saved(SaveTrigger::Auto)), "T23: no Saved(Auto): {:?}", host.events());
    assert_eq!(host.version_of(&file), Some(version), "T23: the host's file as it was");
    assert_eq!(s.with(|e, _| e.infobar_kind()), Some(crate::shell::infobar::InfoBarKind::MarpAutoSaveHeld), "T23: the bar says so");
    // Once: the next look neither writes nor tells again (the bar stays).
    let fired = s.update(|e, w, cx| e.host_auto_save_tick(base + 20_000, w, cx));
    assert!(!fired);
    // ⌘S with the host: the question.
    ctrl_s(&mut s);
    assert!(asked(&mut s).is_some(), "T23: the host's ⌘S asks");
    s.update(|e, _, cx| e.answer_ask(false, cx));
    s.settle();
}

/// A deck of `n` slides, each a title, written under the scenario's folder.
fn made_deck(s: &Scenario, name: &str, n: usize) -> std::path::PathBuf {
    let mut md = String::from("---\nmarp: true\n---\n");
    for i in 0..n {
        if i > 0 {
            md.push_str("\n---\n");
        }
        md.push_str(&format!("\n# スライド {}\n", i + 1));
    }
    let path = s.dir().join(name);
    std::fs::write(&path, md).unwrap();
    path
}

fn open_made(name: &str, n: usize) -> (Scenario, std::path::PathBuf) {
    let start = Scenario::start_view();
    let path = made_deck(&start, name, n);
    drop(start);
    let root = crate::shell::scenario::fixture("");
    let relative = path.strip_prefix(&root).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_else(|_| panic!("{} under {}", path.display(), root.display()));
    let mut s = Scenario::open(&relative);
    let file = s_path(&mut s);
    (s, file)
}

fn t29() {
    let (mut s, _) = open_made("twenty.md", 20);
    for slide in 0..20 {
        move_title(&mut s, slide, 360_000);
    }
    ctrl_s(&mut s);
    let message = asked(&mut s).expect("T29: asked");
    assert!(message.contains(&line(1)) && message.contains(&line(8)), "T29: the first eight: {message}");
    assert!(!message.contains(&line(9)), "T29: not the ninth: {message}");
    let more = crate::shell::i18n::plural("shell.marp-loss.more", Some(12), &[("count", &12)]);
    assert!(message.contains(&more), "T29: and 12 more: {message}");
}

fn t31() {
    // Front matter only.
    let (mut s, file) = open_made("empty.md", 0);
    ctrl_s(&mut s);
    s.wait(200);
    s.settle();
    assert!(file.exists(), "T31: an empty deck saves without a crash");
    drop(s);
    // One slide, moved.
    let (mut s, _) = open_made("one.md", 1);
    move_title(&mut s, 0, 360_000);
    ctrl_s(&mut s);
    assert!(asked(&mut s).expect("T31: one slide asks").contains(&line(1)));
    drop(s);
    // The last slide.
    let (mut s, _) = open_made("three.md", 3);
    move_title(&mut s, 2, 360_000);
    ctrl_s(&mut s);
    let message = asked(&mut s).expect("T31: the last slide asks");
    assert!(message.contains(&line(3)) && !message.contains(&line(2)), "T31: slide 3 only: {message}");
}

