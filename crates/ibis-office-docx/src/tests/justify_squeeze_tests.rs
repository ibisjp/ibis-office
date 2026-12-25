// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! How a justified line takes in one more character (GitHub issues #164 and #165, Word's PDFs of the reporter's
//! `justify-squeeze-or-break.docx` and `justify-distribute-amounts.docx` as the Windows PC's Word set them, `tasks/doc/m112-docx-issues-160-166.md`):
//! the line is taken to the next break by squeezing when the part of the squeeze that it needs, of what it could give, is no more than the part
//! of the room left on the line before it that spreading would use (decided in `Layouter::justify_choice`), and the squeeze is shared out
//! as the line needs it, not stop by stop in halves.

use super::flow_layout::Item;
use crate::shell::scenario::Scenario;
use crate::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::justify164_line_takes_the_next_break_by_squeezing_or_breaks_before", line_takes_the_next_break_by_squeezing_or_breaks_before),
        ("docx::justify165_squeeze_and_spread_amounts_follow_word", squeeze_and_spread_amounts_follow_word),
        ("docx::justify164_a_number_and_an_indent_keep_their_spaces", a_number_and_an_indent_keep_their_spaces),
        ("docx::justify164_colons_are_squeezed_only_in_mode_15", colons_are_squeezed_only_in_mode_15),
        ("docx::justify164_a_colon_or_a_space_of_mode_14_gives_what_the_line_needs", a_colon_or_a_space_gives_what_the_line_needs),
        ("docx::justify164_without_the_balance_setting_a_leading_space_is_squeezed", without_the_balance_setting_a_leading_space_is_squeezed),
        ("docx::justify164r_t01_t02_t04_t05_t06_mode14_squeezes_what_the_line_needs", mode14_squeezes_what_the_line_needs),
        ("docx::justify164r_t11_every_first_line_keeps_its_characters", every_first_line_keeps_its_characters),
        ("docx::justify164r_t13_a_line_both_modes_break_alike_is_set_alike", a_line_both_modes_break_alike_is_set_alike),
        ("docx::justify164r_t03_mode14_p3_spread_starts_the_runs_where_word_sets_them", mode14_p3_spread),
        ("docx::justify164r_t24_mode14_the_space_after_the_last_character_is_not_on_the_line", mode14_the_space_after_the_last_character_is_not_on_the_line),
        ("docx::justify164v_t06_mode14_one_stop_gives_what_the_line_needs", || variants_pass("g1-", 14)),
        ("docx::justify164v_t07_mode14_several_stops_share_what_the_line_needs", || variants_pass("g2-", 14)),
        ("docx::justify164v_t08_mode14_stops_of_other_kinds_and_spaces", || variants_pass("g3-|g4-", 14)),
        ("docx::justify164v_t09_mode14_a_line_that_ends_on_a_stop_or_a_bracket", || variants_pass("g5-", 14)),
        ("docx::justify164v_t10_mode14_other_typefaces_and_sizes", || variants_pass("face-", 14)),
        ("docx::justify164v_t11_mode15_the_same_lines", || variants_pass("", 15)),
        ("docx::justify164v_edge_and_settings", edge_and_settings),
    ]
}

/// Tools (not checks): `--ignored`.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("docx::justify164v_dump", variants_dump), ("docx::justify164_dump", dump)]
}

/// The first line of each of the paragraphs of `file`: each character with its x and its advance.
fn first_lines(file: &str) -> Vec<Vec<(char, f32, f32)>> {
    let mut s = Scenario::open(file);
    s.with(|e, _| {
        let pages = super::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        let mut glyphs: Vec<(f32, f32, char, f32)> = Vec::new();
        for page in &pages.pages {
            for it in &page.items {
                if let Item::Text { x, y, text, offsets, font, size, .. } = it {
                    for (k, c) in text.chars().enumerate() {
                        glyphs.push((*y, x + offsets[k], c, e.resources.text_width(&c.to_string(), font, *size)));
                    }
                }
            }
        }
        glyphs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut lines: Vec<(f32, Vec<(char, f32, f32)>)> = Vec::new();
        for (y, x, c, w) in glyphs {
            if lines.last().is_none_or(|l| (y - l.0).abs() > 1.0) {
                lines.push((y, Vec::new()));
            }
            lines.last_mut().unwrap().1.push((c, x, w));
        }
        // A paragraph's first line: the one that comes after the space between paragraphs (the pitch of lines inside one is the smallest step).
        let pitch = lines.windows(2).map(|w| w[1].0 - w[0].0).fold(f32::MAX, f32::min);
        let mut firsts = Vec::new();
        for (n, l) in lines.iter().enumerate() {
            if n == 0 || l.0 - lines[n - 1].0 > pitch * 1.2 {
                firsts.push(l.1.clone());
            }
        }
        firsts
    })
}

