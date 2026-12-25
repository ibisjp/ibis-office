// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400, the pages of 0.8.14 (`tasks/doc/test-design/K0192-pages-of-0814.md`): the space before the first paragraph of a section, a thick rule between rows,
//! and a typeface under another name (`w:altName`). The documents are `test/fixtures/k0192-0814` (invented marks), the numbers Windows Word 16.0.20625's PDFs of them
//! (`word.tsv`: each marked word's page and baseline, and for a table's row the top and the bottom of the rule under it, from the baseline), 2026-12-18.

#[cfg(windows)]
use crate::docx_k0192_phase_h6::{PdfPage, export_pdf_pages};
#[cfg(windows)]
use ibis_office_pdf::ibis_pdf::CharBox;

/// One line of `word.tsv`: the document, the case, the word, its page (from 1), its baseline, and the rule under it (top, bottom) from the baseline.
#[cfg(windows)]
struct Mark {
    doc: String,
    case: String,
    word: String,
    page: usize,
    baseline: f32,
    rule: Option<(f32, f32)>,
}

#[cfg(windows)]
fn marks() -> Vec<Mark> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0192-0814/word.tsv");
    let text = std::fs::read_to_string(path).expect("word.tsv");
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("document\t"))
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            let rule = f.get(5).and_then(|r| r.split_once("..")).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
            Some(Mark { doc: f[0].to_string(), case: f[1].to_string(), word: f[2].to_string(), page: f.get(3)?.parse().ok()?, baseline: f.get(4)?.parse().ok()?, rule })
        })
        .collect()
}

/// The baseline of `word` on `page`, the word whole (`T1r1` is not `T1r10`).
#[cfg(windows)]
fn baseline_of(page: &PdfPage, word: &str) -> Option<f32> {
    place_of(page, word).map(|(_, baseline)| baseline)
}

/// Where `word` starts on `page` and its baseline, the word whole.
#[cfg(windows)]
fn place_of(page: &PdfPage, word: &str) -> Option<(f32, f32)> {
    let mut chars: Vec<&CharBox> = page.chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
    chars.sort_by(|a, b| a.rect_pt.y1.total_cmp(&b.rect_pt.y1).then(a.rect_pt.x0.total_cmp(&b.rect_pt.x0)));
    let mut lines: Vec<Vec<&CharBox>> = Vec::new();
    for c in chars {
        match lines.iter_mut().find(|l| (l[0].rect_pt.y1 - c.rect_pt.y1).abs() < 0.5) {
            Some(l) => l.push(c),
            None => lines.push(vec![c]),
        }
    }
    for mut line in lines {
        line.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
        let n = word.chars().count();
        for start in 0..line.len().saturating_sub(n - 1) {
            let here: String = line[start..start + n].iter().map(|c| c.ch).collect();
            let next_is_more = line.get(start + n).is_some_and(|c| c.ch.is_ascii_alphanumeric() && c.rect_pt.x0 - line[start + n - 1].rect_pt.x1 < 1.0);
            let prev_is_more = start > 0 && line[start - 1].ch.is_ascii_alphanumeric() && line[start].rect_pt.x0 - line[start - 1].rect_pt.x1 < 1.0;
            if here == word && !next_is_more && !prev_is_more {
                return Some((line[start].rect_pt.x0, line[start].rect_pt.y1));
            }
        }
    }
    None
}

/// The top and the bottom of the first rule under `baseline` on `page` (within 12 pt), from the baseline.
#[cfg(windows)]
fn rule_under(page: &PdfPage, baseline: f32) -> Option<(f32, f32)> {
    // (A rule thicker than the page's line test takes is a filled box: one wider than it is high.)
    let thick = page.boxes.iter().map(|b| &b.rect).filter(|r| (r.x1 - r.x0).abs() > 4.0 * (r.y1 - r.y0).abs());
    let mut rules: Vec<(f32, f32)> = page.hlines.iter().map(|(r, _)| r).chain(thick).map(|r| (r.y0.min(r.y1), r.y0.max(r.y1))).filter(|r| r.0 > baseline && r.0 < baseline + 12.0).collect();
    rules.sort_by(|a, b| a.0.total_cmp(&b.0));
    rules.first().map(|r| (r.0 - baseline, r.1 - baseline))
}

/// The marks of the documents named `docs` that are not where Word has them: the baseline within `tolerance`, the rule within `rule_tolerance`.
#[cfg(windows)]
fn unlike_word(docs: &[&str], tolerance: f32, rule_tolerance: Option<f32>) -> Vec<String> {
    let all = marks();
    let mut wrong = Vec::new();
    for doc in docs {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_{}", doc.replace('-', "_")));
        for m in all.iter().filter(|m| m.doc == *doc) {
            let Some(page) = pages.get(m.page - 1) else {
                wrong.push(format!("{doc} [{}] {}: no page {}", m.case, m.word, m.page));
                continue;
            };
            let Some(got) = baseline_of(page, &m.word) else {
                wrong.push(format!("{doc} [{}] {}: not on page {}", m.case, m.word, m.page));
                continue;
            };
            if (got - m.baseline).abs() > tolerance {
                wrong.push(format!("{doc} [{}] {}: {got:.2}, Word {:.2}", m.case, m.word, m.baseline));
            }
            if let (Some(rt), Some(want)) = (rule_tolerance, m.rule) {
                match rule_under(page, got) {
                    Some(r) if (r.0 - want.0).abs() <= rt && (r.1 - want.1).abs() <= rt => {}
                    r => wrong.push(format!("{doc} [{}] {} rule: {r:?}, Word {want:?}", m.case, m.word)),
                }
            }
        }
    }
    wrong
}

