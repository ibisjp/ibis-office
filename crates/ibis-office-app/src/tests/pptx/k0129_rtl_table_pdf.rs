// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 T70 (tasks/doc/test-design/K0129-rtl-drawing.md): a table whose `a:tblPr` has `rtl="1"`. The files are a table of three columns (2 000 000, 1 000 000 and 1 500 000 EMU wide,
//! at x 1 000 000) with A1 B1 C1 and a row of A2 (right aligned) and B2 (spanning B and C), `rtl` 0 and 1, and the numbers are those of Windows PowerPoint 365's PDF of them
//! (`pdftotext -bbox`, the x of the word's left edge, pt): turned over, the first column is at the right end, a merged cell covers the columns it spans in the file's order (B2 is over C and
//! B), the text keeps its own alignment, and a cell's left border (`lnL`) is at its right.

use crate::export::{Format, Options, export};

/// The words of the PDF of a table file: (text, x of its left edge).
fn words(name: &str) -> Vec<(String, f32)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::fs::read(root.join(format!("test/editing/{name}.pptx"))).expect("the file");
    let presentation = ibis_formats::read(&data).expect("a presentation");
    let out_dir = crate::test_support::private_dir(&format!("k0129_pptx_rtl_table_{name}"));
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: "slide".into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some("table.pptx".into()),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false, dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    let out = crate::test_support::pdftotext().args(["-f", "1", "-l", "1", "-bbox"]).arg(out_dir.join("slide.pdf")).arg("-").output().expect("pdftotext (poppler) is needed");
    let xml = String::from_utf8_lossy(&out.stdout).into_owned();
    let number = |line: &str, key: &str| -> f32 { line.split(&format!("{key}=\"")).nth(1).and_then(|s| s.split('"').next()).and_then(|s| s.parse().ok()).unwrap() };
    xml.lines().map(str::trim).filter(|l| l.starts_with("<word ")).map(|l| (l.split_once('>').unwrap().1.trim_end_matches("</word>").to_string(), number(l, "xMin"))).collect()
}

fn check(name: &str, theirs: &[(&str, f32)]) {
    let ours = words(name);
    let mut wrong = Vec::new();
    for (text, x) in theirs {
        let here = ours.iter().find(|w| w.0 == *text).map_or(f32::NAN, |w| w.1);
        if !((here - x).abs() < 0.75) {
            wrong.push(format!("{name} {text}: {here:.2} (PowerPoint {x:.2})"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("
"));
}

#[test]
fn k0129_pptx_table_left_to_right_is_where_powerpoint_puts_it() {
    check("k0129-pptx-rtl-table-0", &[("A1", 78.744), ("B1", 236.26), ("C1", 315.0)]);
}

#[test]
fn k0129_pptx_table_right_to_left_is_turned_over_as_powerpoint_does() {
    check("k0129-pptx-rtl-table-1", &[("C1", 78.744), ("B2", 78.744), ("B1", 196.87), ("A1", 275.62), ("A2", 416.04)]);
}
