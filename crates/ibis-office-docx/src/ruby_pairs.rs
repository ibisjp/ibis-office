// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The pairs of the ルビ dialog (GitHub issue #380): the base text cut into pairs of a base and its ruby, the ruby that a pair gets from the
//! readings of the system (R14), and the splitting (R16, R17) and joining (R18) of pairs. No UI here: the dialog (`ruby_panel.rs`) keeps the
//! pairs and draws them.

/// The オフセット the file holds (whole points; the document variable [`crate::ruby_panel::OFFSET_VARIABLE`]), `None` when it has none or its value is not a whole number
/// from 0 to [`crate::ruby_panel::OFFSET_LIMIT`] (R39). It is a value of the document, not of a field of the dialog, so it is read here and not in the dialog's file.
pub fn file_offset(doc: &ibis_doc_model::FlowDocument) -> Option<i32> {
    doc.doc_variables.get(crate::ruby_panel::OFFSET_VARIABLE)?.trim().parse::<i32>().ok().filter(|v| (0..=crate::ruby_panel::OFFSET_LIMIT as i32).contains(v))
}

/// A base and its ruby (empty: the base is plain text). `kept`: the pair is a ruby the document already had (its size, raise, alignment and
/// typeface go with it when only the dialog's other pairs are changed).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RubyPair {
    pub base: String,
    pub ruby: String,
}

impl RubyPair {
    pub fn new(base: impl Into<String>, ruby: impl Into<String>) -> Self {
        Self { base: base.into(), ruby: ruby.into() }
    }
}

/// Whether `c` takes ruby by itself: a kanji (CJK ideographs and their extensions, the compatibility ideographs) or 々 〆 〇 ヶ (written with kanji).
pub fn is_kanji(c: char) -> bool {
    matches!(c, '\u{3005}' | '\u{3006}' | '\u{3007}' | '\u{30F6}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3134F}')
}

/// Whether `c` is hiragana (the okurigana after a kanji: 戦[った]).
fn is_hiragana(c: char) -> bool {
    matches!(c, '\u{3041}'..='\u{309F}')
}

/// `text` cut into pairs: each run of kanji is a pair whose ruby is its reading, everything else is a pair without ruby (R14). The reading of a run
/// is asked of `reading` with the hiragana after it (the okurigana, 戦った): the reading of the whole, less that okurigana at its end, is the
/// run's (戦: たたか). `reading` answers `None` where it has none (no reading on this system, D9): the run's ruby is then empty, for the user to type.
pub fn pairs_of(text: &str, reading: &dyn Fn(&str) -> Option<String>) -> Vec<RubyPair> {
    let chars: Vec<char> = text.chars().collect();
    let mut pairs = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let kanji = is_kanji(chars[i]);
        let mut j = i;
        while j < chars.len() && is_kanji(chars[j]) == kanji {
            j += 1;
        }
        let base: String = chars[i..j].iter().collect();
        if kanji {
            let okurigana: String = chars[j..].iter().take_while(|c| is_hiragana(**c)).collect();
            let ruby = reading(&format!("{base}{okurigana}"))
                .and_then(|r| r.strip_suffix(okurigana.as_str()).map(str::to_string))
                .filter(|r| !r.is_empty())
                .or_else(|| (!okurigana.is_empty()).then(|| reading(&base)).flatten())
                .unwrap_or_default();
            pairs.push(RubyPair::new(base, ruby));
        } else {
            match pairs.last_mut() {
                Some(last) if last.ruby.is_empty() && !last.base.chars().any(is_kanji) => last.base.push_str(&base),
                _ => pairs.push(RubyPair::new(base, String::new())),
            }
        }
        i = j;
    }
    pairs
}

