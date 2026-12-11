// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue 295: the document screen's 文字カウント gives Word's numbers (design: `tasks/doc/test-design/issue-295.md`; the numbers
//! C1... are that document's). The documents are `test/editing/wc295/*.docx` (made by `scripts/test-data/make-wc295-docs.py`); Word's numbers
//! for them are `test/editing/wc295/word-counts.tsv` (Word on Windows, `Range.ComputeStatistics`, request
//! `tasks/doc/requests/2026-11-25-295-word-count.md`). Until that file has a row for a case its test fails by saying so: a Windows
//! measurement is part of the requirement, and nothing here is "done" before it.
use super::Scenario;
use ibis_office_docx::ext::*;

/// C1 to C11 pass (the lines: a page break and a section break take a line each, `help_panels::line_count_adjust`).
pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue295_c1_the_issues_own_document_gives_words_numbers", c1_issue_document),
        ("shell::issue295_c2_every_case_gives_words_numbers", c2_every_case),
        ("shell::issue295_c3_without_notes_gives_words_numbers", c3_without_notes),
        ("shell::issue295_c4_the_selection_counts_eight_numbers_like_word_for_mac", c4_selection),
        ("shell::issue295_c5_symbols_dashes_and_spaces_count_like_word", c5_symbols),
        ("shell::issue295_c6_cjk_full_width_and_mixed_text_count_like_word", c6_cjk),
        ("shell::issue295_c7_list_numbers_and_bullets_count_like_word", c7_lists),
        ("shell::issue295_c8_the_selection_counts_part_words_like_word", c8_selection),
        ("docx::issue295_c9_numwords_field_matches_word", c9_numwords),
        ("shell::issue295_c10_the_securities_statement_has_66554_words", c10_securities),
        ("shell::issue295_c11_panel_selection_and_numwords_agree", c11_agree),
    ]
}

/// Nothing is left out.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// The eight numbers of Word's 文字カウント, in the dialog's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Counts {
    pages: i64,
    words: i64,
    chars_no_spaces: i64,
    chars_with_spaces: i64,
    paragraphs: i64,
    lines: i64,
    half_width_words: i64,
    full_width_chars: i64,
}

const NAMES: [&str; 8] = ["ページ数", "単語数", "文字数(スペースを含めない)", "文字数(スペースを含める)", "段落数", "行数", "半角英数の単語数", "全角文字+半角カタカナの数"];

impl Counts {
    fn array(self) -> [i64; 8] {
        [self.pages, self.words, self.chars_no_spaces, self.chars_with_spaces, self.paragraphs, self.lines, self.half_width_words, self.full_width_chars]
    }
}

fn ours(path: &str) -> Counts {
    ours_with(path, true)
}

fn ours_with(path: &str, include_notes: bool) -> Counts {
    let mut s = Scenario::open(path);
    s.size(1200., 900.);
    let st = s.with(|e, _| e.document_statistics_with(include_notes));
    Counts {
        pages: st.pages as i64,
        words: st.words as i64,
        chars_no_spaces: st.characters_no_spaces as i64,
        chars_with_spaces: st.characters_with_spaces,
        paragraphs: st.paragraphs as i64,
        lines: st.lines as i64,
        half_width_words: st.half_width_words as i64,
        full_width_chars: st.full_width_chars as i64,
    }
}

fn differences(label: &str, word: Counts, ours: Counts) -> Option<String> {
    let (w, o) = (word.array(), ours.array());
    let d: Vec<String> = (0..8).filter(|i| w[*i] != o[*i]).map(|i| format!("{} Word {} ours {}", NAMES[i], w[i], o[i])).collect();
    (!d.is_empty()).then(|| format!("{label}: {}", d.join(", ")))
}

/// C1: the document of the issue's screenshot (Word, 文字カウント with the box checked: 2, 3, 12, 14, 2, 6, 3, 0).
fn c1_issue_document() {
    let word = Counts { pages: 2, words: 3, chars_no_spaces: 12, chars_with_spaces: 14, paragraphs: 2, lines: 6, half_width_words: 3, full_width_chars: 0 };
    let got = ours("test/editing/wc295/c06-d0-issue.docx");
    if let Some(d) = differences("c06-d0-issue", word, got) {
        panic!("{d}");
    }
}

/// Word's rows: `id`, `include_notes` (1: the box checked), then the eight numbers.
fn word_rows() -> Vec<(String, Counts)> {
    word_rows_with("1")
}

