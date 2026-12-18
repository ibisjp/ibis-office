// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0211 (the user's request): the ruby dialog and the copy and paste of text with rubies (design: `tasks/doc/test-design/K0211-ruby-dialog.md`).
//! Stage (a): T1–T4, T6–T8 (the dialog's width, its alignment dropdown, the caret at the end), T51, T53, T55, T56, T61–T63 (copy and paste),
//! T89–T92 (the dialog's height). Stage (b): T71, T73, T77 (the offset 2 pt at first), T78, T80–T83, T85, T86 (the file's offset), T91.

use super::issue380_tests::{center, hits, make_with_settings, readings, bases, body, field, make, ok_button, open, ruby_xml, rubies, select_and_open, state, text_p};
use crate::ruby_panel::OFFSET_VARIABLE;
use crate::ext::*;
use crate::scenarios::DocSteps;
use crate::shell::scenario::Scenario;
use crate::shell::scenario::button_probe;
use ibis_doc_model::FlowPos;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0211_t51_t61_t62_t63_a_paragraph_with_rubies_copied_and_pasted", whole_paragraph as fn()),
        ("docx::k0211_t53_the_menu_bars_copy_and_paste", menu_bar),
        ("docx::k0211_t55_part_of_a_paragraph_and_a_ruby_alone_cut", part_of_a_paragraph),
        ("docx::k0211_t56_pasted_in_another_window", another_window),
        ("docx::k0211_t01_t03_t06_t07_the_dialog_is_800_wide_its_alignment_as_its_font_the_caret_at_the_end", dialog_shape),
        ("docx::k0211_t02_t04_a_narrow_window", narrow_window),
        ("docx::k0211_t08_the_caret_at_the_end_after_a_split", caret_after_split),
        ("docx::k0211_t89_t90_t92_no_vertical_scroll_bar", dialog_height),
        ("docx::k0211_t71_t73_a_new_ruby_is_2_pt_above_words", two_points),
        ("docx::k0211_t77_t86_an_ok_without_a_change_keeps_the_other_rubies", unify_changed_only),
        ("docx::k0211_t78_t82_t83_the_offset_given_is_the_files", file_offset_kept),
        ("docx::k0211_t80_closed_or_unchanged_the_file_keeps_its_offset", file_offset_untouched),
        ("docx::k0211_t81_a_ruby_first_and_a_wrong_value_ignored", file_offset_read),
        ("docx::k0211_t85_odt_keeps_it_rtf_does_not", file_offset_formats),
        ("docx::k0211_t91_no_vertical_scroll_bar_after_changes", dialog_height_after_changes),
        ("docx::k0211_t83_the_offset_kept_whatever_the_file_was", file_offset_every_kind),
        ("docx::k0211_t09_t10_t11_t12_a_translucent_line_where_the_pointer_is", hover_line),
        ("docx::k0211_t13_t14_t15_a_click_on_a_ruby_puts_the_caret_there", ruby_click),
        ("docx::k0211_t16_t17_t18_t21_a_drag_on_a_ruby_selects_in_the_field", ruby_drag),
        ("docx::k0211_t19_t21_the_fields_selection_is_the_previews", field_selection),
        ("docx::k0211_t23_t28_the_dialogs_copy", dialog_copy),
        ("docx::k0211_t20_a_selection_by_the_mouse_in_the_field_is_drawn", field_mouse),
        ("docx::k0211_t22_the_lines_and_the_selection_in_the_dark", dark_look),
        ("docx::k0211_t29_t30_the_bases_menu_has_the_common_copy", base_menu),
        ("docx::k0211_t31_t32_t33_t34_t35_the_rubys_menu_cuts_copies_and_pastes", ruby_menu),
        ("docx::k0211_t41_t43_t49_the_bar_under_a_long_preview", preview_bar),
        ("docx::k0211_t44_t45_t46_t48_t50_a_pair_chosen_is_scrolled_into_view", reveal_pair),
        ("docx::k0211_t96_t97_t98_t103_t112_the_caret_between_the_characters_of_a_base", caret_between_bases),
        ("docx::k0211_t98_up_and_down_stop_between_the_characters_of_a_base", caret_up_down_in_base),
        ("docx::k0211_t99_ctrl_arrows_step_over_each_ruby_pair_as_a_word", word_step_over_rubies),
        ("docx::k0211_t100_t101_a_click_and_a_drag_in_a_base", click_in_a_base),
        ("docx::k0211_t100_d25_click_on_the_ruby_text_places_the_caret_in_its_base", click_on_ruby_above_base),
        ("docx::k0211_t102_touch_tap_and_selection_handles_move_a_character_at_a_time", touch_tap_and_handles_in_base),
        ("docx::k0211_t103_t108_t111_a_part_of_a_pair_copied_deleted_typed_into_and_bold", parts_of_a_pair),
        ("docx::k0211_t109_ime_composing_in_a_base_underlines_commits_and_cancels", ime_inside_a_base),
        ("docx::k0211_t113_a_bookmark_after_a_ruby_stays", bookmark_after_a_ruby),
        ("docx::k0211_t113_t65_comments_and_tracked_changes_around_rubies_stay", comments_and_revisions_around_rubies),
        ("docx::k0211_t114_t115_t116_preview_selects_one_character_at_a_time", preview_char_selection_join_and_split),
    ]
}

const SENTENCE: &str = "徳川家康と豊臣秀吉は戦った。";

