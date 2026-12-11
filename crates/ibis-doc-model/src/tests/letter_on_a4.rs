// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #364 T15 and T16 (tasks/doc/test-design/issue-364.md section 6): the MapPaperSize table gives Excel's measured percent for every margin sum
//! it was measured at (each row of test/fixtures/office-truth/2026-12-07-364-map-paper-size.tsv up to 7 in), and nothing for a sum no row measured.

use super::*;

const INCH: Emu = crate::geometry::EMU_PER_INCH;

fn measured() -> Vec<(f64, u32)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/office-truth/2026-12-07-364-map-paper-size.tsv");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines().filter(|l| !l.starts_with('#') && !l.starts_with("margin_sum_in")).map(|l| {
        let mut f = l.split('\t');
        (f.next().unwrap().parse().unwrap(), f.next().unwrap().parse().unwrap())
    }).collect()
}

fn sum(inches: f64) -> Emu {
    (inches * INCH as f64).round() as Emu
}

/// T15 (the table's part): every measured sum up to 7 in gives Excel's percent; the steps' both sides are rows of the measurements.
#[test]
fn every_measured_margin_sum_gives_excels_percent() {
    let rows = measured();
    assert!(rows.len() > 150, "{} rows", rows.len());
    let mut wrong = Vec::new();
    for (inches, percent) in rows.iter().copied().filter(|(i, _)| *i <= 7.0 + 1e-9) {
        if letter_on_a4_percent(sum(inches)) != Some(percent) {
            wrong.push((inches, percent, letter_on_a4_percent(sum(inches))));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
    for (from, to, _) in LETTER_ON_A4_PERCENT {
        for end in [from, to] {
            assert!(rows.iter().any(|(i, _)| (i * 100.0 - f64::from(end)).abs() < 1e-6), "the end {end} of a row is a measured sum");
        }
    }
}

/// T16 (1): a sum between two measured rows (inside a step's 0.01 in), past 7 in, and below 0 give nothing: no interpolation, no row's value nearby.
#[test]
fn a_margin_sum_no_row_measured_gives_nothing() {
    for inches in [0.795, 2.785, 6.905, 7.01, 7.5, 12.0] {
        assert_eq!(letter_on_a4_percent(sum(inches)), None, "{inches}");
    }
    assert_eq!(letter_on_a4_percent(-INCH / 10), None);
    // Inside a step the sum need not be a hundredth (2 cm margins: 1.5748 in).
    assert_eq!(letter_on_a4_percent(sum(1.5748)), Some(95));
}

/// The factor is the page's only when it is laid out as Letter's on A4.
#[test]
fn the_factor_is_for_letter_on_a4_only() {
    let mut print = SheetPrint::default();
    assert_eq!(print.letter_on_a4_factor(), None);
    print.letter_on_a4 = true;
    assert_eq!(print.letter_on_a4_factor(), Some(0.95), "the default margins, 0.7 + 0.7 in");
    print.margins[0] = 0;
    print.margins[1] = 0;
    assert_eq!(print.letter_on_a4_factor(), Some(0.96));
    // Landscape, the margins across the paper's short side are the top and bottom ones (test/fixtures/office-truth/2026-12-09-364-letter-on-a4-place.tsv: land-t25 at 96 %,
    // land-t75 at 95 %, whatever the left and right).
    print.landscape = true;
    print.margins = [INCH * 7 / 10, INCH * 7 / 10, INCH / 4, INCH / 4];
    assert_eq!(print.letter_on_a4_factor(), Some(0.96));
    print.margins[2..].copy_from_slice(&[INCH * 3 / 4, INCH * 3 / 4]);
    assert_eq!(print.letter_on_a4_factor(), Some(0.95));
}

/// T15b (fitToPage): a page fitted to pages is not Letter's on A4, at any margins (Excel lays it out on the A4 paper and does not shrink it:
/// test/fixtures/office-truth/2026-12-07-364-map-paper-size-fit.tsv, where every sum prints at the A4 scale).
#[test]
fn a_fitted_page_is_not_letters_on_a4() {
    let fit = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/office-truth/2026-12-07-364-map-paper-size-fit.tsv")).unwrap();
    let rows: Vec<Vec<&str>> = fit.lines().filter(|l| !l.starts_with('#') && !l.starts_with("margin_sum_in")).map(|l| l.split('\t').collect()).collect();
    assert!(rows.len() >= 9);
    for row in rows {
        assert_eq!(row[1], row[2], "{}: Excel prints the fitted page without a paper size at the A4 scale", row[0]);
        let mut print = SheetPrint { letter_on_a4: true, ..SheetPrint::default() };
        print.margins[0] = sum(row[0].parse::<f64>().unwrap() / 2.0);
        print.margins[1] = print.margins[0];
        assert!(print.letter_on_a4_factor().is_some(), "{}: not fitted, Letter's on A4", row[0]);
        print.fit_to = Some((1, 0));
        assert_eq!(print.letter_on_a4_factor(), None, "{}: fitted", row[0]);
    }
}

/// T16 (1) for S: every Normal font and size of the table gives its S, and a size between two rows, a size past them, a font not measured and a name of another spelling give nothing
/// (no interpolation, no nearest row).
#[test]
fn print_scale_s_only_for_what_was_measured() {
    use super::print_scale_s;
    assert_eq!(print_scale_s("ＭＳ Ｐゴシック", 11.0), Some(7.0)); // i18n-ok (typeface name)
    assert_eq!(print_scale_s("Calibri", 11.0), Some(6.6));
    assert_eq!(print_scale_s(" Calibri ", 11.0), Some(6.6), "the name trimmed");
    for (font, size) in [("Calibri", 11.5), ("Calibri", 13.0), ("Calibri", 8.0), ("Calibri", 16.0), ("Segoe UI", 11.0), ("MS PGothic", 11.0), ("calibri", 11.0)] {
        assert_eq!(print_scale_s(font, size), None, "{font} {size}");
    }
}

/// T14 (the table's part, without GDI): for every gap of the measurements, `round(S * d)` is Excel's whole gap, `d` the screen pixels under the baseline of the cell's font (GDI's at 96 dpi:
/// `tmDescent`, and the lower half of the external leading for 游ゴシック). Every row of the table is used by the measurements, and none is missing.
#[test]
fn print_scale_s_gives_every_measured_gap() {
    let d = |font: &str, size: &str| match (font, size) {
        ("Arial", "8" | "11") => 3,
        ("Arial", "14") => 4,
        ("Arial", "18") => 6,
        ("Arial", "24") => 7,
        ("Arial", "36") => 10,
        ("Arial", "48") => 14,
        ("Times New Roman", "36") => 12,
        ("ＭＳ Ｐゴシック", "36") => 7, // i18n-ok (typeface name)
        ("游ゴシック", "36") => 22, // i18n-ok (typeface name)
        _ => panic!("{font} {size}"),
    };
    let tsv = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/office-truth/2026-12-07-364-print-scale-s.tsv")).unwrap();
    let (mut wrong, mut normals) = (Vec::new(), std::collections::BTreeSet::new());
    for line in tsv.lines().filter(|l| !l.starts_with('#') && !l.starts_with("normal_font")) {
        let f: Vec<&str> = line.split('\t').collect();
        let s = super::print_scale_s(f[0], f[1].parse().unwrap()).unwrap_or_else(|| panic!("{} {} is measured", f[0], f[1]));
        normals.insert((f[0].to_string(), f[1].to_string()));
        let excel = (f[5].parse::<f64>().unwrap() + 0.08).round() as i32;
        if (s * f64::from(d(f[3], f[4])) + 0.5).floor() as i32 != excel {
            wrong.push(line.to_string());
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(normals.len(), super::PRINT_SCALE_S.len(), "every row of the table is measured");
}
