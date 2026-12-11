// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (F400, the bench's page counts), the group G7 (documents with tables): (R-A) an empty paragraph, or one of spaces only, in a table's
//! cell is as high as a line of its Latin typeface (`w:rFonts/@w:ascii`), as in the body, whatever its East Asian typeface; (R-B) a table with an automatic
//! width in a cell does not widen the outer table's column for its text: the text wraps in the column. The design, the requirements and where every
//! number comes from: `tasks/doc/test-design/issue-400-tables.md`.
//!
//! The documents are `test/fixtures/issue400-tables/*.docx` (made by `make.py` there; the text is ours): Letter, 1" margins, Calibri 11 pt by default,
//! "Alpha" before the table and "Omega" after it. The expected numbers are what Word printed for them: Microsoft 365 Word on Windows (a development PC, 2026-12-08),
//! `scripts/corpus/office_truth_win.ps1 -Format docx`. Points, the origin at the page's top left, y down. The checks compare distances between words of
//! one typeface and size (the glyph boxes cancel out) and where a table's vertical borders are.
//!
//! The last two tests read the bench's own documents and Word's PDFs (`test/neurotic_docx_bench`, third-party data that is never committed): they end,
//! saying so, where the bench is not.

use super::docx_issue400_paragraph_borders::{Page, export_bytes, read_pdf, word};

