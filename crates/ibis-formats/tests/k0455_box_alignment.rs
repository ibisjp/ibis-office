// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0455: the alignment of the paragraphs of a shape or a text box of a document is saved. The design is `tasks/doc/test-design/K0455.md` (T01... are its numbers); the files are made by
//! `scripts/gen-k0455-fixtures.py`, and what Word says of them is in the design.

use std::path::PathBuf;
use std::sync::Arc;

use ibis_doc_model::{Block, FlowRunKind, Presentation, Shape, TextAlign, TextBody};
use ibis_formats::SaveOptions;
use ibis_ooxml::{NodeId, Package, XmlDocument};

const ALIGNS: [TextAlign; 5] = [TextAlign::Left, TextAlign::Center, TextAlign::Right, TextAlign::Justify, TextAlign::Distributed];
/// The boxes of boxes.docx: two forms, today's alone, the old one alone, in a cell of a table, two in a group, in the header.
const PLACES: [&str; 7] = ["body", "drawing", "vml", "cell", "group1", "group2", "header"];
/// The paragraphs of each box, and the edge each is aligned to (D1: `w:jc` of one that runs right to left says its start and its end, so none and `left` are the right edge; K0458).
const PARAGRAPHS: [(&str, TextAlign); 11] = [
    ("none", TextAlign::Left),
    ("center", TextAlign::Center),
    ("rich", TextAlign::Left),
    ("style", TextAlign::Center),
    ("both", TextAlign::Justify),
    ("distribute", TextAlign::Distributed),
    ("change", TextAlign::Center),
    ("lines", TextAlign::Right),
    ("rtl", TextAlign::Right),
    ("rtl-left", TextAlign::Right),
    ("rtl-right", TextAlign::Left),
];

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0455").join(name)).expect("the fixture")
}

// limit-ok: the test's own files, a table in a cell at most
fn shapes_of(blocks: &mut [Block], f: &mut impl FnMut(&mut Shape)) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => {
                for run in &mut p.runs {
                    if let FlowRunKind::Shape(s) = &mut run.kind {
                        f(s);
                    }
                }
            }
            Block::Table(t) => t.rows.iter_mut().flat_map(|r| &mut r.cells).for_each(|c| shapes_of(&mut c.blocks, f)),
        }
    }
}

/// Every text of a shape, those of the body first.
fn each_text(p: &mut Presentation, mut f: impl FnMut(&mut TextBody)) {
    let flow = Arc::make_mut(p.flow.as_mut().expect("a document"));
    let mut one = |s: &mut Shape| {
        if let Some(body) = s.text_body_mut() {
            f(body);
        }
    };
    shapes_of(&mut flow.body, &mut one);
    shapes_of(&mut flow.header, &mut one);
}

/// The file with every text of its shapes changed by `f`.
fn saved(bytes: &[u8], f: impl FnMut(&mut TextBody)) -> Vec<u8> {
    let opened = ibis_formats::open(bytes.to_vec()).unwrap();
    let mut now = opened.presentation.clone();
    each_text(&mut now, f);
    opened.source.save(&now, SaveOptions::default()).unwrap()
}

/// (text, alignment) of each paragraph of the shapes; the lines of a paragraph cut by `w:br` are one, told by its last line.
fn aligns(bytes: &[u8]) -> Vec<Vec<(String, TextAlign)>> {
    let mut read = ibis_formats::read(bytes).unwrap();
    let mut out = Vec::new();
    each_text(&mut read, |body| {
        let mut paragraphs: Vec<(String, TextAlign)> = Vec::new();
        for p in &body.paragraphs {
            let (text, align) = (p.runs.iter().map(|r| r.text.as_str()).collect::<String>(), p.align.unwrap_or(body.style.align));
            match paragraphs.last_mut() {
                Some(last) if p.line_break => *last = (format!("{}|{text}", last.0), align),
                _ => paragraphs.push((text, align)),
            }
        }
        out.push(paragraphs);
    });
    out
}

/// The paragraph named `name` of the box, with the lines it is cut into.
fn align_paragraph(body: &mut TextBody, name: &str, align: TextAlign) {
    let Some(first) = body.paragraphs.iter().position(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>() == name) else { return };
    let end = (first + 1..body.paragraphs.len()).find(|&i| !body.paragraphs[i].line_break).unwrap_or(body.paragraphs.len());
    body.paragraphs[first..end].iter_mut().for_each(|p| p.align = Some(align));
}