fn word_rows_with(include_notes: &str) -> Vec<(String, Counts)> {
    let path = ibis_doc_model::test_fixture::require("editing/wc295/word-counts.tsv");
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("id\t") && !l.is_empty())
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 10 && f[1] == include_notes).then(|| {
                let n: Vec<i64> = f[2..10].iter().map(|x| x.parse().unwrap()).collect();
                (f[0].to_string(), Counts { pages: n[0], words: n[1], chars_no_spaces: n[2], chars_with_spaces: n[3], paragraphs: n[4], lines: n[5], half_width_words: n[6], full_width_chars: n[7] })
            })
        })
        .collect()
}

/// C2: every document of `cases.tsv`, the eight numbers against Word's (the box checked). All differences are reported.
fn c2_every_case() {
    let cases = std::fs::read_to_string(ibis_doc_model::test_fixture::require("editing/wc295/cases.tsv")).unwrap();
    let ids: Vec<&str> = cases.lines().skip(1).filter_map(|l| l.split('\t').next()).collect();
    let word = word_rows();
    let missing: Vec<&&str> = ids.iter().filter(|i| !word.iter().any(|(w, _)| w == **i)).collect();
    assert!(missing.is_empty(), "no Word measurement yet for {} of {} cases (test/editing/wc295/word-counts.tsv, request 2026-11-25-295-word-count.md): {missing:?}", missing.len(), ids.len());
    let diffs: Vec<String> = word.iter().filter_map(|(id, w)| differences(id, *w, ours(&format!("test/editing/wc295/{id}.docx")))).collect();
    assert!(diffs.is_empty(), "{} of {} cases differ from Word:\n{}", diffs.len(), word.len(), diffs.join("\n"));
}

/// C3: the box 「テキスト ボックス、脚注、文末脚注を含める」 not checked: the documents with a footnote or a text box (c21, c22, c23, c31) against Word's numbers.
fn c3_without_notes() {
    let word = word_rows_with("0");
    let diffs: Vec<String> = ["c21-footnote", "c22-textbox", "c23-textbox-break", "c31-d0-footnote"]
        .iter()
        .filter_map(|id| {
            let w = word.iter().find(|(i, _)| i == id).unwrap_or_else(|| panic!("no Word measurement for {id} with the box not checked")).1;
            differences(id, w, ours_with(&format!("test/editing/wc295/{id}.docx"), false))
        })
        .collect();
    assert!(diffs.is_empty(), "{} cases differ from Word:\n{}", diffs.len(), diffs.join("\n"));
}

/// A document whose one paragraph is `text`, typed as the keyboard and the input method put it in (a tab with the Tab key, a line break with Shift+Enter).
fn typed(text: &str) -> Scenario {
    // The empty document of the cases (one empty paragraph), the caret in it.
    let mut s = Scenario::open("test/editing/wc295/c00-empty.docx");
    s.size(1200., 900.);
    s.update(|e, w, cx| {
        e.focus_handle.focus(w, cx);
        let first = e.flow().and_then(|d| d.body.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.id) } else { None })).expect("a paragraph");
        e.set_caret(ibis_doc_model::FlowPos::new(first, 0), false, cx);
    });
    let mut part = String::new();
    for c in text.chars() {
        if matches!(c, '\t' | '\u{b}') {
            if !part.is_empty() {
                s.ime_commit(&std::mem::take(&mut part));
            }
            s.key(if c == '\t' { "tab" } else { "shift-enter" });
        } else {
            part.push(c);
        }
    }
    if !part.is_empty() {
        s.ime_commit(&part);
    }
    s.settle();
    let got = s.with(|e, _| e.flow().map(|d| d.body.iter().filter_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect::<Vec<_>>()));
    assert_eq!(got, Some(vec![text.to_string()]), "the document holds the text as typed");
    s
}

/// `U+0061 U+0020 U+0062` as the text.
fn code_points(field: &str) -> String {
    field.split_whitespace().map(|u| char::from_u32(u32::from_str_radix(u.trim_start_matches("U+"), 16).unwrap()).unwrap()).collect()
}

fn measured(name: &str) -> Vec<Vec<String>> {
    std::fs::read_to_string(ibis_doc_model::test_fixture::require(&format!("editing/wc295/{name}")))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| l.split('\t').map(str::to_string).collect())
        .collect()
}

