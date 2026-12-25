// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #164 (2026-12-23, `tasks/doc/test-design/issue-164-random-lines.md`): where each line of a justified paragraph breaks, against this PC's Word, in
//! random paragraphs (`scripts/corpus/issue164_lines/gen_random.py`, seeds 164 and 2026, compatibility modes 14 and 15, 260 each). Word's characters per
//! line are in `test/editing/issue164-random-*.word-lines.tsv`. The paragraphs that break alike are watched; the ones that do not (their cause written
//! in the third column) are checked by the ignored scenarios, until the layout is changed for them. C2's least case (a Latin word in another typeface
//! than the East Asian one, mode 14) is `issue164-c2-latin-face-14.docx`.

use super::flow_layout::Item;
use crate::ext::*;
use crate::shell::scenario::Scenario;

/// The last two are the mode 15 ones with a `styles.xml` (`w:kern` 2 and ja-JP in the defaults), as Word's own documents have: without one, Word kerns the kana of 游明朝 and 游ゴシック.
const SETS: [&str; 6] = ["issue164-random-14-s164", "issue164-random-15-s164", "issue164-random-14-s2026", "issue164-random-15-s2026", "issue164-random-15-styles-s164", "issue164-random-15-styles-s2026"];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue164_lines_the_paragraphs_that_break_as_word_still_do", || each(false)),
        ("docx::issue164_lines_the_space_after_a_latin_letter_is_word_s", latin_gap),
        ("docx::issue164_lines_a_stop_or_bracket_before_a_colon_is_as_narrow_as_word_s", colon_pairs),
        ("docx::issue164_lines_a_typeface_that_is_not_here_takes_the_table_s_space", absent_typeface),
        ("docx::issue164_lines_c2_a_latin_word_in_another_typeface_fits_as_word", c2_latin_face),
        ("docx::issue164_lines_c3_no_break_between_a_letter_or_digit_and_a_leader", c3_leader),
        ("docx::issue164_lines_full_width_spaces_end_a_line_unseen_as_in_word", || wide_spaces(false)),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue164_lines_the_paragraphs_that_break_otherwise_break_as_word", || each(true)),
        ("docx::issue164_lines_the_four_known_differences_break_as_word", known),
        ("docx::issue164_lines_spaces_at_a_line_s_end_that_are_not_as_in_word_yet", || wide_spaces(true)),
    ]
}

/// The characters on each line of the document, spaces left out, page by page and top to bottom.
fn line_counts(file: &str) -> Vec<usize> {
    let mut s = Scenario::open(file);
    s.with(|e, _| {
        let pages = super::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        let mut out = Vec::new();
        for page in &pages.pages {
            let mut lines: Vec<(f32, usize)> = Vec::new();
            for it in &page.items {
                if let Item::Text { y, text, .. } = it {
                    let n = text.chars().filter(|c| !c.is_whitespace()).count();
                    match lines.iter_mut().find(|l| (l.0 - y).abs() < 2.5) {
                        Some(l) => l.1 += n,
                        None => lines.push((*y, n)),
                    }
                }
            }
            lines.sort_by(|a, b| a.0.total_cmp(&b.0));
            out.extend(lines.into_iter().map(|l| l.1).filter(|n| *n > 0));
        }
        out
    })
}

/// Word's lines of each paragraph and its cause, from the TSV.
fn expected(set: &str) -> Vec<(String, Vec<usize>, String)> {
    let path = crate::shell::scenario::repo_root().join(format!("test/editing/{set}.word-lines.tsv"));
    std::fs::read_to_string(path).expect("the TSV").lines().filter(|l| !l.starts_with('#')).map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        (f[0].to_string(), f[1].split(',').map(|n| n.parse().unwrap()).collect(), f.get(2).unwrap_or(&"").to_string())
    }).collect()
}

/// Four paragraphs that broke as Word's on 12-23 only because two errors cancelled out (section 10 of the design). Known differences: the characters' natural widths are Word's now.
/// 83 and 88 of mode 15: Word narrows the line by up to 3.2 and 2.9 pt to take one more character in, and the limit's formula is not known (section 7). 218 of mode 15: only in a
/// document without `styles.xml`, as these are, where Word also kerns the kana; with one Word breaks it as ibisOffice does. 41 of mode 14: the line would end with a ： whose half
/// em went to the bracket after it, which starts the next line; Word counts that ： as an em.
const KNOWN: [(&str, &str); 4] = [("issue164-random-14-s2026", "41"), ("issue164-random-15-s2026", "83"), ("issue164-random-15-s2026", "88"), ("issue164-random-15-s2026", "218")];