fn part(bytes: &[u8], name: &str) -> String {
    String::from_utf8(Package::open(bytes.to_vec()).unwrap().read(name).unwrap().to_vec()).unwrap()
}

/// Every `w:p` of the boxes of the part: its text, its own `w:jc` (not the one of a `w:pPrChange`), the names in its `w:pPr` in their order.
fn box_paragraphs(bytes: &[u8], name: &str) -> Vec<(String, Option<String>, Vec<String>)> {
    let doc = XmlDocument::parse(part(bytes, name).as_bytes()).unwrap();
    let in_box = |mut n: NodeId| {
        while let Some(up) = doc.parent(n) {
            if doc.is_element(up) && doc.local_name(up) == "txbxContent" {
                return true;
            }
            n = up;
        }
        false
    };
    doc.descendants(XmlDocument::ROOT)
        .into_iter()
        .filter(|&n| doc.is_element(n) && doc.local_name(n) == "p" && in_box(n))
        .map(|p| {
            let text = doc.descendants(p).into_iter().filter(|&n| doc.is_element(n) && doc.local_name(n) == "t").map(|n| doc.text(n)).collect();
            let ppr = doc.child(p, "pPr");
            let jc = ppr.and_then(|n| doc.child(n, "jc")).and_then(|n| doc.attr_local(n, "val")).map(str::to_string);
            (text, jc, ppr.map(|n| doc.elements(n).map(|c| doc.local_name(c).to_string()).collect()).unwrap_or_default())
        })
        .collect()
}

/// The part without what an alignment is: `w:jc`, and a `w:pPr` with nothing else in it.
fn but_alignment(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(at) = rest.find("<w:jc ") {
        out.push_str(&rest[..at]);
        rest = &rest[at + rest[at..].find('>').unwrap() + 1..];
    }
    out.push_str(rest);
    out.replace("<w:pPr></w:pPr>", "").replace("<w:pPr/>", "")
}

/// The part without the old copy of its group: a group that is changed loses it (the save's own rule, `drop_stale_fallback`: a reader that takes it would show the group as it was).
fn but_the_groups_old_copy(xml: &str) -> String {
    let old = "<mc:Fallback><w:t></w:t></mc:Fallback>";
    assert!(xml.matches(old).count() <= 1, "setup: the group alone has it");
    xml.replace(old, "")
}

fn jc(align: TextAlign) -> &'static str {
    match align {
        TextAlign::Left => "left",
        TextAlign::Center => "center",
        TextAlign::Right => "right",
        TextAlign::Justify => "both",
        TextAlign::Distributed => "distribute",
    }
}

/// T00: the files are read as Word reads them.
#[test]
fn t00_the_files_are_as_word_says() {
    let read = aligns(&fixture("boxes.docx"));
    let expected: Vec<Vec<(String, TextAlign)>> = PLACES.iter().map(|place| PARAGRAPHS.iter().map(|(name, align)| (format!("{place} {name}{}", if *name == "lines" { "|second" } else { "" }), *align)).collect()).collect();
    assert_eq!(read, expected);
}

