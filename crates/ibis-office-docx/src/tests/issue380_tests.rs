// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #380: the ルビ dialog (design: `tasks/doc/test-design/issue-380-ruby-dialog.md`). The readings are the test's own
//! (`ruby_reading::give_readings`: what an IME answers for these words), so the pairs do not depend on the machine; the expected values of
//! Word's dialog are those measured on Word 16.0.20625 (`scripts/corpus/issue380_word_ruby_dialog_win.ps1`: T65, T67, T68, T71).

use crate::ext::*;
use crate::ruby_pairs::RubyPair;
use crate::ruby_panel::{RubyState, RUBY_SIZE};
use crate::shell::scenario::Scenario;
use crate::scenarios::DocSteps;
use gpui_kit::App;
use ibis_doc_model::{Block, FlowCommand, FlowDocument, FlowParagraph, FlowPos, FlowRunKind, RubyAlign};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue380_t09_t13_t16_t35_the_dialog_opens_with_words_defaults", opens as fn()),
        ("docx::issue380_t14_the_font_is_the_bases", font_of_the_base),
        ("docx::issue380_t11_t12_the_size_has_4_and_5_first", sizes),
        ("docx::issue380_t15_t56_t57_the_offset_read_and_kept", offsets),
        ("docx::issue380_t17_the_check_is_kept_in_the_settings", unify_setting),
        ("docx::issue380_t21_cancel_leaves_the_document", cancel),
        ("docx::issue380_t24_a_ruby_the_text_has_stays", kept_ruby),
        ("docx::issue380_t30_t31_t32_the_preview_is_the_pages_ruby_scaled", preview_scale),
        ("docx::issue380_t34_the_wheel_scrolls_the_preview_across", preview_wheel),
        ("docx::issue380_t36_t37_t39_click_and_type", click_and_type),
        ("docx::issue380_t40_t41_shift_enter_splits", shift_enter),
        ("docx::issue380_t43_t47_split_and_join_in_the_preview", preview_menu),
        ("docx::issue380_t48_a_long_press_in_the_preview_opens_the_menu", preview_long_press),
        ("docx::issue380_t42_shift_enter_while_composing_only_settles", shift_enter_composing),
        ("docx::issue380_t59_rubies_word_made_show_as_in_words_dialog", word_made),
        ("docx::issue380_t49_t50_t55_ok_writes_the_pairs_in_one_step", ok),
        ("docx::issue380_t51_t52_the_whole_document", whole_document),
        ("docx::issue380_t53_remove", remove),
        ("docx::issue380_t54_the_alignment_of_a_ruby_read", alignment_of_a_read_ruby),
        ("docx::issue380_t60_t62_t64_the_offset_stays_when_the_base_changes_size", base_size_changes),
        ("docx::issue380_t70_a_caret_and_two_paragraphs_as_words", as_words),
        ("docx::issue380_t18_t19_languages_and_the_dark_appearance", looks),
        ("docx::issue380_t38_the_previews_caret_follows_and_blinks", preview_caret),
        ("docx::issue380_t29_a_long_selection_opens_at_once", long_selection),
        ("docx::issue380_t33_t58_t63_t66_the_rubies_for_words_pdf", for_words_pdf),
    ]
}

/// What an IME answers for the words of these tests (`None` for anything else: no reading).
pub(crate) fn readings(s: &str) -> Option<String> {
    let r = match s {
        "徳川家康" => "とくがわいえやす",
        "徳川" => "とくがわ",
        "家康" => "いえやす",
        "豊臣秀吉" => "とよとみひでよし",
        "戦った" => "たたかった",
        "戦" => "せん",
        "漢字" => "かんじ",
        _ => return None,
    };
    Some(r.to_string())
}

const SENTENCE: &str = "徳川家康は豊臣秀吉と戦った";

/// A ruby's XML as Word writes it.
pub(crate) fn ruby_xml(base: &str, ruby: &str, align: &str, hps: u32, raise: u32, base_hps: u32) -> String {
    format!(
        r#"<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val="{align}"/><w:hps w:val="{hps}"/><w:hpsRaise w:val="{raise}"/><w:hpsBaseText w:val="{base_hps}"/><w:lid w:val="ja-JP"/></w:rubyPr><w:rt><w:r><w:rPr><w:rFonts w:hint="eastAsia"/><w:sz w:val="{hps}"/></w:rPr><w:t>{ruby}</w:t></w:r></w:rt><w:rubyBase><w:r><w:rPr><w:rFonts w:hint="eastAsia"/><w:sz w:val="{base_hps}"/></w:rPr><w:t>{base}</w:t></w:r></w:rubyBase></w:ruby></w:r>"#
    )
}