/// The fixture `name` (`test/fixtures/issue400-tables/<name>.docx`) exported as the CLI's `--export pdf` does it. With `IBIS_400_TABLES_WORD_PDFS` set to
/// a folder of Word's PDFs of the fixtures (`<name>.pdf`), the tests read those instead: every check then has to pass, which shows that the expected numbers
/// are Word's as this reading sees them.
fn export_fixture(name: &str) -> Vec<Page> {
    if let Some(dir) = std::env::var_os("IBIS_400_TABLES_WORD_PDFS") {
        return read_pdf(&std::fs::read(std::path::Path::new(&dir).join(format!("{name}.pdf"))).expect("Word's PDF of the fixture"));
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue400-tables");
    let data = std::fs::read(root.join(format!("{name}.docx"))).expect("the fixture");
    export_bytes(&data, name)
}

/// How far a distance between two words, or a border, may be from Word's (pt). Word's own numbers move by 0.12 pt from row to row (its rounding to its units).
const TOL: f32 = 0.75;

fn near(actual: f32, expected: f32) -> bool {
    (actual - expected).abs() <= TOL
}

/// The top of `b` is `expected` below the top of `a` (both on `page`), as Word draws them.
fn assert_gap(what: &str, page: &Page, a: &str, b: &str, expected: f32) {
    let (ra, rb) = (word(what, page, a), word(what, page, b));
    let got = rb.y0 - ra.y0;
    assert!(near(got, expected), "{what}: {b} is {expected} pt below {a} in Word's PDF (within {TOL} pt); in ibisOffice's, {got:.2} pt");
}

/// The left of `b` is `expected` right of the left of `a`.
fn assert_across(what: &str, page: &Page, a: &str, b: &str, expected: f32) {
    let (ra, rb) = (word(what, page, a), word(what, page, b));
    let got = rb.x0 - ra.x0;
    assert!(near(got, expected), "{what}: {b} starts {expected} pt right of {a} in Word's PDF (within {TOL} pt); in ibisOffice's, {got:.2} pt");
}

/// The table's vertical borders are where Word draws them.
fn assert_columns(what: &str, page: &Page, expected: &[f32]) {
    let got = &page.columns;
    assert!(
        got.len() == expected.len() && got.iter().zip(expected).all(|(g, e)| near(*g, *e)),
        "{what}: the table's vertical borders are at {expected:?} in Word's PDF (within {TOL} pt); in ibisOffice's at {got:?}"
    );
}

fn one_page(what: &str, name: &str) -> Vec<Page> {
    let pages = export_fixture(name);
    assert_eq!(pages.len(), 1, "{what}: Word prints 1 page; ibisOffice {}", pages.len());
    pages
}

// ---- R-A: an empty paragraph in a table's cell ----

/// Rows of text (Row01, Row03, ...) between rows of empty paragraphs, single spacing: a row of text and an empty row are 26.28 pt (Arial 11 pt: 12.65 pt a
/// line, twice, and the borders), Row01 to Row09 105.24 pt, in Word's PDFs of e01-e05 and e13 alike.
fn assert_empty_rows_as_high_as_arial(what: &str, name: &str) {
    let pages = one_page(what, name);
    let p = &pages[0];
    assert_gap(what, p, "Row01", "Row03", 26.28);
    assert_gap(what, p, "Row01", "Row09", 105.24);
}

/// T01 (e01): Arial with ＭＳ 明朝 as its East Asian typeface: an empty paragraph in a cell is as high as an Arial line, not as a ＭＳ 明朝 one.
#[cfg_attr(windows, test)]
fn issue400_tables_t01_an_empty_cell_paragraph_is_as_high_as_its_latin_typeface() {
    assert_empty_rows_as_high_as_arial("e01", "e01-empty-arial-ea-mincho");
}

/// T02 (e02): the East Asian typeface is Calibri (no Japanese in it): still Arial's height.
#[cfg_attr(windows, test)]
fn issue400_tables_t02_an_east_asian_latin_typeface_does_not_matter() {
    assert_empty_rows_as_high_as_arial("e02", "e02-empty-arial-ea-calibri");
}

/// T03 (e03): the mark's East Asian language is Japanese: still Arial's height.
#[cfg_attr(windows, test)]
fn issue400_tables_t03_a_japanese_language_does_not_matter() {
    assert_empty_rows_as_high_as_arial("e03", "e03-empty-arial-ea-mincho-ja");
}

/// T04 (e04): `w:hint="eastAsia"` on the mark's fonts: still Arial's height.
#[cfg_attr(windows, test)]
fn issue400_tables_t04_the_east_asian_hint_does_not_matter() {
    assert_empty_rows_as_high_as_arial("e04", "e04-empty-arial-hint-eastasia");
}

/// T05 (e05): the East Asian typeface Yu Mincho (its lines much taller than Arial's): still Arial's height.
#[cfg_attr(windows, test)]
fn issue400_tables_t05_a_tall_east_asian_typeface_does_not_matter() {
    assert_empty_rows_as_high_as_arial("e05", "e05-empty-arial-ea-yumincho");
}

/// T06 (e06): Times New Roman with Calibri as the East Asian typeface: Times New Roman's height (Word: the same 12.65 pt a line at 11 pt as Arial).
#[cfg_attr(windows, test)]
fn issue400_tables_t06_times_new_roman_empty_paragraphs() {
    let pages = one_page("e06", "e06-empty-tnr-ea-calibri");
    let p = &pages[0];
    assert_gap("e06", p, "Row01", "Row03", 26.28);
    assert_gap("e06", p, "Row01", "Row09", 105.24);
}

/// T07 (e07): a Japanese document (the document's East Asian language Japanese), Century 10.5 pt with ＭＳ 明朝: Century's height.
#[cfg_attr(windows, test)]
fn issue400_tables_t07_in_a_japanese_document_too() {
    let pages = one_page("e07", "e07-empty-japanese-century");
    let p = &pages[0];
    assert_gap("e07", p, "Row01", "Row03", 26.28);
    assert_gap("e07", p, "Row01", "Row09", 105.0);
}

/// T08 (e08, a guard): the Latin typeface is ＭＳ 明朝 (the East Asian one Arial): the empty rows are as high as ＭＳ 明朝's lines (14.27 pt at 11 pt).
#[cfg_attr(windows, test)]
fn issue400_tables_t08_a_latin_mincho_keeps_mincho_height() {
    let pages = one_page("e08", "e08-empty-mincho-ea-arial");
    let p = &pages[0];
    assert_gap("e08", p, "Row01", "Row03", 29.52);
    assert_gap("e08", p, "Row01", "Row09", 118.08);
}

/// T09 (e09, a guard): the same paragraphs in the body, no table: an empty paragraph there is already as high as its Latin typeface.
#[cfg_attr(windows, test)]
fn issue400_tables_t09_empty_paragraphs_in_the_body_are_unchanged() {
    let pages = one_page("e09", "e09-body-empty-arial-ea-mincho");
    assert_gap("e09", &pages[0], "Line01", "Line07", 151.83);
}

/// T10 (e10): as the bench's documents: Normal 1.15 lines and 10 pt after, Arial text, the first cell of every row empty: a row is 25.08 pt, as with no
/// empty cell (Word's PDF; the bench's document 104 the same, 24.96 in the Mac Word's).
#[cfg_attr(windows, test)]
fn issue400_tables_t10_an_empty_first_cell_does_not_make_the_row_taller() {
    let pages = one_page("e10", "e10-empty-first-cell-276-after200");
    let p = &pages[0];
    assert_gap("e10", p, "Row01", "Row02", 25.08);
    assert_gap("e10", p, "Row01", "Row10", 225.51);
}

/// T11 (e11): e10 with single spacing and nothing after: 13.2 pt a row.
#[cfg_attr(windows, test)]
fn issue400_tables_t11_an_empty_first_cell_single_spacing() {
    let pages = one_page("e11", "e11-empty-first-cell-single");
    let p = &pages[0];
    assert_gap("e11", p, "Row01", "Row02", 13.2);
    assert_gap("e11", p, "Row01", "Row10", 118.32);
}

/// T12 (e12): e10's spacing, rows of text and rows of empty paragraphs: the empty rows take the spacing as the text rows do.
#[cfg_attr(windows, test)]
fn issue400_tables_t12_empty_rows_with_spacing() {
    let pages = one_page("e12", "e12-empty-rows-276-after200");
    let p = &pages[0];
    assert_gap("e12", p, "Row01", "Row03", 50.16);
    assert_gap("e12", p, "Row01", "Row09", 200.43);
}

/// T13 (e13): a cell's paragraph of spaces only is as high as an Arial line, as an empty one.
#[cfg_attr(windows, test)]
fn issue400_tables_t13_a_cell_paragraph_of_spaces_is_as_high_as_its_latin_typeface() {
    assert_empty_rows_as_high_as_arial("e13", "e13-spaces-arial-ea-mincho");
}

/// T14 (e14): a paragraph of text, then an empty one, in every cell: two Arial lines a row (25.8 pt).
#[cfg_attr(windows, test)]
fn issue400_tables_t14_an_empty_paragraph_after_text_in_a_cell() {
    let pages = one_page("e14", "e14-text-then-empty-in-a-cell");
    let p = &pages[0];
    assert_gap("e14", p, "Row01", "Row02", 25.8);
    assert_gap("e14", p, "Row01", "Row05", 103.2);
}

/// T15 (e15): as the bench's document 57: Calibri 36 pt, a word in the first cell and empty paragraphs in the others: a row is a Calibri 36 pt line (44.4 pt).
#[cfg_attr(windows, test)]
fn issue400_tables_t15_large_empty_cell_paragraphs() {
    let pages = one_page("e15", "e15-calibri36-empty-cells");
    let p = &pages[0];
    assert_gap("e15", p, "Q1", "Q2", 44.4);
    assert_gap("e15", p, "Q1", "Q6", 222.15);
}

// ---- R-B: a table with an automatic width in a cell ----

/// The outer table of n01-n03 and n05 as Word draws it: its columns' preferred widths (817, 3656 and 4446 twips), centred.
const OUTER_COLUMNS: [f32; 4] = [83.06, 123.98, 306.77, 529.06];

/// T20 (n01): the inner table (automatic widths) has a sentence longer than the column: Word keeps the column and wraps the sentence in it (4 lines).
#[cfg_attr(windows, test)]
fn issue400_tables_t20_an_automatic_inner_table_does_not_widen_its_column() {
    let pages = one_page("n01", "n01-inner-auto-long");
    let p = &pages[0];
    assert_columns("n01", p, &OUTER_COLUMNS);
    assert_across("n01", p, "Two", "Kilo", 46.2);
    assert_across("n01", p, "Two", "November", 223.71);
    assert_gap("n01", p, "Kilo", "widen", 37.92);
    assert_gap("n01", p, "Alpha", "Omega", 91.32);
}

/// T21 (n02, a guard): the inner table's text is short: the same columns, one line.
#[cfg_attr(windows, test)]
fn issue400_tables_t21_a_short_automatic_inner_table() {
    let pages = one_page("n02", "n02-inner-auto-short");
    let p = &pages[0];
    assert_columns("n02", p, &OUTER_COLUMNS);
    assert_gap("n02", p, "Alpha", "Omega", 53.4);
}

/// T22 (n03, a guard): the inner table and its cell 3440 twips wide: as n01 in Word.
#[cfg_attr(windows, test)]
fn issue400_tables_t22_a_fixed_width_inner_table() {
    let pages = one_page("n03", "n03-inner-dxa-long");
    let p = &pages[0];
    assert_columns("n03", p, &OUTER_COLUMNS);
    assert_gap("n03", p, "Kilo", "widen", 37.92);
    assert_gap("n03", p, "Alpha", "Omega", 91.32);
}

/// T23 (n05, a guard): the long sentence in the cell itself, no inner table.
#[cfg_attr(windows, test)]
fn issue400_tables_t23_a_long_sentence_without_an_inner_table() {
    let pages = one_page("n05", "n05-no-inner-table-long");
    let p = &pages[0];
    assert_columns("n05", p, &OUTER_COLUMNS);
    assert_gap("n05", p, "Kilo", "widen", 25.32);
    assert_gap("n05", p, "Alpha", "Omega", 91.32);
}

/// T24 (n04): the inner table's text has a word longer than the column: Word widens the table to the margins (its left and right borders at 72.26 and
/// 539.86) and no further; the long word breaks inside it.
#[cfg_attr(windows, test)]
#[ignore = "#400: 実装待ち（自動調整の表の最小の幅が余白を超えるとき、Word は表を余白で止めて語を折る。入れ子に限らない直しで、R-B の範囲の外）"]
fn issue400_tables_t24_an_inner_table_with_a_long_word_stays_inside_the_margins() {
    let pages = one_page("n04", "n04-inner-auto-long-word");
    let p = &pages[0];
    let c = &p.columns;
    assert!(
        c.len() == 4 && near(c[0], 72.26) && near(c[3], 539.86),
        "n04: Word draws four vertical borders, the outer ones at 72.26 and 539.86 (the margins); ibisOffice at {c:?}"
    );
    let end = word("n04", p, "end");
    assert!(end.x0 >= c[1] && end.x1 <= c[2], "n04: the inner table's last word is in the middle column ({:.2}..{:.2}); ibisOffice's at {:.2}..{:.2}", c[1], c[2], end.x0, end.x1);
}

// ---- The bench ----

/// The bench's documents `stems` (in `corpus/word/clean`) have the page count of Word's PDF there (the Mac Word's; the Windows Word prints them alike).
fn assert_bench_page_counts(what: &str, stems: &[&str]) {
    let root = std::env::var_os("IBIS_BENCH_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/neurotic_docx_bench"));
    let dir = root.join("corpus/word/clean");
    if !dir.is_dir() {
        eprintln!("{} is not here: the bench's documents are not checked", dir.display());
        return;
    }
    let mut failed = Vec::new();
    for stem in stems {
        let docx = std::fs::read(dir.join(format!("docx/{stem}.docx"))).expect("the bench's document");
        let word_pages = read_pdf(&std::fs::read(dir.join(format!("pdf/{stem}.pdf"))).expect("Word's PDF")).len();
        let ours = export_bytes(&docx, &format!("tables_{}", &stem[..10])).len();
        if ours != word_pages {
            failed.push(format!("{}: Word {word_pages} page(s), ibisOffice {ours}", &stem[..10]));
        }
    }
    assert!(failed.is_empty(), "{what}: the bench's documents have Word's page count: {failed:?}");
}

/// T30: the bench's documents whose rows ibisOffice makes taller with empty cell paragraphs (R-A): Word 4, 1, 5 and 1 pages.
#[cfg_attr(windows, test)]
fn issue400_tables_t30_the_benchs_documents_with_empty_cells_have_words_page_count() {
    assert_bench_page_counts(
        "R-A",
        &[
            "010cd893de_003c49178daa9062e84e769e1d6ab945d773ead75ca6da68",
            "a9799c1c12_c60edb38d05ffa6f106d048d8a07e3ec1f6134ec7c64b515",
            "c185a8c7cb_19b968cfe8104263bb49fc5a8f278cf5482847a9587b64d5",
            "c9939de03d_aab177188825fa8c9516d1ea438f65f5bf2743e02b29b60e",
        ],
    );
}

/// T31: the bench's document with an automatic table in a cell (R-B): Word 11 pages.
#[cfg_attr(windows, test)]
fn issue400_tables_t31_the_benchs_document_with_an_inner_table_has_words_page_count() {
    assert_bench_page_counts("R-B", &["e3d87c5d40_57d3e8f2af09e8376ceb1fb6068ba542964c0cdc936c7995"]);
}