/// Split pair `index` after `base_at` characters of its base (R17, the 分割 of the preview's context menu). The ruby is cut where the readings of the two
/// halves say (D2 A: the reading of the first half is the start of the ruby), else in proportion to the characters (D2 B). `None` when there is
/// nothing on one side.
pub fn split_at_base(pairs: &mut Vec<RubyPair>, index: usize, base_at: usize, reading: &dyn Fn(&str) -> Option<String>) -> Option<()> {
    let pair = pairs.get(index)?.clone();
    let base: Vec<char> = pair.base.chars().collect();
    if base_at == 0 || base_at >= base.len() {
        return None;
    }
    let (first, second): (String, String) = (base[..base_at].iter().collect(), base[base_at..].iter().collect());
    let ruby: Vec<char> = pair.ruby.chars().collect();
    let ruby_at = reading(&first)
        .map(|r| r.chars().count())
        .filter(|&n| n > 0 && n < ruby.len() && pair.ruby.starts_with(&reading(&first).unwrap_or_default()))
        .unwrap_or_else(|| ((ruby.len() * base_at) as f32 / base.len() as f32).round() as usize)
        .min(ruby.len());
    pairs[index] = RubyPair::new(first, ruby[..ruby_at].iter().collect::<String>());
    pairs.insert(index + 1, RubyPair::new(second, ruby[ruby_at..].iter().collect::<String>()));
    Some(())
}

/// Split pair `index` at `ruby_at` characters of its ruby (R16, Shift+Enter in the ruby field). The base is cut where its reading says (D1 A: the
/// shortest start of the base whose reading is the ruby's first part), else in proportion to the characters (D1 B). `None` at either end of the ruby,
/// or for a base of one character.
pub fn split_at_ruby(pairs: &mut Vec<RubyPair>, index: usize, ruby_at: usize, reading: &dyn Fn(&str) -> Option<String>) -> Option<()> {
    let pair = pairs.get(index)?.clone();
    let base: Vec<char> = pair.base.chars().collect();
    let ruby: Vec<char> = pair.ruby.chars().collect();
    if ruby_at == 0 || ruby_at >= ruby.len() || base.len() < 2 {
        return None;
    }
    let first_ruby: String = ruby[..ruby_at].iter().collect();
    let base_at = (1..base.len())
        .find(|&k| reading(&base[..k].iter().collect::<String>()).is_some_and(|r| r == first_ruby))
        .unwrap_or_else(|| (((base.len() * ruby_at) as f32 / ruby.len() as f32).round() as usize).clamp(1, base.len() - 1));
    pairs[index] = RubyPair::new(base[..base_at].iter().collect::<String>(), first_ruby);
    pairs.insert(index + 1, RubyPair::new(base[base_at..].iter().collect::<String>(), ruby[ruby_at..].iter().collect::<String>()));
    Some(())
}