/// The characters on a line, without its spaces.
fn count(line: &[(char, f32, f32)]) -> usize {
    line.iter().filter(|g| !g.0.is_whitespace()).count()
}

/// The room after glyph `k` beyond its own advance (what the glyph's right edge leaves before the next one).
fn gap(line: &[(char, f32, f32)], k: usize) -> f32 {
    line[k + 1].1 - line[k].1 - line[k].2
}

fn dump() {
    if let Some(f) = std::env::var_os("PROBE_FILE") {
        let f = f.to_string_lossy().to_string();
        let mut s = Scenario::open(&f);
        let pages = s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources));
        for it in &pages.pages[0].items {
            if let Item::Text { y, text, .. } = it {
                println!("PROBE y={y:.1} {text}");
            }
        }
        return;
    }
    for f in ["test/editing/justify-squeeze-or-break.docx", "test/editing/justify-squeeze-or-break-compat14.docx", "test/editing/justify-distribute-amounts.docx"] {
        for (n, l) in first_lines(f).iter().enumerate() {
            let text: String = l.iter().map(|g| g.0).collect();
            let gaps: Vec<String> = (0..l.len() - 1).filter(|&k| gap(l, k).abs() > 0.2).map(|k| format!("{}{}:{:+.2}", l[k].0, k, gap(l, k))).collect();
            println!("{f} #{}: {} chars ({} without spaces), end {:.2}  {text}\n    {}", n + 1, l.len(), count(l), l.last().map_or(0.0, |g| g.1 + g.2), gaps.join(" "));
        }
    }
}

/// #164: how many characters the first line of each paragraph has, in Word (compatibility mode 15): 46, 45, 46, 46, 46, 46, 46 and
/// (counting the full-width space) 46. Paragraphs 1 and 2 differ only in the overflow, 4.0 and 4.5 pt, of the 46th character: the squeeze
/// of 4.0 is 0.76 of the stop's 5.25 pt and 0.90 of the room the line before has to spread, 4.5 is 0.86 and 0.83.
fn line_takes_the_next_break_by_squeezing_or_breaks_before() {
    let lines = first_lines("test/editing/justify-squeeze-or-break.docx");
    let word = [46usize, 45, 46, 46, 46, 46, 46, 45];
    for (n, &w) in word.iter().enumerate() {
        assert_eq!(count(&lines[n]), w, "paragraph {}: {} characters on the first line, Word has {w}", n + 1, count(&lines[n]));
    }
}

/// #165: the amounts. Word's first lines (compatibility mode 15, ＭＳ-free Yu Gothic 10.5 pt): the squeeze is what the line needs, shared by the stops
/// (3.0 pt on one 、; 1.5 pt on each of two), a closing 。 that the line cannot hold whole keeps the half em inside the line and the other half past
/// the edge, and a line that is spread and not squeezed keeps the stops as they are.
fn squeeze_and_spread_amounts_follow_word() {
    let lines = first_lines("test/editing/justify-distribute-amounts.docx");
    let near = |a: f32, b: f32, tol: f32, what: &str| assert!((a - b).abs() <= tol, "{what}: {a:.2} against {b:.2}");
    let stop = |l: &[(char, f32, f32)], n: usize| (0..l.len() - 1).filter(|&k| l[k].0 == '\u{3001}').nth(n).unwrap_or_else(|| panic!("a stop"));
    // 1: one 、, 3.0 pt over: it is squeezed by 3.0 and the others stay.
    let l = &lines[0];
    near(gap(l, stop(l, 0)), -3.0, 0.3, "paragraph 1: the stop");
    // 2: two 、, 3.0 pt over: 1.5 pt each.
    let l = &lines[1];
    near(gap(l, stop(l, 0)), -1.56, 0.3, "paragraph 2: the first stop");
    near(gap(l, stop(l, 1)), -1.56, 0.3, "paragraph 2: the second stop");
    // 3: two 、 and a 。 that ends the line, 2.5 pt over: the stops keep their room; the 。 starts half an em before the right edge (529.31 pt).
    let l = &lines[2];
    near(gap(l, stop(l, 0)), 0.0, 0.3, "paragraph 3: the first stop");
    near(gap(l, stop(l, 1)), 0.0, 0.3, "paragraph 3: the second stop");
    let stop_end = l.iter().rposition(|g| g.0 == '\u{3002}').expect("a full stop");
    near(l[stop_end].1, 529.31, 0.4, "paragraph 3: where the closing full stop starts");
    // 4: a line broken before a long Latin word keeps no squeeze: 「「 are not squeezed more than the kerning gives (Word: the gaps are 0.78 pt).
    let l = &lines[3];
    let open = l.iter().position(|g| g.0 == '\u{300c}').expect("an opening bracket");
    near(gap(l, open - 1), 0.78, 0.3, "paragraph 4: kana to the first bracket");
    near(gap(l, open), 0.78, 0.3, "paragraph 4: the first bracket to the second");
    // 5: っ1 and the line broken before the long word: the space beside the 1 is widened before the others (Word: +5.86 and +5.80 from the kana).
    let l = &lines[4];
    let one = l.iter().position(|g| g.0 == '1').expect("a 1");
    near(gap(l, one - 1), 5.86, 0.5, "paragraph 5: small tsu to the 1");
    near(gap(l, one), 5.80, 0.5, "paragraph 5: the 1 to the next kana");
}

