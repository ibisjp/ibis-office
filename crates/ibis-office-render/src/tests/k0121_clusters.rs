// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0121 (design: `tasks/doc/test-design/K0121.md`; the numbers are that document's): the caret, Backspace and Delete of the sheet's cell editor and the presentation's
//! text editing step over `next_cluster_boundary` / `prev_cluster_boundary`, which know the variation selectors only; the document and the layout use `cluster_bounds`,
//! which knows all of a cluster (joiner, skin tone, flag, keycap, combining mark). The two must agree, and a character cluster must be one step everywhere.
//!
//! Registered in `rich_text.rs` (a child module, so `use super::*` sees its functions). TS1-TS3 were written against `next_selector_boundary` / `prev_selector_boundary` (the selectors only); they
//! are pointed at the one part, `next_cluster_boundary` / `prev_cluster_boundary`, which the editors share now (the tests are not weakened).
// (Not `use super::*`: it brings gpui's `test` attribute macro in with the gpui glob imports, and `#[test]` then expands without end.)
use super::{cluster_bounds, cluster_end, next_cluster_boundary, prev_cluster_boundary};

/// Clusters of every kind the request names, as `(label, text, number of clusters)`.
fn samples() -> Vec<(&'static str, &'static str, usize)> {
    vec![
        ("ivs kanji (U+E0100)", "\u{845b}\u{e0100}", 1),
        ("ivs kanji (U+E0101) between two kanji", "\u{8fbb}\u{e0101}\u{8fbb}", 2),
        ("variation selector 16 (heart)", "\u{2764}\u{fe0f}", 1),
        ("variation selector 15 (text)", "\u{2764}\u{fe0e}", 1),
        ("skin tone", "\u{1f44d}\u{1f3fd}", 1),
        ("zwj family", "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}\u{200d}\u{1f466}", 1),
        ("zwj profession with skin tone", "\u{1f469}\u{1f3fd}\u{200d}\u{1f4bb}", 1),
        ("flag (two regional indicators)", "\u{1f1ef}\u{1f1f5}", 1),
        ("two flags", "\u{1f1ef}\u{1f1f5}\u{1f1fa}\u{1f1f8}", 2),
        ("three regional indicators (a flag and a lone one)", "\u{1f1ef}\u{1f1f5}\u{1f1fa}", 2),
        ("keycap", "1\u{fe0f}\u{20e3}", 1),
        ("tag sequence (England flag)", "\u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}", 1),
        ("combining acute", "e\u{301}", 1),
        ("kana with a voiced mark", "\u{304b}\u{3099}", 1),
        ("plain text around a cluster", "a\u{1f468}\u{200d}\u{1f469}b", 3),
    ]
}

/// TC1: `cluster_bounds` and `cluster_end` cut every sample into the expected number of clusters, and they agree with each other.
#[test]
fn k0121_tc1_cluster_bounds_cut_every_kind_of_cluster() {
    for (label, text, count) in samples() {
        let chars: Vec<char> = text.chars().collect();
        let mut at = 0;
        let mut n = 0;
        let mut byte = 0;
        while at < chars.len() {
            let (start, end) = cluster_bounds(&chars, at);
            assert_eq!(start, at, "{label}: a cluster starts where the last ended");
            let next_byte = cluster_end(text, byte);
            assert_eq!(text[byte..next_byte].chars().count(), end - start, "{label}: cluster_end and cluster_bounds agree at char {at}");
            at = end;
            byte = next_byte;
            n += 1;
        }
        assert_eq!(n, count, "{label}: {n} clusters");
    }
}

/// TS1: the caret's forward step (Delete's too) of the sheet and the slide leaves a whole cluster: from every cluster start it goes to the cluster's end.
#[test]
fn k0121_ts1_the_forward_step_is_one_cluster() {
    for (label, text, _) in samples() {
        let chars: Vec<char> = text.chars().collect();
        let mut at = 0;
        while at < chars.len() {
            let (_, end) = cluster_bounds(&chars, at);
            assert_eq!(next_cluster_boundary(&chars, at), end, "{label}: from char {at} the step is to {end}");
            at = end;
        }
    }
}

/// TS2: the backward step (Backspace's) is one cluster back from every cluster end.
#[test]
fn k0121_ts2_the_backward_step_is_one_cluster() {
    for (label, text, _) in samples() {
        let chars: Vec<char> = text.chars().collect();
        let mut at = 0;
        while at < chars.len() {
            let (start, end) = cluster_bounds(&chars, at);
            assert_eq!(prev_cluster_boundary(&chars, end), start, "{label}: from char {end} the step back is to {start}");
            at = end;
        }
    }
}