/// Join pairs `first..=last` into one (R18, 結合): the bases and the rubies one after the other (a pair without ruby adds its base only, D12 A).
pub fn join(pairs: &mut Vec<RubyPair>, first: usize, last: usize) -> Option<()> {
    if first >= last || last >= pairs.len() {
        return None;
    }
    let joined = pairs.drain(first..=last).fold(RubyPair::default(), |mut a, p| {
        a.base.push_str(&p.base);
        a.ruby.push_str(&p.ruby);
        a
    });
    pairs.insert(first, joined);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::{join, pairs_of, split_at_base, split_at_ruby, RubyPair};

    /// A reading for the tests (what an IME answers for these words; `None` for anything else).
    fn reading(s: &str) -> Option<String> {
        let r = match s {
            "徳川家康" => "とくがわいえやす",
            "徳川" => "とくがわ",
            "家康" => "いえやす",
            "豊臣秀吉" => "とよとみひでよし",
            "戦った" => "たたかった",
            "戦" => "せん",
            "人々" => "ひとびと",
            "走る" => "はしる",
            "東京" => "とうきょう",
            "漢字" => "かんじ",
            _ => return None,
        };
        Some(r.to_string())
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<RubyPair> {
        list.iter().map(|(b, r)| RubyPair::new(*b, *r)).collect()
    }

    #[test]
    fn docx_issue380_t22_the_sentence_gets_its_readings() {
        assert_eq!(
            pairs_of("徳川家康は豊臣秀吉と戦った", &reading),
            pairs(&[("徳川家康", "とくがわいえやす"), ("は", ""), ("豊臣秀吉", "とよとみひでよし"), ("と", ""), ("戦", "たたか"), ("った", "")])
        );
    }

    #[test]
    fn docx_issue380_t23_edges_of_the_readings() {
        assert_eq!(pairs_of("人々が走る", &reading), pairs(&[("人々", "ひとびと"), ("が", ""), ("走", "はし"), ("る", "")]));
        assert_eq!(pairs_of("東京タワー", &reading), pairs(&[("東京", "とうきょう"), ("タワー", "")]));
        assert_eq!(pairs_of("ABC漢字", &reading), pairs(&[("ABC", ""), ("漢字", "かんじ")]));
        assert_eq!(pairs_of("鬱金", &reading), pairs(&[("鬱金", "")]));
        // No reading on this system (D9 A): each run of kanji is a pair of its own, its ruby empty.
        assert_eq!(pairs_of("徳川家康は豊臣", &|_| None), pairs(&[("徳川家康", ""), ("は", ""), ("豊臣", "")]));
    }

    /// T25: the real Microsoft IME of this PC gives the sentence the same pairs as the test's readings (`ruby_reading`, IFELanguage).
    #[cfg(windows)]
    #[test]
    fn docx_issue380_t25_the_windows_ime_reads_the_sentence() {
        let got = pairs_of("徳川家康は豊臣秀吉と戦った", &crate::ruby_reading::reading);
        if got.iter().all(|p| p.ruby.is_empty()) {
            eprintln!("skipped: no Japanese IME on this PC");
            return;
        }
        assert_eq!(got, pairs(&[("徳川家康", "とくがわいえやす"), ("は", ""), ("豊臣秀吉", "とよとみひでよし"), ("と", ""), ("戦", "たたか"), ("った", "")]));
    }

    #[test]
    fn docx_issue380_t40_t44_t46_split_and_join() {
        let mut p = pairs(&[("徳川家康", "とくがわいえやす")]);
        assert!(split_at_ruby(&mut p, 0, 4, &reading).is_some());
        assert_eq!(p, pairs(&[("徳川", "とくがわ"), ("家康", "いえやす")]));
        assert!(join(&mut p, 0, 1).is_some());
        assert_eq!(p, pairs(&[("徳川家康", "とくがわいえやす")]));
        assert!(split_at_base(&mut p, 0, 2, &reading).is_some());
        assert_eq!(p, pairs(&[("徳川", "とくがわ"), ("家康", "いえやす")]));
        // Without readings: in proportion (D1 B, D2 B).
        let mut p = pairs(&[("徳川家康", "とくがわいえやす")]);
        assert!(split_at_base(&mut p, 0, 1, &|_| None).is_some());
        assert_eq!(p, pairs(&[("徳", "とく"), ("川家康", "がわいえやす")]));
        // T41, T45: the ends and a pair of one character are not split.
        let mut p = pairs(&[("徳川家康", "とくがわいえやす"), ("戦", "たたか")]);
        assert!(split_at_ruby(&mut p, 0, 0, &reading).is_none());
        assert!(split_at_ruby(&mut p, 0, 8, &reading).is_none());
        assert!(split_at_base(&mut p, 0, 0, &reading).is_none());
        assert!(split_at_base(&mut p, 0, 4, &reading).is_none());
        assert!(split_at_base(&mut p, 1, 1, &reading).is_none());
        assert!(split_at_ruby(&mut p, 1, 2, &reading).is_none());
        // T47 (D12 A): a pair without ruby joins with its base only.
        let mut p = pairs(&[("家康", "いえやす"), ("は", "")]);
        assert!(join(&mut p, 0, 1).is_some());
        assert_eq!(p, pairs(&[("家康は", "いえやす")]));
    }
}