/// With `w:balanceSingleByteDoubleByteWidth` (145 of 150 corpus documents) no space of a line is squeezed to take one more character, wherever it
/// stands (Windows Word, 2026-11-14, `tasks/doc/requests/2026-11-14-many-patterns-1-result.md`: 0 of 128 lines per case, a number's space, indent
/// spaces, the 10th character's space alike; documents 072, 123, 028, 147 of the corpus); the stop in the line gives what the line needs (3.0 pt).
fn a_number_and_an_indent_keep_their_spaces() {
    let lines = first_lines("test/editing/justify-leading-space.docx");
    // (The file's third paragraph, ⅰ and a half-width space, has a shorter line: its space is a quarter of the full-width one's; not checked here.)
    for (n, l) in lines.iter().take(2).enumerate() {
        assert_eq!(l.len(), 46, "paragraph {}: {} characters on the first line", n + 1, l.len());
        let stop = l.iter().position(|g| g.0 == '\u{3001}').expect("a stop");
        assert!((gap(l, stop) + 3.0).abs() < 0.3, "paragraph {}: the stop is squeezed {:.2} pt", n + 1, gap(l, stop));
        for k in 0..2 {
            assert!(gap(l, k).abs() < 0.3, "paragraph {}: the gap after character {k} is {:.2} pt", n + 1, gap(l, k));
        }
    }
}

/// Compatibility mode 14 (GitHub issue #164, DrK-Labo): Word 365's PDF of `justify-squeeze-or-break-compat14.docx` (this PC, 2026-11-26) has first lines of
/// 46, 46, 44, 46, 46, 44, 46 and 45 characters (not counting the full-width space). ： ； and a full-width space inside the line give up their half em as the
/// dots do (paragraphs 5, 7, 8); a ： that would end the line does not (paragraph 6: 44).
fn colons_are_squeezed_only_in_mode_15() {
    let lines = first_lines("test/editing/justify-squeeze-or-break-compat14.docx");
    let word = [46usize, 46, 44, 46, 46, 44, 46, 45];
    for (n, &w) in word.iter().enumerate() {
        assert_eq!(count(&lines[n]), w, "paragraph {} of the mode 14 file: {} characters, Word has {w}", n + 1, count(&lines[n]));
    }
}

