// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 (`tasks/doc/test-design/K0129-rtl-glyph-order.md`, part 2): bold, italic and the size of Arabic and Hebrew text in the document. Word goes by the run: `w:rtl` or `w:cs` makes it take `w:bCs`, `w:iCs` and
//! `w:szCs`; a run with neither takes `w:b`, `w:i` and `w:sz`, whatever its letters are (Word 16.0.20625's PDF of `test/editing/k0129-rtl-bold.docx`, 2026-12-16).
use crate::docx::flow_layout::Item;
use gpui_kit::{FontStyle, FontWeight};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0129_s01_bold_italic_and_size_of_rtl_letters_go_by_the_run", by_the_run as fn()),
        ("docx::k0129_s03_every_script_takes_the_size_bold_and_italic_of_its_run", every_script as fn()),
        ("docx::k0129_s02_bold_and_italic_of_an_arabic_and_a_hebrew_markdown", markdown as fn()),
    ]
}

/// The repository.
fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A line of the pages: its Latin letters and digits, and the bold, italic and size of its right to left letters (all the kinds found, in order).
struct Line {
    page: usize,
    y: f32,
    latin: String,
    rtl: String,
    looks: Vec<(bool, bool, i32)>,
}

fn lines(presentation: &ibis_doc_model::Presentation) -> Vec<Line> {
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let resources = cx.update(|app| {
        let mut resources = crate::render::shape_view::Resources::new(presentation, app);
        resources.print = true;
        resources.exact = true;
        resources.preload.wait_all();
        resources
    });
    let pages = crate::docx::flow_layout::pages(presentation.flow.as_ref().expect("a flowing document"), &resources);
    let mut out: Vec<Line> = Vec::new();
    for (page, p) in pages.pages.iter().enumerate() {
        for item in &p.items {
            // (A run of joined Arabic letters is an `Item::Scaled`.)
            let (Item::Text { y, text, font, size, .. } | Item::Scaled { y, text, font, size, .. }) = item else { continue };
            let at = match out.iter().position(|l| l.page == page && (l.y - y).abs() < 0.5) {
                Some(at) => at,
                None => {
                    out.push(Line { page, y: *y, latin: String::new(), rtl: String::new(), looks: Vec::new() });
                    out.len() - 1
                }
            };
            for c in text.chars() {
                if matches!(c as u32, 0x0590..=0x06FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC) {
                    out[at].rtl.push(c);
                    let look = (font.weight >= FontWeight::SEMIBOLD, font.style != FontStyle::Normal, size.round() as i32);
                    if !out[at].looks.contains(&look) {
                        out[at].looks.push(look);
                    }
                } else {
                    out[at].latin.push(c);
                }
            }
        }
    }
    out
}

/// The 21 lines of the file: the run's `w:rtl` and `w:cs` (0 or 1 each), the one property it has, and how Word draws its letters (bold, italic, points).
const WORD: [(&str, bool, bool, i32); 21] = [
    ("00 :", false, false, 14),
    ("00 b:", true, false, 14),
    ("00 bCs:", false, false, 14),
    ("00 i:", false, true, 14),
    ("00 iCs:", false, false, 14),
    ("00 sz40:", false, false, 20),
    ("00 szCs40:", false, false, 14),
    ("10 :", false, false, 14),
    ("10 b:", false, false, 14),
    ("10 bCs:", true, false, 14),
    ("10 i:", false, false, 14),
    ("10 iCs:", false, true, 14),
    ("10 sz40:", false, false, 14),
    ("10 szCs40:", false, false, 20),
    ("01 :", false, false, 14),
    ("01 b:", false, false, 14),
    ("01 bCs:", true, false, 14),
    ("01 i:", false, false, 14),
    ("01 iCs:", false, true, 14),
    ("01 sz40:", false, false, 14),
    ("01 szCs40:", false, false, 20),
];

fn by_the_run() {
    let file = std::fs::read(root().join("test/editing/k0129-rtl-bold.docx")).expect("the file");
    let lines = lines(&ibis_formats::open(file).expect("a document").presentation);
    let mut wrong = Vec::new();
    for (label, bold, italic, size) in WORD {
        let Some(line) = lines.iter().find(|l| l.latin.trim() == label) else {
            wrong.push(format!("{label} has no line"));
            continue;
        };
        if line.looks != [(bold, italic, size)] {
            wrong.push(format!("{label} (bold, italic, size) {:?}, in Word {:?}", line.looks, (bold, italic, size)));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// `k0129-cs-runs.docx`: a text of 7 scripts in a run that is neither, in a `w:rtl` and in a `w:cs` one, each with `w:b`, `w:i`, `w:sz` 21 and `w:szCs` 56. Word draws all of the first seven in bold italic of
/// 10.5 points and all of the others in plain letters of 28 points.
fn every_script() {
    let file = std::fs::read(root().join("test/editing/k0129-cs-runs.docx")).expect("the file");
    let presentation = ibis_formats::open(file).expect("a document").presentation;
    let mut wrong = Vec::new();
    let mut runs = 0;
    for block in &presentation.flow.as_ref().expect("a flowing document").body {
        let ibis_doc_model::Block::Paragraph(p) = block else { continue };
        for run in &p.runs {
            let ibis_doc_model::FlowRunKind::Text(text) = &run.kind else { continue };
            let want = if runs < 7 { (1050, true, true) } else { (2800, false, false) };
            for c in text.chars() {
                let got = (run.style.size_for(c), run.style.bold_for(c), run.style.italic_for(c));
                if got != want {
                    wrong.push(format!("run {runs} {c:?}: {got:?}, in Word {want:?}"));
                }
            }
            runs += 1;
        }
    }
    assert_eq!(runs, 21);
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// A heading, a word in `**`, one in `*`, the head of a table, and plain text (which stays plain).
fn markdown() {
    let mut wrong = Vec::new();
    for (locale, [heading, bold, italic, head, plain]) in [("ar", ["\u{633}\u{633}", "\u{628}\u{628}", "\u{62a}\u{62a}", "\u{62b}\u{62b}", "\u{62f}\u{62f}"]), ("he", ["\u{5d0}\u{5d0}", "\u{5d1}\u{5d1}", "\u{5d2}\u{5d2}", "\u{5d3}\u{5d3}", "\u{5d4}\u{5d4}"])] {
        let text = format!("# {heading}\n\n**{bold}**\n\n*{italic}*\n\n| {head} |\n| --- |\n| {plain} |\n");
        let opened = ibis_formats::markdown::open_markdown_for_locale(text.into_bytes(), locale).expect("a Markdown");
        let lines = lines(&opened.presentation);
        // (By the letter: Arabic letters may come in their joined forms' own code points, and then the line's order says which it is.)
        assert_eq!(lines.iter().filter(|l| !l.rtl.is_empty()).count(), 5, "{locale}: a line to each");
        let looks: Vec<(bool, bool)> = lines.iter().filter(|l| !l.rtl.is_empty()).flat_map(|l| l.looks.first().map(|k| (k.0, k.1))).collect();
        for (k, (what, want)) in [("heading", (true, false)), ("**", (true, false)), ("*", (false, true)), ("table head", (true, false)), ("table cell", (false, false))].into_iter().enumerate() {
            if looks[k] != want {
                wrong.push(format!("{locale} {what}: (bold, italic) {:?}, not {want:?}", looks[k]));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
