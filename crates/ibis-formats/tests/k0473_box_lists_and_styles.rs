// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0473, designed apart from the fix (tasks/doc/test-design/K0473.md; F01... are its numbers): the paragraphs of a text box whose formatting is a style's or a list's, the numbers that run through the boxes
//! and the body, turned boxes, a table in a box, the old copy of a box beside today's, and what is not changed. What Word shows: `scripts/corpus/k0473_word_box_lists_win.ps1`.
//! The files: `scripts/gen-k0455-fixtures.py` (test/fixtures/k0473).
use std::path::PathBuf;
use std::sync::Arc;

use ibis_doc_model::flow_command::apply_to;
use ibis_doc_model::{Block, FlowCommand, FlowDocument, FlowParagraph, FlowRunKind, LineSpacing, ListKind, ParaChange, ParagraphFormat, Presentation, TextBody};
use ibis_formats::SaveOptions;
use ibis_ooxml::Package;

const PT: i64 = 12_700;
const LISTED: usize = 2;
const CHARS: usize = 5;
/// The paragraphs of styles.docx, in the body and in the box.
const STYLED: usize = 8;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0473").join(name)).expect("the fixture")
}

fn saved(bytes: &[u8], f: impl FnOnce(&mut FlowDocument)) -> Vec<u8> {
    let opened = ibis_formats::open(bytes.to_vec()).unwrap();
    let mut now = opened.presentation.clone();
    f(Arc::make_mut(now.flow.as_mut().expect("a document")));
    opened.source.save(&now, SaveOptions::default()).unwrap()
}

fn read(bytes: &[u8]) -> Presentation {
    ibis_formats::read(bytes).unwrap()
}

fn paragraphs(doc: &mut FlowDocument) -> impl Iterator<Item = &mut FlowParagraph> {
    doc.body.iter_mut().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None })
}

/// The boxes in the order of their anchors.
fn boxes(doc: &mut FlowDocument) -> Vec<&mut TextBody> {
    paragraphs(doc).flat_map(|p| &mut p.runs).filter_map(|r| if let FlowRunKind::Shape(s) = &mut r.kind { s.text_body_mut() } else { None }).collect()
}

fn part(bytes: &[u8], name: &str) -> String {
    String::from_utf8(Package::open(bytes.to_vec()).unwrap().read(name).unwrap().to_vec()).unwrap()
}

/// The paragraph `n` of a box given `format`.
fn give(body: &mut TextBody, n: usize, format: &ParagraphFormat) {
    let at: usize = body.paragraphs[..n].iter().map(|p| p.text().chars().count() + 1).sum();
    body.format_paragraphs(at, at, format);
}

fn list(kind: ListKind) -> ParagraphFormat {
    ParagraphFormat { list: Some(kind), ..Default::default() }
}

/// What a paragraph of a box has: its text, the space before and after (hundredths of a point), the line spacing, the indents, and its mark.
type Look = (String, u32, u32, Option<LineSpacing>, i64, i64, Option<String>);

fn looks(body: &TextBody) -> Vec<Look> {
    // (One line, said or not, is the same.)
    let line = |l: Option<LineSpacing>| l.filter(|l| *l != LineSpacing::Percent(100_000));
    body.paragraphs.iter().map(|p| (p.text(), p.space_before, p.space_after, line(p.line_spacing), p.margin_left, p.indent, p.bullet.as_ref().map(|b| b.text.clone()))).collect()
}

fn all_looks(bytes: &[u8]) -> Vec<Vec<Look>> {
    let mut p = read(bytes);
    boxes(Arc::make_mut(p.flow.as_mut().unwrap())).into_iter().map(|b| looks(b)).collect()
}

/// Each `w:txbxContent` of the document as written, with the `w:pPr` of each of its paragraphs.
fn contents(bytes: &[u8]) -> Vec<(String, Vec<String>)> {
    let xml = part(bytes, "word/document.xml");
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let named = |n: &roxmltree::Node, name: &str| n.tag_name().name() == name;
    doc.descendants()
        .filter(|n| named(n, "txbxContent"))
        .map(|content| {
            let own = content.descendants().filter(|n| named(n, "p"));
            let ppr = own.map(|p| p.children().find(|n| named(n, "pPr")).map_or(String::new(), |n| xml[n.range()].to_string())).collect();
            (xml[content.range()].to_string(), ppr)
        })
        .collect()
}