fn known() {
    check(|set, id, _| KNOWN.contains(&(set, id)), 4);
}

/// `differing`: false checks the paragraphs that broke as Word's on 12-23 (each must still, but the four of `KNOWN`), true the others (each should, once fixed).
fn each(differing: bool) {
    check(|set, id, cause| cause.is_empty() != differing && !KNOWN.contains(&(set, id)), if differing { 1 } else { 101 });
}

/// The paragraphs `wanted` names (set, number, cause), `least` of them or more, break as Word's.
fn check(wanted: impl Fn(&str, &str, &str) -> bool, least: usize) {
    let mut bad = Vec::new();
    let mut checked = 0;
    for set in SETS {
        let ours = line_counts(&format!("test/editing/{set}.docx"));
        let mut at = 0;
        for (id, word, cause) in expected(set) {
            let total: usize = word.iter().sum();
            let mut got = Vec::new();
            let mut need = total;
            while need > 0 && at < ours.len() {
                got.push(ours[at]);
                need = need.saturating_sub(ours[at]);
                at += 1;
            }
            if !wanted(set, &id, &cause) {
                continue;
            }
            checked += 1;
            if got != word {
                bad.push(format!("{set} {id} ({cause}): Word {word:?}, ours {got:?}"));
            }
        }
    }
    assert!(checked >= least, "the sets are read ({checked})");
    assert!(bad.is_empty(), "{} of {checked} paragraphs break otherwise than Word:\n{}", bad.len(), bad.join("\n"));
}

/// C2: Word's first lines hold 24, 24 and 24 characters (Word's PDF on this PC, 12-23); each paragraph is at the narrowest width that holds them.
fn c2_latin_face() {
    let lines = line_counts("test/editing/issue164-c2-latin-face-14.docx");
    let firsts = [lines[0], lines[4], lines[8]];
    assert_eq!(firsts, [24, 24, 24], "the first lines: {lines:?}");
}

/// C3: Word does not break between a Latin letter or a digit and the leader after it (‥ …): it sends 「109.93‥」 and 「abc.de‥」 whole to the next line
/// and breaks after 「年」 (first lines 15 and 15 characters, Word's PDF on this PC, 12-23); the layout of 12-23 breaks before the leader (21 and 21).
fn c3_leader() {
    let lines = line_counts("test/editing/issue164-c3-leader-14.docx");
    let mut firsts = Vec::new();
    let mut at = 0;
    for total in [50usize, 50] {
        firsts.push(lines[at]);
        let mut need = total;
        while need > 0 {
            need = need.saturating_sub(lines[at]);
            at += 1;
        }
    }
    assert_eq!(firsts, [15, 15], "the first lines: {lines:?}");
}

/// The automatic space on each side of a Latin letter or digit: each paragraph of the file is one line of a pair repeated 8 or 10 times, whose span in Word's PDF is in the TSV
/// (`scripts/corpus/issue164_lines/gen_gap.py`): 20 Latin typefaces beside ＭＳ 明朝 at 3 sizes, 6 East Asian ones, what follows the letter, a change of typeface or size at a run's edge,
/// `w:w`, and `autoSpaceDE` and `autoSpaceDN` off one at a time. A paragraph whose typefaces are not all on this PC is left out (its space is a quarter em there).
fn latin_gap() {
    spans_as_word("issue164-latin-gap", |_| false);
}

/// A stop or a closing bracket gives up half its em before ： and ；, and not before ！ and ？: the file has 「漢」 and a pair repeated 8 times in a line (`gen_gap.py --pairs`), in
/// ＭＳ 明朝 (13 stops and brackets), ＭＳ ゴシック, 游明朝, 游ゴシック, メイリオ, ＭＳ Ｐ明朝 and Meiryo UI, before a half-width : and ;, without `w:kern`, and in Chinese. Word's spans are
/// the same in modes 14 and 15. Left out: ！ in Simplified Chinese, which Word squeezes before and ibisOffice does not (section 9 of the design).
fn colon_pairs() {
    spans_as_word("issue164-colon-pairs", |label| label.starts_with("zh-CN") && label.ends_with('！'));
}

