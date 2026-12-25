// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0290: the line feed and the paragraph alignment of the public Ichitaro documents, against Ichitaro 2026's own PDF of each (made on a Windows PC with
//! `scripts/ichitaro/jtd_to_pdf.ps1`). Design: `tasks/doc/test-design/K0290-line-pitch-and-alignment.md`.
//!
//! The documents are not in the repository (`ICHITARO_CORPUS_DIR`, the folder with `sources.tsv`); without it the tests return at once. As in `corpus.rs`,
//! nothing of their content is written here: only file names, counts, positions and values measured on Ichitaro's PDF.
use std::path::PathBuf;

use ibis_doc_model::{Block, FlowAlign, FlowParagraph, FlowRunKind, LineHeight};

const EMU_PER_PT: f64 = 12_700.0;

fn read(name: &str) -> Option<ibis_doc_model::Presentation> {
    let root = PathBuf::from(std::env::var_os("ICHITARO_CORPUS_DIR")?);
    let path = ["corpus", "."].iter().map(|dir| root.join(dir).join(name)).find(|p| p.exists())?;
    Some(ibis_jtd::read(&std::fs::read(path).unwrap()).unwrap())
}

/// The body paragraphs with visible text (not counting white space and the ideographic space), in order: Ichitaro's PDF has a line for each of these.
fn visible_paragraphs(doc: &ibis_doc_model::Presentation) -> Vec<&FlowParagraph> {
    doc.flow
        .as_ref()
        .unwrap()
        .body
        .iter()
        .filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None })
        .filter(|p| {
            p.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Text(t) if t.chars().any(|c| !c.is_whitespace() && c != '\u{3000}')))
        })
        .collect()
}

