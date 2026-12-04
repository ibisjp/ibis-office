// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Issue #158 (the part that needs no typeface of its own): an ideographic variation sequence (a kanji and a selector U+E0100..E01EF) and a character of
//! Plane 16 (U+100000, the private use area of the administrative affairs standard characters) read, move the caret, delete, save and read back whether or
//! not the PC has a typeface for them. `test/editing/docx-ivs-plane16.docx` (made by `scripts/corpus/gen_docx_ivs_158.py`) has the paragraphs
//! U+845B U+E0100 U+57CE, U+845B U+57CE, A U+100000 B and U+2460 U+FE00 C.
use super::scenarios::DocSteps as _;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowPos};
use crate::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::ivs_file_reads_and_saves_back_unchanged", reads_and_saves_back),
        ("docx::k0121_f01_an_odt_of_clusters_is_written_and_read_as_it_is", odt_round_trip),
        ("docx::k0121_f02_copy_takes_the_pair_and_a_pasted_selector_joins_the_base", copy_and_paste),
        ("docx::ivs_caret_moves_over_the_pair_as_one_character", caret_moves_over_the_pair),
        ("docx::ivs_backspace_and_delete_take_the_pair_together", backspace_and_delete),
        ("docx::k0121_backspace_leaves_a_flags_first_indicator_and_a_bases_letter", backspace_like_word),
        ("docx::ivs_selector_added_after_the_base_character_joins_it", selector_added_later),
        ("docx::ivs_plane16_character_is_one_character_for_caret_and_delete", plane16_character),
        ("docx::k0121_f04_a_comment_field_takes_the_pair_as_one_character", comment_field),
    ]
}

const FILE: &str = "test/editing/docx-ivs-plane16.docx";
const KATSU: &str = "\u{845b}";
const IVS: &str = "\u{845b}\u{e0100}";
const JO: &str = "\u{57ce}";

fn texts(s: &mut Scenario) -> Vec<String> {
    let doc = s.document();
    doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect()
}

fn ids(s: &mut Scenario) -> Vec<u32> {
    let doc = s.document();
    doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).collect()
}

fn caret_at(s: &mut Scenario, pos: FlowPos) {
    s.update(|e, _, cx| e.set_caret(pos, false, cx));
}

fn caret(s: &mut Scenario) -> FlowPos {
    s.with(|e, _| e.doc_state().and_then(|d| d.caret)).expect("a caret")
}

fn reads_and_saves_back() {
    let mut s = Scenario::open(FILE);
    let want = vec![format!("{IVS}{JO}"), format!("{KATSU}{JO}"), "A\u{100000}B".to_string(), "\u{2460}\u{fe00}C".to_string()];
    assert_eq!(texts(&mut s), want);
    s.save_as("ivs-plane16.docx");
    s.reload_saved();
    assert_eq!(texts(&mut s), want, "the saved file has the selectors and the Plane 16 character as they were");
}

/// Right from before the pair goes after both; Left from after goes back before both (Word moves over an IVS as one character).
fn caret_moves_over_the_pair() {
    let mut s = Scenario::open(FILE);
    let id = ids(&mut s);
    caret_at(&mut s, FlowPos::new(id[0], 0));
    s.key("right");
    assert_eq!(caret(&mut s), FlowPos::new(id[0], 2), "past the kanji and its selector");
    s.key("right");
    assert_eq!(caret(&mut s), FlowPos::new(id[0], 3));
    s.key("left");
    s.key("left");
    assert_eq!(caret(&mut s), FlowPos::new(id[0], 0), "back before the kanji, not between it and the selector");
    // The standardized selector U+FE00 goes with its base the same way.
    caret_at(&mut s, FlowPos::new(id[3], 0));
    s.key("right");
    assert_eq!(caret(&mut s), FlowPos::new(id[3], 2));
}

fn backspace_and_delete() {
    let mut s = Scenario::open(FILE);
    let id = ids(&mut s);
    caret_at(&mut s, FlowPos::new(id[0], 2));
    s.key("backspace");
    assert_eq!(texts(&mut s)[0], JO, "Backspace after the pair takes the kanji and its selector");
    assert_eq!(caret(&mut s), FlowPos::new(id[0], 0));
    drop(s);
    let mut s = Scenario::open(FILE);
    caret_at(&mut s, FlowPos::new(id[0], 0));
    s.key("delete");
    assert_eq!(texts(&mut s)[0], JO, "Delete before the pair takes both");
    // A kanji alone is still one character.
    caret_at(&mut s, FlowPos::new(id[1], 1));
    s.key("backspace");
    assert_eq!(texts(&mut s)[1], JO);
}