/// A paragraph of `text` in `font` at `half_points`.
pub(crate) fn text_p(text: &str, font: &str, half_points: u32) -> String {
    format!(r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="{font}" w:eastAsia="{font}" w:hAnsi="{font}"/><w:sz w:val="{half_points}"/></w:rPr><w:t>{text}</w:t></w:r></w:p>"#)
}

/// A document of `body` (the body's paragraphs and tables) and a header of `header`'s paragraphs, written to `target/scenario-input`.
pub(crate) fn make(name: &str, body: &str, header: &str) -> String {
    make_with_settings(name, body, header, None)
}

/// [`make`] with a `word/settings.xml` of `settings` (the children of `w:settings`), as Word's files have.
pub(crate) fn make_with_settings(name: &str, body: &str, header: &str, settings: Option<&str>) -> String {
    use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/></Types>"#.to_string();
    let ct = if settings.is_some() { ct.replace("</Types>", r#"<Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>"#) } else { ct };
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rH1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/></Relationships>"#.to_string();
    let doc_rels = if settings.is_some() { doc_rels.replace("</Relationships>", r#"<Relationship Id="rS1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#) } else { doc_rels };
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let header = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr {ns}>{}</w:hdr>"#, if header.is_empty() { "<w:p/>" } else { header });
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {ns}><w:body>{body}<w:sectPr><w:headerReference w:type="default" r:id="rH1"/><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1985" w:right="1701" w:bottom="1701" w:left="1701" w:header="851" w:footer="992" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let mut z = Writer::new();
    z.add("[Content_Types].xml", EntryMeta::new(), ct.as_bytes()).unwrap();
    z.add("_rels/.rels", EntryMeta::new(), rels.as_bytes()).unwrap();
    z.add("word/_rels/document.xml.rels", EntryMeta::new(), doc_rels.as_bytes()).unwrap();
    z.add("word/document.xml", EntryMeta::new(), document.as_bytes()).unwrap();
    z.add("word/header1.xml", EntryMeta::new(), header.as_bytes()).unwrap();
    if let Some(settings) = settings {
        let xml = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings {ns}>{settings}</w:settings>"#);
        z.add("word/settings.xml", EntryMeta::new(), xml.as_bytes()).unwrap();
    }
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    crate::shell::scenario::write_input(dir.join(format!("issue380-{name}.docx")), z.finish().unwrap()).unwrap();
    format!("target/scenario-input/issue380-{name}.docx")
}

/// The document opened with the test's readings, the setting of the check back to its default (on).
pub(crate) fn open(name: &str, body: &str, header: &str) -> Scenario {
    crate::ruby_reading::give_readings(Some(readings));
    crate::shell::settings::set(crate::ruby_panel::UNIFY_KEY, "1");
    Scenario::open(&make(name, body, header))
}

/// The body's paragraphs, in order.
pub(crate) fn body(doc: &FlowDocument) -> Vec<FlowParagraph> {
    doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.clone()) } else { None }).collect()
}

/// Select `from..to` of body paragraph `n` and open the dialog from the menu.
pub(crate) fn select_and_open(s: &mut Scenario, n: usize, from: usize, to: Option<usize>) -> u32 {
    let p = body(&s.document())[n].clone();
    let to = to.unwrap_or_else(|| p.len());
    s.update(|e, _, cx| {
        let st = e.doc_state_mut().unwrap();
        st.anchor = Some(FlowPos::new(p.id, from));
        st.caret = Some(FlowPos::new(p.id, to));
        cx.notify();
    });
    s.menu("docx.text.ruby");
    assert!(s.with(|e, _| e.doc_state().unwrap().ruby.is_some()), "the dialog is open");
    p.id
}

pub(crate) fn state<R>(s: &mut Scenario, f: impl FnOnce(&RubyState, &App) -> R) -> R {
    s.with(|e, cx| f(e.doc_state().unwrap().ruby.as_ref().expect("the dialog"), cx))
}

pub(crate) fn field(s: &mut Scenario, which: fn(&RubyState) -> &gpui_kit::Entity<gpui_kit::component::input::InputState>) -> String {
    state(s, |r, cx| which(r).read(cx).value().to_string())
}

fn pairs(list: &[(&str, &str)]) -> Vec<RubyPair> {
    list.iter().map(|(b, r)| RubyPair::new(*b, *r)).collect()
}

/// The rubies of a paragraph: (base, ruby, size, raise, alignment).
pub(crate) fn rubies(p: &FlowParagraph) -> Vec<(String, String, u32, u32, RubyAlign)> {
    p.runs
        .iter()
        .filter_map(|r| if let FlowRunKind::Ruby { base, text, size, raise, align, .. } = &r.kind { Some((base.clone(), text.clone(), *size, *raise, *align)) } else { None })
        .collect()
}

/// Every paragraph's rubies (the body, its tables, the header).
pub(crate) fn all_rubies(doc: &FlowDocument) -> Vec<(String, String, u32, u32, RubyAlign)> {
    ibis_doc_model::flow_command::all_paragraphs_everywhere(doc).into_iter().flat_map(rubies).collect()
}

/// The base of every pair one after the other: the paragraph's text where the pairs are.
pub(crate) fn bases(p: &FlowParagraph) -> String {
    p.runs
        .iter()
        .map(|r| match &r.kind {
            FlowRunKind::Ruby { base, .. } => base.clone(),
            FlowRunKind::Text(t) => t.clone(),
            _ => String::new(),
        })
        .collect()
}

pub(crate) fn ok_button(s: &mut Scenario) {
    s.update(|e, w, cx| e.apply_ruby_dialog(w, cx));
}

/// The pair boxes of the preview as drawn (window pixels).
pub(crate) fn hits(s: &mut Scenario) -> Vec<crate::ruby_panel::PairHit> {
    s.draw_once();
    state(s, |r, _| r.hits.borrow().clone())
}

pub(crate) fn center(b: gpui_kit::Bounds<gpui_kit::Pixels>) -> (f32, f32) {
    (f32::from(b.origin.x + b.size.width / 2.0), f32::from(b.origin.y + b.size.height / 2.0))
}

/// T9, T13, T16, T35: opened over the sentence, the pairs have the readings, the current pair is the first with a ruby, and the values are Word's
/// for a new ruby over 10.5 pt (offset 0, size 5, 均等割り付け 2: T68), the check on.
fn opens() {
    let mut s = open("opens", &text_p(SENTENCE, "游明朝", 21), "");
    select_and_open(&mut s, 0, 0, None);
    let (got, current, align, unify) = state(&mut s, |r, _| (r.pairs.clone(), r.current, r.align, r.unify));
    assert_eq!(got, pairs(&[("徳川家康", "とくがわいえやす"), ("は", ""), ("豊臣秀吉", "とよとみひでよし"), ("と", ""), ("戦", "たたか"), ("った", "")]));
    assert_eq!(current, 0);
    assert_eq!((align, unify), (RubyAlign::DistributeSpace, true));
    // K0211 R34: a new ruby's offset is 2 pt in the dialog (Word's dialog opens at 0).
    assert_eq!(field(&mut s, |r| &r.offset), "2");
    assert_eq!(field(&mut s, |r| &r.size.input), "5");
    assert_eq!(field(&mut s, |r| &r.text), "とくがわいえやす");
    // T13: the five alignments in their order and their labels.
    let labels: Vec<String> = crate::ruby_panel::ALIGNMENTS.iter().map(|(a, _)| crate::ruby_panel::align_label(*a).to_string()).collect();
    assert_eq!(labels.len(), 5);
    assert_eq!(crate::ruby_panel::ALIGNMENTS.map(|(a, _)| a), [RubyAlign::Center, RubyAlign::DistributeLetter, RubyAlign::DistributeSpace, RubyAlign::Left, RubyAlign::Right]);
    s.screenshot("issue380-dialog");
}

/// T14: the font is the base's: 游明朝 and ＭＳ ゴシック.
fn font_of_the_base() {
    for (n, font) in ["游明朝", "ＭＳ ゴシック"].into_iter().enumerate() {
        let mut s = open(&format!("font{n}"), &text_p(SENTENCE, font, 21), "");
        select_and_open(&mut s, 0, 0, Some(4));
        assert_eq!(field(&mut s, |r| &r.font), font);
    }
    // T74: a base that names no font shows what the toolbar's font box shows for it (its default), not an empty field.
    let mut s = open("font-none", &format!("<w:p><w:r><w:t>{SENTENCE}</w:t></w:r></w:p>"), "");
    select_and_open(&mut s, 0, 0, Some(4));
    let toolbar = s.with(|e, _| e.selection_font_label());
    assert!(!toolbar.is_empty());
    assert_eq!(field(&mut s, |r| &r.font), toolbar);
}

/// T11, T12: the dialog's size control lists 4 and 5 before the toolbar's sizes (the toolbar's own stay as they were), and a size typed in it is the ruby's.
fn sizes() {
    let toolbar = crate::shell::chrome::font_size::TOOLBAR_FONT_SIZE.candidates();
    let dialog = RUBY_SIZE.candidates();
    assert_eq!(dialog[..2], [4.0, 5.0]);
    assert_eq!(dialog[2..], toolbar[..]);
    assert!(!toolbar.contains(&4.0) && !toolbar.contains(&5.0));
    for (typed, hundredths) in [("5.5", 550), ("4", 400)] {
        let mut s = open("sizes", &text_p(SENTENCE, "游明朝", 21), "");
        let id = select_and_open(&mut s, 0, 0, Some(4));
        let input = state(&mut s, |r, _| r.size.input.clone());
        s.update(|_, w, cx| input.update(cx, |i, cx| i.focus(w, cx)));
        s.key("cmd-a");
        s.type_text(typed);
        s.key("tab");
        ok_button(&mut s);
        let p = body(&s.document()).into_iter().find(|p| p.id == id).unwrap();
        assert_eq!(rubies(&p)[0].2, hundredths, "{typed}");
    }
}

/// T15, T56, T57: a ruby read shows the offset of its raise (T65's formula); an odd half point raise (19) is kept by an OK without a change, and an offset typed is
/// whole points from 0 to 100, as Word's dialog takes it (T71).
fn offsets() {
    // 12 pt base: Word's new raise is 22 half points; 26 is 2 pt more.
    let xml = format!("<w:p>{}{}</w:p>", ruby_xml("漢字", "かんじ", "center", 12, 26, 24), ruby_xml("徳川", "とくがわ", "center", 10, 19, 21));
    let mut s = open("offsets", &xml, "");
    select_and_open(&mut s, 0, 0, Some(1));
    assert_eq!(field(&mut s, |r| &r.offset), "2");
    s.update(|e, w, cx| e.close_dialog(w, cx));
    select_and_open(&mut s, 0, 2, Some(4));
    // 19 half points over 10.5 pt: 0.5 pt above Word's 18, shown in the field's whole points (Word's dialog takes no halves), kept exactly by an OK.
    assert_eq!(field(&mut s, |r| &r.offset), "1");
    s.update(|e, _, cx| e.set_ruby_unify(false, cx));
    ok_button(&mut s);
    assert_eq!(rubies(&body(&s.document())[0])[1].3, 950, "kept: OK without a change");
    // Typed: whole points, 0 to 100.
    for (typed, raise) in [("3", 900 + 300), ("-4", 900), ("2.4", 900 + 200), ("250", 900 + 10000)] {
        select_and_open(&mut s, 0, 2, Some(4));
        let input = state(&mut s, |r, _| r.offset.clone());
        s.update(|_, w, cx| input.update(cx, |i, cx| i.set_value(typed, w, cx)));
        s.update(|e, _, cx| e.set_ruby_unify(false, cx));
        ok_button(&mut s);
        assert_eq!(rubies(&body(&s.document())[0])[1].3, raise, "{typed}");
    }
    // T56: saved and opened again, the dialog shows the same.
    s.save_as("issue380-offsets.docx");
    let _ = s.reopen();
    select_and_open(&mut s, 0, 0, Some(1));
    assert_eq!(field(&mut s, |r| &r.offset), "2");
    assert_eq!(field(&mut s, |r| &r.text), "かんじ");
}

/// T16, T17: the check is on at first; turned off it stays off in the settings (another dialog, another document).
fn unify_setting() {
    let mut s = open("unify", &text_p(SENTENCE, "游明朝", 21), "");
    select_and_open(&mut s, 0, 0, Some(4));
    assert!(state(&mut s, |r, _| r.unify));
    s.update(|e, _, cx| e.set_ruby_unify(false, cx));
    ok_button(&mut s);
    assert_eq!(crate::shell::settings::get(crate::ruby_panel::UNIFY_KEY).as_deref(), Some("0"));
    select_and_open(&mut s, 0, 5, Some(9));
    assert!(!state(&mut s, |r, _| r.unify), "off when opened again");
    drop(s);
    let mut other = Scenario::open(&make("unify-other", &text_p("漢字", "游明朝", 21), ""));
    select_and_open(&mut other, 0, 0, None);
    assert!(!state(&mut other, |r, _| r.unify), "off in another document");
    crate::shell::settings::set(crate::ruby_panel::UNIFY_KEY, "1");
}

/// T21: closed without OK (the cancel action, Escape), the document is as it was, the readings it made too.
fn cancel() {
    let mut s = open("cancel", &text_p(SENTENCE, "游明朝", 21), "");
    let before = body(&s.document());
    select_and_open(&mut s, 0, 0, None);
    s.update(|e, w, cx| e.close_dialog(w, cx));
    assert_eq!(body(&s.document()), before);
    select_and_open(&mut s, 0, 0, None);
    s.key("escape");
    assert!(s.with(|e, _| e.doc_state().unwrap().ruby.is_none()), "Escape closes it");
    assert_eq!(body(&s.document()), before);
}

/// T24: a ruby the selection has (家康：いえやすさま) is a pair as it is; the other kanji get their readings.
fn kept_ruby() {
    let xml = format!(r#"<w:p><w:r><w:rPr><w:sz w:val="21"/></w:rPr><w:t>徳川</w:t></w:r>{}<w:r><w:rPr><w:sz w:val="21"/></w:rPr><w:t>は豊臣秀吉</w:t></w:r></w:p>"#, ruby_xml("家康", "いえやすさま", "center", 10, 18, 21));
    let mut s = open("kept", &xml, "");
    select_and_open(&mut s, 0, 0, None);
    let got = state(&mut s, |r, _| r.pairs.clone());
    assert_eq!(got, pairs(&[("徳川", "とくがわ"), ("家康", "いえやすさま"), ("は", ""), ("豊臣秀吉", "とよとみひでよし")]));
    assert_eq!(state(&mut s, |r, _| r.current), 0, "the first pair with a ruby");
}

/// T30, T31, T32: the preview's base is 48 px whatever the base's size, the ruby and its offset scaled the same, and the pairs are the page's own
/// `ruby_items` (the layout of a ruby on the page), only scaled.
fn preview_scale() {
    for (half_points, ruby) in [(21u32, 5.0f32), (24, 8.0), (40, 4.0)] {
        let mut s = open("scale", &text_p(SENTENCE, "游明朝", half_points), "");
        select_and_open(&mut s, 0, 0, Some(4));
        let size = state(&mut s, |r, _| r.size.input.clone());
        s.update(|e, w, cx| {
            size.update(cx, |i, cx| i.set_value(format!("{ruby}"), w, cx));
            if let Some(r) = e.doc_state_mut().and_then(|s| s.ruby.as_mut()) {
                r.size_pt = ruby;
            }
        });
        let layout = s.with(|e, cx| e.ruby_preview_layout(cx).unwrap());
        let base_pt = half_points as f32 / 2.0;
        assert!((layout.scale * base_pt - 48.0).abs() < 0.01);
        let (_, items, _) = &layout.pairs[0];
        let sizes: Vec<f32> = items.iter().filter_map(|i| if let crate::flow_layout::Item::Text { size, .. } = i { Some(*size * layout.scale) } else { None }).collect();
        assert!((sizes[0] - 48.0).abs() <= 1.0, "{sizes:?}");
        assert!((sizes[1] - 48.0 * ruby / base_pt).abs() <= 1.0, "{sizes:?}");
        // The page's layout of the same ruby: the same items.
        let kind = s.with(|e, cx| e.ruby_dialog_runs(cx)[0].clone());
        let style = state(&mut s, |r, _| r.base_style.clone());
        let page = s.with(|e, _| crate::flow_layout::ruby_preview_items(&e.resources, &style, &kind, layout.baseline, gpui_kit::hsla(0.0, 0.0, 0.1, 1.0)).0);
        assert_eq!(items.len(), page.len());
    }
}

/// T34: a long selection's preview is wider than the dialog and the wheel scrolls it across; a short one does not move.
fn preview_wheel() {
    let long: String = SENTENCE.repeat(4);
    let mut s = open("wheel", &text_p(&long, "游明朝", 21), "");
    select_and_open(&mut s, 0, 0, None);
    let first = hits(&mut s)[0].base;
    s.wheel(center(first), -120.0);
    let moved = hits(&mut s)[0].base;
    assert!(moved.origin.x < first.origin.x, "the wheel moved the preview across: {first:?} {moved:?}");
    drop(s);
    let mut s = open("wheel-short", &text_p("漢字", "游明朝", 21), "");
    select_and_open(&mut s, 0, 0, None);
    let first = hits(&mut s)[0].base;
    s.wheel(center(first), -120.0);
    assert_eq!(hits(&mut s)[0].base, first, "a short preview does not move");
}

/// T36, T37, T39: a click on a pair makes it the current one and the field shows its ruby; typing changes the preview's ruby at once; a pair without
/// ruby is made current by a click over it and takes what is typed (D11 A).
fn click_and_type() {
    let mut s = open("click", &text_p(SENTENCE, "游明朝", 21), "");
    select_and_open(&mut s, 0, 0, None);
    // T39: は has no ruby; a click over it makes it current and it takes what is typed.
    let h = hits(&mut s);
    let left = f32::from(h[0].base.origin.x);
    s.click(center(h[1].ruby));
    assert_eq!(state(&mut s, |r, _| r.current), 1);
    s.type_text("わ");
    assert_eq!(state(&mut s, |r, _| r.pairs[1].clone()), RubyPair::new("は", "わ"));
    // T36: 豊臣秀吉, scrolled into the preview, clicked.
    for _ in 0..40 {
        let h = hits(&mut s);
        if center(h[2].ruby).0 < left + 120.0 {
            break;
        }
        s.wheel(center(h[0].base), -24.0);
    }
    let h = hits(&mut s);
    s.click(center(h[2].ruby));
    assert_eq!(state(&mut s, |r, _| r.current), 2);
    assert_eq!(field(&mut s, |r| &r.text), "とよとみひでよし");
    // T37: each key changes the preview's ruby. (The click put the caret where it was clicked, K0211 R5: End takes it to the end.)
    s.key("end");
    s.key("backspace");
    assert_eq!(state(&mut s, |r, _| r.pairs[2].ruby.clone()), "とよとみひでよ");
    s.type_text("し");
    assert_eq!(state(&mut s, |r, _| r.pairs[2].ruby.clone()), "とよとみひでよし");
    s.screenshot("issue380-current");
}

/// T40, T41: Shift+Enter in the ruby splits the pair where the caret is, the base where its readings say; at either end it does nothing.
fn shift_enter() {
    let mut s = open("shift-enter", &text_p(SENTENCE, "游明朝", 21), "");
    select_and_open(&mut s, 0, 0, Some(4));
    s.key("home");
    s.key("shift-enter");
    s.key("end");
    s.key("shift-enter");
    assert_eq!(state(&mut s, |r, _| r.pairs.clone()), pairs(&[("徳川家康", "とくがわいえやす")]), "not at the ends");
    s.key("home");
    for _ in 0..4 {
        s.key("right");
    }
    s.key("shift-enter");
    assert_eq!(state(&mut s, |r, _| r.pairs.clone()), pairs(&[("徳川", "とくがわ"), ("家康", "いえやす")]));
    assert_eq!(state(&mut s, |r, _| r.current), 1);
}

/// T42: while the input method composes in the ruby field, Shift+Enter (sent on as a key, as Android's and the browser's input methods do) settles what
/// is composed and splits nothing; the next Shift+Enter splits.
fn shift_enter_composing() {
    use gpui_kit::EntityInputHandler as _;
    let mut s = open("shift-enter-ime", &text_p(SENTENCE, "游明朝", 21), "");
    select_and_open(&mut s, 0, 0, Some(4));
    let input = state(&mut s, |r, _| r.text.clone());
    s.update(|_, w, cx| input.update(cx, |i, cx| i.set_value("とくがわ", w, cx)));
    s.key("end");
    s.update(|_, w, cx| input.update(cx, |i, cx| i.replace_and_mark_text_in_range(None, "いえやす", Some(4..4), w, cx)));
    assert!(s.update(|_, w, cx| input.update(cx, |i, cx| i.marked_text_range(w, cx))).is_some(), "composing");
    s.key("shift-enter");
    assert_eq!(state(&mut s, |r, _| r.pairs.clone()), pairs(&[("徳川家康", "とくがわいえやす")]), "not split");
    assert_eq!(field(&mut s, |r| &r.text), "とくがわいえやす", "what was composed is in, once");
    assert!(s.update(|_, w, cx| input.update(cx, |i, cx| i.marked_text_range(w, cx))).is_none(), "settled");
    // Not composing: the caret after とくがわ splits.
    s.key("home");
    for _ in 0..4 {
        s.key("right");
    }
    s.key("shift-enter");
    assert_eq!(state(&mut s, |r, _| r.pairs.clone()), pairs(&[("徳川", "とくがわ"), ("家康", "いえやす")]));
}

/// T43–T47: a right click between 川 and 家 marks the place and 分割 splits there; a drag over two pairs chooses them and 結合 joins them; a pair with and
/// one without ruby join with its base only (D12 A); at a pair's ends, or on a pair of one character, 分割 is there but off.
fn preview_menu() {
    let mut s = open("menu", &text_p(SENTENCE, "游明朝", 21), "");
    select_and_open(&mut s, 0, 0, Some(5));
    let h = hits(&mut s);
    let between = (f32::from(h[0].edges[2]) + 2.0, center(h[0].base).1);
    s.right_click(between);
    assert_eq!(state(&mut s, |r, _| r.split_mark), Some((0, 2)), "the red line between 川 and 家");
    s.screenshot("issue380-split-mark");
    // T72: the menu closed without a choice (Esc in the app; here as its dismiss does) takes the red line with it (the screenshot has none).
    assert!(s.with(|e, _| e.link_popup.is_some()), "the right click opened the menu");
    s.update(|e, _, cx| {
        e.link_popup = None;
        cx.notify();
    });
    s.screenshot("issue380-split-mark-gone");
    s.update(|e, w, cx| e.split_ruby_at_base(0, 2, w, cx));
    assert_eq!(state(&mut s, |r, _| r.pairs.clone()), pairs(&[("徳川", "とくがわ"), ("家康", "いえやす"), ("は", "")]));
    // A drag over the two pairs' bases, then 結合 (K0211 R57: character-level selection covering both pairs).
    let h = hits(&mut s);
    s.drag(center(h[0].base), center(h[1].base));
    assert_eq!(state(&mut s, |r, _| r.chosen_pairs()), Some((0, 1)));
    s.screenshot("issue380-chosen");
    s.update(|e, w, cx| e.join_ruby_pairs(w, cx));
    assert_eq!(state(&mut s, |r, _| r.pairs.clone()), pairs(&[("徳川家康", "とくがわいえやす"), ("は", "")]));
    // T47: with the pair without ruby.
    s.update(|e, _, cx| e.choose_ruby_pairs(0, 1, cx));
    s.update(|e, w, cx| e.join_ruby_pairs(w, cx));
    assert_eq!(state(&mut s, |r, _| r.pairs.clone()), pairs(&[("徳川家康は", "とくがわいえやす")]));
    // T45: at the ends nothing is marked (分割 off).
    let h = hits(&mut s);
    s.right_click((f32::from(h[0].edges[0]) + 1.0, center(h[0].base).1));
    assert_eq!(state(&mut s, |r, _| r.split_mark), None);
}

/// T48: with a finger, a long press between two base characters of the preview marks the split as T43's right click does (the window sends the long
/// press as a right click, K0073), and the finger does not choose pairs on its way.
fn preview_long_press() {
    let mut s = open("long-press", &text_p(SENTENCE, "游明朝", 21), "");
    s.use_test_clock();
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    select_and_open(&mut s, 0, 0, Some(5));
    let h = hits(&mut s);
    s.finger_long_press((f32::from(h[0].edges[2]) + 2.0, center(h[0].base).1), 800);
    assert_eq!(state(&mut s, |r, _| r.split_mark), Some((0, 2)), "the red line between 川 and 家");
    s.screenshot("issue380-long-press");
    // A short tap is not the menu.
    s.update(|e, w, cx| e.choose_ruby_pair(0, w, cx));
    let h = hits(&mut s);
    s.finger_long_press((f32::from(h[0].edges[1]) + 2.0, center(h[0].base).1), 100);
    assert_ne!(state(&mut s, |r, _| r.split_mark), Some((0, 1)), "a tap does not mark a split");
}

/// T59: a document of 30 rubies made by Word's COM (`test/fixtures/issue380/word-phonetic-guide.docx`, `scripts/corpus/issue380_word_phonetic_guide_win.ps1`:
/// Raise 0, 3, 6 × FontSize 5, 8 × Alignment 0..4, 游明朝, over 漢字 in 10.5 pt). Each paragraph's dialog shows what Word's own dialog showed for it
/// (`issue380_word_ruby_dialog_win.ps1 -Doc`): the pair, offset 0 for all (Raise 0 is a new ruby's raise; Raise 3 and 6 are w:hpsRaise 6 and 12, under
/// the new one's 18, shown as 0), the size, 游明朝, and the alignment Word wrote; an OK as it opened writes the new ruby's raise, as Word's did.
fn word_made() {
    crate::ruby_reading::give_readings(Some(readings));
    crate::shell::settings::set(crate::ruby_panel::UNIFY_KEY, "1");
    let mut s = Scenario::open("test/fixtures/issue380/word-phonetic-guide.docx");
    let aligns = [RubyAlign::Center, RubyAlign::DistributeLetter, RubyAlign::DistributeSpace, RubyAlign::Left, RubyAlign::Right];
    for n in 0..30 {
        let (word_raise, size) = ([0u32, 3, 6][n / 10], [5.0f32, 8.0][(n / 5) % 2]);
        select_and_open(&mut s, n, 0, None);
        let shown = state(&mut s, |r, cx| (r.pairs.clone(), r.offset.read(cx).value().to_string(), r.font.read(cx).value().to_string(), r.size_pt, r.align));
        assert_eq!(shown, (pairs(&[("漢字", "かんじ")]), "0".to_string(), "游明朝".to_string(), size, aligns[n % 5]), "paragraph {} (Raise {word_raise})", n + 1);
        s.update(|e, w, cx| e.close_dialog(w, cx));
    }
    // OK as it opened over a ruby raised less than a new one: the new one's raise.
    for n in [10, 20] {
        select_and_open(&mut s, n, 0, None);
        s.update(|e, _, cx| e.set_ruby_unify(false, cx));
        ok_button(&mut s);
        assert_eq!(rubies(&body(&s.document())[n])[0].3, ibis_doc_model::ruby_raise_for_offset(0, 1050), "paragraph {}", n + 1);
    }
}

/// T49, T50, T55: OK writes a ruby per pair with a ruby and plain text for the others in one step of the history; the text is as it was; saved, the
/// `w:rubyPr` is as Word writes it.
fn ok() {
    let mut s = open("ok", &text_p(SENTENCE, "游明朝", 21), "");
    let before = body(&s.document())[0].clone();
    select_and_open(&mut s, 0, 0, None);
    ok_button(&mut s);
    let after = body(&s.document())[0].clone();
    let r = rubies(&after);
    assert_eq!(r.iter().map(|r| (r.0.as_str(), r.1.as_str())).collect::<Vec<_>>(), [("徳川家康", "とくがわいえやす"), ("豊臣秀吉", "とよとみひでよし"), ("戦", "たたか")]);
    // K0211 R36: the dialog's 2 pt (900 is Word's new ruby's raise).
    assert!(r.iter().all(|r| (r.2, r.3, r.4) == (500, 900 + 200, RubyAlign::DistributeSpace)), "{r:?}");
    assert_eq!(bases(&after), SENTENCE);
    s.key("cmd-z");
    assert_eq!(body(&s.document())[0].text(), before.text());
    assert!(rubies(&body(&s.document())[0]).is_empty(), "one undo");
    s.key("cmd-shift-z");
    assert_eq!(rubies(&body(&s.document())[0]).len(), 3);
    s.save_as("issue380-ok.docx");
    let xml = std::fs::read(s.dir().join("issue380-ok.docx")).ok().and_then(|d| ibis_formats::ibis_ooxml::Package::open(d).ok()).and_then(|p| p.read("word/document.xml").ok()).map(|x| String::from_utf8_lossy(&x).to_string()).unwrap_or_default();
    assert!(xml.contains(r#"<w:rubyPr><w:rubyAlign w:val="distributeSpace"/><w:hps w:val="10"/><w:hpsRaise w:val="22"/><w:hpsBaseText w:val="21"/><w:lid w:val="ja-JP"/></w:rubyPr>"#), "{xml}");
}

/// T51, T52: with the check on, OK puts the size, the offset and the font on every ruby of the document (the body, a table, the header), their text and
/// alignment staying, in one step; with it off, only the selection's.
fn whole_document() {
    let table = format!(r#"<w:tbl><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:p>{}</w:p></w:tc></w:tr></w:tbl>"#, ruby_xml("漢字", "かんじ", "left", 10, 18, 21));
    let xml = format!("{}<w:p>{}</w:p>{table}", text_p(SENTENCE, "游明朝", 21), ruby_xml("家康", "いえやす", "center", 10, 18, 21));
    let header = format!("<w:p>{}</w:p>", ruby_xml("徳川", "とくがわ", "right", 10, 18, 21));
    for unify in [true, false] {
        let mut s = open(if unify { "whole-on" } else { "whole-off" }, &xml, &header);
        let before = all_rubies(&s.document());
        assert_eq!(before.len(), 3);
        select_and_open(&mut s, 0, 0, Some(4));
        let (size, offset) = state(&mut s, |r, _| (r.size.input.clone(), r.offset.clone()));
        s.update(|e, w, cx| {
            size.update(cx, |i, cx| i.set_value("8", w, cx));
            // 3, not the 2 the dialog opens at (K0211 R34): 統一 gives the other rubies the offset only when it was changed (D16 A).
            offset.update(cx, |i, cx| i.set_value("3", w, cx));
            if let Some(r) = e.doc_state_mut().and_then(|s| s.ruby.as_mut()) {
                r.size_pt = 8.0;
            }
            e.set_ruby_unify(unify, cx);
        });
        ok_button(&mut s);
        let after = all_rubies(&s.document());
        assert_eq!(after.len(), 4);
        for (b, a) in before.iter().zip(after.iter().filter(|a| a.0 != "徳川家康")) {
            assert_eq!((&a.0, &a.1, a.4), (&b.0, &b.1, b.4), "the text and the alignment stay");
            assert_eq!((a.2, a.3), if unify { (800, 900 + 300) } else { (b.2, b.3) }, "{a:?}");
        }
        s.key("cmd-z");
        assert_eq!(all_rubies(&s.document()), before, "one undo");
    }
    crate::shell::settings::set(crate::ruby_panel::UNIFY_KEY, "1");
}

/// T53: ルビの削除 takes the selection's rubies away, the bases staying.
fn remove() {
    let xml = format!("<w:p>{}{}</w:p>", ruby_xml("徳川", "とくがわ", "center", 10, 18, 21), ruby_xml("家康", "いえやす", "center", 10, 18, 21));
    let mut s = open("remove", &xml, "");
    select_and_open(&mut s, 0, 0, None);
    s.update(|e, w, cx| e.remove_ruby_dialog(w, cx));
    let p = body_first(&mut s);
    assert!(rubies(&p).is_empty());
    assert_eq!(p.text(), "徳川家康");
}

fn body_first(s: &mut Scenario) -> FlowParagraph {
    body(&s.document())[0].clone()
}

/// T54: a ruby read and only its alignment changed: saved with the new `w:rubyAlign`.
fn alignment_of_a_read_ruby() {
    let xml = format!("<w:p>{}</w:p>", ruby_xml("漢字", "かんじ", "distributeLetter", 10, 18, 21));
    let mut s = open("align", &xml, "");
    select_and_open(&mut s, 0, 0, None);
    assert_eq!(state(&mut s, |r, _| r.align), RubyAlign::DistributeLetter, "均等割り付け 1");
    s.update(|e, _, cx| e.set_ruby_align(RubyAlign::Left, cx));
    ok_button(&mut s);
    assert_eq!(rubies(&body_first(&mut s))[0].4, RubyAlign::Left);
    s.save_as("issue380-align.docx");
    let xml = std::fs::read(s.dir().join("issue380-align.docx")).ok().and_then(|d| ibis_formats::ibis_ooxml::Package::open(d).ok()).and_then(|p| p.read("word/document.xml").ok()).map(|x| String::from_utf8_lossy(&x).to_string()).unwrap_or_default();
    assert!(xml.contains(r#"<w:rubyAlign w:val="left"/>"#), "{xml}");
}

/// T60, T62, T64: the base made bigger or smaller keeps the ruby's offset (its raise follows Word's raise of a new ruby) and its size.
fn base_size_changes() {
    let xml = format!("<w:p>{}</w:p>", ruby_xml("漢字", "かんじ", "center", 10, 22, 21)); // offset 2 pt over 10.5 pt
    let mut s = open("base-size", &xml, "");
    let id = body_first(&mut s).id;
    for (half_points, raise) in [(40u32, 3800 / 2 + 200), (16, 1400 / 2 + 200), (21, 900 + 200)] {
        let cmd = FlowCommand::SetRunFormat { from: FlowPos::new(id, 0), to: FlowPos::new(id, 1), change: ibis_doc_model::flow_command::RunChange::Size(half_points * 50) };
        s.update(|e, _, cx| e.run_flow(vec![cmd], cx));
        let r = rubies(&body_first(&mut s));
        assert_eq!((r[0].2, r[0].3), (500, raise), "base {half_points} half points");
        let p = body_first(&mut s);
        assert_eq!(ibis_doc_model::ruby_offset(raise, p.runs[0].style.size), 200);
    }
}

/// T70 (Word's dialog, `issue380_word_ruby_dialog_win.ps1`'s `caret` and `two-paragraphs`): with only a caret the dialog is over the word at the caret (D3 A);
/// over two paragraphs it is over the first paragraph's part, and OK leaves the second as it was (D17).
fn as_words() {
    let xml = format!("{}{}", text_p(SENTENCE, "游明朝", 21), text_p("漢字の段落", "游明朝", 21));
    let mut s = open("words", &xml, "");
    let ps = body(&s.document());
    s.update(|e, _, cx| {
        let st = e.doc_state_mut().unwrap();
        st.anchor = Some(FlowPos::new(ps[0].id, 1));
        st.caret = Some(FlowPos::new(ps[0].id, 1));
        cx.notify();
    });
    s.menu("docx.text.ruby");
    assert_eq!(state(&mut s, |r, _| r.pairs.clone()), pairs(&[("徳川家康", "とくがわいえやす")]), "the word at the caret");
    s.update(|e, w, cx| e.close_dialog(w, cx));
    s.update(|e, _, cx| {
        let st = e.doc_state_mut().unwrap();
        st.anchor = Some(FlowPos::new(ps[0].id, 5));
        st.caret = Some(FlowPos::new(ps[1].id, 2));
        cx.notify();
    });
    s.menu("docx.text.ruby");
    assert_eq!(state(&mut s, |r, _| r.pairs.clone()), pairs(&[("豊臣秀吉", "とよとみひでよし"), ("と", ""), ("戦", "たたか"), ("った", "")]));
    ok_button(&mut s);
    let after = body(&s.document());
    assert_eq!(rubies(&after[0]).len(), 2);
    assert!(rubies(&after[1]).is_empty(), "the second paragraph as it was");
}

/// T18, T19: the dialog in Japanese, English and Arabic (right to left) and in the dark appearance, with the current pair's frame, the split mark and a
/// chosen pair; the frame, the mark and the chosen pairs' background are the chrome's colours of the appearance (darker in the dark one), the preview's
/// paper the page's.
fn looks() {
    use crate::shell::i18n::{self, Language};
    for (name, language, dark) in [("ja", Language::Japanese, false), ("en", Language::English, false), ("ar", Language::Arabic, false), ("ja-dark", Language::Japanese, true)] {
        // After the window is opened (a scenario starts in Japanese).
        let mut s = open("looks", &text_p(SENTENCE, "游明朝", 21), "");
        i18n::show(language);
        s.size(1200.0, 800.0);
        let appearance = if dark { gpui_kit::WindowAppearance::Dark } else { gpui_kit::WindowAppearance::Light };
        s.with_app(|app| crate::shell::palette::follow(appearance, None, app));
        select_and_open(&mut s, 0, 0, Some(5));
        for id in ["docx.ruby-panel.unify", "docx.ruby-panel.offset", "docx.ruby-panel.alignment", "docx.ruby-panel.split", "docx.ruby-panel.join"] {
            assert!(!i18n::text(id).is_empty() && i18n::text(id) != id, "{name}: {id}");
        }
        s.update(|e, _, cx| e.choose_ruby_pairs(1, 1, cx));
        let h = hits(&mut s);
        s.right_click((f32::from(h[0].edges[2]) + 2.0, center(h[0].base).1));
        assert_eq!(crate::shell::palette::is_dark(), dark);
        s.screenshot(&format!("issue380-dialog-{name}"));
        s.key("escape");
        s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Light, None, app));
    }
    i18n::show(Language::Japanese);
}

/// T38: the preview's ruby has a caret where the field's is (←, → move both), shown and hidden as the time goes (the editor's blink).
fn preview_caret() {
    let mut s = open("caret", &text_p(SENTENCE, "游明朝", 21), "");
    s.use_test_clock();
    select_and_open(&mut s, 0, 0, Some(4));
    let drawn = |s: &mut Scenario| {
        s.draw_once();
        state(s, |r, _| r.caret_drawn.get())
    };
    assert!(drawn(&mut s).is_some(), "shown when opened");
    s.key("end");
    let end = drawn(&mut s).expect("shown at the end");
    s.key("left");
    let before_last = drawn(&mut s).expect("shown after a key");
    assert!(before_last < end, "{before_last:?} {end:?}");
    s.key("home");
    let start = drawn(&mut s).expect("shown");
    assert!(start < before_last);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..4 {
        s.advance_ms(250);
        seen.insert(drawn(&mut s).is_some());
    }
    assert_eq!(seen.len(), 2, "it blinks: {seen:?}");
}

/// T29: a selection of 200 characters (with this PC's readings, the system's) opens the dialog in a second.
fn long_selection() {
    let long: String = SENTENCE.repeat(16).chars().take(200).collect();
    crate::ruby_reading::give_readings(None);
    crate::shell::settings::set(crate::ruby_panel::UNIFY_KEY, "1");
    let mut s = Scenario::open(&make("long", &text_p(&long, "游明朝", 21), ""));
    let (started, worked) = (crate::clock::Instant::now(), crate::shell::scenario::processor_seconds());
    select_and_open(&mut s, 0, 0, None);
    let took = started.elapsed().as_secs_f32();
    // The work it is, whatever else this PC is doing: the processor time (the time that passed, where there is none).
    let work = worked.zip(crate::shell::scenario::processor_seconds()).map_or(took, |(a, b)| b - a);
    let pairs = state(&mut s, |r, _| r.pairs.len());
    eprintln!("issue380 T29: 200 characters, {pairs} pairs, {took:.2} s, {work:.2} s of processor time");
    assert!(work < 1.0, "{work:.2} s of work ({took:.2} s passed)");
    crate::ruby_reading::give_readings(Some(readings));
}

/// A ruby in 游明朝 as Word's dialog writes one (in a run with its base's formatting), for the comparison with Word's PDF.
fn mincho_ruby(base: &str, ruby: &str, align: &str, hps: u32, raise: u32, base_hps: u32) -> String {
    let fonts = r#"<w:rFonts w:ascii="游明朝" w:eastAsia="游明朝" w:hAnsi="游明朝"/>"#;
    format!(
        r#"<w:r><w:rPr>{fonts}<w:sz w:val="{base_hps}"/></w:rPr><w:ruby><w:rubyPr><w:rubyAlign w:val="{align}"/><w:hps w:val="{hps}"/><w:hpsRaise w:val="{raise}"/><w:hpsBaseText w:val="{base_hps}"/><w:lid w:val="ja-JP"/></w:rubyPr><w:rt><w:r><w:rPr>{fonts}<w:sz w:val="{hps}"/></w:rPr><w:t>{ruby}</w:t></w:r></w:rt><w:rubyBase><w:r><w:rPr>{fonts}<w:sz w:val="{base_hps}"/></w:rPr><w:t>{base}</w:t></w:r></w:rubyBase></w:ruby></w:r>"#
    )
}

/// T33, T58, T63, T66: a document of rubies saved by ibisOffice for Word's PDF (`scripts/corpus/issue380_word_pdf_win.ps1`), and where ibisOffice draws each
/// ruby's characters from its base's first character (`rubies.tsv`, points); `scripts/corpus/issue380_compare_pdf.py` compares them with Word's. One
/// paragraph a case, each with a ruby shorter than its base (かん over 漢字) and one longer (かんじかんじ):
/// - T33, T58: the five alignments × offset 0 and 3 pt × ruby size 5 and 8 pt over 10.5 pt;
/// - T66: offsets 0, 1, 2, 5 and 10 pt over 10.5 and 20 pt (size 5 pt, centred);
/// - T63: offset 2 pt over 10.5 pt, its base then made 20 pt by the editor (R20).
/// The first ruby character of each of T33's and T58's is where Word's PDF puts it (`word_ruby_x`), on the page and in the dialog's preview.
fn for_words_pdf() {
    let gap = r#"<w:r><w:rPr><w:rFonts w:ascii="游明朝" w:eastAsia="游明朝" w:hAnsi="游明朝"/><w:sz w:val="21"/></w:rPr><w:t>　　　　</w:t></w:r>"#;
    let default_raise = |base_hps: u32| 2 * (base_hps / 2 - 1);
    let mut cases = Vec::new();
    for align in ["center", "distributeLetter", "distributeSpace", "left", "right"] {
        for offset in [0u32, 3] {
            for hps in [10u32, 16] {
                cases.push((format!("align {align} offset {offset} size {}", hps / 2), align, hps, default_raise(21) + 2 * offset, 21u32));
            }
        }
    }
    for base_hps in [21u32, 40] {
        for offset in [0u32, 1, 2, 5, 10] {
            cases.push((format!("offset {offset} base {}", base_hps as f32 / 2.0), "center", 10, default_raise(base_hps) + 2 * offset, base_hps));
        }
    }
    cases.push(("R20 offset 2 base 10.5 made 20".to_string(), "center", 10, default_raise(21) + 4, 21));
    let body: String = cases
        .iter()
        .map(|(_, align, hps, raise, base_hps)| format!("<w:p>{}{gap}{}</w:p>", mincho_ruby("漢字", "かん", align, *hps, *raise, *base_hps), mincho_ruby("漢字", "かんじかんじ", align, *hps, *raise, *base_hps)))
        .collect();
    let mut s = open("for-word", &body, "");
    // T63: the last paragraph's bases made 20 pt by the editor.
    let last = body_first_n(&mut s, cases.len() - 1);
    let cmd = FlowCommand::SetRunFormat { from: FlowPos::new(last.id, 0), to: FlowPos::new(last.id, last.len()), change: ibis_doc_model::flow_command::RunChange::Size(2000) };
    s.update(|e, _, cx| e.run_flow(vec![cmd], cx));
    let saved = s.save_as("issue380-word.docx");
    // T58: each ruby in a run whose size is its base's (`w:hpsBaseText`), as Word writes it: Word reads the base's size again from that run when it saves.
    {
        let bytes = std::fs::read(&saved).unwrap();
        let archive = ibis_formats::ibis_ooxml::zip::Archive::new(bytes.into()).unwrap();
        let entry = archive.entries().iter().find(|e| e.name == "word/document.xml").unwrap().clone();
        let xml = String::from_utf8(archive.read(&entry).unwrap()).unwrap();
        let attr = |part: &str, name: &str| part.split(&format!("<w:{name} w:val=\"")).nth(1).map(|v| v.split('"').next().unwrap().to_string());
        let pieces: Vec<&str> = xml.split("<w:ruby>").collect();
        assert_eq!(pieces.len() - 1, cases.len() * 2);
        for k in 1..pieces.len() {
            // The run the ruby is in: from its last `<w:r>` to the ruby.
            let before = pieces[k - 1];
            let run = &before[before.rfind("<w:r>").or_else(|| before.rfind("<w:r ")).unwrap()..];
            assert!(!run.contains("</w:r>") && (run.ends_with("</w:rPr>") || run.ends_with('>')), "a ruby in a run: {run}");
            let base = attr(pieces[k].split("</w:rubyPr>").next().unwrap(), "hpsBaseText").unwrap();
            assert_eq!(attr(run, "sz").unwrap_or_else(|| "21".to_string()), base, "the run's size is the base's: {run}");
        }
    }
    // Where each ruby's characters are drawn, from its base's first character.
    let rows = s.with(|e, _| {
        let doc = e.flow().unwrap().clone();
        let mut rows = Vec::new();
        // Each ruby is drawn just before its base.
        let mut ruby: Option<(f32, f32, String, Vec<f32>, f32)> = None;
        let mut n = 0;
        for page in crate::flow_layout::pages(&doc, &e.resources).pages.iter() {
            for item in &page.items {
                let crate::flow_layout::Item::Text { x, y, text, offsets, size, .. } = item else { continue };
                if text.as_ref() == "かん" || text.as_ref() == "かんじかんじ" {
                    ruby = Some((*x, *y, text.to_string(), offsets.iter().take(text.chars().count()).map(|dx| x + dx).collect(), *size));
                } else if text.as_ref() == "漢字"
                    && let Some((_, ry, rtext, rxs, rsize)) = ruby.take()
                {
                    let bx = x + offsets[0];
                    let xs: Vec<String> = rxs.iter().map(|rx| format!("{:.3}", rx - bx)).collect();
                    rows.push(format!("{}\t{}\t{}\t{:.3}\t{:.3}\t{}", n / 2, rtext, size, rsize, y - ry, xs.join(",")));
                    n += 1;
                }
            }
        }
        rows
    });
    assert_eq!(rows.len(), cases.len() * 2, "every ruby drawn: {rows:?}");
    let names: Vec<String> = cases.iter().map(|c| c.0.clone()).collect();
    let tsv = format!("case\tname\truby\tbase_pt\truby_pt\traised\txs\n{}\n", rows.iter().map(|r| { let i: usize = r.split('\t').next().unwrap().parse().unwrap(); format!("{i}\t{}\t{}", names[i], r.split_once('\t').unwrap().1) }).collect::<Vec<_>>().join("\n"));
    std::fs::write(saved.with_file_name("rubies.tsv"), tsv).unwrap();
    // T58, T33: the first ruby character's x from the base's first (on the page, and in the dialog's preview), as Word's PDF puts it.
    for (k, row) in rows.iter().enumerate().take(40) {
        let (align, hps) = (cases[k / 2].1, cases[k / 2].2);
        let word = word_ruby_x(align, hps, k % 2 == 1);
        let f: Vec<&str> = row.split('\t').collect();
        let ours: f32 = f[5].split(',').next().unwrap().parse().unwrap();
        assert!((ours - word).abs() <= 0.25, "page, {} {}: {ours} against Word's {word}", cases[k / 2].0, f[1]);
    }
    for (k, case) in cases.iter().enumerate().take(20) {
        let p = body_first_n(&mut s, k);
        for (j, run) in p.runs.iter().filter(|r| matches!(r.kind, FlowRunKind::Ruby { .. })).enumerate() {
            let (items, _) = s.with(|e, _| crate::flow_layout::ruby_preview_items(&e.resources, &run.style, &run.kind, 20.0, gpui_kit::hsla(0.0, 0.0, 0.1, 1.0)));
            let x = |i: &crate::flow_layout::Item| if let crate::flow_layout::Item::Text { x, offsets, .. } = i { x + offsets[0] } else { 0.0 };
            let ours = x(&items[1]) - x(&items[0]);
            let word = word_ruby_x(case.1, case.2, j == 1);
            assert!((ours - word).abs() <= 0.25, "preview, {} ruby {j}: {ours} against Word's {word}", case.0);
        }
    }
    // T63: the raise over the 20 pt base keeps the offset of 2 pt.
    let p = body_first_n(&mut s, cases.len() - 1);
    assert!(rubies(&p).iter().all(|r| r.3 == ibis_doc_model::ruby_raise_for_offset(200, 2000)), "{:?}", rubies(&p));
}

/// Where Word puts the first character of a ruby from its base's first character (points): かん (short) or かんじかんじ (long) over 漢字 in 游明朝 10.5 pt,
/// the ruby `hps` half points, by the alignment (T58: Word 16.0.20625's PDF of the document `for_words_pdf` saves, by `scripts/corpus/office_truth_win.ps1`;
/// its x less 0.04 to 0.06 pt, the rounding of Word's PDF, taken off). Under a longer ruby the base is set as the ruby is over a longer base.
fn word_ruby_x(align: &str, hps: u32, long: bool) -> f32 {
    match (align, hps, long) {
        ("center", 10, false) => 5.5,
        ("center", 16, false) => 2.5,
        ("center", 10, true) => -4.5,
        ("center", 16, true) => -13.5,
        ("distributeSpace", 10, false) => 2.75,
        ("distributeSpace", 16, false) => 1.25,
        ("distributeSpace", 10, true) => -2.25,
        ("distributeSpace", 16, true) => -6.75,
        ("right", 10, false) => 11.0,
        ("right", 16, false) => 5.0,
        ("right", 10, true) => -9.0,
        ("right", 16, true) => -27.0,
        // distributeLetter and left: at the base's left.
        _ => 0.0,
    }
}

fn body_first_n(s: &mut Scenario, n: usize) -> FlowParagraph {
    body(&s.document())[n].clone()
}
