// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (F400, the bench's page counts): the bench's documents idx 83, 84, 113 and 118 had Word's page count with the build of
//! 2026-11-25 and have 1 to 5 pages more since. The cause is #234 B9 (55e7d234f): a page break that ends its paragraph needs room like any
//! line, so a page with no room for that line sends it on and the break makes another page. Word does that after a full page of text and
//! after another paragraph's picture, but not where only the paragraph's own floating picture leaves its line no room. The design, the
//! requirements and where every number comes from: `tasks/doc/test-design/issue-400-regress.md`.
//!
//! The documents are `test/fixtures/issue400-regress/*.docx` (made by `make.py` there; the text and the picture are ours): Letter, 1"
//! margins, Calibri 11 pt, single spacing. The expected numbers are what Word printed for them: Microsoft 365 Word on Windows (a development PC,
//! 2026-12-08), `scripts/corpus/office_truth_win.ps1 -Format docx` (p06, with a deletion: `-SaveAs revisions`, its all-markup PDF, as the
//! CLI prints markup by default). With `IBIS_400_WORD_PDFS` set to a folder of those PDFs (`<name>.pdf`), the tests read Word's PDFs
//! instead of exporting: every check then has to pass, which shows that the expected numbers are Word's.
//!
//! The bench's tests read the bench's own documents and Word's PDFs (`test/neurotic_docx_bench`, third-party data that is never
//! committed) from the folder `IBIS_BENCH_DIR` names, and end, saying so, without it.

use crate::export::{Format, Options, export};
use ibis_office_pdf::ibis_pdf::CharBox;

/// The characters of each page of `pdf`.
fn read_pdf(pdf: &[u8]) -> Vec<Vec<CharBox>> {
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf.to_vec()).expect("a PDF");
    let mut pages = Vec::new();
    ibis_office_pdf::ibis_pdf::interpret::visit_export_scenes(&mut container, |scene| {
        pages.push(scene.text_index.chars);
        Ok(())
    })
    .expect("the PDF's pages");
    pages
}

