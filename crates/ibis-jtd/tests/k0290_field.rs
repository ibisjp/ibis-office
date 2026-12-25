// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0290: the characters of the fields (the record `R0x0 [0, 7, width, kind, 0]` and the inline `I[0,3]` after it) and of the layout boxes, against Ichitaro
//! 2026's own PDF of each document. Design: `tasks/doc/test-design/K0290-field-text.md` (F3).
//!
//! The documents are not in the repository (`ICHITARO_CORPUS_DIR`, the folder with `sources.tsv`); without it the tests return at once. As in `corpus.rs`,
//! nothing of their content is written here: only file names, counts and values measured on Ichitaro's PDF.
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use ibis_jtd::{DecodedText, RecordKind};

fn corpus() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("ICHITARO_CORPUS_DIR")?))
}

/// The files of the corpus, in order (the folder `corpus` of `ICHITARO_CORPUS_DIR`, or that folder itself).
fn files() -> Option<Vec<PathBuf>> {
    let root = corpus()?;
    let dir = if root.join("corpus").is_dir() { root.join("corpus") } else { root };
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "jtd" || e == "jtdc")).collect();
    files.sort();
    Some(files)
}

fn data(name: &str) -> Option<Vec<u8>> {
    let root = corpus()?;
    let path = ["corpus", "."].iter().map(|dir| root.join(dir).join(name)).find(|p| p.exists())?;
    Some(std::fs::read(path).unwrap())
}

/// The fields of a text: (index of the record, width, kind, the range of the inline's text).
fn fields(text: &DecodedText) -> Vec<(usize, u16, u16, std::ops::Range<usize>)> {
    let mut result = Vec::new();
    for (index, record) in text.records.iter().enumerate() {
        let RecordKind::Record { class: 0, payload } = &record.kind else { continue };
        let p = &text.units[payload.clone()];
        if p.len() != 5 || p[0] != 0 || p[1] != 7 || p[4] != 0 {
            continue;
        }
        if let Some(RecordKind::Inline { selector: [0, 3], text: inline }) = text.records.get(index + 1).map(|r| &r.kind) {
            result.push((index, p[2], p[3], inline.clone()));
        }
    }
    result
}

/// The characters that show in the HTML of what was read (white space and the ideographic space left out), as `corpus.rs` counts them.
fn shown(data: &[u8]) -> String {
    let html = ibis_jtd::export_html(&ibis_jtd::read(data).unwrap()).unwrap();
    let mut shown = String::new();
    let mut in_tag = false;
    for c in String::from_utf8_lossy(&html).chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag && !c.is_whitespace() && c != '\u{3000}' => shown.push(c),
            _ => {}
        }
    }
    shown
}

/// F3 (the records): how many fields the corpus has, of which kind, and in how many documents; each is followed by its inline `I[0,3]`, and the
/// 1st and 5th values are always 0. The kinds are two: 0x20d and 0x21d (they differ in bit 4, the unit of the width: see F3 (the width)).
#[test]
fn k0290_f3_the_fields_of_the_corpus() {
    let Some(files) = files() else { return };
    let mut kinds: BTreeMap<u16, (usize, BTreeSet<String>)> = BTreeMap::new();
    let mut not_followed = 0;
    let mut with_record = BTreeSet::new();
    for path in files {
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let Ok(text) = ibis_jtd::inspect(&std::fs::read(&path).unwrap()) else { continue };
        for (index, record) in text.records.iter().enumerate() {
            if let RecordKind::Record { class: 0, payload } = &record.kind {
                let p = &text.units[payload.clone()];
                if p.len() == 5 && p[1] == 7 && !matches!(text.records.get(index + 1).map(|r| &r.kind), Some(RecordKind::Inline { selector: [0, 3], .. })) {
                    not_followed += 1;
                }
            }
        }
        for (_, _, kind, inline) in fields(&text) {
            let entry = kinds.entry(kind).or_default();
            entry.0 += 1;
            entry.1.insert(name.clone());
            if text.units[inline].contains(&0x1c) {
                with_record.insert(name.clone());
            }
        }
    }
    let counts: Vec<(u16, usize, usize)> = kinds.iter().map(|(kind, (n, docs))| (*kind, *n, docs.len())).collect();
    let all: BTreeSet<&String> = kinds.values().flat_map(|(_, docs)| docs).collect();
    eprintln!("fields: {counts:?}, documents {}, with a format record in the text {}", all.len(), with_record.len());
    assert_eq!(not_followed, 0);
    assert_eq!(counts, vec![(0x20d, 3480, 146), (0x21d, 101, 18)]);
    assert_eq!(with_record.len(), 7);
}