/// T01: one paragraph of a box set to each alignment, in each of the 7 places and for each of the 11 paragraphs: it is the one the file has when it is opened again, and no other is changed.
#[test]
fn t01_a_paragraph_in_each_place_is_aligned_each_way() {
    let bytes = fixture("boxes.docx");
    let before = aligns(&bytes);
    let mut wrong = Vec::new();
    for (b, place) in PLACES.iter().enumerate() {
        for (i, (name, _)) in PARAGRAPHS.iter().enumerate() {
            for align in ALIGNS {
                let after = aligns(&saved(&bytes, |body| align_paragraph(body, &format!("{place} {name}"), align)));
                let mut expected = before.clone();
                expected[b][i].1 = align;
                if after != expected {
                    wrong.push(format!("{place} {name} -> {align:?}: {:?}{}", after[b][i].1, if after[b][i].1 == align { ", and another changed" } else { "" }));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {}: {wrong:#?}", wrong.len(), PLACES.len() * PARAGRAPHS.len() * ALIGNS.len());
}

/// T02: nothing but the `w:jc` of that paragraph is changed in the package: every other part is byte for byte what it was, the rest of the XML too, and both copies of the text (today's form and the old
/// one) say the same.
#[test]
fn t02_only_its_alignment_is_written() {
    let bytes = fixture("boxes.docx");
    for place in PLACES {
        for (name, was) in PARAGRAPHS {
            let align = if was == TextAlign::Right { TextAlign::Center } else { TextAlign::Right };
            let what = format!("{place} {name}");
            let after = saved(&bytes, |body| align_paragraph(body, &what, align));
            let holder = if place == "header" { "word/header1.xml" } else { "word/document.xml" };
            let (old, new) = (Package::open(bytes.clone()).unwrap(), Package::open(after.clone()).unwrap());
            for part_name in old.names().filter(|n| *n != holder) {
                assert_eq!(old.read(part_name).unwrap(), new.read(part_name).unwrap(), "{what}: {part_name}");
            }
            let before = part(&bytes, holder);
            let before = if place.starts_with("group") { but_the_groups_old_copy(&before) } else { before };
            assert_eq!(but_alignment(&before), but_alignment(&part(&after, holder)), "{what}: the rest of the part");
            let (old, new) = (box_paragraphs(&bytes, holder), box_paragraphs(&after, holder));
            assert_eq!(old.len(), new.len(), "{what}");
            let mut copies = 0;
            for (o, n) in old.iter().zip(&new) {
                if n.0.trim_end_matches("second") == what {
                    copies += 1;
                    assert_eq!(n.1.as_deref(), Some(jc(align.of_paragraph(name.starts_with("rtl")))), "{what}: copy {copies}");
                } else {
                    assert_eq!((&o.1, &o.2), (&n.1, &n.2), "{what}: {} is as it was", o.0);
                }
            }
            assert_eq!(copies, if matches!(place, "body" | "cell" | "header") { 2 } else { 1 }, "{what}: the copies");
        }
    }
}

/// T03: `w:jc` is put where ECMA-376 17.3.1.26 has it: after the indent, before the alignment of the characters, the outline level, the mark's properties and the recorded change. Word calls a file with
/// another order broken.
#[test]
fn t03_the_alignment_is_in_its_order() {
    let after = saved(&fixture("boxes.docx"), |body| {
        for place in PLACES {
            for name in ["rich", "change", "rtl", "none"] {
                // (One that runs right to left is at the right as it is: K0458.)
                align_paragraph(body, &format!("{place} {name}"), if name == "rtl" { TextAlign::Left } else { TextAlign::Right });
            }
        }
    });
    let mut seen = 0;
    for holder in ["word/document.xml", "word/header1.xml"] {
        for (text, _, names) in box_paragraphs(&after, holder) {
            let expected: &[&str] = match text.split(' ').nth(1) {
                Some("rich") => &["keepNext", "spacing", "ind", "jc", "textAlignment", "outlineLvl", "rPr"],
                Some("change") => &["jc", "pPrChange"],
                Some("rtl") => &["bidi", "jc"],
                Some("none") => &["jc"],
                _ => continue,
            };
            assert_eq!(names, expected, "{text}");
            seen += 1;
        }
    }
    assert_eq!(seen, 4 * 10, "the ten texts of the seven boxes");
}

/// T04: the whole box aligned at once, as the button does with the shape selected (the box's own alignment and each paragraph's).
#[test]
fn t04_the_whole_box_is_aligned() {
    for file in ["boxes.docx", "floating.docx"] {
        for align in ALIGNS {
            let after = saved(&fixture(file), |body| {
                body.style.align = align;
                body.paragraphs.iter_mut().for_each(|p| p.align = Some(align));
            });
            assert!(aligns(&after).iter().flatten().all(|(_, a)| *a == align), "{file}, {align:?}: {:?}", aligns(&after));
        }
    }
}

/// T05: paragraphs cut and joined, with an alignment changed in the same save.
#[test]
fn t05_paragraphs_cut_and_joined() {
    let names = |body: &TextBody| body.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>();
    let offset = |body: &TextBody, index: usize| names(body)[..index].iter().map(|t| t.chars().count() + 1).sum::<usize>();
    for part_to_change in 0..3 {
        // "center" cut after its place's name: neither half, the first or the second changed.
        let mut expected = Vec::new();
        let after = saved(&fixture("boxes.docx"), |body| {
            let at = offset(body, 1) + names(body)[1].find(' ').unwrap();
            body.splice(at, 0, "\n");
            if part_to_change > 0 {
                body.paragraphs[part_to_change].align = Some(TextAlign::Right);
            }
            expected.push(body.paragraphs[..5].iter().map(|p| p.align.unwrap_or(body.style.align)).collect::<Vec<_>>());
        });
        let read: Vec<Vec<TextAlign>> = aligns(&after).iter().map(|b| b[..5].iter().map(|(_, a)| *a).collect()).collect();
        assert_eq!(read, expected, "cut, changed: {part_to_change}");
        assert_eq!(expected[0][3..], [TextAlign::Left, TextAlign::Center], "setup: the ones after are what they were");
    }
    for change in [None, Some(TextAlign::Right)] {
        // "none" (left) and "center" joined, "rich" and "style" too.
        let mut expected = Vec::new();
        let after = saved(&fixture("boxes.docx"), |body| {
            for index in [3, 1] {
                body.splice(offset(body, index) - 1, 1, "");
            }
            if let Some(align) = change {
                body.paragraphs[1].align = Some(align);
            }
            expected.push(body.paragraphs[..4].iter().map(|p| p.align.unwrap_or(body.style.align)).collect::<Vec<_>>());
        });
        let read: Vec<Vec<TextAlign>> = aligns(&after).iter().map(|b| b[..4].iter().map(|(_, a)| *a).collect()).collect();
        assert_eq!(read, expected, "joined, changed: {change:?}");
    }
}

/// T06: a box with no text: the alignment chosen before anything is typed is there when the file is opened again.
#[test]
fn t06_an_empty_box_keeps_the_alignment_chosen_for_it() {
    for align in ALIGNS {
        let after = saved(&fixture("empty.docx"), |body| {
            body.style.align = align;
            body.paragraphs.iter_mut().for_each(|p| p.align = Some(align));
        });
        assert_eq!(aligns(&after), vec![vec![(String::new(), align)]; 3], "{align:?}: the two forms, today's, the old one");
    }
}

/// T07: a table in a box: its paragraphs aligned with the box are aligned in the file, and the table is still one.
#[test]
fn t07_a_table_in_a_box() {
    let bytes = fixture("table.docx");
    let after = saved(&bytes, |body| {
        body.style.align = TextAlign::Center;
        body.paragraphs.iter_mut().for_each(|p| p.align = Some(TextAlign::Center));
    });
    assert!(aligns(&after)[0].iter().all(|(_, a)| *a == TextAlign::Center), "{:?}", aligns(&after));
    assert_eq!(but_alignment(&part(&bytes, "word/document.xml")), but_alignment(&part(&after, "word/document.xml")), "the table and the rest are as they were");
    // The first paragraph of a row is what its line is read from: every cell is centred, not the first of a row alone.
    for (text, jc, _) in box_paragraphs(&after, "word/document.xml") {
        assert_eq!(jc.as_deref(), Some("center"), "{text}");
    }
}

/// T08: with a change of the text and of the letters in the same save.
#[test]
fn t08_with_the_text_and_the_letters_changed() {
    let after = saved(&fixture("boxes.docx"), |body| {
        body.splice(0, 0, "new ");
        body.paragraphs[1].runs[0].style.bold = Some(true);
        body.paragraphs[0].align = Some(TextAlign::Right);
        body.paragraphs[1].align = Some(TextAlign::Justify);
    });
    for (place, text) in PLACES.iter().zip(aligns(&after)) {
        assert_eq!(text[..3], [(format!("new {place} none"), TextAlign::Right), (format!("{place} center"), TextAlign::Justify), (format!("{place} rich"), TextAlign::Left)]);
    }
}

/// T09: set back, in the next save and before any: the file aligns it as it did, and what is not changed is written byte for byte.
#[test]
fn t09_set_back() {
    let bytes = fixture("boxes.docx");
    // The alignment it has already, said by the paragraph itself.
    let same = saved(&bytes, |body| body.paragraphs.iter_mut().for_each(|p| p.align = Some(p.align.unwrap_or(body.style.align))));
    assert!(same == bytes, "nothing is changed: the file is the one it was");
    let all = |bytes: &[u8], align: Option<TextAlign>| {
        saved(bytes, |body| {
            for place in PLACES {
                for (name, was) in PARAGRAPHS {
                    align_paragraph(body, &format!("{place} {name}"), align.unwrap_or(was));
                }
            }
        })
    };
    let right = all(&bytes, Some(TextAlign::Right));
    assert!(aligns(&right).iter().flatten().all(|(_, a)| *a == TextAlign::Right));
    let back = all(&right, None);
    assert_eq!(aligns(&back), aligns(&bytes));
    assert_eq!(but_alignment(&part(&back, "word/document.xml")), but_alignment(&but_the_groups_old_copy(&part(&bytes, "word/document.xml"))));
}

/// T11: a right to left paragraph of a box is read as one. Its `left` and `right` are its start and its end (D1: Word draws `left`, or none, at the right edge and `right` at the left one), so while it is
/// not, the edge the screen shows is the other one, and what is chosen by the eye is written the wrong way round.
#[test]
fn t11_a_right_to_left_paragraph_is_read_as_one() {
    let mut read = ibis_formats::read(&fixture("boxes.docx")).unwrap();
    let mut seen = 0;
    each_text(&mut read, |body| {
        for p in &body.paragraphs {
            assert_eq!(p.right_to_left, p.text().contains(" rtl"), "{}", p.text());
            seen += usize::from(p.right_to_left);
        }
    });
    assert_eq!(seen, 3 * PLACES.len());
}

/// K0458: a new box, in a document whose paragraphs run left to right and in one whose paragraphs run right to left (an Arabic one): each paragraph has its direction and its edge when it is opened again.
#[test]
fn k0458_a_new_box_keeps_the_direction_and_the_edge_of_its_paragraphs() {
    use ibis_doc_model::{Command, Document, FlowCommand, FlowPos, ShapeKind};
    // The box of a file, as one pasted from another document is.
    let mut shape = None;
    shapes_of(&mut Arc::make_mut(ibis_formats::read(&fixture("floating.docx")).unwrap().flow.as_mut().unwrap()).body, &mut |s| shape = Some(s.clone()));
    let shape = shape.expect("the box");
    let lines = |body: &TextBody| body.paragraphs.iter().map(|p| (p.text(), p.align.unwrap_or(body.style.align), p.right_to_left)).collect::<Vec<_>>();
    let expected = lines(shape.text_body().unwrap());
    assert!(expected.iter().any(|l| l.2) && expected.iter().any(|l| !l.2), "setup: both directions");
    assert!(matches!(shape.kind, ShapeKind::Auto(_) | ShapeKind::TextBox(_)), "setup: a box");
    for locale in ["ja", "ar"] {
        let opened = ibis_formats::open(ibis_formats::blank_file_for_locale(ibis_formats::Kind::Document, locale).unwrap()).unwrap();
        let mut document = Document::new(opened.presentation.clone());
        let para = document.presentation().flow.as_ref().unwrap().body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).unwrap();
        let mut new = shape.clone();
        new.id = document.ids().new_shape_id();
        document.execute(vec![Command::Flow(FlowCommand::InsertField { at: FlowPos::new(para, 0), kind: FlowRunKind::Shape(Box::new(new)) })]).unwrap();
        let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
        let mut read = ibis_formats::read(&saved).unwrap();
        let mut boxes = Vec::new();
        each_text(&mut read, |body| boxes.push(lines(body)));
        assert_eq!(boxes, [expected.clone()], "{locale}");
    }
}

/// T10 (for D2, run by hand): the files Word is asked about, in `target/k0455/saved/`, with what each paragraph is to be in `expected.tsv` (`scripts/corpus/k0455_word_box_alignment_win.ps1` gives Word's).
#[test]
#[ignore = "K0455: writes the files for Word"]
fn t10_writes_the_files_for_word() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/k0455/saved");
    std::fs::create_dir_all(&dir).unwrap();
    let mut expected = String::new();
    for (n, align) in ALIGNS.into_iter().enumerate() {
        for file in ["boxes", "floating", "empty", "table"] {
            let after = saved(&fixture(&format!("{file}.docx")), |body| {
                body.style.align = align;
                body.paragraphs.iter_mut().for_each(|p| p.align = Some(align));
            });
            std::fs::write(dir.join(format!("{file}-{}.docx", jc(align))), after).unwrap();
            // Word's numbers are in the order of `ALIGNS`: that of a paragraph, and that of one that runs right to left.
            let rtl = ALIGNS.iter().position(|a| *a == align.of_paragraph(true)).unwrap();
            expected.push_str(&format!("{file}-{}.docx\t{n}\t{rtl}\n", jc(align)));
        }
    }
    std::fs::write(dir.join("expected.tsv"), expected).unwrap();
}