/// TS3: over every sample joined by hyphens, the forward steps land only on cluster boundaries and each backward step undoes the forward one.
#[test]
fn k0121_ts3_forward_and_back_are_inverse_over_a_mixed_string() {
    let text: String = samples().iter().map(|s| s.1).collect::<Vec<_>>().join("-");
    let chars: Vec<char> = text.chars().collect();
    let mut stops = vec![0];
    let mut at = 0;
    while at < chars.len() {
        at = next_cluster_boundary(&chars, at);
        stops.push(at);
    }
    for pair in stops.windows(2) {
        assert_eq!(prev_cluster_boundary(&chars, pair[1]), pair[0], "back from {} is {}", pair[1], pair[0]);
        let (start, end) = cluster_bounds(&chars, pair[0]);
        assert_eq!((start, end), (pair[0], pair[1]), "the step from {} stays on the cluster", pair[0]);
    }
}

/// K0121 B06: Backspace as Word 365 does it (`scripts/corpus/word_cluster_truth_win.ps1`): a flag loses one regional indicator, a base loses its last combining
/// mark, every other cluster goes whole.
#[test]
fn k0121_b06_backspace_leaves_what_word_leaves() {
    use super::backspace_boundary;
    let c = |s: &str| s.chars().collect::<Vec<char>>();
    // (text after a letter `a`, expected start of the cut)
    let whole = ["\u{845B}\u{E0100}", "\u{1F44D}\u{1F3FD}", "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}", "\u{1F469}\u{1F3FD}\u{200D}\u{1F4BB}", "1\u{FE0F}\u{20E3}", "\u{2764}\u{FE0F}"];
    for s in whole {
        let t = c(&format!("a{s}"));
        assert_eq!(backspace_boundary(&t, t.len()), 1, "{s:?} goes whole");
    }
    for s in ["\u{1F1EF}\u{1F1F5}", "e\u{301}", "\u{304B}\u{3099}"] {
        let t = c(&format!("a{s}"));
        assert_eq!(backspace_boundary(&t, t.len()), t.len() - 1, "{s:?} loses its last character only");
    }
    // A lone character, the start and the end of the text.
    assert_eq!(backspace_boundary(&c("ab"), 2), 1);
    assert_eq!(backspace_boundary(&c("ab"), 0), 0);
    // The caret after a flag pair that follows another flag: the second one loses its last indicator.
    let t = c("\u{1F1EF}\u{1F1F5}\u{1F1FA}\u{1F1F8}");
    assert_eq!(backspace_boundary(&t, 4), 3);
}

/// K0121 R7 / E02: the characters that continue a cluster and open a run join the run of the cluster's first character (the format of the base).
#[test]
fn k0121_e02_a_cluster_across_runs_is_in_the_run_of_its_first_character() {
    use super::move_cluster_tails;
    let run = |texts: &[&str]| -> Option<Vec<String>> {
        let mut t: Vec<String> = texts.iter().map(|s| s.to_string()).collect();
        move_cluster_tails(&mut t).then_some(t)
    };
    assert_eq!(run(&["a\u{845B}", "\u{E0100}b"]).unwrap(), ["a\u{845B}\u{E0100}", "b"]);
    assert_eq!(run(&["\u{1F468}", "\u{200D}\u{1F469}", "x"]).unwrap(), ["\u{1F468}\u{200D}\u{1F469}", "", "x"]);
    assert_eq!(run(&["e", "\u{301}"]).unwrap(), ["e\u{301}", ""]);
    assert_eq!(run(&["\u{1F44D}", "\u{1F3FD}"]).unwrap(), ["\u{1F44D}\u{1F3FD}", ""]);
    assert!(run(&["ab", "cd"]).is_none());
    assert!(run(&["a", "\u{1F44D}"]).is_none());
    // A piece that is no text (a formula, a picture) stops it.
    assert!(run(&["a", "", "\u{301}"]).is_none());
}