/// F3 (the width): the 2nd value is the width Ichitaro sets the field's characters in (they are spread to fill it, 均等割付); the kind says its
/// unit. Kind 0x21d: 1/100 mm. Kind 0x20d: 1/10 of a half column of the page's character grid (120 = 6 columns). Measured on Ichitaro's PDFs:
/// from the left of the first character to the right of the last.
#[test]
fn k0290_f3_the_width_of_a_field_is_its_second_value() {
    // (file, the field's place among the document's fields, width on Ichitaro's PDF in pt)
    let mm = |pt: f64| pt * 25.4 / 72.0;
    let cases = [
        ("pref_fukushima_lg_jp_458040.jtd", 0, 361.1 - 240.0),
        ("pref_fukushima_lg_jp_458040.jtd", 1, 194.8 - 68.0),
        ("pref_fukushima_lg_jp_458040.jtd", 2, 363.5 - 293.3),
    ];
    for (name, at, width) in cases {
        let Some(data) = data(name) else { return };
        let text = ibis_jtd::inspect(&data).unwrap();
        let (_, value, kind, _) = fields(&text)[at].clone();
        assert_eq!(kind, 0x21d, "{name} {at}");
        assert!((f64::from(value) / 100.0 - mm(width)).abs() < 0.25, "{name} {at}: {value} against {:.2} mm", mm(width));
    }
    // 法務局 001188799: its grid's column is 12.04 pt (the step of the characters of its plain lines) and the characters are 10.44 pt; a field of
    // n columns ends a column's spacing short of n columns. Its three fields are 80.8 pt to 151.4 pt.
    let Some(data) = data("houmukyoku_moj_go_jp_001188799.jtd") else { return };
    let text = ibis_jtd::inspect(&data).unwrap();
    let found = fields(&text);
    assert_eq!(found.len(), 3);
    for (_, value, kind, _) in found {
        assert_eq!(kind, 0x20d);
        let columns = f64::from(value) / 20.0;
        let width = columns * 12.04 - (12.04 - 10.44);
        assert!((width - (151.4 - 80.8)).abs() < 0.5, "{value}: {width:.1} pt");
    }
}

/// F3 (the text): the characters of a field whose text opens with a format record of its own are read (the record left out): as many characters
/// show as Ichitaro draws.
#[test]
fn k0290_f3_the_characters_of_the_fields_show() {
    // (file, the characters on Ichitaro's PDF without white space)
    for (name, ichitaro) in [("houmukyoku_moj_go_jp_001188799.jtd", 247)] {
        let Some(data) = data(name) else { return };
        let count = shown(&data).chars().count();
        assert!(count >= ichitaro, "{name}: {count} characters, Ichitaro {ichitaro}");
    }
    // Each field with a format record in its text: its characters (the record left out) are in what was read.
    let Some(files) = files() else { return };
    let mut checked = 0;
    for path in files {
        let data = std::fs::read(&path).unwrap();
        let Ok(text) = ibis_jtd::inspect(&data) else { continue };
        let found: Vec<String> = fields(&text)
            .into_iter()
            .filter(|(_, _, _, inline)| text.units[inline.clone()].contains(&0x1c))
            .map(|(_, _, _, inline)| {
                let units = &text.units[inline];
                // The characters of the text, without its records and the openings of fields in it (all 9 hold one record and nothing after
                // it but characters and an opening).
                let mut at = 0;
                let mut kept = Vec::new();
                while at < units.len() {
                    match units[at] {
                        0x1c if units[at + 1] == 1 => at += 7,
                        0x1c => at += usize::from(units[at + 2]),
                        unit => {
                            kept.push(unit);
                            at += 1;
                        }
                    }
                }
                String::from_utf16_lossy(&kept).chars().filter(|c| !c.is_whitespace() && *c != '\u{3000}').collect()
            })
            .collect();
        if found.is_empty() {
            continue;
        }
        let shown = shown(&data);
        for field in found {
            checked += 1;
            assert!(shown.contains(&field), "{}: a field's {} characters", path.display(), field.chars().count());
        }
    }
    assert_eq!(checked, 9);
}

/// F1 (458040): the layout boxes drawn twice (a form on two pages, the second a copy of the first group of boxes) are each read: as many
/// characters show as Ichitaro draws (the boxes of each group at their places, `K0290-paragraph-frames.md` N2).
#[test]
fn k0290_f1_the_boxes_drawn_twice_show() {
    // (file, the characters on Ichitaro's PDF without white space)
    let (name, ichitaro) = ("pref_fukushima_lg_jp_458040.jtd", 1040);
    let Some(data) = data(name) else { return };
    let count = shown(&data).chars().count();
    assert!(count >= ichitaro, "{name}: {count} characters, Ichitaro {ichitaro}");
}