/// A1-A4: the space before the first paragraph of a section, a page break before or in it: max(B - A, 0) in mode 14, the section's in mode 15 too
/// (`first-*`, `natural-*`, `more-*`).
#[test]
#[cfg(windows)]
fn a_the_first_paragraph_of_a_section_takes_its_space_before_less_the_space_after() {
    let wrong = unlike_word(&["first-14", "first-15", "natural-14", "natural-15", "more-14", "more-15"], 0.35, None);
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// B1-B6: a row's top rule and margin against the row before's bottom rule: max(the top rule + the top margin, the rule before); the rule drawn down from the
/// boundary (`up-*`, `rows-*`).
#[test]
#[cfg(windows)]
fn b_a_thick_rule_between_rows_overlaps_the_next_rows_margin() {
    let docs = ["up-14", "up-15", "rows-14--20", "rows-14-0", "rows-14-20", "rows-15--20", "rows-15-0", "rows-15-20", "rows-flt-14--20", "rows-flt-15--20"];
    let wrong = unlike_word(&docs, 0.35, Some(0.45));
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// C1-C2: a typeface this PC lacks under the name of one it has (`w:altName`) has that one's line, its external leading too (`altname-*`): each case's lines one after
/// another as Word's, within 0.15 pt (the design's pitches; `Zzz Not Here,Arial`, one name that no typeface has, is a typeface not installed: Calibri's line).
#[test]
#[cfg(windows)]
fn c_a_typeface_under_another_name_has_that_ones_line() {
    let all = marks();
    let mut wrong = Vec::new();
    for doc in ["altname-14", "altname-15"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_{}", doc.replace('-', "_")));
        let ours: Vec<(&Mark, Option<f32>)> = all.iter().filter(|m| m.doc == doc).map(|m| (m, pages.get(m.page - 1).and_then(|p| baseline_of(p, &m.word)))).collect();
        for case in ours.iter().map(|(m, _)| m.case.as_str()).collect::<std::collections::BTreeSet<_>>() {
            let lines: Vec<&(&Mark, Option<f32>)> = ours.iter().filter(|(m, _)| m.case == case).collect();
            let (first, first_got) = (lines[0].0, lines[0].1);
            for (m, got) in &lines[1..] {
                match (got, first_got) {
                    (Some(g), Some(f)) if ((g - f) - (m.baseline - first.baseline)).abs() <= 0.15 => {}
                    _ => wrong.push(format!("{doc} [{case}] {} from {}: {:?}, Word {:.2}", m.word, first.word, got.zip(first_got).map(|(g, f)| g - f), m.baseline - first.baseline)),
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// C, a `w:altName` of names and commas is one name: Word draws the typeface as one not installed, in Calibri with its line, whatever the names are and their order
/// (`alt-list-*`: `Zzz Not Here,Arial`, `Arial,Zzz Not Here`, `Zzz Not Here, Arial`, `Arial, Times New Roman`, `Times New Roman,Arial`, `Zzz;Arial`, `Arial`,
/// `Zzz Not Here`, `Verdana,Arial`, `Zzz,Verdana`; only `Arial` is Arial's; Windows Word 16.0.20625's PDFs, modes 14 and 15 the same, 2026-12-19).
#[test]
#[cfg(windows)]
fn c_an_alt_name_with_commas_is_one_name() {
    const WORD: &[(&str, f32)] = &[
        ("K0n0", 81.62), ("K0n1", 93.74), ("K0n3", 118.22), ("K1n0", 130.46), ("K1n1", 142.58), ("K1n3", 167.06), ("K2n0", 179.30), ("K2n1", 191.42), ("K2n3", 215.90), ("K3n0", 228.02),
        ("K3n1", 240.26), ("K3n3", 264.77), ("K4n0", 276.89), ("K4n1", 289.13), ("K4n3", 313.61), ("K5n0", 325.73), ("K5n1", 337.97), ("K5n3", 362.33), ("K6n0", 374.33), ("K6n1", 385.85),
        ("K6n3", 408.89), ("K7n0", 420.55), ("K7n1", 432.79), ("K7n3", 457.27), ("K8n0", 469.39), ("K8n1", 481.63), ("K8n3", 506.11), ("K9n0", 518.23), ("K9n1", 530.47), ("K9n3", 554.83),
    ];
    let mut wrong = Vec::new();
    for doc in ["alt-list-14", "alt-list-15"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_{}", doc.replace('-', "_")));
        for (word, want) in WORD {
            match baseline_of(&pages[0], word) {
                Some(got) if (got - want).abs() <= 0.15 => {}
                got => wrong.push(format!("{doc} {word}: {got:?}, Word {want:.2}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// D, a run whose `w:rFonts` names a list (a document made from HTML: `Verdana, Geneva, sans-serif`) is set in the name before the first comma, its spaces
/// trimmed; a name in quotes names no typeface (Cambria, as a typeface the PC lacks), and the names after the comma are not tried (`Zzq Sans, Arial` is
/// Cambria). `font-list-*`: each paragraph's text in the list, then ` Qnn` in Arial, where Word starts it (Windows Word 16.0.20625's PDFs, modes 14 and 15
/// the same, 2026-12-19; the Mac Word PDFs of #400's bench draw such runs alike).
#[test]
#[cfg(windows)]
fn d_a_list_of_typefaces_is_its_first_name() {
    const WORD: &[(&str, f32)] = &[
        ("Q00", 311.93), ("Q01", 267.89), ("Q02", 349.03), ("Q03", 267.89), ("Q04", 276.89), ("Q05", 276.89), ("Q06", 267.89), ("Q07", 311.93),
        ("Q08", 267.89), ("Q09", 267.89), ("Q10", 331.75), ("Q11", 267.89), ("Q12", 311.93), ("Q13", 258.53), ("Q14", 311.93), ("Q15", 267.89),
    ];
    let mut wrong = Vec::new();
    for doc in ["font-list-14", "font-list-15"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_{}", doc.replace('-', "_")));
        for (word, want) in WORD {
            match place_of(&pages[0], word) {
                Some((x, _)) if (x - want).abs() <= 0.5 => {}
                got => wrong.push(format!("{doc} {word}: {got:?}, Word x {want:.2}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// E, a run whose typeface Word's PC lacks is drawn in the typeface Word gives its name (`data/word-name-stand-ins.tsv`: Courier is Courier New, Myriad Pro
/// and Lucida Grande Segoe UI, Geneva Arial ...), its bold too, not in Cambria or Calibri. `name-stand-ins`: each of the table's names on "The quick brown fox
/// jumps over the lazy dog", then ` Gnn` in Arial, where Word starts it (Windows Word 16.0.20625's PDF, 2026-12-19); G36 to G38 are names the table lacks
/// (FangSong_GB2312, Zzq Sans, Minion Pro: Cambria), G39 Myriad Pro bold. G34 (Albertus Medium, Word's Eras Medium ITC) is `e2_…`'s.
#[test]
#[cfg(windows)]
fn e_a_missing_typeface_is_the_one_word_gives_its_name() {
    const WORD: &[(&str, f32)] = &[
        ("G00", 296.81), ("G01", 236.57), ("G02", 236.57), ("G03", 236.57), ("G04", 236.57), ("G05", 236.57), ("G06", 236.57), ("G07", 236.57),
        ("G08", 236.57), ("G09", 236.57), ("G10", 236.57), ("G11", 236.57), ("G12", 236.57), ("G13", 236.57), ("G14", 236.57), ("G15", 236.57),
        ("G16", 236.57), ("G17", 236.57), ("G18", 236.57), ("G19", 236.57), ("G20", 236.69), ("G21", 236.69), ("G22", 221.69), ("G23", 221.69),
        ("G24", 221.69), ("G25", 221.69), ("G26", 221.69), ("G27", 221.69), ("G28", 239.69), ("G29", 265.85), ("G30", 217.73), ("G31", 217.49),
        ("G32", 215.21), ("G33", 235.73), ("G35", 217.25), ("G36", 229.13), ("G37", 229.13), ("G38", 229.13), ("G39", 250.73),
    ];
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0192-0814/name-stand-ins.docx");
    let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), "k0192_0814_name_stand_ins");
    let wrong: Vec<String> = WORD
        .iter()
        .filter_map(|(word, want)| match place_of(&pages[0], word) {
            Some((x, _)) if (x - want).abs() <= 0.5 => None,
            got => Some(format!("{word}: {got:?}, Word x {want:.2}")),
        })
        .collect();
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// E2, G34 of `name-stand-ins`: Albertus Medium is drawn in Eras Medium ITC (Windows Word 16.0.20625), which this PC has under its GDI (Win32) family name while DirectWrite groups it under Eras ITC.
#[test]
#[cfg(windows)]
fn e2_a_typeface_found_by_its_gdi_name() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0192-0814/name-stand-ins.docx");
    let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), "k0192_0814_name_stand_ins_e2");
    let x = place_of(&pages[0], "G34").map(|(x, _)| x);
    assert!(x.is_some_and(|x| (x - 237.89).abs() <= 0.5), "G34 at {x:?}, Word x 237.89");
}

/// F, a header's paragraph goes round its own square or top-and-bottom shape (its line under the shape, the body below the header) from compatibility mode 15 only,
/// a paragraph indented to no width too (a floating group's: `f_a_floating_group_is_gone_round_by_its_extent_and_its_shape_drawn_as_its_own`).
/// In a paragraph indented past a box at the column's left with `wrapText` left, the line goes below the box from mode 15 (`wrap-indent-*`). The baselines of
/// Abc and Def in Windows Word 16.0.20625's PDFs (2026-12-19).
#[test]
#[cfg(windows)]
fn f_a_header_goes_round_its_shapes_from_mode_15() {
    const WORD: &[(&str, f32, Option<f32>)] = &[
        ("hf-wrap-normal-square-m14", 99.62, Some(111.14)),
        ("hf-wrap-normal-square-m15", 111.62, Some(123.14)),
        ("hf-wrap-normal-topbottom-m14", 99.62, Some(111.14)),
        ("hf-wrap-normal-topbottom-m15", 111.62, Some(123.14)),
        ("hf-wrap-zero-width-square-m14", 99.62, Some(111.14)),
        ("hf-wrap-zero-width-square-m15", 111.62, Some(123.14)),
        ("wrap-indent-bothSides-m14", 81.38, Some(92.9)),
        ("wrap-indent-bothSides-m15", 81.38, Some(92.9)),
        ("wrap-indent-left-m14", 81.38, None),
        ("wrap-indent-left-m15", 141.38, Some(152.9)),
    ];
    let mut wrong = Vec::new();
    for (doc, abc, def) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_{}", doc.replace('-', "_")));
        for (word, want) in [("Abc", Some(*abc)), ("Def", *def)] {
            let Some(want) = want else { continue };
            match place_of(&pages[0], word) {
                Some((_, y)) if (y - want).abs() <= 0.5 => {}
                got => wrong.push(format!("{doc} {word}: {got:?}, Word baseline {want:.2}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F, a floating group's shape is gone round by the group's extent but drawn at its own place and size: `group-body-m15` (a group of 200 x 120 pt in the left
/// margin, its shape 200 x 40 pt at its top) has its text beside the group's 120 pt and its shape 40 pt high; `group-header-m14` and `…-m15` (a group of 81 pt,
/// its shape 17 to 62 pt in it) draw the shape 45 pt high. Windows Word 16.0.20625's PDFs (2026-12-19): the filled rectangles and the baselines of Abc and Def.
#[test]
#[cfg(windows)]
fn f_a_floating_group_is_gone_round_by_its_extent_and_its_shape_drawn_as_its_own() {
    const WORD: &[(&str, [f32; 4], f32, f32)] = &[
        ("group-body-m15", [28.9, 90.3, 228.9, 130.3], 99.62, 122.66),
        ("group-header-m14", [30.2, 26.0, 585.2, 71.0], 99.62, 111.14),
        ("group-header-m15", [30.2, 26.0, 585.2, 71.0], 110.9, 122.3),
    ];
    let mut wrong = Vec::new();
    for (doc, rect, abc, def) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_draw_{}", doc.replace('-', "_")));
        let fill = [0xDD, 0xEE, 0xFF, 0xFF];
        let drawn: Vec<_> = pages[0].boxes.iter().filter(|b| b.fill == Some(fill)).map(|b| [b.rect.x0, b.rect.y0, b.rect.x1, b.rect.y1]).collect();
        if !drawn.iter().any(|r| r.iter().zip(rect).all(|(a, b)| (a - b).abs() <= 0.5)) {
            wrong.push(format!("{doc}: the shape drawn at {drawn:?}, Word {rect:?}"));
        }
        for (word, want) in [("Abc", abc), ("Def", def)] {
            match place_of(&pages[0], word) {
                Some((_, y)) if (y - want).abs() <= 0.5 => {}
                got => wrong.push(format!("{doc} {word}: {got:?}, Word baseline {want:.2}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 `d34`), a floating picture laid out in a table cell (`layoutInCell`) is placed from the cell's top, whatever the cell's alignment, and a row ends at its
/// foot unless it has no wrapping: `cell-float-*` (the body's and a header's table, a 35 pt inline picture beside a 40 pt square or unwrapped one 3 pt from the
/// margin, the paragraph or 50 pt from the page or aligned to the margin's top, in a cell centred, top or bottom aligned, modes 14 and 15). The tops of the two pictures and the baseline of Abc under the table in
/// Windows Word 16.0.20625's PDFs (2026-12-19).
#[test]
#[cfg(windows)]
fn f_a_floating_picture_in_a_cell_is_placed_from_the_cell_and_ends_its_row() {
    const WORD: &[(&str, f32, f32, f32)] = &[
        ("body-center-margin-m14", 75.4, 74.4, 124.2),
        ("body-center-margin-m15", 75.4, 74.4, 124.2),
        ("body-center-margin-none-m15", 71.4, 74.4, 116.3),
        ("body-center-page-m15", 98.9, 121.4, 171.3),
        ("body-center-para-m15", 75.4, 74.4, 124.2),
        ("body-top-margin-m15", 71.4, 74.4, 124.2),
        ("header-center-margin-m14", 40.0, 39.0, 100.3),
        ("header-center-margin-m15", 40.0, 39.0, 100.3),
        ("header-center-margin-none-m15", 36.0, 39.0, 92.3),
        ("header-center-page-m15", 63.5, 86.0, 147.3),
        ("header-center-para-m15", 40.0, 39.0, 100.3),
        ("header-top-margin-m15", 36.0, 39.0, 100.3),
        ("body-bottom-margin-none-m15", 71.4, 74.4, 116.3),
        ("body-center-margin-aligntop-m15", 73.9, 71.4, 121.2),
        ("body-center-margin-aligntop-none-m15", 71.4, 71.4, 116.3),
        ("body-center-para-none-m15", 71.4, 74.4, 116.3),
        ("header-bottom-margin-none-m15", 36.0, 39.0, 92.3),
        ("header-center-margin-aligntop-m15", 38.5, 36.0, 97.3),
        ("header-center-margin-aligntop-none-m15", 36.0, 36.0, 92.3),
        ("header-center-para-none-m15", 36.0, 39.0, 92.3),
    ];
    let mut wrong = Vec::new();
    for (doc, inline_top, float_top, abc) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/cell-float-{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_cell_float_{}", doc.replace('-', "_")));
        let mut tops: Vec<(f32, f32)> = pages[0].pictures.iter().map(|r| (r.x0, r.y0)).collect();
        tops.sort_by(|a, b| a.0.total_cmp(&b.0));
        let got: Vec<f32> = tops.iter().map(|t| t.1).collect();
        if got.len() != 2 || (got[0] - inline_top).abs() > 0.5 || (got[1] - float_top).abs() > 0.5 {
            wrong.push(format!("{doc}: the pictures' tops {got:?}, Word {inline_top} and {float_top}"));
        }
        match place_of(&pages[0], "Abc") {
            Some((_, y)) if (y - abc).abs() <= 0.5 => {}
            got => wrong.push(format!("{doc} Abc: {got:?}, Word baseline {abc:.2}")),
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 `d14`), a table row divided at the page's end leaves room for the footnotes of the marks in its part on the page: `rowsplit-note-*` (a row whose first
/// line has the mark of a note of 13 lines or of 1, after a page of text with a note of its own or without, modes 14 and 15). The page and the baseline of the
/// row's first line and second line, of the note's lines either side of its division, and of the paragraph after the table in Windows Word 16.0.20625's PDFs
/// (2026-12-19): with a long note, the row's first line stays with as much of the note as the page holds and the rest of the row goes to the next page.
#[test]
#[cfg(windows)]
fn f_a_row_divided_at_the_page_end_leaves_room_for_its_notes() {
    const WORD: &[(&str, &[(&str, usize, f32)])] = &[
        ("big-m14", &[("first", 1, 678.8), ("Rowtextline0", 2, 80.8), ("Note2line2", 1, 768.9), ("Note2line3", 2, 676.9), ("After", 2, 173.3)]),
        ("big-m15", &[("first", 1, 678.8), ("Rowtextline0", 2, 80.8), ("Note2line2", 1, 768.9), ("Note2line3", 2, 676.9), ("After", 2, 173.3)]),
        ("none-earlier-m15", &[("first", 1, 678.8), ("Rowtextline0", 2, 80.8), ("Note2line4", 1, 768.9), ("Note2line5", 2, 699.9), ("After", 2, 173.3)]),
        ("small-m15", &[("first", 1, 678.8), ("Rowtextline0", 1, 690.3), ("After", 2, 138.7)]),
    ];
    let mut wrong = Vec::new();
    for (doc, marks) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/rowsplit-note-{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_rowsplit_note_{}", doc.replace('-', "_")));
        for (word, page, baseline) in *marks {
            let got = pages.iter().enumerate().find_map(|(i, p)| baseline_of(p, word).map(|b| (i + 1, b)));
            match got {
                // (The rest of the row on the next page has the table's bottom border under its text, as the whole row has: within 0.3 pt.)
                Some((p, b)) if p == *page && (b - baseline).abs() <= 0.3 => {}
                got => wrong.push(format!("{doc} {word}: {got:?}, Word page {page} baseline {baseline:.2}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 `d38`), a paragraph kept whole and with the next (a heading of two lines) starts the next page whole when the next paragraph's first line (or all of
/// it, kept whole too) does not fit under it: `keep-head-*` (57 to 59 lines of text before it, modes 14 and 15; one not kept whole, whose last line goes on
/// alone). The page and the baseline of the heading's first line, the next paragraph's and the closing one's in Windows Word 16.0.20625's PDFs (2026-12-19).
#[test]
#[cfg(windows)]
fn f_a_heading_kept_whole_and_with_the_next_goes_on_whole() {
    const WORD: &[(&str, &[(&str, usize, f32)])] = &[
        ("58-m14", &[("Heading", 2, 82.2), ("Next", 2, 107.9), ("Closing", 2, 130.8)]),
        ("58-m15", &[("Heading", 2, 82.2), ("Next", 2, 107.9), ("Closing", 2, 130.8)]),
        ("59-m15", &[("Heading", 2, 82.2), ("Next", 2, 107.9), ("Closing", 2, 130.8)]),
        ("57-next-keeplines-m15", &[("Heading", 2, 82.2), ("Next", 2, 107.9), ("Closing", 2, 130.8)]),
        ("58-nokeeplines-m15", &[("Heading", 1, 749.3), ("Next", 2, 94.1), ("Closing", 2, 117.0)]),
    ];
    let mut wrong = Vec::new();
    for (doc, marks) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/keep-head-{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_keep_head_{}", doc.replace('-', "_")));
        for (word, page, baseline) in *marks {
            let got = pages.iter().enumerate().find_map(|(i, p)| baseline_of(p, word).map(|b| (i + 1, b)));
            match got {
                Some((p, b)) if p == *page && (b - baseline).abs() <= 0.5 => {}
                got => wrong.push(format!("{doc} {word}: {got:?}, Word page {page} baseline {baseline:.2}")),
            }
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// Widow control when no style says (#400, found on `keep-head-*`): Word does it only when the document has a default paragraph style (Normal), with or without
/// `w:widowControl` in it, and not when it has none, whatever `w:docDefaults` says (ECMA-376 part 1 §17.3.1.44: not set anywhere in the hierarchy, it is not
/// applied). `widow-*` (a paragraph of three lines whose first line alone fits at the page's foot, modes 14 and 15): the page and the baseline of its first line in
/// Windows Word 16.0.20625's PDFs (2026-12-19).
#[test]
#[cfg(windows)]
fn widow_control_is_off_in_a_document_with_no_normal_style() {
    const WORD: &[(&str, usize, f32)] = &[
        ("absent-59-m14", 1, 758.7),
        ("absent-59-m15", 1, 758.7),
        ("default-on-59-m15", 1, 758.7),
        ("defaults-bare-59-m15", 1, 758.7),
        ("off-59-m15", 1, 758.7),
        ("on-59-m15", 2, 80.3),
        ("normal-59-m15", 2, 80.3),
        ("normalplain-59-m15", 2, 80.3),
        ("absent-58-m15", 1, 747.3),
        ("on-58-m15", 2, 80.3),
    ];
    let mut wrong = Vec::new();
    for (doc, page, baseline) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/widow-{doc}.docx"));
        // The Japanese Word's (the PDFs'), whatever language this PC's UI shows.
        let pages = ibis_formats::with_word_language(true, || export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_widow_{}", doc.replace('-', "_"))));
        let got = pages.iter().enumerate().find_map(|(i, p)| baseline_of(p, "Para").map(|b| (i + 1, b)));
        match got {
            Some((p, b)) if p == *page && (b - baseline).abs() <= 0.5 => {}
            got => wrong.push(format!("{doc}: {got:?}, Word page {page} baseline {baseline:.2}")),
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 `d38`), a `STYLEREF` in a header shows what is on its page: the first paragraph (`\l` the last) of the style on the page, else the nearest before it; a
/// character style's text is its run: `styleref-hdr-*` (a paragraph style and a character style on page 1, none on page 2, two of each on page 3, modes 14 and
/// 15; `NS=` a field with no result, no `separate`). The header's five fields on each page in Windows Word 16.0.20625's PDFs (2026-12-19).
#[test]
#[cfg(windows)]
fn f_a_styleref_in_a_header_shows_what_is_on_its_page() {
    const WORD: &[&[&str]] = &[
        &["H1=[Alpha", "H1L=[Alpha", "CS=[CharOne]", "CSL=[CharOne]", "NS=[CharOne]"],
        &["H1=[Alpha", "H1L=[Alpha", "CS=[CharOne]", "CSL=[CharOne]", "NS=[CharOne]"],
        &["H1=[Bravo", "H1L=[Charlie", "CS=[CharTwo]", "CSL=[CharThree]", "NS=[CharTwo]"],
    ];
    let mut wrong = Vec::new();
    for doc in ["m14", "m15"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/styleref-hdr-{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_styleref_hdr_{doc}"));
        for (i, words) in WORD.iter().enumerate() {
            for word in *words {
                if pages.get(i).and_then(|p| p.find_word(word)).is_none() {
                    wrong.push(format!("{doc} page {}: no {word}", i + 1));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (K0192), a `STYLEREF` in the body looks from the field back to the start, then on to the end, `\l` or not; a character style's text is the nearest group of its
/// runs, the last before the field (in its paragraph first), else the first after it: `bsref-*` (the fields with a saved result `old` and without; before any
/// heading, after a paragraph with two groups, in a paragraph with a group before the field and after it, and on a page of their own). Windows Word 16.0.20625's
/// PDFs (2026-12-19) of both: Word makes them anew.
#[test]
#[cfg(windows)]
fn f_a_styleref_in_the_body_looks_back_from_the_field() {
    const WORD: &[&[&str]] = &[
        &["B0=[Alpha", "B0C=[CharOne]", "B0L=[Alpha", "B1=[Alpha", "B1C=[CharOneB]", "B1CL=[CharOneB]", "B1L=[Alpha", "[InPara]", "[AfterField]", "[OnlyAfter]"],
        &["B2=[Bravo", "B2L=[Bravo", "B2C=[OnlyAfterL]", "B2CL=[OnlyAfterL]"],
    ];
    let mut wrong = Vec::new();
    for doc in ["cached", "bare"] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/bsref-{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_bsref_{doc}"));
        for (i, words) in WORD.iter().enumerate() {
            for word in *words {
                if pages.get(i).and_then(|p| p.find_word(word)).is_none() {
                    wrong.push(format!("{doc} page {}: no {word}", i + 1));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 5d848a2e1c), which typeface, size and weight the characters of a run take, by `w:rtl` / `w:cs`: `cs-font-*` (`docDefaults` of `ascii`/`hAnsi` Arial, Georgia or
/// Times New Roman, `eastAsia` ＭＳ 明朝, `cs` Courier New, `sz` 10 pt and `szCs` 14 pt; a line of Arabic and Latin letters in a plain run, an `rtl`, a `cs`, a `b`, a `bCs`
/// run, `rtl` with `b` and with `bCs`; kana, kanji, digits, Hebrew in `rtl` and `cs` runs). Windows Word 16.0.20625's PDFs (2026-12-19): an `rtl` or `cs` run is all in the `cs`
/// typeface at `szCs` and `bCs` but its kana and kanji (ＭＳ 明朝); in a plain run Arabic and Hebrew are in the Latin typeface where it has them (Arial, Times New Roman), at
/// `sz` and `b`, and where it lacks them (Georgia) not in it. Italic lines are not checked (Word draws their Arabic in Tahoma, a fallback not modelled).
#[test]
#[cfg(windows)]
fn f_a_complex_script_run_takes_the_cs_typeface_and_a_plain_one_the_latin_where_it_has_the_glyph() {
    // (doc, the line's label, a character of the line, the typeface Word draws it in, its size, bold)
    const WORD: &[(&str, &str, char, &str, f32, bool)] = &[
        ("arial", "A1", 'ح', "Arial", 10.0, false),
        ("arial", "A2", 'ح', "Courier New", 14.0, false),
        ("arial", "A2", 'L', "Courier New", 14.0, false),
        ("arial", "A3", 'L', "Courier New", 14.0, false),
        ("arial", "A4", 'ح', "Arial", 10.0, true),
        ("arial", "A5", 'ح', "Arial", 10.0, false),
        ("arial", "A6", 'ح', "Courier New", 14.0, false),
        ("arial", "A7", 'L', "Courier New", 14.0, true),
        ("tnr", "A1", 'ح', "Times New Roman", 10.0, false),
        ("tnr", "A5", 'ح', "Times New Roman", 10.0, true),
        ("georgia", "A1", 'L', "Georgia", 10.0, false),
        ("kana", "K1", 'か', "MS Mincho", 14.0, false),
        ("kana", "K1", '1', "Courier New", 14.0, false),
        ("kana", "K2", 'A', "Courier New", 14.0, false),
        ("kana", "K3", 'ש', "Courier New", 14.0, false),
        ("kana", "K4", 'ש', "Arial", 10.0, false),
    ];
    let mut wrong = Vec::new();
    let mut pages_of = std::collections::HashMap::new();
    for (doc, label, c, family, size, bold) in WORD {
        let pages = pages_of.entry(*doc).or_insert_with(|| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/cs-font-{doc}.docx"));
            let mut presentation = ibis_formats::read(&std::fs::read(path).expect("the fixture")).expect("a document");
            let (_platform, mut cx) = crate::export::headless_app();
            cx.allow_parking();
            let resources = cx.update(|app| {
                let mut resources = crate::render::shape_view::Resources::new(&presentation, app);
                resources.print = true;
                resources.exact = true;
                resources.preload.wait_all();
                resources
            });
            crate::docx::flow_layout::update_fields_on_open(&mut presentation, &resources);
            crate::docx::flow_layout::pages(presentation.flow.as_ref().expect("a flowing document"), &resources)
        });
        let texts: Vec<(f32, &str, String, f32, bool)> = pages.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                crate::docx::flow_layout::Item::Text { y, text, font, size, .. } => Some((*y, text.as_ref(), font.family.to_string(), *size, font.weight.0 >= 600.0)),
                // (A word of Arabic is drawn as one scaled item.)
                crate::docx::flow_layout::Item::Scaled { y, text, font, size, .. } => Some((*y, text.as_ref(), font.family.to_string(), *size, font.weight.0 >= 600.0)),
                _ => None,
            })
            .collect();
        // The line of the label (its first text), then the text with the character on that line.
        let Some(line) = texts.iter().find(|t| t.1.trim_end() == *label || t.1.starts_with(&format!("{label} "))).map(|t| t.0) else {
            wrong.push(format!("{doc} {label}: no line"));
            continue;
        };
        // (An Arabic letter is drawn in the form it takes in its word: any Arabic letter of the line.)
        let arabic = |x: char| matches!(x as u32, 0x0600..=0x06FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF);
        let got = texts.iter().find(|t| (t.0 - line).abs() < 3.0 && (t.1.contains(*c) || (arabic(*c) && t.1.chars().any(arabic))) && !t.1.starts_with(&format!("{label} ")));
        match got {
            Some((_, _, f, s, b)) if crate::render::font_metrics::same_typeface(f, family) && (s - size).abs() < 0.1 && b == bold => {}
            got => wrong.push(format!(
                "{doc} {label} {c}: {:?}, Word {family} {size} {} (the line: {:?})",
                got.map(|g| (&g.2, g.3, g.4)),
                if *bold { "bold" } else { "regular" },
                texts.iter().filter(|t| (t.0 - line).abs() < 3.0).map(|t| (t.1, &t.2)).collect::<Vec<_>>()
            )),
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 60c8b69ce1), a CJK ideograph ＭＳ 明朝 lacks is drawn in the typeface Word's table gives it, and the line of ＭＳ 明朝 with it is as high as Word's: `cjk-fallback`
/// (Chinese text in runs of `eastAsia` Calibri and ＭＳ 明朝) and `cjk-lines` (lines of ＭＳ 明朝, of ＭＳ 明朝 with SimSun's 发现, with Yu Gothic's 权威). Windows Word 16.0.20625's
/// PDFs (2026-12-20): 发 对 预 in SimSun, 权 in Yu Gothic; the lines' distances from the line before S1 15.6, M3 15.6, G1 17.64, M5 18.0 pt.
#[test]
#[cfg(windows)]
fn f_a_cjk_ideograph_the_east_asian_typeface_lacks_is_in_words_fallback_typeface() {
    let mut wrong = Vec::new();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0192-0814/cjk-fallback.docx");
    let mut presentation = ibis_formats::read(&std::fs::read(path).expect("the fixture")).expect("a document");
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let resources = cx.update(|app| {
        let mut resources = crate::render::shape_view::Resources::new(&presentation, app);
        resources.print = true;
        resources.exact = true;
        resources.preload.wait_all();
        resources
    });
    crate::docx::flow_layout::update_fields_on_open(&mut presentation, &resources);
    let pages = crate::docx::flow_layout::pages(presentation.flow.as_ref().expect("a flowing document"), &resources);
    for (c, family) in [('发', "SimSun"), ('对', "SimSun"), ('预', "SimSun"), ('权', "Yu Gothic"), ('以', "MS Mincho")] {
        let got: Vec<String> = pages.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                crate::docx::flow_layout::Item::Text { text, font, .. } if text.contains(c) => Some(font.family.to_string()),
                _ => None,
            })
            .collect();
        if got.is_empty() || got.iter().any(|f| !crate::render::font_metrics::same_typeface(f, family)) {
            wrong.push(format!("{c}: {got:?}, Word {family}"));
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0192-0814/cjk-lines.docx");
    let pdf = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), "k0192_0814_cjk_lines");
    for (before, label, word) in [("M2", "S1", 15.6), ("S1", "M3", 15.6), ("M4", "G1", 17.64), ("G1", "M5", 18.0), ("M5", "Y1", 17.64), ("Y1", "M6", 18.0)] {
        match (baseline_of(&pdf[0], before), baseline_of(&pdf[0], label)) {
            (Some(a), Some(b)) if ((b - a) - word).abs() <= 0.15 => {}
            got => wrong.push(format!("{label}: {got:?}, Word {word} below {before}")),
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 008e54e6e2), a wrap distance is a signed 32-bit number and a negative one is none: `dist-*` (a line of no height wrapped square and top and bottom, both
/// distances 0, 4294967294, 2147483648 and 2147483647). Windows Word 16.0.20625's PDFs (2026-12-20): the anchor's paragraph and the next ones where they are with 0 for
/// 4294967294 and 2147483648; with 2147483647 top and bottom the paragraphs after the anchor's go off the first page.
#[test]
#[cfg(windows)]
fn f_a_wrap_distance_is_a_signed_32_bit_number() {
    let mut wrong = Vec::new();
    for wrap in ["sq", "tb"] {
        let at = |d: &str| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/dist-{wrap}-{d}.docx"));
            export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_dist_{wrap}_{d}"))
        };
        let zero = at("0");
        let want = (baseline_of(&zero[0], "Anchor"), baseline_of(&zero[0], "P2"));
        for d in ["4294967294", "2147483648"] {
            let pages = at(d);
            let got = (baseline_of(&pages[0], "Anchor"), baseline_of(&pages[0], "P2"));
            if want.0.is_none() || got.0.zip(want.0).is_none_or(|(g, w)| (g - w).abs() > 0.1) || got.1.zip(want.1).is_none_or(|(g, w)| (g - w).abs() > 0.1) {
                wrong.push(format!("{wrap} {d}: {got:?}, Word as 0 {want:?}"));
            }
        }
        if wrap == "tb" && baseline_of(&at("2147483647")[0], "P0").is_some() {
            wrong.push("tb 2147483647: P0 on the first page, Word's on a later one".to_string());
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 `d23`), a length in twips written with a fraction is the whole twips without it: `frac-*` (auto line spacing, space before, a left indent and exact line
/// spacing of 360, 200, 1000 and 300 twips; of the same with .7; of 361 ...; of 359.3 ...). The first to the eleventh line of the auto and the exact paragraph, the
/// baseline of the paragraph after the space and the indent (its first letter from the margin's) in Windows Word 16.0.20625's PDFs (2026-12-19): .7 lays out as the
/// whole number, 359.3 as 359.
#[test]
#[cfg(windows)]
fn f_a_length_in_twips_with_a_fraction_is_the_whole_twips() {
    // (doc, auto lines, Bmark's baseline, indent, exact lines)
    const WORD: &[(&str, f32, f32, f32, f32)] = &[
        ("int", 183.17, 292.97, 50.06, 150.02),
        ("trunc", 183.17, 292.97, 50.06, 150.02),
        ("up", 183.65, 293.57, 50.06, 150.5),
        ("neg", 182.69, 292.37, 49.94, 149.54),
    ];
    let mut wrong = Vec::new();
    for (doc, auto, b, indent, exact) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/frac-{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_frac_{doc}"));
        let at = |w: &str| place_of(&pages[0], w);
        let (Some(a0), Some(a10), Some(bm), Some(cm), Some(e0), Some(e10), Some(z)) = (at("A0line"), at("A10line"), at("Bmark"), at("Cmark"), at("E0line"), at("E10line"), at("Zend")) else {
            wrong.push(format!("{doc}: a mark missing"));
            continue;
        };
        let got = (a10.1 - a0.1, bm.1, cm.0 - z.0, e10.1 - e0.1);
        // (Within 0.15 pt: a twip is 0.05 pt, the lines' sum of ten is 0.48 pt a twip apart in the auto paragraph.)
        if (got.0 - auto).abs() > 0.15 || (got.1 - b).abs() > 0.15 || (got.2 - indent).abs() > 0.15 || (got.3 - exact).abs() > 0.15 {
            wrong.push(format!("{doc}: {got:?}, Word ({auto}, {b}, {indent}, {exact})"));
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 `d04`), a Symbol bullet higher than its Arial text: the line spacing's multiple is of the text's line, the bullet's ascent beyond the text's goes on top of it, not
/// multiplied, and its part below the baseline takes no room: `bullet-symbol-*` (three paragraphs of Arial 11 pt, each followed by a bulleted one, at single, 1.08 and 1.5
/// lines). The bulleted line's distance from the line before and the next line's from it in Windows Word 16.0.20625's PDFs (2026-12-19), Word's pixels of 0.12 pt apart.
#[test]
#[cfg(windows)]
fn f_a_bullet_above_its_text_adds_its_ascent_beyond_the_text_unmultiplied() {
    const WORD: &[(&str, f32, f32)] = &[("240", 13.44, 12.6), ("259", 14.4, 13.68), ("360", 19.68, 18.96)];
    let mut wrong = Vec::new();
    for (doc, bullet, after) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/bullet-symbol-{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_bullet_symbol_{doc}"));
        // The lines of the page's Latin letters (all Arial 11 pt: their boxes' feet are as far from the baselines), top down, with their text.
        let mut lines: Vec<(f32, String)> = Vec::new();
        let mut chars: Vec<&CharBox> = pages[0].chars.iter().filter(|c| c.ch.is_ascii_alphanumeric()).collect();
        chars.sort_by(|a, b| a.rect_pt.y1.total_cmp(&b.rect_pt.y1).then(a.rect_pt.x0.total_cmp(&b.rect_pt.x0)));
        for c in chars {
            match lines.last_mut() {
                Some(l) if (c.rect_pt.y1 - l.0).abs() < 2.0 => l.1.push(c.ch),
                _ => lines.push((c.rect_pt.y1, c.ch.to_string())),
            }
        }
        for k in 0..3 {
            let Some(i) = lines.iter().position(|l| l.1.starts_with(&format!("L{k}x"))).filter(|i| *i > 0 && i + 1 < lines.len()) else {
                wrong.push(format!("{doc} L{k}x: no line"));
                continue;
            };
            let (got_bullet, got_after) = (lines[i].0 - lines[i - 1].0, lines[i + 1].0 - lines[i].0);
            if (got_bullet - bullet).abs() > 0.07 || (got_after - after).abs() > 0.13 {
                wrong.push(format!("{doc} L{k}x: {got_bullet:.2} and {got_after:.2}, Word {bullet} and {after}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 fb1c56c1e0), a paragraph in a table cell has widow and orphan control only in compatibility mode 15, one outside a table in every mode: `cellwidow-*` (50
/// or 53 lines of 12 pt, then a paragraph of five in a cell, or `body` outside a table; `none` no `w:widowControl` anywhere, `defaults` in `w:pPrDefault`, `para` in
/// the paragraph, `para0` off there; `orph` the paragraph's first line alone fits). The page and the baseline of `W5` (the last line) or `W1` (the first) in Windows
/// Word 16.0.20625's PDFs (2026-12-20): below 15 the cell is divided at the room's last line whatever the paragraph says.
#[test]
#[cfg(windows)]
fn f_a_cell_paragraph_has_widow_control_only_in_compatibility_mode_15() {
    const WORD: &[(&str, &str, usize, f32)] = &[
        ("cell-none-m14", "W5", 2, 81.62),
        ("cell-defaults-m14", "W5", 2, 81.62),
        ("cell-para-m14", "W5", 2, 81.62),
        ("cell-para-m12", "W5", 2, 81.62),
        ("cell-para-m11", "W5", 2, 81.62),
        ("cell-none-m15", "W5", 2, 93.62),
        ("cell-para0-m15", "W5", 2, 81.62),
        ("orph-cell-none-m14", "W1", 1, 717.7),
        ("orph-cell-none-m15", "W1", 2, 81.62),
        ("body-none-m12", "W5", 2, 93.62),
        ("body-none-m14", "W5", 2, 93.62),
        ("body-none-m15", "W5", 2, 93.62),
    ];
    let mut wrong = Vec::new();
    for (doc, word, page, baseline) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/cellwidow-{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_cellwidow_{}", doc.replace('-', "_")));
        let got = pages.iter().enumerate().find_map(|(i, p)| baseline_of(p, word).map(|b| (i + 1, b)));
        match got {
            Some((p, b)) if p == *page && (b - baseline).abs() <= 0.5 => {}
            got => wrong.push(format!("{doc} {word}: {got:?}, Word page {page} baseline {baseline:.2}")),
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 1d5505e889), on a page with footnotes a paragraph's space after needs room above them: `fn-after-*` (lines of 12 pt, then a paragraph `Xmark` of one line
/// (`l1`) or three (`l3`, the mark on the last) with 0, 9 or 18 pt after it (`a0`, `a180`, `a360`) after `f` lines; `ref` the paragraph has a note's mark, `noref` not,
/// `e` the page has a note earlier). The page and the baseline of `Xmark`'s first line in Windows Word 16.0.20625's PDFs (2026-12-20): where the line fits above the
/// notes and its space after does not, it goes on to the next page.
#[test]
#[cfg(windows)]
fn f_a_paragraphs_space_after_needs_room_on_a_page_with_footnotes() {
    const WORD: &[(&str, usize, f32)] = &[
        ("a0-l1-f55", 1, 740.6),
        ("a180-l1-f54", 1, 728.6),
        ("a180-l1-f55", 2, 80.5),
        ("a360-l1-f53", 1, 716.6),
        ("a360-l1-f54", 2, 80.5),
        ("a180-l3-f53", 2, 80.5),
        ("noref-e-a180-f53", 1, 716.6),
        ("noref-e-a180-f54", 2, 80.5),
        ("noref-e-a360-f53", 2, 80.5),
        ("ref-e-a180-f53", 2, 80.5),
    ];
    let mut wrong = Vec::new();
    for (doc, page, baseline) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/fn-after-{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_fn_after_{}", doc.replace('-', "_")));
        let got = pages.iter().enumerate().find_map(|(i, p)| baseline_of(p, "Xmark").map(|b| (i + 1, b)));
        match got {
            Some((p, b)) if p == *page && (b - baseline).abs() <= 0.5 => {}
            got => wrong.push(format!("{doc}: {got:?}, Word page {page} baseline {baseline:.2}")),
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}

/// F (#400 1d5505e889), below compatibility mode 15 a line whose note does not fit under it, on a page that has a note already, stays and its note goes whole to the
/// next page: `fn-defer-*` (`m12`, `m14`, `m15` the mode; lines of 12 pt, then a paragraph `Xmark` of one line (`l1`) or three (`l3`, the mark on the last) after `f`
/// lines; `e` a note of two lines earlier on the page; `s9` the separators and notes in a Normal style of 1.1 lines and 9 pt after, the paragraph 9 pt after with `a`,
/// mode 12; `noref` the paragraph has no mark and 9 pt after). The page and the baseline of `Xmark`'s first line and of note 2 in Windows Word 16.0.20625's PDFs
/// (2026-12-20), and the width of the line over note 2: the full-width continuation separator (453.6 pt) where note 2 moved alone, the separator (144 pt) where its line moved.
#[test]
#[cfg(windows)]
fn f_a_note_that_does_not_fit_under_its_line_goes_whole_to_the_next_page_below_mode_15() {
    const WORD: &[(&str, usize, f32, usize, f32, f32)] = &[
        ("m12-l1-a0-e-f54", 1, 728.62, 2, 768.94, 453.6),
        ("m14-l1-a0-e-f54", 1, 728.62, 2, 768.94, 453.6),
        ("m15-l1-a0-e-f54", 2, 80.52, 2, 768.94, 144.0),
        ("m12-l1-a0-f56", 2, 80.52, 2, 768.94, 144.0),
        ("s9-l1-e-f53", 1, 716.62, 2, 767.86, 453.6),
        ("s9-l1-e-f54", 2, 80.52, 2, 767.86, 144.0),
        ("s9-l3-e-f51", 1, 692.62, 2, 767.86, 453.6),
        ("s9-l3a-e-f51", 1, 692.62, 2, 767.86, 453.6),
        ("s9-l3a-e-f52", 2, 80.52, 2, 767.86, 144.0),
        ("m12-noref-e-a180-f54", 1, 728.62, 0, 0.0, 0.0),
    ];
    let mut wrong = Vec::new();
    for (doc, page, baseline, note_page, note_baseline, rule) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-0814/fn-defer-{doc}.docx"));
        let pages = export_pdf_pages(&std::fs::read(&path).expect("the fixture"), &format!("k0192_0814_fn_defer_{}", doc.replace('-', "_")));
        let got = pages.iter().enumerate().find_map(|(i, p)| baseline_of(p, "Xmark").map(|b| (i + 1, b)));
        match got {
            Some((p, b)) if p == *page && (b - baseline).abs() <= 0.5 => {}
            got => wrong.push(format!("{doc} Xmark: {got:?}, Word page {page} baseline {baseline:.2}")),
        }
        if *note_page > 0 {
            let got = pages.iter().enumerate().find_map(|(i, p)| baseline_of(p, "Note2.").map(|b| (i + 1, b)));
            match got {
                Some((p, b)) if p == *note_page && (b - note_baseline).abs() <= 0.5 => {}
                got => wrong.push(format!("{doc} note 2: {got:?}, Word page {note_page} baseline {note_baseline:.2}")),
            }
            let widths: Vec<f32> = pages.get(note_page - 1).map_or(Vec::new(), |p| p.hlines.iter().map(|(r, _)| r).chain(p.boxes.iter().map(|b| &b.rect)).filter(|r| (r.y1 - r.y0).abs() < 2.0).map(|r| (r.x1 - r.x0).abs()).filter(|w| *w > 50.0).collect());
            if !widths.iter().any(|w| (w - rule).abs() <= 1.0) {
                wrong.push(format!("{doc} the line over note 2: {widths:?}, Word {rule:.1}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} unlike Word:\n{}", wrong.len(), wrong.join("\n"));
}