/// Mode 14, Word's PDF of `justify-squeeze-or-break-compat14.docx` (GitHub issue #164, DrK-Labo's measure): the first line of paragraphs 5, 7 and 8 needs 2.04 pt, and the colon,
/// semicolon or full-width space gives that and no more (と to ： and ： to な 9.48 pt each, と to な past the space 18.96 pt); the other characters keep their advances
/// (10.44 to 10.56 pt), nothing is spread over them. Gaps within 0.25 pt, the line's last character within 1.0 pt of Word's 524.75.
fn a_colon_or_a_space_gives_what_the_line_needs() {
    let lines = first_lines("test/editing/justify-squeeze-or-break-compat14.docx");
    for (n, special) in [(4usize, 2usize), (6, 2), (7, 1)] {
        let l = &lines[n];
        let at = l.iter().position(|g| matches!(g.0, '\u{ff1a}' | '\u{ff1b}' | '\u{3000}')).expect("the special character");
        let step = |k: usize| l[k + 1].1 - l[k].1;
        if special == 2 {
            assert!((step(at - 1) - 9.48).abs() < 0.25 && (step(at) - 9.48).abs() < 0.25, "paragraph {}: {:.2} and {:.2} pt, Word has 9.48 each", n + 1, step(at - 1), step(at));
        } else {
            assert!((l[at + 1].1 - l[at - 1].1 - 18.96).abs() < 0.25, "paragraph {}: {:.2} pt past the space, Word has 18.96", n + 1, l[at + 1].1 - l[at - 1].1);
        }
        for k in 0..l.len() - 1 {
            if k + 1 == at || k == at || (special == 1 && k == at - 1) {
                continue;
            }
            assert!((step(k) - 10.5).abs() < 0.25, "paragraph {}: the advance {} is {:.2} pt, Word keeps 10.5", n + 1, k, step(k));
        }
        assert!((l.last().unwrap().1 - 524.75).abs() < 1.0, "paragraph {}: the last character at {:.2}", n + 1, l.last().unwrap().1);
    }
}

/// Without the setting every space is squeezed, a line's first ones too (the same file without `balanceSingleByteDoubleByteWidth`): the stop gives
/// less than the 3.0 pt it gave when the spaces kept theirs, and the space after the first character is narrower than the full-width one.
fn without_the_balance_setting_a_leading_space_is_squeezed() {
    let lines = first_lines("test/editing/justify-leading-space-unbalanced.docx");
    for (n, l) in lines.iter().take(2).enumerate() {
        let stop = l.iter().position(|g| g.0 == '\u{3001}').expect("a stop");
        let squeezed_spaces: f32 = (0..2).map(|k| gap(l, k)).sum();
        assert!(squeezed_spaces < -0.5, "paragraph {}: the leading spaces are squeezed by {:.2} pt in all", n + 1, -squeezed_spaces);
        assert!(gap(l, stop) > -3.0 + 0.3, "paragraph {}: the stop is squeezed {:.2} pt", n + 1, gap(l, stop));
    }
}

const MODE14: &str = "test/editing/justify-squeeze-or-break-compat14.docx";
const MODE15: &str = "test/editing/justify-squeeze-or-break.docx";

/// The step from glyph `k` to the next (the x of the next less the x of this one), as the PDF's origins give it.
fn step(l: &[(char, f32, f32)], k: usize) -> f32 {
    l[k + 1].1 - l[k].1
}

/// #164 reopened (DrK-Labo, 12-08; `tasks/doc/test-design/issue-164-reopen.md`): mode 14's first lines of paragraphs 1, 2 and 4, which take in one more character by
/// squeezing, give what the line needs and no more (Windows Word's PDF: 、→ぬ 6.48 and 5.88 pt, 。→」 9.48 pt with the 」 past the edge, わ→。 10.32), and spread nothing
/// over the other characters (T05: their steps are their advances); their last characters where Word has them (T06: 522.67, 522.19, 525.67, 0.25 pt).
fn mode14_squeezes_what_the_line_needs() {
    let lines = first_lines(MODE14);
    let near = |a: f32, b: f32, what: &str| assert!((a - b).abs() <= 0.25, "{what}: {a:.2} against Word's {b:.2}");
    let at = |l: &[(char, f32, f32)], ch: char| l.iter().position(|g| g.0 == ch).unwrap_or_else(|| panic!("a {ch}"));
    // T01, T02: the 、 gives 4.0 and 4.5 pt (the PDF's 0.12 pt steps make Word's 6.0 a 5.88).
    for (n, word) in [(0usize, 6.48f32), (1, 5.88)] {
        let l = &lines[n];
        near(step(l, at(l, '\u{3001}')), word, &format!("T01/T02 paragraph {}: 、→ぬ", n + 1));
    }
    // T04: the 」 hangs past the edge and the 。 gives the 1.0 pt that is left.
    let l = &lines[3];
    let stop = at(l, '\u{3002}');
    near(step(l, stop), 9.48, "T04 paragraph 4: 。→」");
    near(step(l, stop - 1), 10.32, "T04 paragraph 4: わ→。");
    // T05: the other steps are the characters' advances.
    for n in [0usize, 1, 3] {
        let l = &lines[n];
        let squeezed = l.iter().position(|g| matches!(g.0, '\u{3001}' | '\u{3002}')).expect("the stop");
        for k in 0..l.len() - 1 {
            if k != squeezed {
                assert!((step(l, k) - l[k].2).abs() <= 0.01, "T05 paragraph {}: the step after {}{k} is {:.3}, its advance {:.3}: nothing is spread on a squeezed line", n + 1, l[k].0, step(l, k), l[k].2);
            }
        }
    }
    // T06
    for (n, word) in [(0usize, 522.67f32), (1, 522.19), (3, 525.67)] {
        near(lines[n].last().unwrap().1, word, &format!("T06 paragraph {}: the last character", n + 1));
    }
}