fn run(text: &str) -> String {
    format!(r#"<w:r><w:rPr><w:rFonts w:ascii="游明朝" w:eastAsia="游明朝" w:hAnsi="游明朝"/></w:rPr><w:t>{text}</w:t></w:r>"#)
}

/// The user's sentence with three rubies of different values (size, raise, alignment), and a second paragraph 「あいう」 in another face to paste into.
fn sentence_doc(name: &str) -> Scenario {
    let p = format!(
        "<w:p>{}{}{}{}{}{}</w:p>",
        ruby_xml("徳川家康", "とくがわいえやす", "distributeSpace", 10, 20, 21),
        run("と"),
        ruby_xml("豊臣秀吉", "とよとみひでよし", "center", 12, 24, 21),
        run("は"),
        ruby_xml("戦", "たたか", "right", 10, 18, 21),
        run("った。"),
    );
    let other = r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="ＭＳ ゴシック" w:eastAsia="ＭＳ ゴシック" w:hAnsi="ＭＳ ゴシック"/><w:sz w:val="24"/></w:rPr><w:t>あいう</w:t></w:r></w:p>"#;
    open(&format!("k0211-{name}"), &format!("{p}{other}"), "")
}

fn select(s: &mut Scenario, n: usize, from: usize, to: usize) {
    let id = body(&s.document())[n].id;
    s.update(|e, _, cx| {
        let st = e.doc_state_mut().unwrap();
        st.anchor = if from == to { None } else { Some(FlowPos::new(id, from)) };
        st.caret = Some(FlowPos::new(id, to));
        cx.notify();
    });
}

fn clipboard_text(s: &mut Scenario) -> String {
    s.update(|_, _, cx| cx.read_from_clipboard().and_then(|i| i.text()).unwrap_or_default())
}

/// T51 (the user's steps: the whole sentence, Ctrl+C, Enter at its end, Ctrl+V), T61 (the OS's text is the bases), T62 (one undo), T63 (saved and read again).
fn whole_paragraph() {
    let mut s = sentence_doc("whole");
    let source = body(&s.document())[0].clone();
    assert_eq!(bases(&source), SENTENCE);
    let want = rubies(&source);
    assert_eq!(want.len(), 3);
    select(&mut s, 0, 0, source.len());
    s.key("cmd-c");
    assert_eq!(clipboard_text(&mut s).trim_end(), SENTENCE, "T61: the OS's text is the bases");
    select(&mut s, 0, source.len(), source.len());
    s.key("enter");
    let before = s.document();
    s.key("cmd-v");
    let after = s.document();
    let pasted: Vec<_> = body(&after).into_iter().filter(|p| bases(p) == SENTENCE).collect();
    assert_eq!(pasted.len(), 2, "T51: the sentence twice, {:?}", body(&after).iter().map(bases).collect::<Vec<_>>());
    assert_eq!(rubies(&pasted[1]), want, "T51: the rubies as they were");
    s.key("cmd-z");
    assert_eq!(s.document(), before, "T62: one undo");
    s.key("cmd-shift-z");
    assert_eq!(s.document(), after, "T62: redo");
    s.save_as("k0211-whole-saved.docx");
    let saved = s.reopen();
    let doc = saved.flow.as_deref().expect("a document");
    let read: Vec<_> = body(doc).into_iter().filter(|p| bases(p) == SENTENCE).collect();
    assert_eq!(read.len(), 2, "T63");
    assert_eq!(rubies(&read[1]), want, "T63: the rubies read again");
}

/// T53: the menu bar's 編集 ▸ コピー and 貼り付け give what the keys give.
fn menu_bar() {
    let mut s = sentence_doc("menu");
    let source = body(&s.document())[0].clone();
    select(&mut s, 0, 0, 9); // 徳川家康 (4 positions), と, 豊臣秀吉 (4): K0211 D24 A
    s.menu("edit.copy");
    assert_eq!(clipboard_text(&mut s), "徳川家康と豊臣秀吉");
    let other = body(&s.document())[1].len();
    select(&mut s, 1, other, other);
    s.menu("edit.paste");
    let p = body(&s.document())[1].clone();
    assert_eq!(bases(&p), "あいう徳川家康と豊臣秀吉");
    assert_eq!(rubies(&p), rubies(&source)[..2].to_vec());
}

/// T55: (1) 「と豊臣秀吉は」, a ruby between letters; (2) a ruby alone, cut and undone.
fn part_of_a_paragraph() {
    let mut s = sentence_doc("part");
    let source = body(&s.document())[0].clone();
    select(&mut s, 0, 4, 10);
    s.key("cmd-c");
    assert_eq!(clipboard_text(&mut s), "と豊臣秀吉は");
    select(&mut s, 1, 0, 0);
    s.key("cmd-v");
    let p = body(&s.document())[1].clone();
    assert_eq!(bases(&p), "と豊臣秀吉はあいう");
    assert_eq!(rubies(&p), vec![rubies(&source)[1].clone()]);
    // (2) The ruby 徳川家康 alone, cut: gone from the sentence, back with one undo; pasted it is the ruby.
    let before = s.document();
    select(&mut s, 0, 0, 4);
    s.key("cmd-x");
    assert_eq!(bases(&body(&s.document())[0]), "と豊臣秀吉は戦った。");
    assert_eq!(clipboard_text(&mut s), "徳川家康");
    let end = body(&s.document())[1].len();
    select(&mut s, 1, end, end);
    s.key("cmd-v");
    let p = body(&s.document())[1].clone();
    assert_eq!(bases(&p), "と豊臣秀吉はあいう徳川家康");
    assert_eq!(rubies(&p), vec![rubies(&source)[1].clone(), rubies(&source)[0].clone()]);
    s.key("cmd-z");
    s.key("cmd-z");
    assert_eq!(s.document(), before, "T62: the cut is one undo");
}

/// T56: copied in one window, pasted in another document's window (its own default face): the rubies and their values as they were.
fn another_window() {
    let mut s = sentence_doc("source");
    let source = body(&s.document())[0].clone();
    select(&mut s, 0, 0, 9);
    s.key("cmd-c");
    let clipboard = s.update(|_, _, cx| cx.read_from_clipboard().unwrap());
    drop(s);
    let other = r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="ＭＳ ゴシック" w:eastAsia="ＭＳ ゴシック" w:hAnsi="ＭＳ ゴシック"/><w:sz w:val="28"/></w:rPr><w:t>かきく</w:t></w:r></w:p>"#;
    let mut d = Scenario::open(&make("k0211-destination", other, ""));
    d.update(|_, _, cx| cx.write_to_clipboard(clipboard));
    select(&mut d, 0, 3, 3);
    d.key("cmd-v");
    let p = body(&d.document())[0].clone();
    assert_eq!(bases(&p), "かきく徳川家康と豊臣秀吉");
    assert_eq!(rubies(&p), rubies(&source)[..2].to_vec());
}

fn dialog_bounds(s: &mut Scenario) -> gpui_kit::Bounds<gpui_kit::Pixels> {
    for _ in 0..3 {
        s.draw_once();
    }
    s.with(|e, _| e.dialog.bounds).expect("the dialog")
}

fn widths(id: &str) -> f32 {
    f32::from(button_probe::bounds(id).unwrap_or_else(|| panic!("{id} drawn")).size.width)
}

/// The ruby field: (its value's length, the caret, the selection).
fn caret(s: &mut Scenario) -> (usize, usize, std::ops::Range<usize>) {
    state(s, |r, cx| {
        let i = r.text.read(cx);
        (i.value().len(), i.cursor(), i.selected_range())
    })
}

/// T1 (800 px in a 1600 × 1000 window), T3 (the alignment's button as wide as the font's), T6 (the caret at the end, nothing selected, a letter typed is
/// added), T7 (a ruby the text has: the same).
fn dialog_shape() {
    let _probe = button_probe::Probe::new();
    let mut s = sentence_doc("shape");
    s.size(1600., 1000.);
    select_and_open(&mut s, 0, 0, Some(1));
    let b = dialog_bounds(&mut s);
    assert!((f32::from(b.size.width) - 800.).abs() <= 1., "T1: {:?}", b.size);
    let (align, font) = (widths("ruby-align"), widths("ruby-font"));
    assert!((align - font).abs() <= 1., "T3: alignment {align}, font {font}");
    let (len, at, sel) = caret(&mut s);
    assert_eq!(field(&mut s, |r| &r.text), "とくがわいえやす", "T7: the ruby the text has");
    assert_eq!((at, sel.clone()), (len, len..len), "T7: the caret at the end, nothing selected");
    s.type_text("a");
    assert_eq!(field(&mut s, |r| &r.text), "とくがわいえやすa", "T6: the letter is added at the end");
}

/// T2 and T4: in a 600 px window the dialog is no wider than the window and at least 320 px, its alignment as wide as its font.
fn narrow_window() {
    let _probe = button_probe::Probe::new();
    let mut s = sentence_doc("narrow");
    s.size(600., 720.);
    select_and_open(&mut s, 0, 0, Some(1));
    let b = dialog_bounds(&mut s);
    let w = f32::from(b.size.width);
    assert!((320. ..=600.).contains(&w), "T2: {w}");
    let (align, font) = (widths("ruby-align"), widths("ruby-font"));
    assert!((align - font).abs() <= 1., "T4: alignment {align}, font {font}");
}

/// T8: after Shift+Enter splits the pair, the current pair's ruby has the caret at its end.
fn caret_after_split() {
    let mut s = sentence_doc("split");
    select_and_open(&mut s, 0, 0, Some(1));
    s.key("left");
    s.key("left");
    s.key("left");
    s.key("left");
    s.key("shift-enter");
    let (len, at, sel) = caret(&mut s);
    assert_eq!((at, sel), (len, len..len), "T8");
}

/// T89, T90, T92: the dialog in the windows of a 1366 × 768 screen at 100 % (1366 × 728) and a 1920 × 1080 screen at 150 % (1280 × 650) has no
/// vertical scroll bar and is inside the window; in a 1280 × 500 window its OK button is in the window. The heights are printed (T89).
fn dialog_height() {
    let _probe = button_probe::Probe::new();
    for (w, h, scroll_allowed) in [(1366., 728., false), (1280., 650., false), (1280., 500., true)] {
        let mut s = sentence_doc(&format!("height-{w}x{h}"));
        s.size(w, h);
        select_and_open(&mut s, 0, 0, None);
        let b = dialog_bounds(&mut s);
        let over = s.with(|e, _| f32::from(e.dialog.scroll.max_offset().y));
        eprintln!("T89 {w}x{h}: the dialog {:.1} x {:.1} at y {:.1}, the body over its room by {over:.1} px", f32::from(b.size.width), f32::from(b.size.height), f32::from(b.origin.y));
        if !scroll_allowed {
            assert!(over <= 0.5, "T90 {w}x{h}: a vertical scroll bar ({over} px)");
            assert!(f32::from(b.origin.y + b.size.height) <= h, "T90 {w}x{h}: the dialog is inside the window");
        }
        let ok = button_probe::bounds("ruby-apply").expect("the OK button drawn");
        assert!(f32::from(ok.origin.y + ok.size.height) <= h, "T92 {w}x{h}: OK in the window ({ok:?})");
    }
}

fn set_offset(s: &mut Scenario, typed: &str) {
    let input = state(s, |r, _| r.offset.clone());
    s.update(|_, w, cx| input.update(cx, |i, cx| i.set_value(typed, w, cx)));
}

fn variable(s: &mut Scenario) -> Option<String> {
    s.document().doc_variables.get(OFFSET_VARIABLE).cloned()
}

/// Two paragraphs with no ruby, in a file with a `word/settings.xml` as Word's files have (the docx saver writes `w:docVars` into it).
fn two_paragraphs(name: &str) -> Scenario {
    crate::ruby_reading::give_readings(Some(readings));
    crate::shell::settings::set(crate::ruby_panel::UNIFY_KEY, "1");
    let body = format!("{}{}", text_p("徳川家康", "游明朝", 21), text_p("豊臣秀吉", "游明朝", 21));
    Scenario::open(&make_with_settings(&format!("k0211-{name}"), &body, "", Some(r#"<w:defaultTabStop w:val="840"/>"#)))
}

/// T71, T73: over a base of 10.5, 12, 20 and 36 pt with no ruby the field is 2; OK as it opened writes w:hpsRaise 22, 26, 42, 74 (Word's dialog for 2: twice
/// floor(pt) − 1, plus 4), and the dialog opened again on the ruby shows 2.
fn two_points() {
    for (hps, want) in [(21, 22), (24, 26), (40, 42), (72, 74)] {
        let mut s = open(&format!("k0211-two-{hps}"), &text_p("漢字", "游明朝", hps), "");
        select_and_open(&mut s, 0, 0, None);
        assert_eq!(field(&mut s, |r| &r.offset), "2", "T71 {hps}");
        ok_button(&mut s);
        let r = rubies(&body(&s.document())[0]);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].3, want * 50, "T73 {hps}");
        select_and_open(&mut s, 0, 0, Some(1));
        assert_eq!(field(&mut s, |r| &r.offset), "2", "T73 {hps}: opened again");
        s.update(|e, w, cx| e.close_dialog(w, cx));
        if hps == 21 {
            s.save_as("k0211-two.docx");
            let xml = std::fs::read(s.dir().join("k0211-two.docx")).ok().and_then(|d| ibis_formats::ibis_ooxml::Package::open(d).ok()).and_then(|p| p.read("word/document.xml").ok()).map(|x| String::from_utf8_lossy(&x).to_string()).unwrap_or_default();
            assert!(xml.contains(r#"<w:hpsRaise w:val="22"/>"#), "T73: {xml}");
        }
        assert_eq!(variable(&mut s), None, "an OK without a change leaves the file's offset");
    }
}

/// T77, T86: Word's ruby (hpsRaise 18 over 10.5 pt) in another paragraph; 統一 on and the field not changed: it keeps 18, the new ones are 22. The field
/// changed to 5: 統一 on gives it to every ruby and the file; 統一 off to the selection's and the file.
fn unify_changed_only() {
    let xml = format!("<w:p>{}</w:p>{}", ruby_xml("家康", "いえやす", "center", 10, 18, 21), text_p(SENTENCE, "游明朝", 21));
    let mut s = open("k0211-unify", &xml, "");
    select_and_open(&mut s, 1, 0, None);
    ok_button(&mut s);
    let word = rubies(&body(&s.document())[0]);
    assert_eq!(word[0].3, 900, "T77: Word's ruby keeps its raise");
    assert!(rubies(&body(&s.document())[1]).iter().all(|r| r.3 == 1100), "T77: the new ones 2 pt");
    assert_eq!(variable(&mut s), None);
    drop(s);
    for unify in [true, false] {
        let mut s = open(&format!("k0211-unify-{unify}"), &xml, "");
        select_and_open(&mut s, 1, 0, None);
        set_offset(&mut s, "5");
        s.update(|e, _, cx| e.set_ruby_unify(unify, cx));
        ok_button(&mut s);
        assert!(rubies(&body(&s.document())[1]).iter().all(|r| r.3 == 900 + 500), "T86 {unify}: the selection's");
        assert_eq!(rubies(&body(&s.document())[0])[0].3, if unify { 1400 } else { 900 }, "T86 {unify}: Word's ruby");
        assert_eq!(variable(&mut s).as_deref(), Some("5"), "T86 {unify}: the file's");
    }
    crate::shell::settings::set(crate::ruby_panel::UNIFY_KEY, "1");
}

/// T78 (5 given in paragraph 1, paragraph 2 opens at 5), T82 (one undo takes both back, redo both), T83 (saved in w:docVars, read again; another document 2).
fn file_offset_kept() {
    let mut s = two_paragraphs("file");
    select_and_open(&mut s, 0, 0, None);
    assert_eq!(field(&mut s, |r| &r.offset), "2");
    set_offset(&mut s, "5");
    ok_button(&mut s);
    assert_eq!(variable(&mut s).as_deref(), Some("5"), "T78");
    select_and_open(&mut s, 1, 0, None);
    assert_eq!(field(&mut s, |r| &r.offset), "5", "T78");
    s.update(|e, w, cx| e.close_dialog(w, cx));
    s.key("cmd-z");
    assert_eq!(variable(&mut s), None, "T82: the variable back");
    assert!(rubies(&body(&s.document())[0]).is_empty(), "T82: the rubies back, one undo");
    select_and_open(&mut s, 1, 0, None);
    assert_eq!(field(&mut s, |r| &r.offset), "2", "T82");
    s.update(|e, w, cx| e.close_dialog(w, cx));
    s.key("cmd-shift-z");
    assert_eq!(variable(&mut s).as_deref(), Some("5"), "T82: redo");
    assert_eq!(rubies(&body(&s.document())[0]).len(), 1, "T82: redo");
    s.save_as("k0211-file.docx");
    let settings = std::fs::read(s.dir().join("k0211-file.docx")).ok().and_then(|d| ibis_formats::ibis_ooxml::Package::open(d).ok()).and_then(|p| p.read("word/settings.xml").ok()).map(|x| String::from_utf8_lossy(&x).to_string()).unwrap_or_default();
    assert!(settings.contains(r#"<w:docVar w:name="IbisOffice.RubyOffset" w:val="5"/>"#), "T83: {settings}");
    s.reload_saved();
    select_and_open(&mut s, 1, 0, None);
    assert_eq!(field(&mut s, |r| &r.offset), "5", "T83: read again");
    drop(s);
    let mut other = two_paragraphs("file-other");
    select_and_open(&mut other, 0, 0, None);
    assert_eq!(field(&mut other, |r| &r.offset), "2", "T83: another document");
}

/// T80: OK without a change, the cancel action, Escape and ルビの削除 leave the file's offset as it was (none, then 5).
fn file_offset_untouched() {
    for before in [None, Some("5")] {
        let mut s = two_paragraphs(&format!("untouched-{}", before.unwrap_or("none")));
        if let Some(v) = before {
            select_and_open(&mut s, 1, 0, None);
            set_offset(&mut s, v);
            ok_button(&mut s);
        }
        let want = before.map(str::to_string);
        select_and_open(&mut s, 0, 0, None);
        ok_button(&mut s);
        assert_eq!(variable(&mut s), want, "OK without a change");
        for close in ["cancel", "escape", "remove"] {
            select_and_open(&mut s, 0, 0, Some(1));
            set_offset(&mut s, "9");
            match close {
                "cancel" => s.update(|e, w, cx| e.close_dialog(w, cx)),
                "escape" => s.key("escape"),
                _ => s.update(|e, w, cx| e.remove_ruby_dialog(w, cx)),
            }
            assert_eq!(variable(&mut s), want, "{close}");
        }
    }
}

/// T81: a selection with Word's ruby (offset 0) opens at 0 though the file says 5; "abc", "200" and "-1" in the file are none: 2.
fn file_offset_read() {
    let xml = format!("{}<w:p>{}</w:p>", text_p("豊臣秀吉", "游明朝", 21), ruby_xml("家康", "いえやす", "center", 10, 18, 21));
    let mut s = open("k0211-read", &xml, "");
    select_and_open(&mut s, 0, 0, None);
    set_offset(&mut s, "5");
    s.update(|e, _, cx| e.set_ruby_unify(false, cx));
    ok_button(&mut s);
    select_and_open(&mut s, 1, 0, Some(1));
    assert_eq!(field(&mut s, |r| &r.offset), "0", "the ruby's own");
    s.update(|e, w, cx| e.close_dialog(w, cx));
    for wrong in ["abc", "200", "-1"] {
        let mut vars = s.document().doc_variables.clone();
        vars.insert(OFFSET_VARIABLE.to_string(), wrong.to_string());
        s.update(|e, _, cx| {
            e.run_flow(vec![ibis_doc_model::FlowCommand::SetDocumentVariables(vars)], cx);
        });
        let n = body(&s.document()).len();
        let last = body(&s.document())[n - 1].len();
        let id = body(&s.document())[n - 1].id;
        s.update(|e, _, cx| {
            let st = e.doc_state_mut().unwrap();
            st.anchor = None;
            st.caret = Some(FlowPos::new(id, last));
            cx.notify();
        });
        s.key("enter");
        s.type_text("漢字");
        select_and_open(&mut s, n, 0, None);
        assert_eq!(field(&mut s, |r| &r.offset), "2", "{wrong}");
        s.update(|e, w, cx| e.close_dialog(w, cx));
    }
    crate::shell::settings::set(crate::ruby_panel::UNIFY_KEY, "1");
}

/// T85: saved as ODT and read again the offset is 5; as RTF it is not kept (D21): 2.
fn file_offset_formats() {
    use ibis_formats::docx_convert::DocxConvertFormat;
    for (ext, format, want) in [("odt", DocxConvertFormat::Odt, "5"), ("rtf", DocxConvertFormat::Rtf, "2")] {
        let mut s = two_paragraphs(&format!("formats-{ext}"));
        select_and_open(&mut s, 0, 0, None);
        set_offset(&mut s, "5");
        ok_button(&mut s);
        let path = s.dir().join(format!("k0211-formats.{ext}"));
        s.update(|e, _, cx| e.export_docx_to_file(format, &path, cx)).expect("exported");
        // The file written, read as opening it does: the dialog's offset over a selection with no ruby is the file's, else 2.
        let read = crate::read_file(&path).unwrap_or_else(|e| panic!("{ext}: {e}"));
        let doc = read.presentation.flow.as_deref().expect("a document");
        assert_eq!(crate::ruby_panel::file_offset(doc).unwrap_or(crate::ruby_panel::DEFAULT_OFFSET_PT).to_string(), want, "{ext}");
    }
}

/// T91: in a 1280 × 650 window, the offset 0 → 10, the size 5 → 8 and three splits leave no vertical scroll bar.
fn dialog_height_after_changes() {
    let _probe = button_probe::Probe::new();
    let mut s = sentence_doc("height-changes");
    s.size(1280., 650.);
    select_and_open(&mut s, 0, 0, None);
    let over = |s: &mut Scenario| {
        let b = dialog_bounds(s);
        (s.with(|e, _| f32::from(e.dialog.scroll.max_offset().y)), f32::from(b.origin.y + b.size.height))
    };
    set_offset(&mut s, "10");
    let (o, bottom) = over(&mut s);
    assert!(o <= 0.5 && bottom <= 650., "offset 10: {o} {bottom}");
    let size = state(&mut s, |r, _| r.size.input.clone());
    s.update(|e, w, cx| {
        size.update(cx, |i, cx| i.set_value("8", w, cx));
        if let Some(r) = e.doc_state_mut().and_then(|s| s.ruby.as_mut()) {
            r.size_pt = 8.0;
        }
    });
    let (o, bottom) = over(&mut s);
    assert!(o <= 0.5 && bottom <= 650., "size 8: {o} {bottom}");
    for n in 0..3 {
        s.update(|e, w, cx| e.split_ruby_at_caret(1, w, cx));
        let (o, bottom) = over(&mut s);
        assert!(o <= 0.5 && bottom <= 650., "split {n}: {o} {bottom}");
    }
    let pairs = state(&mut s, |r, _| r.pairs.len());
    eprintln!("T91: {pairs} pairs after the splits");
}

/// T83 for every kind of file (the coordinator's: a docx with no `word/settings.xml` dropped the w:docVar): a new document, a docx without settings.xml, and
/// an ODT, an RTF and a Markdown file; the offset 5 given in paragraph 1, saved as a docx, read again: paragraph 2 opens at 5, and the docx has the variable.
fn file_offset_every_kind() {
    use ibis_formats::docx_convert::DocxConvertFormat;
    let body = format!("{}{}", text_p("徳川家康", "游明朝", 21), text_p("豊臣秀吉", "游明朝", 21));
    let plain = make("k0211-kinds", &body, "");
    // The other kinds, written from the docx without settings.xml.
    let mut others = Vec::new();
    {
        let mut s = Scenario::open(&plain);
        for (ext, format) in [("odt", DocxConvertFormat::Odt), ("rtf", DocxConvertFormat::Rtf), ("md", DocxConvertFormat::Markdown)] {
            let path = s.dir().join(format!("k0211-kinds.{ext}"));
            s.update(|e, _, cx| e.export_docx_to_file(format, &path, cx)).expect("exported");
            others.push((ext, path.to_string_lossy().into_owned()));
        }
    }
    let mut kinds: Vec<(&str, Option<String>)> = vec![("new", None), ("docx without settings.xml", Some(plain))];
    kinds.extend(others.into_iter().map(|(ext, path)| (ext, Some(path))));
    for (kind, path) in kinds {
        crate::ruby_reading::give_readings(Some(readings));
        crate::shell::settings::set(crate::ruby_panel::UNIFY_KEY, "1");
        let mut s = match &path {
            Some(path) => Scenario::open(path),
            None => {
                // The application's new document: its blank file (`ibis_formats::blank_file`, which a new document is saved from), typed into.
                let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
                std::fs::create_dir_all(&dir).unwrap();
                crate::shell::scenario::write_input(dir.join("k0211-new.docx"), ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap()).unwrap();
                let mut s = Scenario::open("target/scenario-input/k0211-new.docx");
                select(&mut s, 0, 0, 0);
                s.type_text("徳川家康");
                s.key("enter");
                s.type_text("豊臣秀吉");
                s
            }
        };
        let n = body_with_text(&mut s);
        assert!(n.len() >= 2, "{kind}: two paragraphs, {n:?}");
        select_and_open(&mut s, n[0], 0, None);
        set_offset(&mut s, "5");
        ok_button(&mut s);
        let saved = s.save_as("k0211-kinds-saved.docx");
        let settings = std::fs::read(&saved).ok().and_then(|d| ibis_formats::ibis_ooxml::Package::open(d).ok()).and_then(|p| p.read("word/settings.xml").ok()).map(|x| String::from_utf8_lossy(&x).to_string()).unwrap_or_default();
        assert!(settings.contains(r#"w:name="IbisOffice.RubyOffset" w:val="5""#), "{kind}: the saved settings.xml: {settings}");
        drop(s);
        let mut again = Scenario::open(&saved.to_string_lossy());
        let n = body_with_text(&mut again);
        select_and_open(&mut again, n[1], 0, None);
        assert_eq!(field(&mut again, |r| &r.offset), "5", "{kind}: read again");
    }
}

/// The body paragraphs that have text (a converted file may have empty ones), by their index among the body's paragraphs.
fn body_with_text(s: &mut Scenario) -> Vec<usize> {
    body(&s.document()).iter().enumerate().filter(|(_, p)| !bases(p).trim().is_empty()).map(|(i, _)| i).collect()
}

/// The sentence (no ruby yet) with the dialog open over all of it: its pairs 徳川家康・は・豊臣秀吉・と・戦・った.
fn sentence_dialog(name: &str) -> Scenario {
    let mut s = open(&format!("k0211-{name}"), &text_p(SENTENCE, "游明朝", 21), "");
    select_and_open(&mut s, 0, 0, None);
    s
}

fn ruby_y(h: &crate::ruby_panel::PairHit) -> f32 {
    center(h.ruby).1
}

/// T9 (between 川 and 家: the line there, where the menu's would be: T12), T10 (a pair's ends, a pair of one character: none), T11 (over the ruby, out of
/// the preview: gone).
fn hover_line() {
    let mut s = sentence_dialog("hover");
    let h = hits(&mut s);
    let between = (f32::from(h[0].edges[2]) + 2.0, center(h[0].base).1);
    s.hover(between);
    assert_eq!(state(&mut s, |r, _| r.hover_mark), Some((0, 2)), "T9");
    assert_eq!(crate::ruby_panel::base_gap(&h, gpui_kit::point(gpui_kit::px(between.0), gpui_kit::px(between.1))), Some((0, 2)), "T12: the menu's place");
    s.screenshot("k0211-hover-line");
    for (what, at) in [("the left end", (f32::from(h[0].edges[0]) + 1.0, center(h[0].base).1)), ("the right end", (f32::from(*h[0].edges.last().unwrap()) - 1.0, center(h[0].base).1)), ("戦", center(h[4].base))] {
        s.hover(at);
        assert_eq!(state(&mut s, |r, _| r.hover_mark), None, "T10 {what}");
    }
    s.hover(between);
    s.hover((between.0, ruby_y(&h[0])));
    assert_eq!(state(&mut s, |r, _| r.hover_mark), None, "T11: over the ruby");
    s.hover(between);
    s.hover((5.0, 5.0));
    assert_eq!(state(&mut s, |r, _| r.hover_mark), None, "T11: out of the preview");
}

/// T13 (between the 3rd and 4th of とくがわいえやす), T14 (another pair's ruby: it is the current one), T15 (left of the first, right of the last).
fn ruby_click() {
    let mut s = sentence_dialog("ruby-click");
    let h = hits(&mut s);
    s.click((f32::from(h[0].ruby_edges[3]) + 1.0, ruby_y(&h[0])));
    assert_eq!(state(&mut s, |r, _| r.current), 0);
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), 3..3, "T13");
    let h = hits(&mut s);
    // The 2nd character of とよとみひでよし, its right half: the gap after it.
    let (a, b) = (f32::from(h[2].ruby_edges[1]), f32::from(h[2].ruby_edges[2]));
    s.click((a + (b - a) * 0.75, ruby_y(&h[2])));
    assert_eq!(state(&mut s, |r, _| r.current), 2, "T14: the pair clicked is the current one");
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), 2..2, "T14");
    assert_eq!(field(&mut s, |r| &r.text), "とよとみひでよし");
    let h = hits(&mut s);
    s.click((f32::from(h[2].ruby.origin.x) + 1.0, ruby_y(&h[2])));
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), 0..0, "T15: left of the first");
    let h = hits(&mut s);
    s.click((f32::from(h[2].ruby.origin.x + h[2].ruby.size.width) - 1.0, ruby_y(&h[2])));
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), 8..8, "T15: right of the last");
}

