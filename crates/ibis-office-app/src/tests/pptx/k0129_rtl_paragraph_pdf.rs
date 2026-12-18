// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 T68, T69 (tasks/doc/test-design/K0129-rtl-drawing.md): where a paragraph's text is on the slide with `algn` (l, r, ctr, just, dist), `rtl`, `marL` and `marR`. The file is
//! 22 text boxes (6 000 000 EMU wide, no inset) with "Hello" in 14 pt, and the numbers are those of Windows PowerPoint 365's PDF of it (`pdftotext -bbox`, the x of the word's left edge, pt).

use crate::export::{Format, Options, export};

/// (the box's number, what is set, the x of the word's left edge in PowerPoint's PDF). The boxes 18 to 21 are the bullets and the first-line indent (not here: T69's bullets).
const POWERPOINT: [(usize, &str, f32); 18] = [
    (0, "algn=l rtl=0", 78.744),
    (1, "algn=l rtl=1", 78.984),
    (2, "algn=r rtl=0", 517.54),
    (3, "algn=r rtl=1", 517.66),
    (4, "algn=ctr rtl=0", 298.18),
    (5, "algn=ctr rtl=1", 298.30),
    (6, "algn=just rtl=0 (one line: its start side)", 78.744),
    (7, "algn=just rtl=1 (one line: its start side)", 517.66),
    (10, "marL=72pt algn=l rtl=0", 150.77),
    (11, "marR=72pt algn=l rtl=0", 78.744),
    (12, "marL=72pt algn=r rtl=0", 517.54),
    (13, "marR=72pt algn=r rtl=0", 445.51),
    (14, "marL=72pt algn=l rtl=1 (marL is the right margin)", 78.984),
    (15, "marR=72pt algn=l rtl=1 (marR is the left margin)", 151.01),
    (16, "marL=72pt algn=r rtl=1", 445.63),
    (17, "marR=72pt algn=r rtl=1", 517.66),
    (8, "algn=dist rtl=0 (first letter at the left)", 78.744),
    (9, "algn=dist rtl=1 (first letter at the left)", 78.864),
];

/// The x of the left edge of every word of each of the text boxes (a bullet is a word), in the order of their y.
fn lines() -> Vec<Vec<f32>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::fs::read(root.join("test/editing/k0129-pptx-rtl-probe.pptx")).expect("the file");
    let presentation = ibis_formats::read(&data).expect("a presentation");
    let out_dir = crate::test_support::private_dir("k0129_pptx_rtl_paragraph_pdf");
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: "slide".into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some("probe.pptx".into()),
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
    let mut words: Vec<(f32, f32, String)> = xml.lines().map(str::trim).filter(|l| l.starts_with("<word ")).map(|l| (number(l, "yMin"), number(l, "xMin"), l.split_once('>').unwrap().1.trim_end_matches("</word>").to_string())).collect();
    words.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.partial_cmp(&b.1).unwrap()));
    // The words of a line: the words in the same y (the spread "Hello" of the distributed boxes is five, a bullet is a little off the text's y).
    let mut lines: Vec<(f32, Vec<f32>)> = Vec::new();
    for (y, x, _) in words {
        match lines.last_mut() {
            Some(l) if (y - l.0).abs() <= 3.0 => l.1.push(x),
            _ => lines.push((y, vec![x])),
        }
    }
    if std::env::var_os("K0129_PRINT_WORDS").is_some() {
        println!("{lines:?}");
    }
    lines.into_iter().map(|mut l| { l.1.sort_by(|a, b| a.total_cmp(b)); l.1 }).collect()
}

/// The x of the left edge of the first word of each of the text boxes, in the order of their y.
fn lefts() -> Vec<f32> {
    lines().into_iter().map(|l| l[0]).collect()
}

/// K0129 T69: bullets and the first-line indent (boxes 18 to 21 of the same file; PowerPoint 365's PDF): marL 54 pt, indent -27 pt, a bullet: left to right the bullet is at 105.74 and the text
/// at 132.77; right to left (left aligned) the text is at 78.98 and the bullet 27.03 past its end, at 134.69. An indent of 36 pt without a bullet moves the first line to 114.74 from the
/// left, and to the right in a right to left paragraph (left aligned: the text does not move, 78.98).
#[test]
fn k0129_pptx_rtl_bullets_and_first_line_indent_are_where_powerpoint_puts_them() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let lines = lines();
    let at = |box_: usize, word: usize| lines.get(box_).and_then(|l| l.get(word)).copied().unwrap_or(f32::NAN);
    let mut wrong = Vec::new();
    for (box_, word, theirs, what) in [
        (18, 0, 105.74, "left to right: the bullet"),
        (18, 1, 132.77, "left to right: the text"),
        (19, 0, 114.74, "left to right: the first line's indent"),
        (20, 0, 78.984, "right to left: the text"),
        (20, 1, 134.69, "right to left: the bullet, after the text's end"),
        (21, 0, 78.984, "right to left: the first line's indent does not move left aligned text"),
    ] {
        // (The PDF is laid out on the 1920 px page: two pixels to a point, so a position is on a half point, and a bullet's is the sum of three of them.)
        if !((at(box_, word) - theirs).abs() < 0.75) {
            wrong.push(format!("{box_} {what}: {:.2} (PowerPoint {theirs:.2})", at(box_, word)));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("
"));
}

#[test]
fn k0129_pptx_paragraph_margins_and_alignment_are_where_powerpoint_puts_them() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let ours = lefts();
    let mut wrong = Vec::new();
    for (index, what, theirs) in POWERPOINT {
        let here = ours.get(index).copied().unwrap_or(f32::NAN);
        if !((here - theirs).abs() < 0.6) {
            wrong.push(format!("{index} {what}: {here:.2} (PowerPoint {theirs:.2})"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("
"));
}