/// T11: the characters of every first line (not counting spaces) as Word's PDFs have them, in both files.
fn every_first_line_keeps_its_characters() {
    for (file, word) in [(MODE14, [46usize, 46, 44, 46, 46, 44, 46, 45]), (MODE15, [46, 45, 46, 46, 46, 46, 46, 45])] {
        let lines = first_lines(file);
        for (n, &w) in word.iter().enumerate() {
            assert_eq!(count(&lines[n]), w, "{file} paragraph {}", n + 1);
        }
    }
}

/// T13: the first lines that break at the same character in both modes (paragraphs 1, 4, 5, 7, 8) are set alike, every character's x within 0.01 pt (Word's PDFs:
/// 0.00 pt apart, the squeeze shared out alike in both modes).
fn a_line_both_modes_break_alike_is_set_alike() {
    let (a, b) = (first_lines(MODE14), first_lines(MODE15));
    for n in [0usize, 3, 4, 6, 7] {
        assert_eq!(a[n].len(), b[n].len(), "paragraph {}", n + 1);
        for (k, (g, h)) in a[n].iter().zip(&b[n]).enumerate() {
            assert!(g.0 == h.0 && (g.1 - h.1).abs() <= 0.01, "paragraph {} character {k} {}: {:.3} in mode 14, {:.3} in mode 15", n + 1, g.0, g.1, h.1);
        }
    }
}

/// T03: mode 14's paragraph 3, a spread line with two spaces between Japanese and Latin, compared where Word set it: the starts of its runs in Word's PDF
/// (`Tm`, scripts/corpus/word_pdf_runs.py), nn at 473.86 pt and the あ after it at 491.38 pt (Windows Word, 2026-12-20). Not the glyphs inside a run: Word's
/// PDF writer moves them by `TJ` amounts that fall about 1/1000 em short at each gap it widens, so す is drawn 0.31 pt left of where Word set it and
/// す→n reads 16.36 pt (tasks/doc/test-design/issue-164-reopen.md, section 8).
fn mode14_p3_spread() {
    let l = &first_lines(MODE14)[2];
    let n = l.iter().position(|g| g.0 == 'n').expect("n");
    let a = (n + 1..l.len()).find(|&k| l[k].0 == 'あ').expect("あ");
    // The line starts at the left margin, 1080 twips: 54 pt in Word's PDF.
    let left = l[0].1 - 54.0;
    let (n_x, a_x) = (l[n].1 - left, l[a].1 - left);
    assert!((n_x - 473.86).abs() <= 0.25 && (a_x - 491.38).abs() <= 0.25, "T03: nn at {n_x:.2} (Word 473.86), あ at {a_x:.2} (Word 491.38)");
}

/// T24 (#164 reopen): below mode 15 the automatic space after the last character a line would take is past the edge, not on the line: the line takes in
/// the kana or the Latin word when the spaces inside it give what it needs. `test/editing/justify-compat14-latin-near-the-end.docx` (made by
/// `scripts/corpus/gen_164_compat14_variants.py`'s kinds: nn at right indents 260 and 280 twips, nnn at 400, two groups of nn at 220, 240 and 260, then
/// n at 280 and 320, nn at 300, three groups of nn at 320 and 340): Windows Word's PDF (2026-12-10) has first lines of 46, 46, 45, 46, 46, 46, 45, 44,
/// 44, 46 and 45 characters. (n at 300, a kana after a Latin letter 5.18 pt past the edge, Word keeps 44 and this keeps 45: Word takes such a kana in
/// up to about 5/12 em, not half an em, for no reason found yet; not in this file.)
fn mode14_the_space_after_the_last_character_is_not_on_the_line() {
    let lines = first_lines("test/editing/justify-compat14-latin-near-the-end.docx");
    let word = [46usize, 46, 45, 46, 46, 46, 45, 44, 44, 46, 45];
    let ours: Vec<usize> = lines.iter().map(|l| l.len()).collect();
    assert_eq!(ours, word, "the first lines' characters");
}