/// C5: Word's words of `a X b` and `aXb` for the dashes, the bullet, the symbols and the special spaces (`test/editing/wc295/word-symbols.tsv`, 68 texts).
fn c5_symbols() {
    let rows = measured("word-symbols.tsv");
    assert!(rows.len() >= 68, "{} rows", rows.len());
    let diffs: Vec<String> = rows
        .iter()
        .filter_map(|r| {
            let (word, text) = (r[0].parse::<usize>().unwrap(), code_points(&r[1]));
            let ours = typed(&text).with(|e, _| e.document_statistics_with(true).words);
            (ours != word).then(|| format!("{:?} ({}): Word {word}, ours {ours}", text, r[1]))
        })
        .collect();
    assert!(diffs.is_empty(), "{} of {} texts differ from Word:\n{}", diffs.len(), rows.len(), diffs.join("\n"));
}

/// C6: Word's words, characters, characters with spaces and East Asian characters (全角文字＋半角カタカナ) of CJK, full-width and mixed texts
/// (`test/editing/wc295/word-cjk.tsv`, 29 texts).
fn c6_cjk() {
    let rows: Vec<Vec<String>> = measured("word-cjk.tsv").into_iter().filter(|r| r[0].starts_with("words=")).collect();
    assert!(rows.len() >= 29, "{} rows", rows.len());
    let num = |f: &str| f.split('=').nth(1).unwrap().parse::<usize>().unwrap();
    let diffs: Vec<String> = rows
        .iter()
        .filter_map(|r| {
            let word = (num(&r[0]), num(&r[1]), num(&r[2]), num(&r[3]));
            let text = code_points(&r[4]);
            let st = typed(&text).with(|e, _| e.document_statistics_with(true));
            let ours = (st.words, st.characters_no_spaces, st.characters_with_spaces as usize, st.full_width_chars);
            (ours != word).then(|| format!("{text:?}: Word (words, characters, with spaces, East Asian) {word:?}, ours {ours:?}"))
        })
        .collect();
    assert!(diffs.is_empty(), "{} of {} texts differ from Word:\n{}", diffs.len(), rows.len(), diffs.join("\n"));
}

/// The words of the selection of the characters `from..to` of the one paragraph.
fn selection_words(s: &mut Scenario, from: usize, to: usize) -> usize {
    s.update(|e, _, cx| {
        let first = e.flow().and_then(|d| d.body.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.id) } else { None })).expect("a paragraph");
        e.set_caret(ibis_doc_model::FlowPos::new(first, 0), false, cx);
    });
    for _ in 0..from {
        s.key("right");
    }
    for _ in from..to {
        s.key("shift-right");
    }
    s.with(|e, _| {
        assert!(e.has_selection());
        let st = e.document_statistics();
        assert!(st.is_selection);
        st.words
    })
}

/// C8: a selection counts each word it touches, the part of a word too (Word's `Range(s, e).ComputeStatistics(wdStatisticWords)`, 9.2 (F)).
fn c8_selection() {
    let mut diffs = Vec::new();
    for (text, cases) in [
        ("alpha beta gamma delta", vec![(6, 16, 2), (8, 13, 2), (5, 17, 2)]),
        ("日本語テスト", vec![(1, 3, 2), (2, 4, 2), (0, 6, 6)]),
        ("abc日本語", vec![(1, 4, 2), (2, 3, 1), (3, 5, 2)]),
    ] {
        let mut s = typed(text);
        for (from, to, word) in cases {
            let ours = selection_words(&mut s, from, to);
            if ours != word {
                diffs.push(format!("{text:?} {from}..{to}: Word {word}, ours {ours}"));
            }
        }
    }
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}

/// What a `NUMWORDS` field put in the document shows.
fn numwords(s: &mut Scenario) -> String {
    s.with(|e, _| e.flow().and_then(|d| d.bare_info_text("NUMWORDS")).expect("NUMWORDS has a result"))
}

/// C9: `NUMWORDS` after "one two three" shows 3 (Word 365, 9.2 (G)); at the start of the securities statement 66554.
fn c9_numwords() {
    assert_eq!(numwords(&mut typed("one two three")), "3");
    assert_eq!(numwords(&mut Scenario::open("test/benchmark/securities-registration-statement.docx")), "66554");
}

/// C10: the securities statement's words in the panel, with the box checked and not (Word: 66,554 both ways, 9.2 (H)).
fn c10_securities() {
    let mut s = Scenario::open("test/benchmark/securities-registration-statement.docx");
    s.size(1200., 900.);
    let (with, without) = s.with(|e, _| (e.document_statistics_with(true).words, e.document_statistics_with(false).words));
    assert_eq!((with, without), (66_554, 66_554), "Word: 66554 with the box checked and not");
}