/// The space after a letter of a typeface whose file is not here is half the average width the table of the typefaces Office ships has (`office-font-metrics.bin`): Aptos and
/// Aptos Narrow, Microsoft 365's cloud typefaces, which Word draws and Windows has not installed. Each is a line with the automatic spaces and one without; the lines' difference is
/// the 8 pairs of spaces, whatever the letters are drawn with. Aptos Bold is left out: the table has no face of it.
fn absent_typeface() {
    let word = [("Aptos", 333.17 - 248.33), ("Aptos Narrow", 322.73 - 241.25)]; // issue164-cloud-typeface.word-spans.tsv
    let (lines, _) = line_marks("issue164-cloud-typeface");
    assert_eq!(lines.len(), 6, "one line per paragraph");
    let span = |xs: &Vec<f32>| xs.iter().copied().fold(f32::MIN, f32::max) - xs.iter().copied().fold(f32::MAX, f32::min);
    for ((name, word), at) in word.into_iter().zip([0, 4]) {
        let ours = span(&lines[at]) - span(&lines[at + 1]);
        assert!((ours - word).abs() < 0.3, "{name}: the 8 pairs of spaces are {word} pt in Word, {ours} here");
    }
}

/// Each paragraph of `test/editing/<name>.docx` is one line, as wide from its first character to its last as Word's (`<name>.word-spans.tsv`) but the ones `skip` names.
fn spans_as_word(name: &str, skip: fn(&str) -> bool) {
    let tsv = std::fs::read_to_string(crate::shell::scenario::repo_root().join(format!("test/editing/{name}.word-spans.tsv"))).expect("the TSV");
    let word: Vec<(&str, usize, f32)> = tsv.lines().filter(|l| !l.starts_with('#')).map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        (f[0], f[1].parse().unwrap(), f[2].parse().unwrap())
    }).collect();
    let (ours, lacking) = line_marks(name);
    assert_eq!(ours.len(), word.len(), "one line per paragraph");
    let (mut bad, mut checked) = (Vec::new(), 0);
    for ((label, n, span), xs) in word.iter().zip(&ours) {
        // Arial Bold's space is 0.245 em in Word, half its xAvgCharWidth 0.239 (why is not known): not checked.
        if lacking.iter().any(|l| label.contains(l)) || (!lacking.is_empty() && !label.starts_with("ＭＳ") && !label.starts_with('游')) || label.contains("Arial*") || skip(label) {
            continue;
        }
        checked += 1;
        let got = xs.iter().copied().fold(f32::MIN, f32::max) - xs.iter().copied().fold(f32::MAX, f32::min);
        if xs.len() != *n || (got - span).abs() > 0.4 {
            bad.push(format!("{label}: Word {span} ({n}), ours {got:.2} ({})", xs.len()));
        }
    }
    // A Windows PC has all these typefaces: lines left out for want of one there are a lookup that broke, not a pass.
    assert!(!cfg!(windows) || checked * 10 >= word.len() * 9, "{checked} of {} lines checked, without {lacking:?}", word.len());
    assert!(bad.is_empty(), "{} of {} lines are not as wide as Word's:\n{}", bad.len(), word.len(), bad.join("\n"));
}

/// The x of each character of each line of `test/editing/<name>.docx`, top to bottom, and the typefaces of the samples that are not on this PC.
fn line_marks(name: &str) -> (Vec<Vec<f32>>, Vec<&'static str>) {
    let mut s = Scenario::open(&format!("test/editing/{name}.docx"));
    s.with(|e, _| {
        let pages = super::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        let mut lines: Vec<Vec<f32>> = Vec::new();
        for page in &pages.pages {
            let mut here: Vec<(f32, Vec<f32>)> = Vec::new();
            for it in &page.items {
                // `w:w` draws each character by itself (`Scaled`).
                let (y, xs): (f32, Vec<f32>) = match it {
                    Item::Text { x, y, text, offsets, .. } => (*y, text.chars().enumerate().map(|(k, _)| x + offsets[k]).collect()),
                    Item::Scaled { x, y, .. } => (*y, vec![*x]),
                    _ => continue,
                };
                match here.iter_mut().find(|l| (l.0 - y).abs() < 3.0) {
                    Some(l) => l.1.extend(xs),
                    None => here.push((y, xs)),
                }
            }
            here.sort_by(|a, b| a.0.total_cmp(&b.0));
            lines.extend(here.into_iter().map(|l| l.1));
        }
        let names = ["Arial", "Century", "Times New Roman", "Calibri", "Cambria", "Courier New", "Verdana", "Georgia", "Segoe UI", "Tahoma", "Consolas", "ＭＳ 明朝", "ＭＳ Ｐ明朝", "ＭＳ Ｐゴシック", "游明朝", "游ゴシック", "メイリオ", "Meiryo UI", "Yu Gothic UI", "ＭＳ ゴシック", "SimSun", "Microsoft YaHei", "Microsoft JhengHei"];
        (lines, names.into_iter().filter(|n| e.resources.win_row_metrics(n).is_none()).collect::<Vec<_>>())
    })
}

