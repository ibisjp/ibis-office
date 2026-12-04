// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0121 E04 and E05 (tasks/doc/test-design/K0121.md): a character cluster counts as one character in the layouts that count characters. Word's measurement
//! (`scripts/corpus/word_layout_cluster_truth_win.ps1`, `tasks/doc/test-design/K0121-office-layout-truth.tsv`): in a text of あ + sample + い + う the letter after
//! the sample stands where it stands after the sample's base alone, in normal text, on a character grid, distributed, with character spacing and in vertical
//! text (an IVS or a variation selector, a combining mark, a skin tone). The tests are watches: the same text laid out with the base alone and with the cluster
//! must put the following letters at the same places. (A ZWJ family and a flag are drawn by the emoji font, not as their base: not compared.)
use super::flow_layout::{Item, Pagination};
use super::issue179_180_rest_tests::{make, mincho, near, pages_of};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0121_e04_grid_pitch_counts_a_cluster_as_one_character", grid),
        ("docx::k0121_e04_distributed_line_counts_a_cluster_as_one_character", distribute),
        ("docx::k0121_e04_character_spacing_is_added_once_to_a_cluster", spacing),
        ("docx::k0121_e04_a_cluster_has_the_width_of_its_base", plain),
        ("docx::k0121_e05_vertical_text_counts_a_cluster_as_one_character", vertical),
    ]
}

/// The clusters measured: (the base alone, the cluster) in a typeface that has the base.
const PAIRS: [(&str, &str); 5] = [
    ("\u{845b}", "\u{845b}\u{e0100}"),
    ("\u{845b}", "\u{845b}\u{fe00}"),
    ("\u{304b}", "\u{304b}\u{3099}"),
    ("e", "e\u{301}"),
    ("\u{1f44d}", "\u{1f44d}\u{1f3fd}"),
];

/// Where `c` is drawn first: (x, y), whatever the item (horizontal or turned vertical).
fn place(p: &Pagination, c: char) -> (f32, f32) {
    p.pages[0]
        .items
        .iter()
        .find_map(|it| match it {
            Item::Text { x, y, text, offsets, .. } => text.chars().position(|ch| ch == c).and_then(|i| offsets.get(i)).map(|o| (x + o, *y)),
            Item::Turned { x, y, text, .. } | Item::Scaled { x, y, text, .. } if text.chars().next() == Some(c) => Some((*x, *y)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{c} is not drawn"))
}

/// The letters after the sample, laid out by `body_of(sample)` with the section's extra XML `section`: the plain base and the cluster put them in the same places.
fn same_places(name: &str, section: &str, ppr: &str, rpr: &str) {
    for (i, (base, cluster)) in PAIRS.iter().enumerate() {
        let lay = |what: &str, sample: &str| {
            let body = format!(r#"<w:p><w:pPr>{ppr}</w:pPr><w:r><w:rPr>{rpr}</w:rPr><w:t>あ{sample}いう</w:t></w:r></w:p>"#);
            pages_of(&make(&format!("k0121-{name}-{i}-{what}"), &mincho(), 40, section, &body))
        };
        let (a, b) = (lay("base", base), lay("cluster", cluster));
        for c in ['い', 'う'] {
            let (pa, pb) = (place(&a, c), place(&b, c));
            near(pb.0, pa.0, 0.3, &format!("{name}: x of {c} after {cluster:?} against after {base:?}"));
            near(pb.1, pa.1, 0.3, &format!("{name}: y of {c} after {cluster:?} against after {base:?}"));
        }
    }
}

fn plain() {
    same_places("plain", "", r#"<w:jc w:val="left"/>"#, "");
}

fn grid() {
    same_places("grid", r#"<w:docGrid w:type="snapToChars" w:linePitch="360" w:charSpace="4096"/>"#, r#"<w:jc w:val="left"/>"#, "");
}

fn distribute() {
    same_places("distribute", "", r#"<w:jc w:val="distribute"/>"#, "");
}

fn spacing() {
    same_places("spacing", "", r#"<w:jc w:val="left"/>"#, r#"<w:spacing w:val="100"/>"#);
}

fn vertical() {
    same_places("vertical", r#"<w:textDirection w:val="tbRl"/>"#, r#"<w:jc w:val="left"/>"#, "");
}