/// K0121 A05: the one cluster part against UAX #29 (the extended grapheme clusters of `unicode-segmentation`, which does not call it): every sequence of up to three characters of a
/// set of the kinds that matter (a letter, a kanji, a mark, a selector, a joiner, an emoji and its modifier, a regional indicator, a keycap, a tag, Hangul jamo, CR LF).
/// What differs is listed in the failure, but for the one difference the part has on purpose (below).
#[test]
fn k0121_a05_clusters_agree_with_uax29() {
    use unicode_segmentation::UnicodeSegmentation;
    let set: Vec<char> = vec![
        'a', '\u{845B}', ' ', '\r', '\n', '\u{301}', '\u{3099}', '\u{FE0F}', '\u{FE0E}', '\u{E0100}', '\u{200D}', '\u{1F468}', '\u{1F44D}', '\u{1F3FD}', '\u{2764}', '\u{1F1EF}', '\u{1F1F5}', '\u{20E3}', '1',
        '\u{E0067}', '\u{E007F}', '\u{1100}', '\u{1161}', '\u{11A8}', '\u{AC00}', '\u{0E33}', '\u{094D}', '\u{0915}',
    ];
    let mut differ: Vec<String> = Vec::new();
    let mut seq = vec![0usize; 0];
    let mut count = 0usize;
    for len in 1..=3usize {
        seq.clear();
        seq.resize(len, 0);
        loop {
            let chars: Vec<char> = seq.iter().map(|&i| set[i]).collect();
            let text: String = chars.iter().collect();
            // The part's clusters: cluster_bounds from each start.
            let mut ours: Vec<usize> = Vec::new();
            let mut at = 0;
            while at < chars.len() {
                let (_, end) = cluster_bounds(&chars, at);
                ours.push(end);
                at = end.max(at + 1);
            }
            let mut theirs: Vec<usize> = Vec::new();
            let mut n = 0;
            for g in text.graphemes(true) {
                n += g.chars().count();
                theirs.push(n);
            }
            count += 1;
            // The one difference the part has on purpose: a joiner joins the pictograph after it whatever came before the joiner (UAX #29's GB11 asks for a pictograph there too).
            let pictograph = |c: char| matches!(c, '\u{1F468}' | '\u{1F44D}' | '\u{2764}');
            let joiner_before_emoji = chars.windows(2).enumerate().any(|(i, w)| w[0] == '\u{200D}' && pictograph(w[1]) && (i == 0 || !pictograph(chars[i - 1])));
            // The other: an Indic conjunct (a consonant, a virama, a consonant: UAX #29's GB9c) is two clusters here; the languages of the app have none.
            let conjunct = chars.contains(&'\u{94D}');
            if ours != theirs && !joiner_before_emoji && !conjunct {
                differ.push(format!("{:?} ours {:?} uax29 {:?}", chars.iter().map(|c| format!("{:X}", *c as u32)).collect::<Vec<_>>(), ours, theirs));
            }
            let mut k = len;
            loop {
                if k == 0 {
                    break;
                }
                k -= 1;
                seq[k] += 1;
                if seq[k] < set.len() {
                    break;
                }
                seq[k] = 0;
                if k == 0 {
                    k = usize::MAX;
                    break;
                }
            }
            if k == usize::MAX || (k == 0 && seq[0] == 0) {
                break;
            }
        }
    }
    assert!(differ.is_empty(), "{} of {count} sequences differ from UAX #29, among them {:?}", differ.len(), &differ[..differ.len().min(20)]);
}

/// The half width voiced and semi-voiced marks are characters of their own in Word (Word 365 of this PC, `scripts/corpus/word_cluster_truth_win.ps1`: after ｶﾞ and ﾊﾟ Delete leaves the mark, MoveRight goes one
/// unit, Backspace takes the mark alone), though UAX #29 has them as Extend: they do not join the character before them (GitHub issue #304: 和欧間 stands beside them).
#[test]
fn k0121_the_half_width_voiced_marks_are_characters_of_their_own() {
    for chars in [['\u{FF76}', '\u{FF9E}'], ['\u{FF8A}', '\u{FF9F}']] {
        assert_eq!(cluster_bounds(&chars, 0), (0, 1), "{chars:?}: the base alone");
        assert_eq!(cluster_bounds(&chars, 1), (1, 2), "{chars:?}: the mark alone");
        assert!(!crate::rich_text::joins_previous(Some(chars[0]), chars[1]));
    }
    // The full width mark (U+3099) still joins: Word's Delete takes the pair there.
    assert_eq!(cluster_bounds(&['\u{304B}', '\u{3099}'], 0), (0, 2));
}