/// T16 (the 2nd to the 5th character), T17 (right to left the same; let go in one character: the caret), T18 (into the next pair: it stops at the pair's
/// end, D2 A), T21 (the field's selection is the one drawn).
fn ruby_drag() {
    let mut s = sentence_dialog("ruby-drag");
    let h = hits(&mut s);
    let y = ruby_y(&h[0]);
    let at = |n: usize| f32::from(h[0].ruby_edges[n]) + 1.0;
    s.drag((at(1), y), (at(5), y));
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), 1..5, "T16");
    let range = state(&mut s, |r, cx| r.text.read(cx).selected_range());
    assert_eq!(range, 3..15, "T16: the field's selection (bytes)");
    s.screenshot("k0211-ruby-selection");
    s.drag((at(5), y), (at(1), y));
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), 1..5, "T17: right to left");
    s.drag((at(2), y), (at(2) + 2.0, y));
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), 2..2, "T17: in one character");
    s.drag((at(4), y), (center(h[2].ruby).0, ruby_y(&h[2])));
    assert_eq!(state(&mut s, |r, _| r.current), 0, "T18: the pair stays");
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), 4..8, "T18: to its end");
}

/// T19: Shift+Left three times in the field, the last three selected; Ctrl+A all; Left none. The preview draws the field's selection (T21).
fn field_selection() {
    let mut s = sentence_dialog("field-selection");
    for _ in 0..3 {
        s.key("shift-left");
    }
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), 5..8, "T19");
    s.key("cmd-a");
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), 0..8, "T19: all");
    s.key("left");
    let sel = s.with(|e, cx| e.ruby_selection_chars(cx));
    assert_eq!(sel.start, sel.end, "T19: none");
}