/// C11: the panel, the selection of the whole text and `NUMWORDS` give one number for the same text (two each of the dashes, the special spaces,
/// U+2027, CJK and mixed text).
fn c11_agree() {
    let mut diffs = Vec::new();
    for text in ["a — b", "1–2", "a\u{2002}b", "a\u{a0}b", "a‧b", "a‧日本語", "日本語、日本語。", "한국어 한국어", "abc\u{3000}日本語", "テスト test"] {
        let mut s = typed(text);
        let panel = s.with(|e, _| e.document_statistics_with(true).words);
        let field: usize = numwords(&mut s).parse().unwrap();
        let selection = selection_words(&mut s, 0, text.chars().count());
        if !(panel == field && field == selection) {
            diffs.push(format!("{text:?}: panel {panel}, NUMWORDS {field}, selection {selection}"));
        }
    }
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}

/// C7: Word counts a list item's number or bullet and the tab after it (9.2 (E), and Word 365 on `test/editing/wc295/c7-*.docx`, made by
/// `scripts/test-data/make-wc295-lists.py`): "apple pie" and "banana split" are 4 words, 19 and 21 characters; with the bullet (Symbol U+F0B7) 6, 21
/// and 25; with "1." and "2." 6, 23 and 27. The panel and `NUMWORDS` both.
fn c7_lists() {
    let mut diffs = Vec::new();
    for (name, words, no_spaces, with_spaces) in [("plain", 4, 19, 21), ("bullet", 6, 21, 25), ("number", 6, 23, 27)] {
        let mut s = Scenario::open(&format!("test/editing/wc295/c7-{name}.docx"));
        s.size(1200., 900.);
        let st = s.with(|e, _| e.document_statistics_with(true));
        let got = (st.words as i64, st.characters_no_spaces as i64, st.characters_with_spaces);
        if got != (words, no_spaces, with_spaces) {
            diffs.push(format!("{name}: Word {:?}, ours {got:?}", (words, no_spaces, with_spaces)));
        }
        let field = numwords(&mut s);
        if field != words.to_string() {
            diffs.push(format!("{name}: NUMWORDS {field}, Word {words}"));
        }
    }
    assert!(diffs.is_empty(), "{}", diffs.join("\n"));
}

/// C4 (R6): the eight numbers of the selection, against the 文字カウント dialog of Word for Mac (`test/editing/wc295/word-mac-selection.tsv`: each row a document and a range of Word's
/// character positions, the end `end` for the whole text up to the last paragraph mark; read from the dialog's accessibility tree). A position counts one for a character, a line break
/// and a paragraph mark alike, as the arrow key moves.
fn c4_selection() {
    let rows = measured("word-mac-selection.tsv");
    assert!(rows.len() >= 17, "{} rows", rows.len());
    let mut diffs = Vec::new();
    for r in rows.iter().filter(|r| r[0] != "doc") {
        let n: Vec<i64> = r[3..11].iter().map(|x| x.parse().unwrap()).collect();
        let word = Counts { pages: n[0], words: n[1], chars_no_spaces: n[2], chars_with_spaces: n[3], paragraphs: n[4], lines: n[5], half_width_words: n[6], full_width_chars: n[7] };
        let mut s = Scenario::open(&format!("test/editing/wc295/{}.docx", r[0]));
        s.size(1200., 900.);
        s.update(|e, _, cx| {
            let first = e.flow().and_then(|d| d.body.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.id) } else { None })).expect("a paragraph");
            e.set_caret(ibis_doc_model::FlowPos::new(first, 0), false, cx);
        });
        if r[2] == "end" {
            s.key("cmd-a");
        } else {
            let (from, to): (usize, usize) = (r[1].parse().unwrap(), r[2].parse().unwrap());
            for _ in 0..from {
                s.key("right");
            }
            for _ in from..to {
                s.key("shift-right");
            }
        }
        let st = s.with(|e, _| {
            assert!(e.has_selection(), "{} {}..{}: a selection", r[0], r[1], r[2]);
            e.document_statistics_with(true)
        });
        assert!(st.is_selection, "{} {}..{}: the numbers are the selection's", r[0], r[1], r[2]);
        let got = Counts {
            pages: st.pages as i64,
            words: st.words as i64,
            chars_no_spaces: st.characters_no_spaces as i64,
            chars_with_spaces: st.characters_with_spaces,
            paragraphs: st.paragraphs as i64,
            lines: st.lines as i64,
            half_width_words: st.half_width_words as i64,
            full_width_chars: st.full_width_chars as i64,
        };
        if let Some(d) = differences(&format!("{} {}..{}", r[0], r[1], r[2]), word, got) {
            diffs.push(d);
        }
    }
    assert!(diffs.is_empty(), "{} of {} selections differ from Word for Mac:\n{}", diffs.len(), rows.len(), diffs.join("\n"));
}