/// The first lines of the variants' paragraphs (`scripts/corpus/gen_164_compat14_squeeze_variants.py`): for each, the name, Word's characters and x (the table
/// `justify-compat<mode>-squeeze-variants.tsv`, Windows Word's PDF of this PC) and this layout's, matched by the paragraph's text.
fn variant_lines(mode: u32) -> Vec<(String, Vec<(char, f32)>, Vec<(char, f32)>)> {
    let base = format!("test/editing/justify-compat{mode}-squeeze-variants");
    let mut s = Scenario::open(&format!("{base}.docx"));
    let mut lines: Vec<Vec<(char, f32)>> = Vec::new();
    s.with(|e, _| {
        let pages = super::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        for page in &pages.pages {
            let mut glyphs: Vec<(f32, f32, char)> = Vec::new();
            for it in &page.items {
                if let Item::Text { x, y, text, offsets, .. } = it {
                    for (k, c) in text.chars().enumerate() {
                        if !c.is_whitespace() {
                            glyphs.push((*y, x + offsets[k], c));
                        }
                    }
                }
            }
            glyphs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            let mut page_lines: Vec<(f32, Vec<(char, f32)>)> = Vec::new();
            for (y, x, c) in glyphs {
                if page_lines.last().is_none_or(|l| (y - l.0).abs() > 1.0) {
                    page_lines.push((y, Vec::new()));
                }
                page_lines.last_mut().unwrap().1.push((c, x));
            }
            lines.extend(page_lines.into_iter().map(|l| l.1));
        }
    });
    let root = crate::shell::scenario::repo_root();
    let word = std::fs::read_to_string(root.join(format!("{base}.tsv"))).expect("Word's table");
    let names = std::fs::read_to_string(root.join(format!("{base}.names.txt"))).expect("the names");
    let mut out = Vec::new();
    let mut at = 0;
    for (w, n) in word.lines().zip(names.lines()) {
        let (w, n) = (w.split('\t').collect::<Vec<_>>(), n.split('\t').collect::<Vec<_>>());
        let wx: Vec<(char, f32)> = w[1].chars().zip(w[2].split(',').filter_map(|x| x.parse::<f32>().ok())).collect();
        let want: String = n[1].chars().filter(|c| !c.is_whitespace()).collect();
        while at < lines.len() && !want.starts_with(&lines[at].iter().map(|g| g.0).collect::<String>()) {
            at += 1;
        }
        out.push((n[0].to_string(), wx, lines.get(at).cloned().unwrap_or_default()));
        at += 2;
    }
    out
}

/// One line: how it differs from Word's (`tasks/doc/test-design/issue-164-mode14.md` §4: same characters, every step `k -> k+1` and every
/// span across a character `k-1 -> k+1` within 0.25 pt of Word's PDF so Word's 0.12 pt PDF quantization over 45+ characters does not mask
/// real squeezing errors or cause false failures).
fn variant_difference(word: &[(char, f32)], ours: &[(char, f32)]) -> Option<String> {
    let (a, b): (String, String) = (word.iter().map(|g| g.0).collect(), ours.iter().map(|g| g.0).collect());
    if a != b {
        return Some(format!("{} characters, Word has {}", b.chars().count(), a.chars().count()));
    }
    let mut worst: Option<(f32, String)> = None;
    for k in 0..word.len().saturating_sub(1) {
        let ws = word[k + 1].1 - word[k].1;
        let os = ours[k + 1].1 - ours[k].1;
        let d = os - ws;
        if d.abs() > 0.25 && worst.as_ref().is_none_or(|w| d.abs() > w.0) {
            worst = Some((d.abs(), format!("step {}{}({k}) is {:.2} vs Word {:.2} ({d:+.2} pt)", word[k].0, word[k + 1].0, os, ws)));
        }
    }
    for k in 1..word.len().saturating_sub(1) {
        let ws = word[k + 1].1 - word[k - 1].1;
        let os = ours[k + 1].1 - ours[k - 1].1;
        let d = os - ws;
        if d.abs() > 0.25 && worst.as_ref().is_none_or(|w| d.abs() > w.0) {
            worst = Some((d.abs(), format!("span {}{}({k}) is {:.2} vs Word {:.2} ({d:+.2} pt)", word[k - 1].0, word[k + 1].0, os, ws)));
        }
    }
    worst.map(|w| w.1)
}