fn copies(s: &mut Scenario) -> usize {
    state(s, |r, _| r.copies)
}

/// T23 (the field's selection), T24 (after a drag on the ruby), T25 (the bases chosen), T26 (the newer selection), T27 (each goes through the dialog's
/// copy), T28 (nothing selected: the clipboard stays).
fn dialog_copy() {
    let mut s = sentence_dialog("copy");
    let set_clipboard = |s: &mut Scenario, t: &str| {
        let t = t.to_string();
        s.update(move |_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(t)));
    };
    s.update(|e, w, cx| e.select_in_ruby(0, 0, 4, w, cx));
    let before = copies(&mut s);
    s.key("cmd-c");
    assert_eq!(clipboard_text(&mut s), "とくがわ", "T23");
    assert_eq!(copies(&mut s), before + 1, "T27: the key");
    let h = hits(&mut s);
    let y = ruby_y(&h[0]);
    s.drag((f32::from(h[0].ruby_edges[4]) + 1.0, y), (f32::from(h[0].ruby_edges[8]) - 1.0, y));
    s.key("cmd-c");
    assert_eq!(clipboard_text(&mut s), "いえやす", "T24");
    let h = hits(&mut s);
    let base_y = center(h[0].base).1;
    s.drag((f32::from(h[0].edges[0]) + 1.0, base_y), (f32::from(*h[1].edges.last().unwrap()) - 1.0, base_y));
    assert_eq!(state(&mut s, |r, _| r.chosen_pairs()), Some((0, 1)));
    assert_eq!(state(&mut s, |r, _| r.base_selected.clone()), Some(0..5));
    let sel = s.with(|e, cx| e.ruby_selection_chars(cx));
    assert_eq!(sel.start, sel.end, "T26: the ruby's selection went");
    s.key("cmd-c");
    assert_eq!(clipboard_text(&mut s), "徳川家康と", "T25");
    s.drag((f32::from(h[0].ruby_edges[0]) + 1.0, y), (f32::from(h[0].ruby_edges[2]) + 1.0, y));
    assert_eq!(state(&mut s, |r, _| r.base_selected.clone()), None, "T26: the bases chosen went");
    s.key("cmd-c");
    assert_eq!(clipboard_text(&mut s), "とく", "T26");
    s.update(|e, w, cx| e.select_in_ruby(0, 3, 3, w, cx));
    set_clipboard(&mut s, "x");
    s.key("cmd-c");
    assert_eq!(clipboard_text(&mut s), "x", "T28: nothing selected, the clipboard stays");
    assert_eq!(copies(&mut s), before + 5, "T27: every copy went through the dialog's");
}

/// The lines of a menu: (id, disabled).
fn lines(entries: &[crate::shell::chrome::MenuEntry]) -> Vec<(String, bool)> {
    entries
        .iter()
        .map(|e| match e {
            crate::shell::chrome::MenuEntry::Item(i) => (i.id.to_string(), i.disabled),
            crate::shell::chrome::MenuEntry::Separator => ("-".to_string(), false),
            _ => ("?".to_string(), false),
        })
        .collect()
}

/// Run the line `id` of `entries` as a click on it does.
fn run_line(s: &mut Scenario, entries: Vec<crate::shell::chrome::MenuEntry>, id: &str) {
    let handler = entries
        .into_iter()
        .find_map(|e| match e {
            crate::shell::chrome::MenuEntry::Item(i) if i.id == id => i.handler,
            _ => None,
        })
        .unwrap_or_else(|| panic!("{id} has no handler"));
    s.update(move |e, w, cx| handler(e, w, cx));
}

/// The body's right-click menu's line `id` (its words and shortcut, which the dialog's must be).
fn body_line(s: &mut Scenario, id: &str) -> (String, Option<&'static str>) {
    s.with(|e, _| {
        e.doc_body_popup_entries()
            .into_iter()
            .find_map(|l| match l {
                crate::shell::chrome::MenuEntry::Item(i) if i.id == id => Some((i.label.to_string(), i.shortcut)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{id} in the body's menu"))
    })
}

/// T20: a click, a drag and a double click in the ruby field: the field's selection, which the preview draws (R7, R8).
fn field_mouse() {
    let _probe = button_probe::Probe::new();
    let mut s = sentence_dialog("field-mouse");
    s.draw_once();
    let b = button_probe::bounds("ruby-text").expect("the ruby field drawn");
    let y = f32::from(b.origin.y + b.size.height / 2.0);
    // The field's text starts after its padding (the shared input takes the press on its text, not on the padding: 2 and 8 px in do not reach it, 12 does).
    let x0 = f32::from(b.origin.x) + 12.0;
    let caret = |s: &mut Scenario| state(s, |r, cx| r.text.read(cx).value()[..r.text.read(cx).cursor()].chars().count());
    s.click((x0 + 16.0, y));
    let at = caret(&mut s);
    assert!(at > 0 && at < 8, "T20: a click puts the caret between two characters ({at})");
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), at..at, "T20: the preview's caret is the field's");
    s.drag((x0, y), (x0 + 40.0, y));
    let chars = s.with(|e, cx| e.ruby_selection_chars(cx));
    let field_sel = state(&mut s, |r, cx| {
        let t = r.text.read(cx);
        let v = t.value();
        let range = t.selected_range();
        v[..range.start].chars().count()..v[..range.end].chars().count()
    });
    assert!(field_sel.start == 0 && field_sel.end > 0, "T20: the drag selected from the start: {field_sel:?}");
    assert_eq!(chars, field_sel, "T20: the preview's selection is the field's");
    s.screenshot("k0211-field-drag");
    s.click((x0 + 16.0, y));
    assert!(s.with(|e, cx| e.ruby_selection_chars(cx)).is_empty(), "T20: a click takes the selection off");
    s.double_click((x0 + 16.0, y));
    let chars = s.with(|e, cx| e.ruby_selection_chars(cx));
    assert!(!chars.is_empty(), "T20: the double click selected: {chars:?}");
}

/// T22: the dark appearance, the ruby's selection and the line under the pointer (screenshots).
fn dark_look() {
    let mut s = sentence_dialog("dark");
    s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Dark, None, app));
    s.update(|e, w, cx| e.select_in_ruby(0, 1, 5, w, cx));
    let h = hits(&mut s);
    s.hover((f32::from(h[0].edges[2]) + 2.0, center(h[0].base).1));
    assert_eq!(state(&mut s, |r, _| r.hover_mark), Some((0, 2)));
    assert!(crate::shell::palette::is_dark());
    s.screenshot("k0211-dark");
    s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Light, None, app));
}

/// T29 (分割, 結合, a line, then the common コピー: the body menu's words and shortcut), T30 (it copies the bases chosen; with none it is off: D5 B; a right
/// click opens it).
fn base_menu() {
    let mut s = sentence_dialog("base-menu");
    let menu = s.update(|e, _, cx| e.ruby_base_menu(0, 2, cx));
    assert_eq!(lines(&menu), [("ruby-preview-split".to_string(), false), ("ruby-preview-join".to_string(), true), ("-".to_string(), false), ("edit.copy".to_string(), true)], "T29, T30: none chosen, copy off");
    let copy = menu.iter().find_map(|l| match l {
        crate::shell::chrome::MenuEntry::Item(i) if i.id == "edit.copy" => Some((i.label.to_string(), i.shortcut)),
        _ => None,
    });
    assert_eq!(copy, Some(body_line(&mut s, "edit.copy")), "T29: the body's words and shortcut");
    s.update(|e, _, cx| e.choose_ruby_pairs(0, 1, cx));
    let menu = s.update(|e, _, cx| e.ruby_base_menu(0, 2, cx));
    assert!(lines(&menu).contains(&("edit.copy".to_string(), false)), "T30: on with bases chosen");
    run_line(&mut s, menu, "edit.copy");
    assert_eq!(clipboard_text(&mut s), "徳川家康と", "T30");
    let h = hits(&mut s);
    s.right_click((f32::from(h[0].edges[2]) + 2.0, center(h[0].base).1));
    assert!(s.with(|e, _| e.link_popup.is_some()), "T29: the right click opens it");
}

