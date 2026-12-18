// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0278 (test design `tasks/doc/test-design/K0278.md`): a REF field with `\n`, `\r`, `\w` (and `\t`) is the number of the paragraph it names, as Word 365 gives it, never the paragraph's
//! words. The right values are Word's own (`test/fixtures/office-truth/k0278/numbers-*.tsv`: five lists, every switch, from paragraphs of four levels).

use ibis_doc_model::FlowRunKind;

fn folder() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/office-truth/k0278")
}

/// The instruction and the shown text of every field of the body after the fields are brought up to date (F9), in order.
fn updated(file: &str) -> Vec<(String, String)> {
    let data = std::fs::read(folder().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let mut presentation = ibis_formats::read(&data).unwrap();
    let doc = std::sync::Arc::make_mut(presentation.flow.as_mut().unwrap());
    for command in ibis_doc_model::flow_command::updated_fields(doc) {
        ibis_doc_model::flow_command::apply_to(doc, command).unwrap();
    }
    let mut fields = Vec::new();
    for p in ibis_doc_model::flow_command::all_paragraphs(doc) {
        for run in &p.runs {
            if let FlowRunKind::Field { instruction, shown } = &run.kind {
                fields.push((instruction.trim().to_string(), shown.clone()));
            }
        }
    }
    fields
}

/// The rows of Word's answers whose instruction `wanted` takes, that ours do not give.
fn differences(wanted: impl Fn(&str) -> bool) -> (usize, Vec<String>) {
    let (mut looked, mut wrong) = (0, Vec::new());
    for list in 1..=5 {
        let ours = updated(&format!("numbers-{list}.docx"));
        let text = std::fs::read_to_string(folder().join(format!("numbers-{list}.tsv"))).unwrap();
        let rows: Vec<Vec<&str>> = text.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
        assert_eq!(rows.len(), ours.len(), "list {list}: as many fields as Word has");
        for (row, (instruction, shown)) in rows.iter().zip(&ours) {
            assert_eq!(row[1], instruction, "list {list}: the same field");
            if row[0].contains("missing") || !wanted(instruction) {
                continue;
            }
            looked += 1;
            if row[2] != shown {
                wrong.push(format!("list {list} {} {instruction}: Word {:?}, ours {shown:?}", row[0], row[2]));
            }
        }
    }
    (looked, wrong)
}

fn number_switch(instruction: &str) -> bool {
    ["\\n", "\\r", "\\w"].iter().any(|s| instruction.contains(s))
}

/// T01: `\n`, `\r`, `\w`, each alone, with `\t`, with `\h`, and with a general format switch.
#[test]
fn k0278_t01_a_number_reference_is_words_number() {
    let (looked, wrong) = differences(|i| number_switch(i) && !i.contains("\\p"));
    assert_eq!(looked, 5 * 13 * 8, "every row of the tables is looked at");
    assert!(wrong.is_empty(), "{} of {looked}:\n{}", wrong.len(), wrong.join("\n"));
}

/// T02: with no switch the reference is the words of the paragraph, as before.
#[test]
fn k0278_t02_a_reference_without_a_switch_is_the_words() {
    let (looked, wrong) = differences(|i| !number_switch(i) && !i.contains("\\p"));
    assert_eq!(looked, 5 * 13);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// T05: F9 on a made-up agreement with references to an article, a paragraph and an item leaves `3`, `2`, `2`: never the sentences they name (which went into the saved file).
#[test]
fn k0278_t05_updating_the_fields_never_puts_a_sentence_for_a_number() {
    let shown: Vec<String> = updated("terms.docx").into_iter().map(|(_, shown)| shown).collect();
    assert_eq!(shown, ["3", "2", "2"]);
}

/// The words for where a paragraph is are in the language of the document, and are not looked at here: what is before the space.
fn number_of(shown: &str) -> &str {
    shown.rsplit_once(' ').map_or(shown, |(number, _)| number)
}

/// T03: with `\p` the number comes first, then a space and the word for where the paragraph is.
#[test]
fn k0278_t03_a_number_comes_before_where_the_paragraph_is() {
    let mut looked = 0;
    for list in 1..=5 {
        let ours = updated(&format!("numbers-{list}.docx"));
        let text = std::fs::read_to_string(folder().join(format!("numbers-{list}.tsv"))).unwrap();
        for (line, (instruction, shown)) in text.lines().filter(|l| !l.starts_with('#')).zip(&ours) {
            let row: Vec<&str> = line.split('\t').collect();
            if row[0].contains("missing") || !number_switch(instruction) || !instruction.contains("\\p") {
                continue;
            }
            looked += 1;
            assert_eq!(number_of(row[2]), number_of(shown), "list {list} {} {instruction}", row[0]);
            assert!(shown.contains(' '), "{shown}");
        }
    }
    assert_eq!(looked, 5 * 13 * 2);
}

/// T13: 23 more lists (a full stop between the levels, the marks `\t` leaves, levels that name the ones above), references from a paragraph of another list, from a cell and to the paragraph
/// itself, switches in capitals, together and with no space before them, and STYLEREF.
#[test]
fn k0278_t13_the_other_lists_and_places() {
    let (mut looked, mut wrong) = (0, Vec::new());
    for file in 1..=3 {
        let ours = updated(&format!("more-{file}.docx"));
        let text = std::fs::read_to_string(folder().join(format!("more-{file}.tsv"))).unwrap();
        let rows: Vec<Vec<&str>> = text.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
        let mut shown = ours.iter();
        for row in rows {
            let (place, instruction, word) = (row[0], row[1], row[2]);
            // PAGEREF is read as a run of its own, and a bookmark alone is not read as a field.
            if instruction.starts_with("PAGEREF") || instruction.starts_with("B1") {
                continue;
            }
            let (our_instruction, our) = shown.next().unwrap_or_else(|| panic!("more-{file}: no field for {place} {instruction}"));
            assert_eq!(our_instruction, instruction, "more-{file}: the same field");
            // What Word makes of a level with no number (`none`) or of a bullet under numbers is not a number of the list (10345021).
            let not_a_number = word.contains("10345021") || word.contains("エラー");
            // Not worked out: what the file shows stays.
            let kept = instruction.contains("\\q") || instruction.contains("\\d") || instruction.starts_with("NOTEREF") || instruction.starts_with("STYLEREF Z");
            let same = if kept {
                our == "OLD"
            } else if not_a_number {
                continue;
            } else if instruction.contains("\\p") {
                number_switch(instruction).then(|| number_of(word) == number_of(our)).unwrap_or(our != "OLD")
            } else {
                // A bullet of the Symbol typeface is the Unicode one in our text.
                word.replace('\u{f0b7}', "●").trim_end() == our.trim_end()
            };
            looked += 1;
            if !same {
                wrong.push(format!("more-{file} {place} {instruction}: Word {word:?}, ours {our:?}"));
            }
        }
        assert!(shown.next().is_none(), "more-{file}: no field is left");
    }
    assert!(looked > 950, "{looked} looked at");
    assert!(wrong.is_empty(), "{} of {looked}:\n{}", wrong.len(), wrong.join("\n"));
}

/// The kana numbers are Word's, 1 to 50: half-width and full-width.
#[test]
fn k0278_the_kana_numbers_are_words() {
    let text = std::fs::read_to_string(folder().join("kana.tsv")).unwrap();
    let rows: Vec<(&str, &str)> = text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).collect();
    assert_eq!(rows.len(), 4);
    for (format, word) in rows {
        let ours: Vec<String> = (1..=50).map(|n| ibis_doc_model::format_list_number(n, format)).collect();
        assert_eq!(ours.join(" "), word, "{format}");
    }
}

/// T12 (Markdown): the numbers are in the text written.
#[test]
fn k0278_t12_markdown_has_the_numbers() {
    let presentation = ibis_formats::read(&std::fs::read(folder().join("terms.docx")).unwrap()).unwrap();
    let doc = presentation.flow.as_ref().unwrap();
    let text = ibis_formats::markdown::export_blocks_to_markdown(&doc.body, doc, &presentation.media);
    assert!(text.contains("第3条第2項の（2）"), "{text}");
}

/// T13 (footnotes): the lists of the notes are not counted, so a field that names a numbered paragraph of a note (Word: `1`, `a`, `1.a`) keeps what the file shows. The fields in the notes
/// are not brought up to date, so they keep theirs too.
#[test]
fn k0278_t13_references_to_footnotes_keep_what_the_file_shows() {
    let ours = updated("notes.docx");
    let text = std::fs::read_to_string(folder().join("notes.tsv")).unwrap();
    let rows: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix("1\t")).collect();
    assert_eq!((rows.len(), ours.len()), (5, 5), "the fields of the body");
    for (row, (instruction, shown)) in rows.iter().zip(&ours) {
        assert!(row.starts_with(instruction), "{row}: {instruction}");
        assert_eq!(shown, "OLD", "{instruction}");
    }
}