/// J1: one line of a page is as tall as Ichitaro draws it. Ichitaro's PDF places the baselines of a page on a grid; the pitch below is the commonest
/// distance between neighbouring baselines on its first page (the PDF's coordinates come in steps of 0.12 pt, so a pitch reads ±0.12).
#[test]
fn k0290_j1_the_line_pitch_is_ichitaros() {
    // (file, the pitch on Ichitaro's PDF in pt, lines a page as Ichitaro's document style says)
    let cases = [
        ("mext_go_jp_1242587_007.jtd", 12.60, 61),
        ("mext_go_jp_1242587_023.jtd", 12.60, 61),
        ("wwwcms_pref_fukushima_jp_seizo1reiyo4.jtd", 11.91, 60),
        ("wwwcms_pref_fukushima_jp_seizo1reiyo3.jtd", 11.16, 64),
        ("wwwcms_pref_fukushima_jp_manyuaruhonbun.jtd", 23.67, 30),
        ("pref_aomori_lg_jp_sikin_sesiidou.jtd", 18.78, 41),
    ];
    let mut failures = Vec::new();
    for (name, expected, lines) in cases {
        let Some(doc) = read(name) else { return };
        let pitch = doc.flow.as_ref().unwrap().page.line_pitch.unwrap() as f64 / EMU_PER_PT;
        if (pitch - expected).abs() > 0.15 {
            failures.push(format!("{name}: {pitch:.2} pt, Ichitaro {expected:.2} pt ({lines} lines)"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// J2: a paragraph that has no paragraph format of its own is left-aligned, as Ichitaro draws it; it does not take the centring or the right alignment of the
/// paragraph before. The paragraphs that do have one keep it (the title is centred, the sender is to the right).
#[test]
fn k0290_j2_an_unformatted_paragraph_does_not_take_the_alignment_before() {
    // Ichitaro's PDF, first page. aomori sekaisan: the 1st visible line is at the left margin, the 2nd (the title) is centred on the page, and no later line
    // is centred. alps 102: the 1st (the title) is centred, the 2nd ends at the right margin, the 3rd starts at the left margin.
    let Some(aomori) = read("pref_aomori_lg_jp_sikin_sekaisan.jtd") else { return };
    let paragraphs = visible_paragraphs(&aomori);
    // Ichitaro sets the lines of a paragraph with no alignment of its own to both edges (K0290-oikomi.md O4): a one-line paragraph starts at the left
    // margin either way, so left and both edges both agree with the PDF here.
    assert!(matches!(paragraphs[0].align, FlowAlign::Left | FlowAlign::Justify), "aomori 1st: {:?}", paragraphs[0].align);
    assert_eq!(paragraphs[1].align, FlowAlign::Center, "aomori title");
    let centred: Vec<usize> = paragraphs.iter().enumerate().skip(2).filter(|(_, p)| p.align == FlowAlign::Center).map(|(i, _)| i).collect();
    assert!(centred.is_empty(), "aomori: centred paragraphs after the title: {centred:?}");

    let Some(alps) = read("alps_or_jp_102.jtd") else { return };
    let paragraphs = visible_paragraphs(&alps);
    assert_eq!(paragraphs[0].align, FlowAlign::Center, "alps title");
    assert_eq!(paragraphs[1].align, FlowAlign::Right, "alps sender");
    assert!(matches!(paragraphs[2].align, FlowAlign::Left | FlowAlign::Justify), "alps 3rd: {:?}", paragraphs[2].align);
}

/// J3: a paragraph that has no paragraph format of its own does not take the line feed of the paragraph before. On Ichitaro's PDF of aomori sekaisan every
/// line after the title is on the page's grid (19.28 pt = 40 lines), not on a narrower one.
#[test]
fn k0290_j3_an_unformatted_paragraph_does_not_take_the_line_feed_before() {
    let Some(doc) = read("pref_aomori_lg_jp_sikin_sekaisan.jtd") else { return };
    let pitch = doc.flow.as_ref().unwrap().page.line_pitch.unwrap();
    assert!((pitch as f64 / EMU_PER_PT - 19.28).abs() <= 0.15, "aomori pitch {}", pitch as f64 / EMU_PER_PT);
    let narrower: Vec<(usize, LineHeight)> = visible_paragraphs(&doc)
        .iter()
        .enumerate()
        .skip(2)
        .filter(|(_, p)| match p.line {
            LineHeight::Exact(v) | LineHeight::AtLeast(v) => v < pitch - 635,
            LineHeight::Auto(_) => false,
        })
        .map(|(i, p)| (i, p.line))
        .collect();
    assert!(narrower.is_empty(), "aomori: paragraphs after the title on a narrower feed than the page's {pitch} EMU: {narrower:?}");
}

/// K0290 S1 (`tasks/doc/test-design/K0290-run-face-and-scale.md`): characters Ichitaro draws at half their width are read at half their width. On Ichitaro's PDF
/// of seizo2yo, page 5, the labels of the applicant's name are 10.8 pt characters 5.28 pt wide (a horizontal scale of 50 %).
#[test]
fn k0290_s1_half_width_characters_keep_their_scale() {
    let Some(doc) = read("wwwcms_pref_fukushima_jp_seizo2yo.jtd") else { return };
    let half: usize = doc
        .flow
        .as_ref()
        .unwrap()
        .body
        .iter()
        .flat_map(|b| match b {
            Block::Paragraph(p) => vec![p],
            Block::Table(t) => t.rows.iter().flat_map(|r| r.cells.iter()).flat_map(|c| c.blocks.iter()).filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect(),
        })
        .flat_map(|p| p.runs.iter())
        .filter(|r| r.style.scale == 50 && matches!(&r.kind, FlowRunKind::Text(t) if !t.trim().is_empty()))
        .count();
    assert!(half >= 3, "seizo2yo: runs drawn at 50 % width: {half}");
}

/// K0290 S4 (`tasks/doc/test-design/K0290-run-face-and-scale.md`): characters Ichitaro scales both across and up (properties 4 and 5 both 66 %) are smaller
/// characters, not narrower ones. On Ichitaro's PDF of aomori R3 sikin seidou, 30 characters are 6.48 pt (9.96 pt at 66 %, within the PDF's 0.12 pt
/// steps) and as wide as they are tall (no run keeps the 66 % as a horizontal scale only).
#[test]
fn k0290_s4_characters_scaled_both_ways_are_smaller() {
    let Some(doc) = read("pref_aomori_lg_jp_R3_sikin_seidou.jtd") else { return };
    let runs: Vec<(u32, u32)> = doc
        .flow
        .as_ref()
        .unwrap()
        .body
        .iter()
        .flat_map(|b| match b {
            Block::Paragraph(p) => vec![p],
            Block::Table(t) => t.rows.iter().flat_map(|r| r.cells.iter()).flat_map(|c| c.blocks.iter()).filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect(),
        })
        .flat_map(|p| p.runs.iter())
        .filter(|r| matches!(&r.kind, FlowRunKind::Text(t) if !t.trim().is_empty()))
        .map(|r| (r.style.size, r.style.scale))
        .collect();
    // Against the body size as read (the commonest run size), so that this test does not also hold the body size (Ichitaro draws the body at 9.96 pt).
    let mut sizes = std::collections::BTreeMap::new();
    for (size, _) in &runs {
        *sizes.entry(*size).or_insert(0) += 1;
    }
    let body = *sizes.iter().max_by_key(|(_, n)| **n).unwrap().0 as f64;
    let small = runs.iter().filter(|(size, _)| (*size as f64 / body - 0.66).abs() <= 0.02).count();
    assert!(small >= 2, "aomori seidou: runs at 66 % of the body size {body}: {small} of {runs:?}");
    let narrowed: Vec<_> = runs.iter().filter(|(_, scale)| *scale == 66).collect();
    assert!(narrowed.is_empty(), "aomori seidou: runs scaled both ways drawn only narrower: {narrowed:?}");
}

/// K0290 Z1 (`tasks/doc/test-design/K0290-body-size.md`): the body is read at the size Ichitaro draws it. The size is the commonest size of the runs with
/// text; Ichitaro's PDF gives sizes in steps of 0.12 pt, so a size within 0.12 pt of the PDF's agrees.
#[test]
fn k0290_z1_the_body_is_read_at_ichitaros_size() {
    // (file, the body size on Ichitaro's PDF in pt)
    let cases = [
        ("police_pref_hokkaido_lg_jp_4-2.jtd", 9.96),
        ("police_pref_hokkaido_lg_jp_5-2.jtd", 9.96),
        ("pref_aomori_lg_jp_sikin_sekaisan.jtd", 9.96),
        ("police_pref_hokkaido_lg_jp_sin-torisage.jtd", 11.16),
        ("pref_saitama_lg_jp_11768.jtd", 9.72),
        ("pref_saitama_lg_jp_11761.jtd", 9.72),
    ];
    let mut failures = Vec::new();
    for (name, expected) in cases {
        let Some(doc) = read(name) else { return };
        let mut sizes = std::collections::BTreeMap::new();
        for p in visible_paragraphs(&doc) {
            for r in &p.runs {
                if matches!(&r.kind, FlowRunKind::Text(t) if !t.trim().is_empty()) {
                    *sizes.entry(r.style.size).or_insert(0usize) += 1;
                }
            }
        }
        let body = *sizes.iter().max_by_key(|(_, n)| **n).unwrap().0 as f64 / 100.0;
        if (body - expected).abs() > 0.12 + 1e-9 {
            failures.push(format!("{name}: {body:.2} pt, Ichitaro {expected:.2} pt"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// K0290 O4 (`tasks/doc/test-design/K0290-oikomi.md`): a paragraph with no alignment of its own is set to both edges, as Ichitaro sets it. On Ichitaro's PDF of
/// mhlw y-5 every line of the body but the last of a paragraph reaches the right margin (537.3 pt).
#[test]
fn k0290_o4_an_unaligned_paragraph_is_set_to_both_edges() {
    let Some(doc) = read("mhlw_go_jp_y-5.jtd") else { return };
    let paragraphs = visible_paragraphs(&doc);
    let justified = paragraphs.iter().filter(|p| p.align == FlowAlign::Justify).count();
    let left = paragraphs.iter().filter(|p| p.align == FlowAlign::Left).count();
    assert!(justified > 0 && left == 0, "mhlw y-5: {justified} paragraphs to both edges, {left} to the left");
}

/// K0290 P1 (`tasks/doc/test-design/K0290-page-style.md`): the body is set with the page style Ichitaro applies to it, not with the document style. On
/// Ichitaro's PDF: the pitch of the lines (from the page style's lines a page), the left edge of the text (its left margin) and the body size.
#[test]
fn k0290_p1_the_body_is_set_with_its_page_style() {
    // (file, line pitch pt, left margin pt, body size pt) on Ichitaro's PDF
    let cases = [
        ("houmukyoku_moj_go_jp_001188748.jtd", 16.59, 56.7, 10.44),
        ("houmukyoku_moj_go_jp_001188793.jtd", 15.93, 56.7, 10.44),
        ("dokyoi_pref_hokkaido_lg_jp_iburimoderu.jtd", 11.47, 42.5, 10.44),
        ("pref_fukushima_lg_jp_458073.jtd", 16.56, 70.9, 10.44),
    ];
    let mut failures = Vec::new();
    for (name, pitch, left, size) in cases {
        let Some(doc) = read(name) else { return };
        let page = &doc.flow.as_ref().unwrap().page;
        let got_pitch = page.line_pitch.map_or(0.0, |p| p as f64 / EMU_PER_PT);
        let got_left = page.left as f64 / EMU_PER_PT;
        let mut sizes = std::collections::BTreeMap::new();
        for p in visible_paragraphs(&doc) {
            for r in &p.runs {
                if matches!(&r.kind, FlowRunKind::Text(t) if !t.trim().is_empty()) {
                    *sizes.entry(r.style.size).or_insert(0usize) += 1;
                }
            }
        }
        let got_size = *sizes.iter().max_by_key(|(_, n)| **n).unwrap().0 as f64 / 100.0;
        if (got_pitch - pitch).abs() > 0.15 || (got_left - left).abs() > 0.5 || (got_size - size).abs() > 0.12 + 1e-9 {
            failures.push(format!(
                "{name}: pitch {got_pitch:.2} (Ichitaro {pitch:.2}), left {got_left:.1} ({left:.1}), size {got_size:.2} ({size:.2}) pt"
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// K0290 M1 (`tasks/doc/test-design/K0290-margin-mask.md`): the document style's margins are read whatever items its mask carries, so the text starts at
/// the left margin Ichitaro draws it at (the leftmost text on the first page of Ichitaro's PDF, in mm; a margin within 0.5 mm agrees).
#[test]
fn k0290_m1_the_margins_are_read_whatever_the_mask() {
    // (file, the left margin on Ichitaro's PDF in mm)
    let cases = [
        ("houmukyoku_moj_go_jp_001320191.jtdc", 20.0),
        ("police_pref_hokkaido_lg_jp_sin-kei.jtd", 17.0),
        ("pref_aomori_lg_jp_kifukojo.jtd", 20.0),
        ("pref_aomori_lg_jp_sikin_segiinsinaituti.jtd", 17.6),
        ("pref_fukushima_lg_jp_458040.jtd", 24.0),
    ];
    let mut failures = Vec::new();
    for (name, expected) in cases {
        let Some(doc) = read(name) else { return };
        let left = doc.flow.as_ref().unwrap().page.left as f64 / 36_000.0;
        if (left - expected).abs() > 0.5 {
            failures.push(format!("{name}: {left:.1} mm, Ichitaro {expected:.1} mm"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// K0290 L1 (`tasks/doc/test-design/K0290-left-edge.md`): a document with no body of its own and no sheet in front is laid out with the page of the sheet
/// whose text it shows, not the root's. Ichitaro's PDF of fukushima 458070 starts the text 25 mm from the left and 20 mm from the top (the sheet's
/// DocumentViewStyles); the root's says 30 mm all round.
#[test]
fn k0290_l1_the_page_of_the_sheet_shown() {
    let Some(doc) = read("pref_fukushima_lg_jp_458070.jtd") else { return };
    let page = &doc.flow.as_ref().unwrap().page;
    let (left, top) = (page.left as f64 / 36_000.0, page.top as f64 / 36_000.0);
    assert!((left - 25.0).abs() <= 0.3 && (top - 20.0).abs() <= 0.3, "458070: left {left:.1} mm, top {top:.1} mm (Ichitaro 25.0, 20.0)");
}

/// K0290 L2 (`tasks/doc/test-design/K0290-left-edge.md`): an indent of a paragraph format (0x26) is signed. fukushima 509546 has a first line indent of
/// 65043 (−4.93 mm as a signed 16-bit value); read unsigned it is 650 mm and the first character of the line falls off the page. Ichitaro starts the line at
/// the text's left edge: no line starts left of it or beyond the text area.
#[test]
fn k0290_l2_an_indent_is_signed() {
    let Some(doc) = read("pref_fukushima_lg_jp_509546.jtd") else { return };
    let flow = doc.flow.as_ref().unwrap();
    let width = flow.page.size.width - flow.page.left - flow.page.right;
    let bad: Vec<_> = visible_paragraphs(&doc)
        .iter()
        .enumerate()
        .filter(|(_, p)| p.left + p.first_line < 0 || p.left + p.first_line >= width)
        .map(|(i, p)| format!("paragraph {i}: left {} first {} EMU", p.left, p.first_line))
        .collect();
    assert!(bad.is_empty(), "509546: {bad:#?}");
}

/// K0290 W2 (`tasks/doc/test-design/K0290-right-margin.md`): a document style whose 0x1002 has no right margin (bit 6) is set with the right margin
/// Ichitaro uses then. Ichitaro's PDFs of the documents without one end the text 70.9 pt (25 mm) from the right edge; tokushima 510969's 0x1002 is
/// `00 b8 | 0bb8 0bb8 09c4 0bb8` (top 30, bottom 30, left 25 mm and bit 7, no right).
#[test]
fn k0290_w2_a_missing_right_margin_is_ichitaros() {
    for name in ["pref_tokushima_lg_jp_510969.jtd", "mext_go_jp_1242587_003.jtd", "alps_or_jp_127.jtd"] {
        let Some(doc) = read(name) else { continue };
        let right = doc.flow.as_ref().unwrap().page.right as f64 / 36_000.0;
        assert!((right - 25.0).abs() <= 0.3, "{name}: right margin {right:.1} mm (Ichitaro 25.0)");
    }
}