/// T31 (a selection: 切り取り・コピー・貼り付け, all on, the body's words), T32 (none: cut and copy off; paste on with text on the clipboard, off with
/// none), T33 (cut, paste, paste over a selection), T34 (a line break and a tab taken out), T35 (the field's undo, the document's history untouched).
fn ruby_menu() {
    let mut s = sentence_dialog("ruby-menu");
    let doc_before = s.document();
    let set_clipboard = |s: &mut Scenario, t: &str| {
        let t = t.to_string();
        s.update(move |_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(t)));
    };
    set_clipboard(&mut s, "さま");
    s.update(|e, w, cx| e.select_in_ruby(0, 0, 4, w, cx));
    let menu = s.with(|e, cx| e.ruby_text_menu(cx));
    assert_eq!(lines(&menu), [("edit.cut".to_string(), false), ("edit.copy".to_string(), false), ("edit.paste".to_string(), false)], "T31");
    for id in ["edit.cut", "edit.copy", "edit.paste"] {
        let got = menu.iter().find_map(|l| match l {
            crate::shell::chrome::MenuEntry::Item(i) if i.id == id => Some((i.label.to_string(), i.shortcut)),
            _ => None,
        });
        assert_eq!(got, Some(body_line(&mut s, id)), "T31: {id} as the body's");
    }
    s.update(|e, w, cx| e.select_in_ruby(0, 2, 2, w, cx));
    assert_eq!(lines(&s.with(|e, cx| e.ruby_text_menu(cx))), [("edit.cut".to_string(), true), ("edit.copy".to_string(), true), ("edit.paste".to_string(), false)], "T32");
    set_clipboard(&mut s, "");
    assert!(lines(&s.with(|e, cx| e.ruby_text_menu(cx)))[2].1, "T32: nothing to paste");
    // T33: cut とくがわ.
    s.update(|e, w, cx| e.select_in_ruby(0, 0, 4, w, cx));
    let menu = s.with(|e, cx| e.ruby_text_menu(cx));
    run_line(&mut s, menu, "edit.cut");
    assert_eq!(field(&mut s, |r| &r.text), "いえやす", "T33: cut");
    assert_eq!(state(&mut s, |r, _| r.pairs[0].ruby.clone()), "いえやす", "T33: the preview's ruby");
    assert_eq!(clipboard_text(&mut s), "とくがわ", "T33");
    // T35: the field's undo takes it back; the document's history is not the dialog's.
    s.key("cmd-z");
    assert_eq!(field(&mut s, |r| &r.text), "とくがわいえやす", "T35: the field's undo");
    assert_eq!(s.document(), doc_before, "T35: the document untouched");
    // Paste at the end, then over a selection.
    set_clipboard(&mut s, "さま");
    s.update(|e, w, cx| e.select_in_ruby(0, 8, 8, w, cx));
    let menu = s.with(|e, cx| e.ruby_text_menu(cx));
    run_line(&mut s, menu, "edit.paste");
    assert_eq!(field(&mut s, |r| &r.text), "とくがわいえやすさま", "T33: paste");
    assert_eq!(state(&mut s, |r, _| r.pairs[0].ruby.clone()), "とくがわいえやすさま");
    s.update(|e, w, cx| e.select_in_ruby(0, 0, 4, w, cx));
    set_clipboard(&mut s, "x");
    let menu = s.with(|e, cx| e.ruby_text_menu(cx));
    run_line(&mut s, menu, "edit.paste");
    assert_eq!(field(&mut s, |r| &r.text), "xいえやすさま", "T33: over a selection");
    // T34.
    set_clipboard(&mut s, "a\r\nb\tc");
    s.update(|e, w, cx| e.select_in_ruby(0, 0, 0, w, cx));
    let menu = s.with(|e, cx| e.ruby_text_menu(cx));
    run_line(&mut s, menu, "edit.paste");
    assert_eq!(field(&mut s, |r| &r.text), "abcxいえやすさま", "T34");
    assert_eq!(state(&mut s, |r, _| r.pairs.len()), 6, "T34: not split");
    // T35: closed without OK, the document is as it was.
    s.update(|e, w, cx| e.close_dialog(w, cx));
    assert_eq!(s.document(), doc_before, "T35: cancelled");
    // The right click over a ruby opens it.
    select_and_open(&mut s, 0, 0, None);
    let h = hits(&mut s);
    s.right_click(center(h[0].ruby));
    assert!(s.with(|e, _| e.link_popup.is_some()), "T31: the right click opens it");
}

fn long_dialog(name: &str) -> Scenario {
    let mut s = open(&format!("k0211-{name}"), &text_p(&SENTENCE.repeat(3), "游明朝", 21), "");
    select_and_open(&mut s, 0, 0, None);
    s
}

/// The preview's scroll across (pixels of the pairs left of the box) and the box (its left and right, window pixels).
fn preview_scroll(s: &mut Scenario) -> (f32, f32, f32) {
    s.draw_once();
    state(s, |r, _| {
        let b = r.scroll.bounds();
        (-f32::from(r.scroll.offset().x), f32::from(b.origin.x), f32::from(b.origin.x + b.size.width))
    })
}

/// T41 (a long preview scrolls, a short one does not, the shared bar is under the pairs), T43, T49 (the bar and the move are the shell's: the ruby screen has
/// no bar of its own and no interpolation).
fn preview_bar() {
    let mut s = long_dialog("bar-long");
    let over = state(&mut s, |r, _| f32::from(r.scroll.max_offset().x));
    assert!(over > 0.5, "T41: the long preview is wider than its box ({over})");
    let (h, box_bottom) = (hits(&mut s), state(&mut s, |r, _| f32::from(r.scroll.bounds().origin.y + r.scroll.bounds().size.height)));
    assert!(h.iter().all(|p| f32::from(p.base.origin.y + p.base.size.height) <= box_bottom + 0.5), "T41: the pairs are in the box above the bar's room");
    s.screenshot("k0211-preview-bar");
    drop(s);
    let mut s = open("k0211-bar-short", &text_p("漢字", "游明朝", 21), "");
    select_and_open(&mut s, 0, 0, None);
    s.draw_once();
    assert!(state(&mut s, |r, _| f32::from(r.scroll.max_offset().x)) <= 0.5, "T41: a short preview has nothing to scroll");
    let source = std::fs::read_to_string(crate::shell::scenario::repo_root().join("crates/ibis-office-docx/src/ruby_panel.rs")).unwrap();
    assert!(source.contains("horizontal_scrollbar_overlay(\"ruby-preview-scrollbar\""), "T43: the shared bar");
    assert!(!source.contains("REVEAL_MS") && !source.contains("elapsed()"), "T49: the move is the shell's");
}

/// T44 (a pair out on the right: unchanged at once, between at 100 ms, its frame's right at the box's right less the margin at 200 ms), T45 (out on the
/// left: its left), T46 (one shown: no move), T48 (another chosen while it moves: from where it is), T50 (Shift+Enter's split goes through the same).
fn reveal_pair() {
    use crate::shell::chrome::scroll_reveal::REVEAL_MARGIN;
    let mut s = long_dialog("reveal");
    s.use_test_clock();
    let (scroll0, left, right) = preview_scroll(&mut s);
    assert_eq!(scroll0, 0.0);
    // The first pair whose ruby goes past the box's right but starts in it.
    let h = hits(&mut s);
    let i = h.iter().position(|p| f32::from(p.ruby.origin.x) < right - 6.0 && f32::from(p.ruby.origin.x + p.ruby.size.width) > right).expect("a pair cut at the right");
    s.click((f32::from(h[i].ruby.origin.x) + 3.0, center(h[i].ruby).1));
    assert_eq!(state(&mut s, |r, _| r.current), i);
    let (at0, _, _) = preview_scroll(&mut s);
    assert!((at0 - scroll0).abs() < 0.5, "T44: unchanged at once ({at0})");
    s.advance_ms(100);
    let (mid, _, _) = preview_scroll(&mut s);
    s.advance_ms(100);
    let (end, _, _) = preview_scroll(&mut s);
    assert!(scroll0 < mid && mid < end, "T44: between at 100 ms: {scroll0} {mid} {end}");
    let h = hits(&mut s);
    let frame_right = f32::from(h[i].ruby.origin.x + h[i].ruby.size.width);
    assert!((frame_right + REVEAL_MARGIN - right).abs() <= 1.0, "T44: the frame's right at the box's right: {frame_right} {right}");
    // T46: a pair shown whole: no move.
    let j = h.iter().position(|p| f32::from(p.ruby.origin.x) > left + 10.0 && f32::from(p.ruby.origin.x + p.ruby.size.width) < right - 10.0 && f32::from(p.ruby.size.width) > 8.0).expect("a pair shown");
    s.click(center(h[j].ruby));
    s.advance_ms(200);
    let (still, _, _) = preview_scroll(&mut s);
    assert!((still - end).abs() < 0.5, "T46: no move ({still} {end})");
    // T45: a pair cut at the left.
    let h = hits(&mut s);
    let k = h.iter().position(|p| f32::from(p.ruby.origin.x) < left && f32::from(p.ruby.origin.x + p.ruby.size.width) > left + 6.0 && f32::from(p.ruby.size.width) > 8.0);
    if let Some(k) = k {
        s.click((f32::from(h[k].ruby.origin.x + h[k].ruby.size.width) - 3.0, center(h[k].ruby).1));
        s.advance_ms(200);
        preview_scroll(&mut s);
        let h = hits(&mut s);
        assert!((f32::from(h[k].ruby.origin.x) - REVEAL_MARGIN - left).abs() <= 1.0, "T45: its left at the box's left");
    } else {
        eprintln!("T45: no pair is cut at the left after T44's move (the pairs' widths): not tried");
    }
    // T48: the first pair (out on the left), then while it moves the next one: it moves on from where it was.
    s.update(|e, w, cx| e.choose_ruby_pair(0, w, cx));
    preview_scroll(&mut s);
    s.advance_ms(100);
    let (half, _, _) = preview_scroll(&mut s);
    let last = state(&mut s, |r, _| r.pairs.len() - 1);
    s.update(|e, w, cx| e.choose_ruby_pair(last, w, cx));
    let (restart, _, _) = preview_scroll(&mut s);
    assert!((restart - half).abs() < 0.5, "T48: from where it was ({half} {restart})");
    s.advance_ms(200);
    let (at_last, _, right_now) = preview_scroll(&mut s);
    let h = hits(&mut s);
    assert!(f32::from(h[last].ruby.origin.x + h[last].ruby.size.width) <= right_now + 0.5 && at_last > half, "T48: the last pair shown");
    // T50: Shift+Enter's split makes the second half current: the same move shows it.
    s.update(|e, w, cx| e.choose_ruby_pair(0, w, cx));
    s.advance_ms(200);
    preview_scroll(&mut s);
    assert!(state(&mut s, |r, _| !r.reveal.borrow().is_moving()), "T50: settled");
}

// (d) The caret between the characters of a ruby's base (R49-R58, D24 A: a ruby is as many positions as its base has characters; D26 for a part of a pair).

/// The caret (and the selection's anchor) in the document.
fn doc_caret(s: &mut Scenario) -> (FlowPos, Option<FlowPos>) {
    s.with(|e, _| {
        let st = e.doc_state().expect("a document");
        (st.caret.expect("a caret"), st.anchor)
    })
}

/// The caret's x on its page (points) at `offset` of body paragraph `n`.
fn x_at(s: &mut Scenario, n: usize, offset: usize) -> f32 {
    let id = body(&s.document())[n].id;
    s.with(|e, _| e.caret_box(&e.flow_lines(), FlowPos::new(id, offset)).expect("laid out").1)
}

/// The window point at `offset` of body paragraph `n`, `dx` points right of the caret's place, half way down the line.
fn point_at(s: &mut Scenario, n: usize, offset: usize, dx: f32) -> (f32, f32) {
    let id = body(&s.document())[n].id;
    s.with(|e, _| {
        let (page, x, y, h) = e.caret_box(&e.flow_lines(), FlowPos::new(id, offset)).expect("laid out");
        let (origin, k) = e.page_origin(page).expect("the page placed");
        (f32::from(origin.x) + (x + dx) * k, f32::from(origin.y) + (y + h * 0.75) * k)
    })
}

