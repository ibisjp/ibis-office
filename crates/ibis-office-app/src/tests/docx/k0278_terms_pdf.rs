// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0278 T04: a made-up agreement whose first article refers to numbers of articles has the pages and the lines of Word's PDF (2 pages, 52 lines; with the sentences named in place of the
//! numbers it had 3 and 58). Word's lines are in `test/fixtures/office-truth/k0278/terms-lines.tsv`.
use crate::export::{Format, Options, export};
use ibis_office_pdf::ibis_pdf::{PdfContainer, interpret};

/// The page and the letters of each line, without the spaces.
fn lines(pdf: Vec<u8>) -> Vec<(usize, String)> {
    let mut container = PdfContainer::from_bytes(pdf).expect("a PDF");
    let pages = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
    let mut out = Vec::new();
    for i in 0..pages {
        let scene = interpret::interpret_page_scene(&mut container, i).expect("a page");
        let mut lines: Vec<(f32, Vec<(f32, char)>)> = Vec::new();
        for c in scene.text_index.chars.iter().filter(|c| !c.ch.is_whitespace()) {
            let middle = (c.rect_pt.y0 + c.rect_pt.y1) / 2.0;
            match lines.iter_mut().find(|(y, _)| (*y - middle).abs() < 5.0) {
                Some((_, line)) => line.push((c.rect_pt.x0, c.ch)),
                None => lines.push((middle, vec![(c.rect_pt.x0, c.ch)])),
            }
        }
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, mut line) in lines {
            line.sort_by(|a, b| a.0.total_cmp(&b.0));
            out.push((i + 1, line.into_iter().map(|(_, c)| c).collect()));
        }
    }
    out
}

#[test]
fn k0278_t04_the_agreement_has_words_pages_and_lines() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/office-truth/k0278");
    let presentation = ibis_formats::read(&std::fs::read(folder.join("terms.docx")).unwrap()).unwrap();
    let out_dir = crate::test_support::private_dir("k0278-t04");
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: "terms".into(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some("terms.docx".into()),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        markup_view: Default::default(),
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    let ours = lines(std::fs::read(out_dir.join("terms.pdf")).unwrap());
    let words: Vec<(usize, String)> = std::fs::read_to_string(folder.join("terms-lines.tsv"))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split_once('\t').map(|(page, text)| (page.parse().unwrap(), text.to_string())).unwrap())
        .collect();
    assert_eq!(words.len(), 52);
    for (word, our) in words.iter().zip(&ours) {
        assert_eq!(word, our);
    }
    assert_eq!(ours.len(), words.len());
}