/// K0121 B06 (Word 365, `scripts/corpus/word_cluster_truth_win.ps1`): Backspace takes one regional indicator off a flag and only the mark off a base with a combining mark; Delete takes both whole.
fn backspace_like_word() {
    let mut s = Scenario::open(FILE);
    let id = ids(&mut s);
    let before = texts(&mut s)[2].clone();
    caret_at(&mut s, FlowPos::new(id[2], 0));
    s.type_text("e\u{301}\u{1F1EF}\u{1F1F5}");
    s.key("backspace");
    assert_eq!(texts(&mut s)[2], format!("e\u{301}\u{1F1EF}{before}"), "Backspace after a flag takes the second indicator only");
    s.key("backspace");
    assert_eq!(texts(&mut s)[2], format!("e\u{301}{before}"), "the lone indicator goes");
    s.key("backspace");
    assert_eq!(texts(&mut s)[2], format!("e{before}"), "Backspace after a base with a mark takes the mark only");
    s.key("backspace");
    assert_eq!(texts(&mut s)[2], before);
    s.type_text("e\u{301}");
    caret_at(&mut s, FlowPos::new(id[2], 0));
    s.key("delete");
    assert_eq!(texts(&mut s)[2], before, "Delete takes the base with its mark");
}

/// A selector put after a kanji that was there alone: the pair is one character for the caret from then on.
fn selector_added_later() {
    let mut s = Scenario::open(FILE);
    let id = ids(&mut s);
    caret_at(&mut s, FlowPos::new(id[1], 1));
    s.type_text("\u{e0100}");
    assert_eq!(texts(&mut s)[1], format!("{IVS}{JO}"));
    caret_at(&mut s, FlowPos::new(id[1], 0));
    s.key("right");
    assert_eq!(caret(&mut s), FlowPos::new(id[1], 2));
    s.save_as("ivs-added.docx");
    s.reload_saved();
    assert_eq!(texts(&mut s)[1], format!("{IVS}{JO}"));
}

/// U+100000 is one character (one position, one Backspace) with or without a typeface for it.
fn plane16_character() {
    let mut s = Scenario::open(FILE);
    let id = ids(&mut s);
    caret_at(&mut s, FlowPos::new(id[2], 1));
    s.key("right");
    assert_eq!(caret(&mut s), FlowPos::new(id[2], 2));
    s.key("backspace");
    assert_eq!(texts(&mut s)[2], "AB");
}

/// K0121 F01: the text of the IVS file exported as an ODT and read again has the same code points; the base and its selector are not parted into other paragraphs or lost.
fn odt_round_trip() {
    let mut s = Scenario::open(FILE);
    let want = texts(&mut s);
    let dir = crate::shell::scenario::repo_root().join("target/k0121");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("clusters.odt");
    s.update(|e, _, cx| e.export_docx_to_file(ibis_formats::docx_convert::DocxConvertFormat::Odt, &path, cx)).expect("export as ODT");
    let opened = crate::read_file(&path).expect("the ODT opens");
    let flow = opened.presentation.flow.expect("a text document");
    let got: Vec<String> = flow.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect();
    assert_eq!(got, want, "the ODT has the paragraphs' code points as they were");
}

/// K0121 F02: one Shift+Right selects the kanji with its selector, and Ctrl+C puts both on the clipboard; pasted at the end of another paragraph they arrive whole. A pasted text that
/// is a selector alone, after a kanji, makes the pair with it: the caret then steps over both at once.
fn copy_and_paste() {
    let mut s = Scenario::open(FILE);
    let id = ids(&mut s);
    caret_at(&mut s, FlowPos::new(id[0], 0));
    s.key("shift-right");
    s.key("cmd-c");
    let clip = s.update(|_, _, cx| cx.read_from_clipboard().unwrap());
    assert_eq!(clip.text().as_deref(), Some(IVS), "the clipboard has the kanji and its selector, no more and no less");
    let end = texts(&mut s)[2].chars().count();
    caret_at(&mut s, FlowPos::new(id[2], end));
    s.key("cmd-v");
    assert_eq!(texts(&mut s)[2], format!("A\u{100000}B{IVS}"));
    // A selector alone, pasted after the kanji of the second paragraph.
    s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("\u{e0100}".to_string())));
    caret_at(&mut s, FlowPos::new(id[1], 1));
    s.key("cmd-v");
    assert_eq!(texts(&mut s)[1], format!("{IVS}{JO}"));
    caret_at(&mut s, FlowPos::new(id[1], 0));
    s.key("right");
    assert_eq!(caret(&mut s), FlowPos::new(id[1], 2), "the pasted selector is one character with the kanji before it");
}

/// K0121 F04: the comment's input field (the shell's shared text area) moves over, inserts next to and deletes an IVS as one character.
fn comment_field() {
    let mut s = Scenario::open(FILE);
    let id = match &s.document().body[0] { Block::Paragraph(p) => p.id, _ => panic!("paragraph") };
    s.click_text(FlowPos::new(id, 0));
    s.key("shift-right");
    s.menu("insert.comment");
    s.type_text("A\u{845b}\u{e0100}B");
    let value = |s: &mut Scenario| -> String {
        s.with(|e, cx| e.doc_state().and_then(|st| st.comments.as_ref()).map(|c| c.input.read(cx).value().to_string()).unwrap_or_default())
    };
    assert_eq!(value(&mut s), "A\u{845b}\u{e0100}B");
    s.key("left");
    s.key("left");
    s.type_text("X");
    assert_eq!(value(&mut s), "AX\u{845b}\u{e0100}B", "two steps back: over B and the pair");
    s.key("right");
    s.key("backspace");
    assert_eq!(value(&mut s), "AXB", "backspace takes the pair together");
}