/// T96 (→ and ← one character at a time through the rubies' bases, the caret's x growing), T97 (Shift+→ selects 「川家」, Shift+← takes one back), T98 (Home,
/// End, Shift+Home in a pair), T103 (the selected text, the paragraph's text), T112 (one counting: the paragraph's length, its text and the caret's places
/// agree at every position).
fn caret_between_bases() {
    let mut s = sentence_doc("caret");
    let p = body(&s.document())[0].clone();
    assert_eq!(p.len(), SENTENCE.chars().count(), "T112: a ruby is as many positions as its base has characters");
    assert_eq!(p.text(), SENTENCE, "T103, T112: the paragraph's text is the bases");
    select(&mut s, 0, 0, 0);
    let mut last = x_at(&mut s, 0, 0);
    for k in 1..=p.len() {
        s.key("right");
        assert_eq!(doc_caret(&mut s).0.offset, k, "T96: → moves one character");
        let x = x_at(&mut s, 0, k);
        assert!(x > last + 1.0, "T96, T112: the caret's place {k} is right of {} ({x} {last})", k - 1);
        last = x;
    }
    for k in (0..p.len()).rev() {
        s.key("left");
        assert_eq!(doc_caret(&mut s).0.offset, k, "T96: ← one character back");
    }
    select(&mut s, 0, 1, 1);
    s.key("shift-right");
    s.key("shift-right");
    let (caret, anchor) = doc_caret(&mut s);
    assert_eq!((anchor.map(|a| a.offset), caret.offset), (Some(1), 3), "T97");
    assert_eq!(s.with(|e, _| e.selected_text()), "川家", "T97, T103: only the characters selected");
    s.key("shift-left");
    assert_eq!(doc_caret(&mut s).0.offset, 2, "T97: Shift+← takes one back");
    select(&mut s, 0, 3, 3);
    s.key("home");
    assert_eq!(doc_caret(&mut s).0.offset, 0, "T98: Home");
    select(&mut s, 0, 3, 3);
    s.key("end");
    assert_eq!(doc_caret(&mut s).0.offset, p.len(), "T98: End");
    select(&mut s, 0, 3, 3);
    s.key("shift-home");
    let (caret, anchor) = doc_caret(&mut s);
    assert_eq!((anchor.map(|a| a.offset), caret.offset), (Some(3), 0), "T98: Shift+Home from 家|康");
    s.screenshot("k0211-caret-in-a-base");
}

/// T100 (a click on the right half of 川 puts the caret at 川|家, on the left half of 豊 at と|豊), T101 (a drag from 川 to 臣 selects 「川家康と豊臣」).
fn click_in_a_base() {
    let mut s = sentence_doc("click");
    let w = x_at(&mut s, 0, 2) - x_at(&mut s, 0, 1);
    let at = point_at(&mut s, 0, 2, -w * 0.25);
    s.click(at);
    assert_eq!(doc_caret(&mut s), (FlowPos::new(body(&s.document())[0].id, 2), None), "T100: 川|家");
    let w = x_at(&mut s, 0, 6) - x_at(&mut s, 0, 5);
    let at = point_at(&mut s, 0, 5, w * 0.25);
    s.click(at);
    assert_eq!(doc_caret(&mut s).0.offset, 5, "T100: と|豊");
    let (from, to) = (point_at(&mut s, 0, 1, 1.0), point_at(&mut s, 0, 7, -1.0));
    s.drag(from, to);
    let (caret, anchor) = doc_caret(&mut s);
    assert_eq!((anchor.map(|a| a.offset), caret.offset), (Some(1), 7), "T101");
    assert_eq!(s.with(|e, _| e.selected_text()), "川家康と豊臣", "T101");
}

/// The first ruby of body paragraph `n`: its base and its ruby.
fn first_ruby(s: &mut Scenario, n: usize) -> (String, String) {
    let r = rubies(&body(&s.document())[n]);
    (r[0].0.clone(), r[0].1.clone())
}

/// D26 (a) a copy of 「川家」 is the text without a ruby, (b) a deletion of it leaves 「徳康」 with its ruby, (c) bold given to it goes to the whole pair, (e) a
/// letter typed at 川|家 goes into the base; T108 (each), T111 (each one undo), T103 (the search finds 「家康」 in a pair, 文字数 counts the bases).
fn parts_of_a_pair() {
    let mut s = sentence_doc("parts");
    let before = s.document();
    let id = body(&before)[0].id;
    // (a)
    select(&mut s, 0, 1, 3);
    s.key("cmd-c");
    assert_eq!(clipboard_text(&mut s), "川家", "D26 (a)");
    let end = body(&s.document())[1].len();
    select(&mut s, 1, end, end);
    s.key("cmd-v");
    let p = body(&s.document())[1].clone();
    assert_eq!((bases(&p), rubies(&p).len()), ("あいう川家".to_string(), 0), "D26 (a): pasted as text, no ruby made of a part");
    s.key("cmd-z");
    assert_eq!(s.document(), before, "T111");
    // (b)
    select(&mut s, 0, 1, 3);
    s.key("delete");
    assert_eq!(first_ruby(&mut s, 0), ("徳康".to_string(), "とくがわいえやす".to_string()), "D26 (b): the rest of the base keeps its ruby");
    assert_eq!(bases(&body(&s.document())[0]), "徳康と豊臣秀吉は戦った。");
    assert_eq!(doc_caret(&mut s).0, FlowPos::new(id, 1), "the caret where the characters were");
    s.key("cmd-z");
    assert_eq!(s.document(), before, "T111: one undo");
    // A deletion over a pair's end: from 康 to と; and all of a base: the pair goes.
    select(&mut s, 0, 3, 5);
    s.key("delete");
    assert_eq!(first_ruby(&mut s, 0), ("徳川家".to_string(), "とくがわいえやす".to_string()), "D26 (b): over the pair's end");
    s.key("cmd-z");
    select(&mut s, 0, 0, 4);
    s.key("delete");
    assert_eq!(rubies(&body(&s.document())[0]).len(), 2, "D26 (b): all of its base gone, the pair goes");
    s.key("cmd-z");
    assert_eq!(s.document(), before);
    // (e)
    select(&mut s, 0, 2, 2);
    s.type_text("x");
    assert_eq!(first_ruby(&mut s, 0), ("徳川x家康".to_string(), "とくがわいえやす".to_string()), "D26 (e): into the base, the ruby kept");
    assert_eq!(doc_caret(&mut s).0, FlowPos::new(id, 3), "the caret after the letter typed");
    s.key("cmd-z");
    assert_eq!(s.document(), before, "T111");
    // A ruby pasted at 川|家 goes after the pair (a ruby is not put in a ruby), the caret after it.
    select(&mut s, 0, 5, 9);
    s.key("cmd-c");
    select(&mut s, 0, 2, 2);
    s.key("cmd-v");
    let p = body(&s.document())[0].clone();
    assert_eq!(bases(&p), "徳川家康豊臣秀吉と豊臣秀吉は戦った。", "D26: after the pair");
    assert_eq!(rubies(&p).len(), 4);
    assert_eq!(doc_caret(&mut s).0, FlowPos::new(id, 8), "the caret after the pasted pair");
    s.key("cmd-z");
    assert_eq!(s.document(), before, "T111");
    // (c)
    select(&mut s, 0, 1, 3);
    s.key("cmd-b");
    let p = body(&s.document())[0].clone();
    let ruby_runs: Vec<_> = p.runs.iter().filter(|r| matches!(r.kind, ibis_doc_model::FlowRunKind::Ruby { .. })).collect();
    assert_eq!(ruby_runs.len(), 3, "D26 (c): the pair is not cut");
    assert_eq!(ruby_runs[0].format.bold, Some(true), "D26 (c): the whole pair bold");
    assert_eq!(bases(&p), SENTENCE);
    s.key("cmd-z");
    assert_eq!(s.document(), before, "T111");
    // T103: found inside a pair, counted as its characters.
    let hits = s.with(|e, _| crate::find::find_all(&e.resources.markup_view, e.flow().unwrap(), "家康"));
    assert_eq!(hits, vec![(FlowPos::new(id, 2), FlowPos::new(id, 4))], "T103: the search finds 家康 in the pair");
    let count = s.with(|e, _| crate::doc_ui::count_characters(e.flow().unwrap()));
    assert_eq!(count, SENTENCE.chars().count() + "あいう".chars().count(), "T103: 文字数 counts the bases' characters");
}

/// T113: a bookmark after a ruby is at the same character when the file is read and when it is saved and read again (the counting of the positions changed).
fn bookmark_after_a_ruby() {
    let p = format!(
        r#"<w:p>{}<w:bookmarkStart w:id="0" w:name="mark"/>{}<w:bookmarkEnd w:id="0"/>{}</w:p>"#,
        ruby_xml("徳川家康", "とくがわいえやす", "distributeSpace", 10, 20, 21),
        run("と"),
        ruby_xml("豊臣秀吉", "とよとみひでよし", "center", 12, 24, 21),
    );
    let mut s = open("k0211-bookmark", &p, "");
    let read = body(&s.document())[0].clone();
    assert_eq!((read.bookmarks.clone(), read.bookmark_at.clone()), (vec!["mark".to_string()], vec![4]), "T113: after the 4 characters of 徳川家康");
    s.save_as("k0211-bookmark-saved.docx");
    let saved = s.reopen();
    let again = body(saved.flow.as_deref().expect("a document"))[0].clone();
    assert_eq!(again.bookmark_at, vec![4], "T113: saved and read again");
    assert_eq!(bases(&again), "徳川家康と豊臣秀吉");
}

/// T98 (remaining): ↑ / ↓ and Shift+↑ / Shift+↓ in a 2-line paragraph with rubies on the upper line stop between characters of a base at the nearest x.
fn caret_up_down_in_base() {
    let p = format!(
        "<w:p>{}{}{}{}<w:r><w:br/></w:r>{}</w:p>",
        ruby_xml("徳川家康", "とくがわいえやす", "distributeSpace", 10, 20, 21),
        run("と"),
        ruby_xml("豊臣秀吉", "とよとみひでよし", "center", 12, 24, 21),
        run("は戦った。"),
        run("あいうえおかきくけこ"),
    );
    let mut s = open("k0211-updown", &p, "");
    let para = body(&s.document())[0].clone();
    let id = para.id;
    // Line 1 has 14 chars (0..=14), LineBreak at 14 (len 1), line 2 starts at 15 ("あ" at 15, "い" at 16, "う" at 17...).
    let line2_at = 17; // 2 characters into line 2, aligned with 川|家 (offset 2) on line 1.
    select(&mut s, 0, line2_at, line2_at);
    let x_target = x_at(&mut s, 0, line2_at);
    s.key("up");
    let up_pos = doc_caret(&mut s).0;
    assert_eq!(up_pos.para, id, "T98: stayed in same 2-line paragraph");
    assert!(up_pos.offset > 0 && up_pos.offset < 4, "T98: ↑ stops inside 徳川家康 base, got offset {}", up_pos.offset);
    assert!((x_at(&mut s, 0, up_pos.offset) - x_target).abs() < 6.0, "T98: ↑ stops at nearest x");
    s.key("down");
    let down_pos = doc_caret(&mut s).0;
    assert_eq!(down_pos.offset, line2_at, "T98: ↓ returns to line 2");
    s.key("shift-up");
    let (caret, anchor) = doc_caret(&mut s);
    assert_eq!(anchor, Some(FlowPos::new(id, line2_at)), "T98: Shift+↑ keeps anchor on line 2");
    assert_eq!(caret, up_pos, "T98: Shift+↑ extends selection into ruby base");
    s.key("shift-down");
    let (caret, _) = doc_caret(&mut s);
    assert_eq!(caret.offset, line2_at, "T98: Shift+↓ returns to anchor");
}