/// Full-width spaces at the end of a line, alone and with half-width ones, a tab and a line break, before six kinds of characters, in every alignment, in the body and in a table's
/// cell: each line holds Word's characters, the first and the last one where Word has them (`gen_spaces.py`, section 11 of the design); with `w:wordWrap` 0 too, where the spaces wrap and count. `known`: only what is not done.
fn wide_spaces(known: bool) {
    let (mut bad, mut checked) = (Vec::new(), 0);
    for (mode, wrap) in [(14, ""), (15, ""), (14, "wrap0-"), (15, "wrap0-")] {
        let name = format!("issue164-wide-space-{wrap}{mode}");
        let tsv = std::fs::read_to_string(crate::shell::scenario::repo_root().join(format!("test/editing/{name}.word-spaces.tsv"))).expect("the TSV");
        let ours = paragraphs_seen(&name);
        let lines: Vec<&str> = tsv.lines().filter(|l| !l.starts_with('#')).collect();
        assert_eq!(ours.len(), lines.len(), "{name}: the paragraphs");
        for (line, got) in lines.into_iter().zip(ours) {
            let (label, word) = line.split_once('\t').unwrap();
            let word: Vec<Vec<f32>> = word.split(' ').map(|l| l.split(',').map(|n| n.parse().unwrap()).collect()).collect();
            let spread = label.contains(" distribute ") || label.contains(" both ");
            // Not done: a run of spaces longer than the line in mode 15 where the line is not justified (Word sends the character before them down with them); a tab in a
            // centred or right aligned line; and, spread with `w:wordWrap` 0, which gaps beside a half-width space widen.
            let not_yet = (mode == 15 && wrap.is_empty() && label.contains(&"□".repeat(21)) && !spread)
                || (label.contains('→') && (label.contains(" center ") || label.contains(" right ")))
                || (!wrap.is_empty() && label.contains(" distribute ") && label.contains('_') && !label.contains("頭山川田"));
            if not_yet != known {
                continue;
            }
            checked += 1;
            if got.len() != word.len() || got.iter().zip(&word).any(|(g, w)| g.iter().zip(w).any(|(a, b)| (a - b).abs() > if spread && !wrap.is_empty() { 0.15 } else { 0.06 })) {
                bad.push(format!("mode {wrap}{mode} {label}: Word {word:.2?}, ours {got:.2?}"));
            }
        }
    }
    assert!(checked >= if known { 6 } else { 1370 }, "the TSV is read ({checked})");
    assert!(bad.is_empty(), "{} of {checked} paragraphs are not as Word's:\n{}", bad.len(), bad.join("\n"));
}

/// The lines of each paragraph of `test/editing/<name>.docx` (each starts with 頭): the characters, spaces left out, and the first and the last one's place in ems from the line's
/// left edge (35 pt; ＭＳ 明朝 10.5 pt).
fn paragraphs_seen(name: &str) -> Vec<Vec<Vec<f32>>> {
    let mut s = Scenario::open(&format!("test/editing/{name}.docx"));
    s.with(|e, _| {
        let pages = super::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        let mut out: Vec<Vec<Vec<f32>>> = Vec::new();
        for page in &pages.pages {
            let mut lines: Vec<(f32, Vec<(f32, char)>)> = Vec::new();
            for it in &page.items {
                if let Item::Text { x, y, text, offsets, .. } = it {
                    let seen = text.chars().enumerate().filter(|(_, c)| !c.is_whitespace()).map(|(k, c)| ((x + offsets[k] - 35.0) / 10.5, c));
                    match lines.iter_mut().find(|l| (l.0 - y).abs() < 3.0) {
                        Some(l) => l.1.extend(seen),
                        None => lines.push((*y, seen.collect())),
                    }
                }
            }
            lines.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, mut l) in lines.into_iter().filter(|l| !l.1.is_empty()) {
                l.sort_by(|a, b| a.0.total_cmp(&b.0));
                if l[0].1 == '頭' {
                    out.push(Vec::new());
                }
                out.last_mut().expect("the first line starts with 頭").push(vec![l.len() as f32, l[0].0, l[l.len() - 1].0]);
            }
        }
        out
    })
}