/// Spread-only space variants in `justify-compat{14,15}-squeeze-variants.docx` (`tasks/doc/test-design/issue-164-mode14.md` §4・§9):
/// these crossed `o > S` and broke before the overflowing character, so Word **spreads** positive slack into `' '` / `　` rather than squeezing.
/// Their break point (character count) is still verified strictly; only the spread-line space-widening step is excluded (out of scope of #164 squeezing).
fn is_spread_space_exception(mode: u32, name: &str) -> bool {
    match mode {
        14 => matches!(
            name,
            "g4-full-width-space-and-stop-130"
                | "g4-half-width-space-and-stop-70"
                | "g4-half-width-space-and-stop-90"
                | "g4-half-width-space-and-stop-110"
                | "g4-half-width-space-and-stop-130"
        ),
        15 => matches!(
            name,
            "g4-half-width-space-and-stop-50"
                | "g4-half-width-space-and-stop-70"
                | "g4-half-width-space-and-stop-90"
                | "g4-half-width-space-and-stop-110"
                | "g4-half-width-space-and-stop-130"
        ),
        _ => false,
    }
}

fn has_windows_cjk_fonts() -> bool {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let installed: Vec<String> = s.update(|_, _, cx| cx.text_system().all_font_names());
    ["Yu Gothic", "MS Mincho", "Meiryo", "MS Gothic"].iter().all(|need| {
        installed.iter().any(|f| {
            f.eq_ignore_ascii_case(need)
                || (*need == "Yu Gothic" && f.contains("游ゴシック"))
                || (*need == "MS Mincho" && f.contains("ＭＳ 明朝"))
                || (*need == "Meiryo" && f.contains("メイリオ"))
                || (*need == "MS Gothic" && f.contains("ＭＳ ゴシック"))
        })
    })
}

fn variants_pass(groups: &str, mode: u32) {
    if !has_windows_cjk_fonts() {
        // Test design §7: Windows CJK fonts are required for these Word-PDF metrics; skip on macOS/Linux without them.
        return;
    }
    let mut bad = Vec::new();
    let mut seen = 0;
    for (name, word, ours) in variant_lines(mode) {
        if !groups.split('|').any(|g| name.starts_with(g)) {
            continue;
        }
        seen += 1;
        if is_spread_space_exception(mode, &name) {
            // Still enforce exact break point (same characters on line 1).
            let (a, b): (String, String) = (word.iter().map(|g| g.0).collect(), ours.iter().map(|g| g.0).collect());
            if a != b {
                bad.push(format!("{name}: {} characters, Word has {}", b.chars().count(), a.chars().count()));
            }
            continue;
        }
        if let Some(d) = variant_difference(&word, &ours) {
            bad.push(format!("{name}: {d}"));
        }
    }
    assert!(seen > 0, "no variant of {groups}");
    assert!(bad.is_empty(), "{} of {seen} variants differ from Word's PDF (mode {mode}):\n{}", bad.len(), bad.join("\n"));
}