/// T99: Ctrl+→ / Ctrl+← step over each ruby pair as a single word (matching Word T104), including mixed kanji+kana bases and adjacent plain kanji.
fn word_step_over_rubies() {
    let p = format!(
        "<w:p>{}{}{}{}{}{}</w:p>",
        run("将軍"),
        ruby_xml("徳川家康", "とくがわいえやす", "distributeSpace", 10, 20, 21),
        run("と"),
        ruby_xml("豊臣秀吉", "とよとみひでよし", "center", 12, 24, 21),
        run("は"),
        ruby_xml("戦った", "たたかった", "distributeSpace", 10, 20, 21),
    );
    let mut s = open("k0211-word-step", &p, "");
    // Offsets: 将軍(0..2), 徳川家康(2..6), と(6..7), 豊臣秀吉(7..11), は(11..12), 戦った(12..15).
    let expected = [2usize, 6, 7, 11, 12, 15];
    select(&mut s, 0, 0, 0);
    let mut forward_stops = Vec::new();
    for _ in 0..expected.len() {
        s.key("ctrl-right");
        forward_stops.push(doc_caret(&mut s).0.offset);
    }
    assert_eq!(forward_stops, expected, "T99: Ctrl+→ stops at each ruby boundary and steps over mixed-script base 「戦った」 as one word");
    let mut back_stops = Vec::new();
    for _ in 0..expected.len() {
        s.key("ctrl-left");
        back_stops.push(doc_caret(&mut s).0.offset);
    }
    assert_eq!(back_stops, [12, 11, 7, 6, 2, 0], "T99: Ctrl+← reverses the same boundaries");
    // Starting inside a ruby base (川|家 = offset 4): Ctrl+→ goes to the pair's end (6), Ctrl+← to its start (2).
    select(&mut s, 0, 4, 4);
    s.key("ctrl-right");
    assert_eq!(doc_caret(&mut s).0.offset, 6, "T99: Ctrl+→ from inside a ruby goes to pair end");
    select(&mut s, 0, 4, 4);
    s.key("ctrl-left");
    assert_eq!(doc_caret(&mut s).0.offset, 2, "T99: Ctrl+← from inside a ruby goes to pair start");
}

/// T100 (D25 A): clicking on the small ruby text above a base places the caret at the nearest gap in its base,
/// and on a second line under a preceding line it is not pulled onto the upper line.
fn click_on_ruby_above_base() {
    let p1 = format!("<w:p>{}</w:p>", run("あいうえおかきくけこさしすせそ"));
    let p2 = format!(
        "<w:p>{}{}{}{}</w:p>",
        ruby_xml("徳川家康", "とくがわいえやす", "distributeSpace", 10, 20, 21),
        run("と"),
        ruby_xml("豊臣秀吉", "とよとみひでよし", "center", 12, 24, 21),
        run("は戦った。"),
    );
    let mut s = open("k0211-d25-click", &format!("{p1}{p2}"), "");
    let id2 = body(&s.document())[1].id;
    let ruby_click_pt = |s: &mut Scenario, offset: usize, dx: f32| -> (f32, f32) {
        s.with(|e, _| {
            let (page, x, y, _h) = e.caret_box(&e.flow_lines(), FlowPos::new(id2, offset)).expect("laid out");
            let (origin, k) = e.page_origin(page).expect("page placed");
            // Near the top of line 2's height where the small ruby text sits (above the base characters, below line 1).
            (f32::from(origin.x) + (x + dx) * k, f32::from(origin.y) + (y + 2.0) * k)
        })
    };
    let w = x_at(&mut s, 1, 2) - x_at(&mut s, 1, 1);
    let at = ruby_click_pt(&mut s, 2, -w * 0.25);
    s.click(at);
    assert_eq!(doc_caret(&mut s), (FlowPos::new(id2, 2), None), "T100 D25 A: click on ruby above 川 places caret at 川|家 on line 2 (not line 1)");
    let w = x_at(&mut s, 1, 6) - x_at(&mut s, 1, 5);
    let at = ruby_click_pt(&mut s, 5, w * 0.25);
    s.click(at);
    assert_eq!(doc_caret(&mut s), (FlowPos::new(id2, 5), None), "T100 D25 A: click on ruby above left half of 豊 places caret at と|豊 on line 2");
}

/// T102: touch tap places the caret at 川|家, and dragging the document's touch selection handles extends/shrinks one character at a time.
fn touch_tap_and_handles_in_base() {
    let mut s = sentence_doc("touch");
    s.use_test_clock();
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    let id = body(&s.document())[0].id;
    let w = x_at(&mut s, 0, 2) - x_at(&mut s, 0, 1);
    let tap_at = point_at(&mut s, 0, 2, -w * 0.25);
    s.finger_tap(tap_at);
    assert_eq!(doc_caret(&mut s).0, FlowPos::new(id, 2), "T102: finger_tap puts caret at 川|家");
    // Select 「川家」 (1..3) and drag the end handle 1 character right to 4 (「川家康」), then start handle 1 character right to 2 (「家康」).
    select(&mut s, 0, 1, 3);
    s.settle();
    let handles = s.with(|e, _| e.touch_selection_handles());
    assert_eq!(handles.len(), 2, "T102: touch selection has start and end handles");
    let end_knob = handles.iter().find(|h| !h.is_start).expect("end handle").knob;
    let dx_end = s.with(|e, _| {
        let lines = e.flow_lines();
        let (page, x3, _, _) = e.caret_box(&lines, FlowPos::new(id, 3)).unwrap();
        let (_, x4, _, _) = e.caret_box(&lines, FlowPos::new(id, 4)).unwrap();
        let (_, k) = e.page_origin(page).unwrap();
        (x4 - x3) * k
    });
    s.finger_drag_at(end_knob, dx_end, 0.0, 160);
    assert_eq!(s.with(|e, _| e.selected_text()), "川家康", "T102: end handle drag extends by one base character");
    let handles = s.with(|e, _| e.touch_selection_handles());
    let start_knob = handles.iter().find(|h| h.is_start).expect("start handle").knob;
    let dx_start = s.with(|e, _| {
        let lines = e.flow_lines();
        let (page, x1, _, _) = e.caret_box(&lines, FlowPos::new(id, 1)).unwrap();
        let (_, x2, _, _) = e.caret_box(&lines, FlowPos::new(id, 2)).unwrap();
        let (_, k) = e.page_origin(page).unwrap();
        (x2 - x1) * k
    });
    s.finger_drag_at(start_knob, dx_start, 0.0, 160);
    assert_eq!(s.with(|e, _| e.selected_text()), "家康", "T102: start handle drag shrinks by one base character");
}

/// T109 (R54): IME composition at 川|家 draws composing text starting at 川's right edge with clause underlines only under the composing characters,
/// reports candidate bounds near 川, commits into the base keeping the ruby (R53 e), and restores cleanly on Backspace / Esc.
fn ime_inside_a_base() {
    use gpui_kit::{ImeClause, ImeLine};
    let mut s = sentence_doc("ime-base");
    let before = s.document();
    let id = body(&before)[0].id;
    select(&mut s, 0, 2, 2);
    let x_kawa_right = x_at(&mut s, 0, 2);
    // (1) Compose 「あい」 at 川|家 with two clauses.
    s.update(|e, w, cx| {
        e.doc_replace_and_mark_text_in_range(None, "あい", None, w, cx);
        e.doc_set_ime_clauses(
            vec![
                ImeClause { range: 0..1, thick: true, line: ImeLine::Solid },
                ImeClause { range: 1..2, thick: false, line: ImeLine::Dotted },
            ],
            w,
            cx,
        );
    });
    s.settle();
    let x_comp_start = x_at(&mut s, 0, 2);
    let x_comp_end = x_at(&mut s, 0, 4);
    assert!((x_comp_start - x_kawa_right).abs() < 1.0, "T109: composing text starts at 川's right edge ({x_comp_start} vs {x_kawa_right})");
    assert!(x_comp_end > x_comp_start + 10.0, "T109: composing text advances across 2 characters ({x_comp_start}..{x_comp_end})");
    // Candidate window bounds near 川's right edge.
    let cand_x = s.update(|e, w, cx| {
        let b = e.doc_bounds_for_range(2..4, gpui_kit::Bounds::default(), w, cx).expect("candidate bounds");
        let (origin, k) = e.page_origin(0).expect("page 0");
        (f32::from(b.origin.x - origin.x)) / k
    });
    assert!((cand_x - x_comp_start).abs() < 2.0, "T109: IME candidate bounds x at 川's right edge ({cand_x} vs {x_comp_start})");
    // Underlines drawn only under 「あい」 (x_comp_start..x_comp_end), not over the whole ruby base.
    let underline_xs: Vec<(f32, f32)> = s.with(|e, _| {
        let pagination = crate::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        let mut xs = Vec::new();
        for item in &pagination.pages[0].items {
            if let crate::flow_layout::Item::Rect { x, w, h, .. } = item
                && *h > 0.1
                && *h < 3.0
                && *w > 1.0
            {
                xs.push((*x, *x + *w));
            }
        }
        xs
    });
    assert!(!underline_xs.is_empty(), "T109: IME clause underlines must be drawn under composing text inside a ruby base");
    let min_u = underline_xs.iter().map(|a| a.0).fold(f32::MAX, f32::min);
    let max_u = underline_xs.iter().map(|a| a.1).fold(f32::MIN, f32::max);
    assert!((min_u - x_comp_start).abs() < 2.0 && (max_u - x_comp_end).abs() < 2.0, "T109: underline covers only 「あい」 ({min_u}..{max_u} vs {x_comp_start}..{x_comp_end})");
    // (3) Backspace during composition shrinks marked text, then Esc cancels composition without modifying the document.
    s.update(|e, w, cx| e.doc_replace_and_mark_text_in_range(None, "あ", None, w, cx));
    assert_eq!(s.with(|e, _| e.doc_state().unwrap().marked.clone()), Some("あ".to_string()), "T109: Backspace shrinks composing text");
    s.update(|e, w, cx| e.doc_unmark_text(w, cx));
    assert_eq!(s.with(|e, _| e.doc_state().unwrap().marked.clone()), None, "T109: Esc unmarks composing text");
    assert_eq!(s.document(), before, "T109: cancelled composition leaves document untouched");
    // (2) Compose again and commit 「あい」 -> inserted into base keeping ruby (R53 e), undo restores caret to 川|家.
    s.update(|e, w, cx| e.doc_replace_and_mark_text_in_range(None, "あい", None, w, cx));
    s.update(|e, w, cx| e.doc_replace_text_in_range(None, "あい", w, cx));
    assert_eq!(first_ruby(&mut s, 0), ("徳川あい家康".to_string(), "とくがわいえやす".to_string()), "T109: committed text enters ruby base keeping ruby");
    assert_eq!(doc_caret(&mut s).0, FlowPos::new(id, 4), "T109: caret after committed text");
    s.key("cmd-z");
    assert_eq!(s.document(), before, "T109/T111: undo restores original document");
    s.key("cmd-shift-z");
    assert_eq!(first_ruby(&mut s, 0), ("徳川あい家康".to_string(), "とくがわいえやす".to_string()), "T109/T111: redo restores committed text in ruby base");
}