/// The pages of the fixture `name` (`test/fixtures/issue400-regress/<name>.docx`) exported as the CLI's `--export pdf` does it (markup
/// printed), or Word's PDF of it from `IBIS_400_WORD_PDFS`.
fn export_fixture(name: &str) -> Vec<Vec<CharBox>> {
    if let Some(dir) = std::env::var_os("IBIS_400_WORD_PDFS") {
        return read_pdf(&std::fs::read(std::path::Path::new(&dir).join(format!("{name}.pdf"))).expect("Word's PDF of the fixture"));
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue400-regress");
    let data = std::fs::read(root.join(format!("{name}.docx"))).expect("the fixture");
    export_bytes(&data, name)
}

fn export_bytes(data: &[u8], name: &str) -> Vec<Vec<CharBox>> {
    let presentation = ibis_formats::read(data).expect("a document");
    let out_dir = crate::test_support::private_dir(&format!("issue400_regress_{name}"));
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.to_string(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{name}.docx")),
        print_backgrounds: false,
        print_hidden_text: false,
        // As the CLI (`--no-print-markup` not given) and Word's all-markup PDF.
        print_markup: true,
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
    read_pdf(&std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("the PDF"))
}

/// The text of a page, spaces left out.
fn text(page: &[CharBox]) -> String {
    page.iter().map(|c| c.ch).filter(|c| !c.is_whitespace()).collect()
}

/// The 1-based number of the page `word` is on.
fn page_of(pages: &[Vec<CharBox>], word: &str) -> Option<usize> {
    pages.iter().position(|p| text(p).contains(word)).map(|i| i + 1)
}

/// The fixture has `count` pages and each of `words` is on its page.
fn assert_layout(name: &str, count: usize, words: &[(&str, usize)]) {
    let pages = export_fixture(name);
    let found: Vec<(&str, Option<usize>)> = words.iter().map(|(w, _)| (*w, page_of(&pages, w))).collect();
    assert_eq!(pages.len(), count, "{name}: Word's {count} pages (the words on pages {found:?})");
    for ((w, expected), (_, at)) in words.iter().zip(&found) {
        assert_eq!(*at, Some(*expected), "{name}: {w} is on page {expected}, as in Word's PDF");
    }
}

/// T01: a picture as big as the paper (text square round it) and a page break in one paragraph: Word prints the picture's page and
/// goes on to Bravo on the next (3 pages; the 11-25 build too). The paragraph's own picture does not send the break's line on.
#[cfg_attr(windows, test)]
fn issue400_regress_t01_a_page_break_beside_its_own_cover_picture_makes_one_page() {
    assert_layout("p01-cover-square-break", 3, &[("Alpha", 1), ("Bravo", 3)]);
}

/// T02: T01 with the text above and below the picture (topAndBottom): 3 pages.
#[cfg_attr(windows, test)]
fn issue400_regress_t02_the_same_with_top_and_bottom_wrapping() {
    assert_layout("p02-cover-topbottom-break", 3, &[("Alpha", 1), ("Bravo", 3)]);
}

/// T03: T01 with the picture behind the text (no wrapping): 3 pages (a guard: nothing keeps the line off).
#[cfg_attr(windows, test)]
fn issue400_regress_t03_the_same_with_the_picture_behind_the_text() {
    assert_layout("p03-cover-behind-break", 3, &[("Alpha", 1), ("Bravo", 3)]);
}

/// T04: a picture inside the margins as high as the text leaves 7.2 pt under it, less than the break's line: 3 pages (Word puts the
/// line under the picture, past the bottom margin).
#[cfg_attr(windows, test)]
fn issue400_regress_t04_a_page_break_under_its_own_tall_picture_makes_one_page() {
    assert_layout("p04-tall-square-break", 3, &[("Alpha", 1), ("Bravo", 3)]);
}

/// T05: T01 with the picture and the break deleted as a tracked change (as in the bench's idx 83 and 84), printed with markup: 3 pages.
#[cfg_attr(windows, test)]
fn issue400_regress_t05_the_same_deleted_and_printed_with_markup() {
    assert_layout("p06-cover-square-break-deleted", 3, &[("Alpha", 1), ("Bravo", 3)]);
}

/// T14: T01's cover paragraph after a line of text on the same page (as in the bench's idx 83): Word puts the paragraph and its picture on
/// page 2 and Bravo on page 3.
#[cfg_attr(windows, test)]
fn issue400_regress_t14_a_cover_paragraph_after_text_goes_on_and_makes_one_page() {
    assert_layout("p12-text-then-cover-break", 3, &[("Alpha", 1), ("Bravo", 3)]);
}

/// T15: T14 with the picture and the break deleted as a tracked change, printed with markup (the bench's idx 83 and 84): 3 pages.
#[cfg_attr(windows, test)]
fn issue400_regress_t15_the_same_deleted_and_printed_with_markup() {
    assert_layout("p13-text-then-cover-break-deleted", 3, &[("Alpha", 1), ("Bravo", 3)]);
}

/// T06: a paragraph with only a page break after 48 lines that fill the page: the break's line goes on to page 2 and breaks from there,
/// Bravo on page 3 (#234 W8 kept, Word's PDF of this fixture).
#[cfg_attr(windows, test)]
fn issue400_regress_t06_a_page_break_after_a_full_page_of_text_still_makes_a_page() {
    assert_layout("p07-full-page-then-break", 3, &[("Line01", 1), ("Line48", 1), ("Bravo", 3)]);
}

/// T07: the same after 47 lines, where the break's line fits: 2 pages.
#[cfg_attr(windows, test)]
fn issue400_regress_t07_a_page_break_with_room_on_the_page_makes_one_page() {
    assert_layout("p08-room-then-break", 2, &[("Line47", 1), ("Bravo", 2)]);
}

/// T08: T06 with the break's paragraph spaced as in the bench's idx 113 (10 pt after, 1.15 lines): 3 pages.
#[cfg_attr(windows, test)]
fn issue400_regress_t08_the_same_with_the_benchs_spacing() {
    assert_layout("p09-full-page-then-break-spaced", 3, &[("Line48", 1), ("Bravo", 3)]);
}

/// T09: a paragraph with only a page break that another paragraph's picture (set from the margin, down to the bottom margin) leaves no
/// room: Word sends it on, Bravo on page 4.
#[cfg_attr(windows, test)]
fn issue400_regress_t09_another_paragraphs_picture_does_send_the_break_on() {
    assert_layout("p10-other-picture-then-break", 4, &[("Delta", 2), ("Bravo", 4)]);
}

/// T10: T09 with a line of text (Echo) in place of the break: Echo on page 3.
#[cfg_attr(windows, test)]
fn issue400_regress_t10_another_paragraphs_picture_sends_a_line_of_text_on() {
    assert_layout("p11-other-picture-then-text", 3, &[("Delta", 2), ("Echo", 3)]);
}

/// T11: the cover picture with a line of text (Charlie) in its paragraph and no break: Word keeps Charlie on the picture's page (page 2,
/// at the top of the text, under the picture), Bravo on page 3. ibisOffice puts Charlie on page 3 (before and after 11-25: not the regression).
#[cfg_attr(windows, test)]
#[ignore = "#400: 実装待ち（段落自身の図に押されて次のページに出る文字の行。11-25 より前から）"]
fn issue400_regress_t11_a_line_of_text_beside_its_own_cover_picture_stays_on_its_page() {
    assert_layout("p05-cover-square-text", 3, &[("Charlie", 2), ("Bravo", 3)]);
}

/// The bench's document `stem` in `corpus/word/<folder>`, exported, has `expected` pages, or (`None`) the page count of the bench's PDF.
fn bench_page_count(folder: &str, stem: &str, expected: Option<usize>) -> Option<String> {
    let root = std::path::PathBuf::from(std::env::var_os("IBIS_BENCH_DIR")?);
    let dir = root.join("corpus/word").join(folder);
    let docx = std::fs::read(dir.join(format!("docx/{stem}.docx"))).expect("the bench's document");
    let word_pages = expected.unwrap_or_else(|| read_pdf(&std::fs::read(dir.join(format!("pdf/{stem}.pdf"))).expect("Word's PDF")).len());
    // The stems share their first part: the last ten characters tell them apart.
    let ours = export_bytes(&docx, &format!("bench_{}", &stem[stem.len() - 10..])).len();
    (ours != word_pages).then(|| format!("{}: Word {word_pages} page(s), ibisOffice {ours}", &stem[stem.len() - 10..]))
}

fn assert_bench_page_counts(what: &str, docs: &[(&str, &str, Option<usize>)]) {
    if std::env::var_os("IBIS_BENCH_DIR").is_none() {
        eprintln!("IBIS_BENCH_DIR is not set: the bench's documents are not checked");
        return;
    }
    let failed: Vec<String> = docs.iter().filter_map(|(folder, stem, expected)| bench_page_count(folder, stem, *expected)).collect();
    assert!(failed.is_empty(), "{what}: the bench's documents have Word's page count: {failed:?}");
}

/// T12: the bench's idx 83 and 84 (a deleted cover picture and a page break in one paragraph): 8 and 13 pages, as Word 365 on Windows
/// prints them with markup (`office_truth_win.ps1 -SaveAs revisions`, 2026-12-08). (The bench's own PDF of 84, from Word on a Mac, has 14:
/// a blank page before the cover that Word on Windows does not make.)
#[cfg_attr(windows, test)]
fn issue400_regress_t12_the_benchs_documents_with_a_cover_picture_have_words_page_count() {
    assert_bench_page_counts(
        "idx 83, 84",
        &[
            ("tracking_without_comments", "3bfcb371e2_00003fff80a444ad2f706c74f3c0d9fbef00d7a99ba0c105__vs__5203829c7a_001cc92b88566d5f930fe57f25813c0bf52a7bdc72c217d0_redline_1b64829cd7", Some(8)),
            ("tracking_without_comments", "3bfcb371e2_00003fff80a444ad2f706c74f3c0d9fbef00d7a99ba0c105__vs__a5f2b9318d_002aa60c2ae1187417b4b157c5ec6450324cc056ec551a12_redline_52a3f84699", Some(13)),
        ],
    );
}

/// T13: the bench's idx 113 and 118: Word 106 and 109 pages (the bench's PDFs). Word's PDFs have 10 almost blank pages (a page break after a full page,
/// as T06); ibisOffice now has 5 of them and two more pages before them; the 11-25 build had none of them and matched the count by chance.
#[cfg_attr(windows, test)]
#[ignore = "#400: 実装待ち（白紙のページの数と、その前のページの流れが Word と違う。11-25 のビルドの一致は偶然）"]
fn issue400_regress_t13_the_benchs_documents_with_page_breaks_after_full_pages_have_words_page_count() {
    assert_bench_page_counts(
        "idx 113, 118",
        &[
            ("with_comments_clean", "da7fb8a123_sample_document_word_repair_of_our_output_word_r", None),
            ("with_comments_tracking", "970fd9303f_sample_document_word_repair_of_our_output_word_r__vs__8441c4ae21_sd_2517_localized_heading_styles_redline_9c71031b8a", None),
        ],
    );
}