/// The attribute `name` of the `element` in this `w:pPr` (with no declarations: found in its text).
fn attribute<'a>(ppr: &'a str, element: &str, name: &str) -> Option<&'a str> {
    let tag = ppr.split(&format!("<w:{element} ")).nth(1)?.split('>').next()?;
    tag.split(&format!("w:{name}=\"")).nth(1)?.split('"').next()
}

/// The settings a box's paragraph can be given, each its own.
fn settings() -> Vec<(&'static str, ParagraphFormat)> {
    vec![
        ("line", ParagraphFormat { line_spacing: Some(Some(LineSpacing::Percent(200_000))), ..Default::default() }),
        ("single line", ParagraphFormat { line_spacing: Some(None), ..Default::default() }),
        ("before", ParagraphFormat { space_before: Some(1_800), ..Default::default() }),
        ("no space before", ParagraphFormat { space_before: Some(0), ..Default::default() }),
        ("after", ParagraphFormat { space_after: Some(900), ..Default::default() }),
        ("no space after", ParagraphFormat { space_after: Some(0), ..Default::default() }),
        ("left", ParagraphFormat { margin_left: Some(60 * PT), ..Default::default() }),
        ("no indent", ParagraphFormat { margin_left: Some(0), ..Default::default() }),
        ("first line", ParagraphFormat { indent: Some(30 * PT), ..Default::default() }),
        ("no first line", ParagraphFormat { indent: Some(0), ..Default::default() }),
        ("bullet", list(ListKind::Bullet)),
        ("number", list(ListKind::Numbered)),
        ("no list", list(ListKind::None)),
    ]
}

/// F01: read as Word shows them: what is a style's, a list's, and the paragraph's own over either.
#[test]
#[ignore = "K0478: the numbers of the boxes are counted with those of the body"]
fn f01_what_a_style_or_a_list_sets_is_read() {
    let looks = all_looks(&fixture("styles.docx")).remove(0);
    let wide = Some(LineSpacing::Percent(150_000));
    let of = |n: usize| (looks[n].1, looks[n].2, looks[n].3, looks[n].4, looks[n].5, looks[n].6.as_deref());
    assert_eq!(looks.len(), STYLED);
    assert_eq!(of(0), (600, 400, wide, 21 * PT, 21 * PT / 2, None), "of its style");
    assert_eq!(of(1), (1_200, 400, wide, 42 * PT, 21 * PT / 2, None), "with its own space and margin");
    assert_eq!(of(2), (0, 0, None, 22 * PT, -22 * PT, Some("1.")), "in the list of its style");
    assert_eq!(of(3), (0, 0, None, 42 * PT, -22 * PT, Some("2.")), "with its own margin");
    assert_eq!(of(CHARS), (600, 0, None, 16 * PT, 8 * PT, None), "in characters and lines, of its style");
    assert_eq!(of(6), (1_200, 0, None, 8 * PT, 16 * PT, None), "in characters and lines of its own");
    assert_eq!(of(7), (0, 0, None, 0, 0, None), "with nothing");
}