/// Build a minimal docx with body XML and a `word/comments.xml` part for T113.
fn make_with_comments(name: &str, body_xml: &str, comments_xml: &str) -> String {
    use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rC1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/></Relationships>"#;
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {ns}><w:body>{body_xml}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1985" w:right="1701" w:bottom="1701" w:left="1701" w:header="851" w:footer="992" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let comments = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments {ns}>{comments_xml}</w:comments>"#);
    let mut w = Writer::new();
    for (p, data) in [
        ("[Content_Types].xml", ct.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/document.xml", document.as_bytes()),
        ("word/comments.xml", comments.as_bytes()),
    ] {
        w.add(p, EntryMeta::new(), data).expect("zip");
    }
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario-input");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{name}.docx"));
    crate::shell::scenario::write_input(&path, w.finish().expect("zip")).expect("write");
    path.to_string_lossy().into_owned()
}

/// T113 (comments and tracked changes around rubies survive save/reopen) and T65 (pasting rubies with track changes on marks insertions, accept keeps rubies, reject removes them).
fn comments_and_revisions_around_rubies() {
    use ibis_doc_model::{FlowRunKind, RevisionKind};
    let p = format!(
        r#"<w:p>{}<w:commentRangeStart w:id="1"/>{}{}<w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r><w:ins w:id="2" w:author="Tester" w:date="2026-12-13T00:00:00Z">{}</w:ins><w:del w:id="3" w:author="Tester" w:date="2026-12-13T00:00:00Z">{}</w:del></w:p>"#,
        ruby_xml("徳川家康", "とくがわいえやす", "distributeSpace", 10, 20, 21),
        run("と"),
        ruby_xml("豊臣秀吉", "とよとみひでよし", "center", 12, 24, 21),
        ruby_xml("戦", "たたか", "right", 10, 18, 21),
        ruby_xml("織田", "おだ", "center", 10, 20, 21),
    );
    let c = r#"<w:comment w:id="1" w:author="Tester" w:date="2026-12-13T00:00:00Z"><w:p><w:r><w:t>note</w:t></w:r></w:p></w:comment>"#;
    let path = make_with_comments("k0211-t113-comments-revs", &p, c);
    let mut s = Scenario::open(&path);
    let check_para = |para: &ibis_doc_model::FlowParagraph, tag: &str| {
        let mut at = 0;
        let (mut cs, mut ce) = (None, None);
        let mut commented = String::new();
        let mut in_comment = false;
        let mut ins_ruby = false;
        let mut del_ruby = false;
        for r in &para.runs {
            match &r.kind {
                FlowRunKind::CommentStart(1) => {
                    cs = Some(at);
                    in_comment = true;
                }
                FlowRunKind::CommentEnd(1) => {
                    ce = Some(at);
                    in_comment = false;
                }
                FlowRunKind::Text(t) if in_comment => commented.push_str(t),
                FlowRunKind::Ruby { base, text, .. } => {
                    if in_comment {
                        commented.push_str(base);
                    }
                    if base == "戦" && text == "たたか" && r.revision.as_ref().is_some_and(|rev| rev.kind == RevisionKind::Insert) {
                        ins_ruby = true;
                    }
                    if base == "織田" && text == "おだ" && r.revision.as_ref().is_some_and(|rev| rev.kind == RevisionKind::Delete) {
                        del_ruby = true;
                    }
                }
                _ => {}
            }
            at += r.len();
        }
        assert_eq!(cs, Some(4), "T113 ({tag}): commentStart after 4-char ruby 徳川家康");
        assert_eq!(commented, "と豊臣秀吉", "T113 ({tag}): comment spans と豊臣秀吉");
        assert!(ce.is_some_and(|e| e > 4), "T113 ({tag}): commentEnd after 豊臣秀吉");
        assert!(ins_ruby, "T113 ({tag}): inserted ruby preserved");
        assert!(del_ruby, "T113 ({tag}): deleted ruby preserved");
    };
    check_para(&body(&s.document())[0], "read");
    s.save_as("k0211-t113-comments-revs-saved.docx");
    let reopened = s.reopen();
    let again = body(reopened.flow.as_deref().expect("a document"))[0].clone();
    check_para(&again, "saved-reopened");
    drop(s);
    // T65: pasting rubies with track changes ON marks pasted runs as insertions; accept keeps rubies, reject removes them.
    let mut s = sentence_doc("t65-track");
    let source = body(&s.document())[0].clone();
    let want = rubies(&source);
    select(&mut s, 0, 0, source.len());
    s.key("cmd-c");
    s.update(|e, _, cx| e.toggle_track_changes(cx));
    let end = body(&s.document())[1].len();
    select(&mut s, 1, end, end);
    s.key("cmd-v");
    let pasted = body(&s.document())[1].clone();
    assert_eq!(rubies(&pasted), want, "T65: pasted rubies preserved under track changes");
    let pasted_rubies_inserted = pasted
        .runs
        .iter()
        .filter(|r| matches!(r.kind, FlowRunKind::Ruby { .. }))
        .all(|r| r.revision.as_ref().is_some_and(|rev| rev.kind == RevisionKind::Insert));
    assert!(pasted_rubies_inserted, "T65: pasted ruby runs marked as tracked insertions");
    let with_tracked = s.document();
    s.update(|e, _, cx| e.resolve_revisions(true, true, cx));
    let accepted = body(&s.document())[1].clone();
    assert_eq!(rubies(&accepted), want, "T65: accept all keeps rubies");
    assert!(accepted.runs.iter().all(|r| r.revision.is_none()), "T65: accept all clears revisions");
    s.key("cmd-z");
    assert_eq!(s.document(), with_tracked, "T65: undo accept restores tracked paste");
    s.update(|e, _, cx| e.resolve_revisions(true, false, cx));
    let rejected = body(&s.document())[1].clone();
    assert_eq!((bases(&rejected), rubies(&rejected).len()), ("あいう".to_string(), 0), "T65: reject all removes pasted rubies");
}

/// T114 (character-level base drag draws highlight only on selected chars and Ctrl+C copies them),
/// T115 (join merges every pair touched by selection; selection strictly inside 1 pair disables join),
/// T116 (split uses right-click gap even when a character-level selection is active), and D27 (mutually exclusive with ruby selection).
fn preview_char_selection_join_and_split() {
    let mut s = sentence_dialog("char-sel");
    let h = hits(&mut s);
    let y = center(h[0].base).1;
    // T114: drag from 「川」 (pair 0 edge 1) to after 「豊」 (pair 2 edge 1) -> selects 「川家康と豊」 (1..6).
    let from = (f32::from(h[0].edges[1]) + 1.0, y);
    let to = (f32::from(h[2].edges[1]) - 1.0, y);
    s.drag(from, to);
    assert_eq!(state(&mut s, |r, _| r.base_selected.clone()), Some(1..6), "T114: selected 「川家康と豊」");
    assert_eq!(state(&mut s, |r, _| r.chosen_pairs()), Some((0, 2)), "T114/T115: spans pairs 0..=2");
    s.draw_once();
    let drawn = state(&mut s, |r, _| r.base_sel_drawn.borrow().clone());
    assert_eq!(drawn.len(), 3, "T114: highlight drawn across 3 touched pairs");
    assert!((f32::from(drawn[0].origin.x) - f32::from(h[0].edges[1])).abs() < 1.0, "T114: pair 0 highlight starts at 川, not 徳");
    assert!((f32::from(drawn[2].origin.x + drawn[2].size.width) - f32::from(h[2].edges[1])).abs() < 1.0, "T114: pair 2 highlight ends after 豊, not the whole pair");
    s.key("cmd-c");
    assert_eq!(clipboard_text(&mut s), "川家康と豊", "T114: Ctrl+C copies exact selected base characters");
    // T115 (1): join is enabled and merges pairs 0..=2 (徳川家康・と・豊臣秀吉) into one pair.
    let menu = s.update(|e, _, cx| e.ruby_base_menu(0, 2, cx));
    assert!(lines(&menu).contains(&("ruby-preview-join".to_string(), false)), "T115: join enabled when selection touches multiple pairs");
    run_line(&mut s, menu, "ruby-preview-join");
    let joined = state(&mut s, |r, _| r.pairs[0].clone());
    assert_eq!((joined.base.as_str(), joined.ruby.as_str()), ("徳川家康と豊臣秀吉", "とくがわいえやすとよとみひでよし"), "T115: touched pairs joined into one");
    drop(s);
    // T115 (2): selection strictly inside 1 pair (「川家」 = 1..3) disables join, enables copy.
    let mut s = sentence_dialog("char-sel-one");
    let h = hits(&mut s);
    let y = center(h[0].base).1;
    s.drag((f32::from(h[0].edges[1]) + 1.0, y), (f32::from(h[0].edges[3]) - 1.0, y));
    assert_eq!(state(&mut s, |r, _| r.base_selected.clone()), Some(1..3), "T115: selected 「川家」 inside pair 0");
    assert_eq!(state(&mut s, |r, _| r.chosen_pairs()), Some((0, 0)), "T115: touches only pair 0");
    let menu = s.update(|e, _, cx| e.ruby_base_menu(0, 3, cx));
    assert!(lines(&menu).contains(&("ruby-preview-join".to_string(), true)), "T115: join disabled within a single pair");
    assert!(lines(&menu).contains(&("edit.copy".to_string(), false)), "T115: copy enabled within a single pair");
    s.key("cmd-c");
    assert_eq!(clipboard_text(&mut s), "川家", "T115: Ctrl+C copies 「川家」");
    // T116: with 1..3 selected, right-click at gap 3 (家|康) splits at gap 3 (not at selection edge 1).
    let h = hits(&mut s);
    s.right_click((f32::from(h[0].edges[3]) + 1.0, y));
    assert_eq!(state(&mut s, |r, _| r.split_mark), Some((0, 3)), "T116: split mark at right-click gap 3");
    s.update(|e, w, cx| e.split_ruby_at_base(0, 3, w, cx));
    let bases_after: Vec<String> = state(&mut s, |r, _| r.pairs.iter().take(2).map(|p| p.base.clone()).collect());
    assert_eq!(bases_after, vec!["徳川家".to_string(), "康".to_string()], "T116: split at right-click gap, not selection edge");
    s.update(|e, _, cx| {
        e.link_popup = None;
        cx.notify();
    });
    // D27: selecting ruby clears base selection and vice versa.
    let h = hits(&mut s);
    s.drag((f32::from(h[0].edges[0]) + 1.0, center(h[0].base).1), (f32::from(h[0].edges[2]) - 1.0, center(h[0].base).1));
    assert_eq!(state(&mut s, |r, _| r.base_selected.clone()), Some(0..2), "D27: base selected");
    s.update(|e, w, cx| e.select_in_ruby(0, 0, 2, w, cx));
    assert_eq!(state(&mut s, |r, _| r.base_selected.clone()), None, "D27: ruby selection clears base selection");
    assert_eq!(s.with(|e, cx| e.ruby_selection_chars(cx)), 0..2, "D27: ruby selected");
    s.update(|e, _, cx| e.select_in_bases(0, 2, cx));
    assert_eq!(state(&mut s, |r, _| r.base_selected.clone()), Some(0..2), "D27: base selected again");
    assert!(s.with(|e, cx| e.ruby_selection_chars(cx)).is_empty(), "D27: base selection clears ruby selection");
}
