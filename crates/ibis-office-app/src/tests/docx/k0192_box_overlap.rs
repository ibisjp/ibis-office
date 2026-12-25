// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400: a paragraph whose line the shapes before it send below the page's end goes on to the next page with its own shapes (a `wrapSquare` box as wide as the text, after another).
//! The documents are `test/fixtures/k0192-box-overlap` (letters and plain boxes), the numbers Windows Word's PDFs of them, 2026-12-17: a letter's baseline, a box's top (`S4`: the fourth of the
//! document), the pages divided by ` / `.

#[cfg(windows)]
use crate::docx_k0192_phase_h6::export_pdf_pages;

#[cfg(windows)]
const WORD: &[(&str, &str)] = &[
    ("14-20", "A83.2 S1:92.0 S2:297.0 S3:507.0 / S4:92.0 S5:262.0 S6:472.0 / C83.2 D97.0"),
    ("14-21", "A83.2 S1:92.0 S2:297.0 S3:507.0 / B83.2 S4:92.0 S5:262.0 S6:472.0 / C83.2 D97.0"),
    ("14-22", "A83.2 S1:92.0 S2:297.0 S3:507.0 / C146.8 D160.6 S4:92.0"),
    ("14-23", "A83.2 S1:92.0 S2:297.0 S3:507.0 / B83.2 C146.8 D160.6 S4:92.0"),
    ("14-24", "A83.2 S1:92.0 S2:297.0 S3:507.0 / C97.0 D110.8 S4:92.0"),
    ("14-25", "A83.2 S1:92.0 S2:297.0 S3:507.0 / C97.0 D110.8"),
    ("14-26", "A83.2 S1:92.0 S2:297.0 S3:507.0 / B83.2 C97.0 D110.8"),
    ("14-27", "A83.2 C525.7 D539.5 S1:92.0 S2:297.0 S3:105.8"),
    ("14-28", "A83.2 B511.9 C525.7 D539.5 S1:92.0 S2:297.0 S3:105.8"),
    ("14-29", "A83.2 C694.4 D708.2 S1:92.0 S2:297.0 S3:105.8 S4:275.8 S5:485.8"),
    ("14-30", "A83.2 B680.6 C694.4 D708.2 S1:92.0 S2:297.0 S3:105.8 S4:275.8 S5:485.8"),
    ("14-31", "A83.2 S1:92.0 S2:297.0 / S3:92.0 S4:262.0 S5:472.0 / C83.2 D97.0"),
    ("14-32", "A83.2 S1:92.0 S2:297.0 S3:528.0 / C83.2 D97.0"),
    ("14-33", "A83.2 S1:92.0 / C256.8 D270.7 S2:92.0 S3:372.0 S4:528.0"),
    ("14-34", "A83.2 S1:92.0 S2:297.0 S3:507.0 / C256.8 D270.7 S4:92.0 S5:372.0 S6:528.0"),
    ("14-35", "A83.2 S1:92.0 S2:297.0 S3:507.0 / B83.2 C256.8 D270.7 S4:92.0 S5:372.0 S6:528.0"),
    ("15-20", "A83.2 S1:92.0 S2:297.0 S3:507.0 / C426.8 D440.6 S4:92.0 S5:262.0 S6:472.0"),
    ("15-21", "A83.2 S1:92.0 S2:297.0 S3:507.0 / B83.2 C426.8 D440.6 S4:92.0 S5:262.0 S6:472.0"),
    ("15-22", "A83.2 S1:92.0 S2:297.0 S3:507.0 / C146.8 D160.6 S4:92.0"),
    ("15-23", "A83.2 S1:92.0 S2:297.0 S3:507.0 / B83.2 C146.8 D160.6 S4:92.0"),
    ("15-24", "A83.2 S1:92.0 S2:297.0 S3:507.0 / C97.0 D110.8 S4:92.0"),
    ("15-25", "A83.2 S1:92.0 S2:297.0 S3:507.0 / C97.0 D110.8"),
    ("15-26", "A83.2 S1:92.0 S2:297.0 S3:507.0 / B83.2 C97.0 D110.8"),
    ("15-27", "A83.2 C525.7 D539.5 S1:92.0 S2:297.0 S3:105.8"),
    ("15-28", "A83.2 B511.9 C525.7 D539.5 S1:92.0 S2:297.0 S3:105.8"),
    ("15-29", "A83.2 C694.4 D708.2 S1:92.0 S2:297.0 S3:105.8 S4:275.8 S5:485.8"),
    ("15-30", "A83.2 B680.6 C694.4 D708.2 S1:92.0 S2:297.0 S3:105.8 S4:275.8 S5:485.8"),
    ("15-31", "A83.2 S1:92.0 S2:297.0 / S3:92.0 S4:262.0 S5:420.0 / C83.2 D97.0"),
    ("15-32", "A83.2 S1:92.0 S2:297.0 / C97.0 D110.8 S3:456.0"),
    ("15-33", "A83.2 S1:92.0 / C256.8 D270.7 S2:92.0 S3:372.0 S4:456.0"),
    ("15-34", "A83.2 S1:92.0 S2:297.0 S3:507.0 / C256.8 D270.7 S4:92.0 S5:372.0 S6:456.0"),
    ("15-35", "A83.2 S1:92.0 S2:297.0 S3:507.0 / B83.2 C256.8 D270.7 S4:92.0 S5:372.0 S6:456.0"),
];

/// Below mode 15, Word takes the paragraphs after one whose own boxes fill the page on to a further page; they stand in the gap between the boxes here (as in 0.8.12: `tasks/todo-docx.md`).
#[cfg(windows)]
const AFTER_IS_ANOTHERS: &[&str] = &["14-20", "14-21", "14-31"];

#[test]
#[cfg(windows)]
fn a_paragraph_sent_on_by_the_boxes_before_it_takes_its_own_along() {
    let mut wrong = Vec::new();
    for (name, word) in WORD {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/k0192-box-overlap/ov-{name}.docx"));
        let pages = export_pdf_pages(&std::fs::read(path).expect("the fixture"), &format!("k0192_overlap_{name}"));
        let first = pages[0].find_word("A").expect("the first letter").3 - 83.2;
        for (n, page) in word.split(" / ").enumerate() {
            for mark in page.split_whitespace() {
                let digits = if mark.starts_with('S') { mark.find(':').unwrap() + 1 } else { 1 };
                let (what, want) = (mark[..digits].trim_end_matches(':'), mark[digits..].parse::<f32>().unwrap());
                if AFTER_IS_ANOTHERS.contains(name) && matches!(what, "C" | "D") {
                    continue;
                }
                let got = pages.get(n).and_then(|p| match what.strip_prefix('S') {
                    Some(number) => p.boxes.iter().find(|b| b.fill.is_some_and(|f| f[..3] == [number.parse::<u8>().unwrap(), 0x80, 0x40])).map(|b| b.rect.y0),
                    None => p.find_word(what).map(|w| w.3 - first),
                });
                if got.is_none_or(|got| (got - want).abs() > 0.35) {
                    wrong.push(format!("{name} page {}: {what} at {got:.2?}, Word {want}", n + 1));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