/// F02: each setting of each of those paragraphs is read again as it was given, and no other paragraph is another.
#[test]
#[ignore = "K0478: the numbers of the boxes are counted with those of the body"]
fn f02_a_setting_over_a_style_or_a_list_is_kept() {
    let bytes = fixture("styles.docx");
    let mut bad = Vec::new();
    for (what, format) in settings() {
        for n in 0..STYLED {
            let mut wanted = Vec::new();
            let out = saved(&bytes, |doc| {
                let mut all = boxes(doc);
                give(all[0], n, &format);
                wanted = looks(all[0]);
            });
            // One out of the style's list, the next begins it.
            if n == LISTED && wanted[LISTED].6.as_deref() != Some("1.") {
                wanted[LISTED + 1].6 = Some("1.".to_string());
            }
            let now = all_looks(&out).remove(0);
            for (i, (now, wanted)) in now.iter().zip(&wanted).enumerate().filter(|(_, (a, b))| a != b) {
                bad.push(format!("{what} of {n}: paragraph {i} is {now:?}, not {wanted:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}

/// F03: a length given to a paragraph whose style, or itself, counts in characters or lines: Word goes by those (measured: `w:firstLine="0"` alone leaves the style's character), so they are written as 0
/// or taken away with it; in a box and in the body.
#[test]
fn f03_a_length_is_written_over_characters_and_lines() {
    let bytes = fixture("styles.docx");
    let mut bad = Vec::new();
    let cases: [(&str, ParagraphFormat, ParaChange, &str, &str, &str, &str); 6] = [
        ("no first line", ParagraphFormat { indent: Some(0), ..Default::default() }, ParaChange::FirstLineIndent(0), "ind", "firstLine", "0", "firstLineChars"),
        ("first line", ParagraphFormat { indent: Some(30 * PT), ..Default::default() }, ParaChange::FirstLineIndent(30 * PT), "ind", "firstLine", "600", "firstLineChars"),
        ("no indent", ParagraphFormat { margin_left: Some(0), ..Default::default() }, ParaChange::LeftIndent(0), "ind", "left", "0", "leftChars"),
        ("left", ParagraphFormat { margin_left: Some(60 * PT), ..Default::default() }, ParaChange::LeftIndent(60 * PT), "ind", "left", "1200", "leftChars"),
        ("no space before", ParagraphFormat { space_before: Some(0), ..Default::default() }, ParaChange::SpaceBefore(0), "spacing", "before", "0", "beforeLines"),
        ("before", ParagraphFormat { space_before: Some(1_800), ..Default::default() }, ParaChange::SpaceBefore(18 * PT), "spacing", "before", "360", "beforeLines"),
    ];
    for (what, format, change, element, name, value, counted) in cases {
        for (n, of_the_style) in [(CHARS, true), (CHARS + 1, false)] {
            let in_box = saved(&bytes, |doc| give(boxes(doc)[0], n, &format));
            let in_body = saved(&bytes, |doc| {
                let id = paragraphs(doc).nth(n).unwrap().id;
                apply_to(doc, FlowCommand::SetParagraphFormat { first: id, last: id, change: change.clone() }).unwrap();
            });
            let body_ppr = |b: &[u8]| -> String {
                let xml = part(b, "word/document.xml");
                let doc = roxmltree::Document::parse(&xml).unwrap();
                let p = doc.descendants().filter(|n| n.tag_name().name() == "p").nth(n).unwrap();
                p.children().find(|n| n.tag_name().name() == "pPr").map_or(String::new(), |n| xml[n.range()].to_string())
            };
            for (place, ppr) in [("the box", contents(&in_box)[0].1[n].clone()), ("the body", body_ppr(&in_body))] {
                let count = attribute(&ppr, element, counted);
                if attribute(&ppr, element, name) != Some(value) || !(count == Some("0") || (count.is_none() && !of_the_style)) {
                    bad.push(format!("{what} of {n} in {place}: {ppr}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
}

/// styles.docx with a hanging of 2 characters (16 pt) in place of the first line's: that of the style and that of the paragraph after it, whose indents are its own.
fn hung() -> Vec<u8> {
    let mut package = Package::open(fixture("styles.docx")).unwrap();
    for (name, was, now) in [
        ("word/styles.xml", r#"w:leftChars="200" w:left="320" w:firstLineChars="100" w:firstLine="160""#, r#"w:left="320" w:hangingChars="200" w:hanging="320""#),
        ("word/document.xml", r#"w:leftChars="100" w:left="160" w:firstLineChars="200" w:firstLine="320""#, r#"w:leftChars="100" w:left="480" w:hangingChars="200" w:hanging="320""#),
    ] {
        let xml = String::from_utf8(package.read(name).unwrap()).unwrap();
        assert!(xml.contains(was), "{name}");
        package.set_bytes(name, xml.replace(was, now).into_bytes());
    }
    package.save(SaveOptions::default()).unwrap()
}

/// The indents of a paragraph of the box and of the same one of the body, given `format` and `change`: as `w:ind` of each, and as read again.
fn indents_after(bytes: &[u8], n: usize, format: &ParagraphFormat, change: &ParaChange) -> [(String, i64, i64); 2] {
    let out = saved(bytes, |doc| {
        give(boxes(doc)[0], n, format);
        let id = paragraphs(doc).nth(n).unwrap().id;
        apply_to(doc, FlowCommand::SetParagraphFormat { first: id, last: id, change: change.clone() }).unwrap();
        let p = paragraphs(doc).nth(n).unwrap();
        assert!(p.first_line_chars.is_none(), "a length on the screen too");
    });
    let xml = part(&out, "word/document.xml");
    let parsed = roxmltree::Document::parse(&xml).unwrap();
    let p = parsed.descendants().filter(|n| n.tag_name().name() == "p").nth(n).unwrap();
    let in_body = p.children().find(|n| n.tag_name().name() == "pPr").map_or(String::new(), |n| xml[n.range()].to_string());
    let mut now = read(&out);
    let doc = Arc::make_mut(now.flow.as_mut().unwrap());
    let q = &boxes(doc)[0].paragraphs[n];
    let of_box = (contents(&out)[0].1[n].clone(), q.margin_left, q.indent);
    let q = paragraphs(doc).nth(n).unwrap();
    [of_box, (in_body, q.left, q.first_line)]
}

/// (Measured after F03.) The left indent alone changed where the hanging is in characters: Word leaves `w:left` for the characters' hanging (36 pt is 16) unless the hanging is a length as well.
#[test]
fn the_left_indent_over_a_hanging_in_characters() {
    let bytes = hung();
    for (n, of_the_style) in [(CHARS, true), (CHARS + 1, false)] {
        let format = ParagraphFormat { margin_left: Some(36 * PT), ..Default::default() };
        for (ppr, left, first) in indents_after(&bytes, n, &format, &ParaChange::LeftIndent(36 * PT)) {
            assert_eq!((left, first), (36 * PT, -16 * PT), "{ppr}");
            assert_eq!((attribute(&ppr, "ind", "left"), attribute(&ppr, "ind", "hanging"), attribute(&ppr, "ind", "hangingChars")), (Some("720"), Some("320"), None), "{ppr}");
            assert_eq!(attribute(&ppr, "ind", "firstLineChars"), of_the_style.then_some("0"), "{ppr}");
        }
    }
}

/// (Measured after F03.) The hanging alone changed: Word puts the text at the characters of the left indent and the hanging, unless the left indent is a length as well.
#[test]
fn the_hanging_alone_over_characters() {
    let bytes = hung();
    for (n, was) in [(CHARS, 16), (CHARS + 1, 24)] {
        let format = ParagraphFormat { indent: Some(-12 * PT), ..Default::default() };
        for (ppr, left, first) in indents_after(&bytes, n, &format, &ParaChange::FirstLineIndent(-12 * PT)) {
            assert_eq!((left, first), (was * PT, -12 * PT), "{ppr}");
            assert_eq!((attribute(&ppr, "ind", "left"), attribute(&ppr, "ind", "leftChars")), (Some((was * 20).to_string().as_str()), None), "{ppr}");
            assert_eq!((attribute(&ppr, "ind", "hanging"), attribute(&ppr, "ind", "hangingChars")), (Some("240"), None), "{ppr}");
        }
    }
}

/// (Measured after F03.) A file that has the one without the other is read as Word shows it: the text at 16 pt, and at 28.
#[test]
fn one_indent_as_a_length_and_the_other_in_characters() {
    let mut package = Package::open(fixture("styles.docx")).unwrap();
    let styles = String::from_utf8(package.read("word/styles.xml").unwrap()).unwrap();
    let both = |ind: &str| styles.replace(r#"w:leftChars="200" w:left="320" w:firstLineChars="100" w:firstLine="160""#, ind);
    let document = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
    for (style, own, left, first) in [
        (r#"w:left="320" w:hangingChars="200" w:hanging="320""#, r#"w:left="720" w:leftChars="0""#, 16, -16),
        (r#"w:left="320" w:hangingChars="200" w:hanging="320""#, r#"w:left="720" w:leftChars="0" w:hanging="240" w:firstLineChars="0""#, 36, -12),
        (r#"w:leftChars="200" w:left="320""#, r#"w:hanging="240" w:firstLineChars="0""#, 28, -12),
        ("", r#"w:left="720" w:hangingChars="200" w:hanging="320""#, 16, -16),
        ("", r#"w:left="720" w:leftChars="0" w:hangingChars="200" w:hanging="320""#, 16, -16),
        ("", r#"w:left="720" w:firstLineChars="200" w:firstLine="320""#, 36, 16),
        ("", r#"w:left="720" w:leftChars="0" w:hanging="320" w:firstLineChars="0""#, 36, -16),
        (r#"w:leftChars="200" w:left="320""#, r#"w:left="720" w:hangingChars="200" w:hanging="320""#, 32, -16),
        (r#"w:leftChars="200" w:left="320""#, r#"w:left="720" w:leftChars="0" w:hangingChars="200" w:hanging="320""#, 16, -16),
        (r#"w:leftChars="200" w:left="320""#, r#"w:left="320" w:leftChars="0" w:hanging="240" w:firstLineChars="0""#, 16, -12),
    ] {
        package.set_bytes("word/styles.xml", both(style).into_bytes());
        package.set_bytes("word/document.xml", document.replace(r#"<w:pStyle w:val="Chars"/>"#, &format!(r#"<w:pStyle w:val="Chars"/><w:ind {own}/>"#)).into_bytes());
        let mut now = read(&package.save(SaveOptions::default()).unwrap());
        let doc = Arc::make_mut(now.flow.as_mut().unwrap());
        let q = &boxes(doc)[0].paragraphs[CHARS];
        assert_eq!((q.margin_left, q.indent), (left * PT, first * PT), "the box: {style}, {own}");
        let q = paragraphs(doc).nth(CHARS).unwrap();
        assert_eq!((q.left, q.first_line), (left * PT, first * PT), "the body: {style}, {own}");
    }
}

/// F04: the first line's indent of a style, and of a list, made none: `w:firstLine="0"` is written and read, in a box and in the body, and Word's own `w:hanging` is gone.
#[test]
fn f04_no_first_line_is_none() {
    let bytes = fixture("styles.docx");
    for n in [0, LISTED] {
        let out = saved(&bytes, |doc| {
            give(boxes(doc)[0], n, &ParagraphFormat { indent: Some(0), ..Default::default() });
            let id = paragraphs(doc).nth(n).unwrap().id;
            apply_to(doc, FlowCommand::SetParagraphFormat { first: id, last: id, change: ParaChange::FirstLineIndent(0) }).unwrap();
        });
        let ppr = &contents(&out)[0].1[n];
        assert_eq!((attribute(ppr, "ind", "firstLine"), attribute(ppr, "ind", "hanging")), (Some("0"), None), "{ppr}");
        let mut now = read(&out);
        let doc = Arc::make_mut(now.flow.as_mut().unwrap());
        assert_eq!(boxes(doc)[0].paragraphs[n].indent, 0, "paragraph {n} of the box");
        assert_eq!(paragraphs(doc).nth(n).unwrap().first_line, 0, "paragraph {n} of the body");
    }
    // A paragraph that has none is not given one by another change.
    let out = saved(&bytes, |doc| {
        give(boxes(doc)[0], STYLED - 1, &ParagraphFormat { space_before: Some(600), ..Default::default() });
        let id = paragraphs(doc).nth(STYLED - 1).unwrap().id;
        apply_to(doc, FlowCommand::SetParagraphFormat { first: id, last: id, change: ParaChange::SpaceBefore(6 * PT) }).unwrap();
    });
    assert!(!contents(&out)[0].1[STYLED - 1].contains("<w:ind"), "the box");
    let xml = part(&out, "word/document.xml");
    let plain = &xml[..xml.find("body plain").unwrap()];
    assert!(!plain[plain.rfind("<w:p>").unwrap()..].contains("<w:ind"), "the body");
}

/// The marks of the paragraphs of each box of numbers.docx, the last cell of each row being in its row's line.
const MARKS: [&[Option<&str>]; 6] = [
    &[Some("1."), None, Some("2."), Some("V.")],
    &[Some("3."), None, Some("4."), Some("VI.")],
    &[Some("5."), None, Some("6."), Some("VII.")],
    &[Some("7."), None, Some("8."), Some("VIII.")],
    &[Some("9."), None, Some("10."), Some("IX.")],
    // (The second cell of the first row is 13.)
    &[Some("11."), Some("12."), Some("14."), Some("15.")],
];

fn marks(bytes: &[u8]) -> Vec<Vec<Option<String>>> {
    all_looks(bytes).into_iter().map(|b| b.into_iter().map(|l| l.6).collect()).collect()
}

/// The numbers of the paragraphs of the body that have one.
fn body_numbers(bytes: &[u8]) -> Vec<String> {
    let mut p = read(bytes);
    let doc = Arc::make_mut(p.flow.as_mut().unwrap());
    let labels = ibis_doc_model::flow::list_labels(doc);
    paragraphs(doc).filter_map(|p| labels.get(&p.id).cloned()).collect()
}

/// F05: one list through the body and six boxes, as Word counts it: the body by itself (1 to 7), all the boxes by themselves (1 to 15), turned or not; a list that begins at 5 likewise.
#[test]
#[ignore = "K0478: the numbers of the boxes are counted with those of the body"]
fn f05_the_body_and_the_boxes_are_counted_apart() {
    let bytes = fixture("numbers.docx");
    let boxes = marks(&bytes);
    let mut bad = Vec::new();
    for (n, (now, wanted)) in boxes.iter().zip(MARKS).enumerate() {
        if now.iter().map(|m| m.as_deref()).collect::<Vec<_>>() != wanted {
            bad.push(format!("box {n}: {now:?}, not {wanted:?}"));
        }
    }
    assert_eq!(boxes.len(), MARKS.len());
    let body = body_numbers(&bytes);
    if body != ["1.", "2.", "3.", "4.", "5.", "6.", "7."] {
        bad.push(format!("the body: {body:?}"));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// F06: the paragraph between the two numbers of a box numbered: it begins a list of its own, and no number of another paragraph, box or the body is another. In each box, the turned ones too.
#[test]
#[ignore = "K0478: the numbers of the boxes are counted with those of the body"]
fn f06_a_number_given_in_one_box_changes_no_other() {
    let bytes = fixture("numbers.docx");
    let (was, body) = (marks(&bytes), body_numbers(&bytes));
    for n in 0..5 {
        let out = saved(&bytes, |doc| give(boxes(doc)[n], 1, &list(ListKind::Numbered)));
        let mut wanted = was.clone();
        wanted[n][1] = Some("1.".to_string());
        assert_eq!((marks(&out), body_numbers(&out)), (wanted, body.clone()), "box {n}");
        // Taken away again, no list is left on it.
        let back = saved(&out, |doc| give(boxes(doc)[n], 1, &list(ListKind::None)));
        assert_eq!((marks(&back), body_numbers(&back)), (was.clone(), body.clone()), "box {n}, taken away");
    }
}

/// F07: a number of the shared list taken away in a box: the boxes after count one less, the body as before.
#[test]
#[ignore = "K0478: the numbers of the boxes are counted with those of the body"]
fn f07_a_number_taken_away_closes_the_count_of_the_boxes() {
    let bytes = fixture("numbers.docx");
    let out = saved(&bytes, |doc| give(boxes(doc)[1], 0, &list(ListKind::None)));
    let (was, now) = (marks(&bytes), marks(&out));
    assert_eq!(now[0], was[0]);
    assert_eq!(now[1][..3], [None, None, Some("3.".to_string())]);
    assert_eq!(now[2][..3], [Some("4.".to_string()), None, Some("5.".to_string())]);
    assert_eq!(body_numbers(&out), body_numbers(&bytes));
}

/// F08: a table in a box: a setting goes to all the cells of the row; the lists of the other cells stay, whatever the row's own mark becomes.
#[test]
fn f08_the_cells_of_a_row_keep_their_lists() {
    let bytes = fixture("numbers.docx");
    // The paragraphs of the box as they are in the file: before, a, b, c, d, after.
    let own = |b: &[u8]| contents(b).split_off(5)[0].1.clone();
    let was = own(&bytes);
    assert_eq!(was.len(), 6);
    let before = own(&saved(&bytes, |doc| give(boxes(doc)[5], 1, &ParagraphFormat { space_before: Some(600), ..Default::default() })));
    for (i, (was, now)) in was.iter().zip(&before).enumerate() {
        if [1, 2].contains(&i) {
            assert_eq!((attribute(now, "spacing", "before"), attribute(now, "numId", "val")), (Some("120"), Some("1")), "{now}");
        } else {
            assert_eq!(was, now, "paragraph {i}");
        }
    }
    let none = own(&saved(&bytes, |doc| give(boxes(doc)[5], 1, &list(ListKind::None))));
    assert_eq!(attribute(&none[1], "numId", "val").filter(|n| *n != "0"), None, "{}", none[1]);
    assert_eq!(([&none[0], &none[2]], &none[3..]), ([&was[0], &was[2]], &was[3..]), "the other cells and paragraphs");
}

/// F09: saved with nothing changed, the document and its lists are the same to the byte; with one box changed, or the body, so is every other box and the rest of the document.
#[test]
fn f09_what_is_not_changed_is_the_same_to_the_byte() {
    for name in ["numbers.docx", "styles.docx"] {
        let bytes = fixture(name);
        let same = saved(&bytes, |_| {});
        for part_name in ["word/document.xml", "word/numbering.xml", "word/styles.xml"] {
            assert_eq!(part(&same, part_name), part(&bytes, part_name), "{name} {part_name}");
        }
        // Of the document, what is outside of the boxes.
        // (A run of a text and a box is written as two when the box is changed, whatever is changed in it.)
        let around = |b: &[u8]| contents(b).iter().fold(part(b, "word/document.xml"), |xml, (content, _)| xml.replacen(content, "", 1)).replace("</w:r><w:r>", "");
        let was = contents(&bytes);
        let count = all_looks(&bytes).len();
        for n in 0..count {
            for (what, format) in [("before", ParagraphFormat { space_before: Some(1_800), ..Default::default() }), ("bullet", list(ListKind::Bullet))] {
                let out = saved(&bytes, |doc| give(boxes(doc)[n], 0, &format));
                let now = contents(&out);
                assert_eq!(now.len(), was.len());
                assert_eq!(around(&out), around(&bytes), "{name}, {what} in box {n}: outside of the boxes");
                let changed: Vec<usize> = (0..was.len()).filter(|&i| was[i].0 != now[i].0).collect();
                // (The last box of numbers.docx and the one of styles.docx have an old copy beside them.)
                let wanted: Vec<usize> = if n + 1 == count { vec![n, n + 1] } else { vec![n] };
                assert_eq!(changed, wanted, "{name}, {what} in box {n}");
                for &i in &changed {
                    let others = |c: &(String, Vec<String>)| c.1[1..].to_vec();
                    assert_eq!(others(&now[i]), others(&was[i]), "{name}, {what} in box {n}: its other paragraphs");
                }
            }
        }
        let out = saved(&bytes, |doc| {
            let id = paragraphs(doc).next().unwrap().id;
            apply_to(doc, FlowCommand::SetParagraphFormat { first: id, last: id, change: ParaChange::SpaceBefore(18 * PT) }).unwrap();
        });
        assert_eq!(contents(&out), was, "{name}: the body changed, no box is");
        // Changed and changed back before the save.
        let out = saved(&bytes, |doc| {
            let before = boxes(doc)[0].clone();
            give(boxes(doc)[0], 0, &list(ListKind::Bullet));
            *boxes(doc)[0] = before;
        });
        assert_eq!((part(&out, "word/document.xml"), part(&out, "word/numbering.xml")), (part(&bytes, "word/document.xml"), part(&bytes, "word/numbering.xml")), "{name}: changed back");
    }
}

/// F10: the old copy of a box (`mc:Fallback`), which was alike, is alike after each setting: a program that takes it shows the same.
#[test]
fn f10_the_old_copy_is_as_todays() {
    for (name, n) in [("styles.docx", 0), ("numbers.docx", 5)] {
        let bytes = fixture(name);
        let copies = |b: &[u8]| {
            let mut all = contents(b);
            let old = all.pop().unwrap();
            (all.pop().unwrap().1, old.1)
        };
        let (new, old) = copies(&bytes);
        assert_eq!(new, old, "{name}: alike before");
        for (what, format) in settings() {
            let out = saved(&bytes, |doc| {
                let mut all = boxes(doc);
                let count = all[n].paragraphs.len();
                for i in 0..count {
                    give(all[n], i, &format);
                }
            });
            assert!(part(&out, "word/document.xml").contains("<mc:Fallback>"), "{name}, {what}: the old copy is there");
            let (new, old) = copies(&out);
            assert_eq!(new, old, "{name}, {what}");
        }
    }
}

/// (Of the fix.) A length written over the characters and lines of a style is what the paragraph of the body is laid out by when the file is read again.
#[test]
fn a_length_over_characters_and_lines_is_read_as_the_length() {
    let out = saved(&fixture("styles.docx"), |doc| {
        let id = paragraphs(doc).nth(CHARS).unwrap().id;
        for change in [ParaChange::LeftIndent(60 * PT), ParaChange::FirstLineIndent(30 * PT), ParaChange::SpaceBefore(18 * PT)] {
            apply_to(doc, FlowCommand::SetParagraphFormat { first: id, last: id, change }).unwrap();
        }
        let p = paragraphs(doc).nth(CHARS).unwrap();
        assert_eq!((p.left, p.left_chars, p.first_line, p.first_line_chars, p.space_before, p.space_before_lines), (60 * PT, None, 30 * PT, None, 18 * PT, None), "changed");
    });
    let mut now = read(&out);
    let p = paragraphs(Arc::make_mut(now.flow.as_mut().unwrap())).nth(CHARS).unwrap();
    assert_eq!((p.left, p.left_chars, p.first_line, p.first_line_chars, p.space_before, p.space_before_lines), (60 * PT, None, 30 * PT, None, 18 * PT, None), "read");
}

/// (Measured after F03.) A left indent of 20 mm and a hanging of 2 characters, given to a paragraph of the body in either order, over a style with characters and with none: Word has no such pair in a file, so
/// the hanging is a length there, and 20 mm is 20 mm when it is read again. A first line in by 2 characters stays in characters.
#[test]
fn a_hanging_in_characters_beside_a_left_indent_as_a_length() {
    let bytes = fixture("styles.docx");
    let mm20 = ParaChange::LeftIndent(1_134 * 635);
    let lengths = |p: &FlowParagraph| (p.left, p.left_chars, p.first_line, p.first_line_chars);
    for n in [0, CHARS, CHARS + 1, 7] {
        for (chars, kept) in [(-200, None), (200, Some(200))] {
            let first = ParaChange::FirstLineIndentChars(i64::from(chars) * 16 * PT / 200, chars);
            for order in [[&mm20, &first], [&first, &mm20]] {
                let wanted = (1_134 * 635, None, i64::from(chars) * 16 * PT / 200, kept);
                let out = saved(&bytes, |doc| {
                    let id = paragraphs(doc).nth(n).unwrap().id;
                    for change in order {
                        apply_to(doc, FlowCommand::SetParagraphFormat { first: id, last: id, change: change.clone() }).unwrap();
                    }
                    assert_eq!(lengths(paragraphs(doc).nth(n).unwrap()), wanted, "{n}, {order:?}: on the screen");
                });
                let mut now = read(&out);
                let doc = Arc::make_mut(now.flow.as_mut().unwrap());
                assert_eq!(lengths(paragraphs(doc).nth(n).unwrap()), wanted, "{n}, {order:?}: in the file");
            }
        }
    }
    // With no left indent, the text is at the hanging, and both stay as Word writes them.
    let out = saved(&bytes, |doc| {
        let id = paragraphs(doc).nth(7).unwrap().id;
        apply_to(doc, FlowCommand::SetParagraphFormat { first: id, last: id, change: ParaChange::FirstLineIndentChars(-16 * PT, -200) }).unwrap();
        assert_eq!(lengths(paragraphs(doc).nth(7).unwrap()), (16 * PT, None, -16 * PT, Some(-200)), "on the screen");
    });
    let mut now = read(&out);
    assert_eq!(lengths(paragraphs(Arc::make_mut(now.flow.as_mut().unwrap())).nth(7).unwrap()), (16 * PT, None, -16 * PT, Some(-200)), "in the file");
}