/// #164 mode 14 test design §5 (`doNotCompress`, Left/Center/Right alignments), §6 (G7/P10 edge cases: empty, 1-char, no stops, o=0, o>em/2),
/// and §8 (compatibilityMode 12 matches compatibilityMode 14).
fn edge_and_settings() {
    use ibis_doc_model::{Block, FlowAlign, FlowDocument, FlowRun, FlowRunKind};
    let mut s = Scenario::open(MODE14);
    s.with(|e, _| {
        let base_doc = e.flow().expect("a document");
        let res = &e.resources;
        let p1 = base_doc.body.iter().find_map(|b| match b { Block::Paragraph(p) => Some(p.clone()), _ => None }).expect("paragraph 1");
        let make_doc = |compat: Option<u32>, compress: bool, align: FlowAlign, right_emu: i64, text: &str| -> std::sync::Arc<FlowDocument> {
            let mut doc = (**base_doc).clone();
            doc.compat_mode = compat;
            doc.compress_punctuation = compress;
            let mut p = p1.clone();
            p.align = align;
            p.right = right_emu;
            let style = p.runs.first().map(|r| r.style.clone()).unwrap_or_default();
            p.runs = vec![FlowRun { kind: FlowRunKind::Text(text.to_string()), style, ..Default::default() }];
            doc.body = vec![Block::Paragraph(p)];
            std::sync::Arc::new(doc)
        };
        let first_line_of = |doc: &std::sync::Arc<FlowDocument>| -> Vec<(char, f32)> {
            let pages = super::flow_layout::pages(doc, res);
            let mut glyphs: Vec<(f32, f32, char)> = Vec::new();
            for page in &pages.pages {
                for it in &page.items {
                    if let Item::Text { x, y, text, offsets, .. } = it {
                        for (k, c) in text.chars().enumerate() {
                            glyphs.push((*y, x + offsets[k], c));
                        }
                    }
                }
            }
            glyphs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            let Some(y0) = glyphs.first().map(|g| g.0) else { return Vec::new() };
            glyphs.into_iter().filter(|g| (g.0 - y0).abs() <= 1.0).map(|g| (g.2, g.1)).collect()
        };

        // §5: `doNotCompress` does not squeeze punctuation on an overflowing justified line (breaks at 45 instead of squeezing to 46).
        let fill = "あいうえおかきくけこ、しすせそたちつてとなにぬねのはひふへほ、みむめもやゆよらりるれろわをんあいうえお";
        let d_compress = make_doc(Some(14), true, FlowAlign::Justify, 90 * 635, fill);
        let d_nocompress = make_doc(Some(14), false, FlowAlign::Justify, 90 * 635, fill);
        let l_c = first_line_of(&d_compress);
        let l_nc = first_line_of(&d_nocompress);
        assert_eq!(l_c.len(), 46, "§5: compressPunctuation takes 46 chars");
        assert_eq!(l_nc.len(), 45, "§5: doNotCompress breaks at 45 chars without squeezing stops");
        // §5: Left/Center/Right alignments lay out cleanly without panic and keep all non-empty lines.
        for align in [FlowAlign::Left, FlowAlign::Center, FlowAlign::Right] {
            let l = first_line_of(&make_doc(Some(14), true, align, 90 * 635, fill));
            assert!(l.len() >= 45 && l.len() <= 46, "§5: {align:?} laid out {} chars", l.len());
        }

        // §6 (G7/P10): empty paragraph, 1-char paragraph, no-stops line, o > em/2 breaks before.
        assert!(first_line_of(&make_doc(Some(14), true, FlowAlign::Justify, 0, "")).is_empty(), "§6: empty paragraph");
        assert_eq!(first_line_of(&make_doc(Some(14), true, FlowAlign::Justify, 0, "あ")).len(), 1, "§6: single-char paragraph");
        let no_stops = "あ".repeat(60);
        assert_eq!(first_line_of(&make_doc(Some(14), true, FlowAlign::Justify, 90 * 635, &no_stops)).len(), 45, "§6: no-stops line breaks at 45");
        assert_eq!(first_line_of(&make_doc(Some(14), true, FlowAlign::Justify, 130 * 635, fill)).len(), 45, "§6: o > em/2 breaks before");

        // §8: compatibilityMode 12 sets the exact same character x positions as compatibilityMode 14 (two stops share equally).
        let d14 = make_doc(Some(14), true, FlowAlign::Justify, 90 * 635, fill);
        let d12 = make_doc(Some(12), true, FlowAlign::Justify, 90 * 635, fill);
        let (l14, l12) = (first_line_of(&d14), first_line_of(&d12));
        assert_eq!(l14.len(), l12.len(), "§8: compat 12 and 14 break identically");
        for (k, (a, b)) in l14.iter().zip(&l12).enumerate() {
            assert!(a.0 == b.0 && (a.1 - b.1).abs() <= 0.01, "§8: compat 12 vs 14 differ at {k}: {a:?} vs {b:?}");
        }
    });
}

/// Tool: every variant's difference from Word, both modes (`--ignored`).
fn variants_dump() {
    for mode in [14, 15] {
        for (name, word, ours) in variant_lines(mode) {
            println!("V{mode} {name}: {}", variant_difference(&word, &ours).unwrap_or_else(|| "same".into()));
        }
    }
}
