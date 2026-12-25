// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0473: the line spacing, the space before and after, the indents, the bullets and the numbers of the paragraphs of a text box of a document are saved. (Of the screen: T07 of `tasks/doc/test-design/K0462.md`.)
//! The files are K0455's (`scripts/gen-k0455-fixtures.py`).

use std::path::PathBuf;
use std::sync::Arc;

use ibis_doc_model::{Block, FlowRunKind, LineSpacing, ListKind, NumberScheme, ParagraphFormat, Presentation, Shape, ShapeId, TextBody};
use ibis_formats::SaveOptions;
use ibis_ooxml::Package;

const PT: i64 = 12_700;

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

/// The file with its document changed by `f`.
fn saved(bytes: &[u8], f: impl FnOnce(&mut Presentation)) -> Vec<u8> {
    let opened = ibis_formats::open(bytes.to_vec()).unwrap();
    let mut now = opened.presentation.clone();
    f(&mut now);
    opened.source.save(&now, SaveOptions::default()).unwrap()
}

/// What a paragraph of a box has: its text, the line spacing, the space before and after (hundredths of a point), the indents, and the mark it shows with whether it is a number.
type Look = (String, Option<LineSpacing>, u32, u32, i64, i64, Option<(String, bool)>);

/// The paragraphs of each box, the lines of one as one.
fn looks(p: &Presentation) -> Vec<Vec<Look>> {
    let mut p = p.clone();
    let mut out = Vec::new();
    each_text(&mut p, |body| {
        let paragraphs = body.paragraphs.chunk_by(|_, next| next.line_break).map(|lines| {
            let first = &lines[0];
            (
                lines.iter().map(|l| l.text()).collect::<Vec<_>>().join("|"),
                first.line_spacing,
                first.space_before,
                lines.iter().map(|l| l.space_after).max().unwrap(),
                first.margin_left,
                first.indent,
                first.bullet.as_ref().map(|b| (b.text.clone(), b.auto.is_some())),
            )
        });
        out.push(paragraphs.collect());
    });
    out
}

fn read(bytes: &[u8]) -> Vec<Vec<Look>> {
    looks(&ibis_formats::read(bytes).unwrap())
}

fn part(bytes: &[u8], name: &str) -> String {
    String::from_utf8(Package::open(bytes.to_vec()).unwrap().read(name).unwrap().to_vec()).unwrap()
}

/// The paragraphs `from..to` of the box given `format`.
fn give(body: &mut TextBody, from: usize, to: usize, format: &ParagraphFormat) {
    let starts: Vec<usize> = {
        let mut at = 0;
        let next = |p: &ibis_doc_model::Paragraph| {
            let start = at;
            at += p.text().chars().count() + 1;
            start
        };
        body.paragraphs.iter().map(next).collect()
    };
    // (A selection that ends at the start of a paragraph leaves it out.)
    body.format_paragraphs(starts[from], starts[to - 1] + usize::from(to - from > 1), format);
}

fn list(kind: ListKind) -> ParagraphFormat {
    ParagraphFormat { list: Some(kind), ..Default::default() }
}

/// Saved with every box changed by `f`, the file is read as the model was: every paragraph, the ones not changed too.
fn kept(what: &str, bytes: &[u8], f: impl Fn(&mut TextBody)) -> Vec<u8> {
    let mut wanted = Vec::new();
    let out = saved(bytes, |p| {
        each_text(p, &f);
        wanted = looks(p);
    });
    assert_eq!(read(&out), wanted, "{what}");
    out
}

/// Each setting of one paragraph, in a box of today's form and the old one, in a cell, in a group and in the header.
#[test]
fn each_setting_of_a_paragraph_is_in_the_file() {
    let bytes = fixture("boxes.docx");
    let settings: [(&str, ParagraphFormat); 12] = [
        ("twice the line", ParagraphFormat { line_spacing: Some(Some(LineSpacing::Percent(200_000))), ..Default::default() }),
        ("one and a half", ParagraphFormat { line_spacing: Some(Some(LineSpacing::Percent(150_000))), ..Default::default() }),
        ("18 pt", ParagraphFormat { line_spacing: Some(Some(LineSpacing::Points(1_800))), ..Default::default() }),
        ("before", ParagraphFormat { space_before: Some(1_200), ..Default::default() }),
        ("after", ParagraphFormat { space_after: Some(900), ..Default::default() }),
        ("margin", ParagraphFormat { indent_by: Some(21 * PT), ..Default::default() }),
        ("first line", ParagraphFormat { indent: Some(10 * PT), ..Default::default() }),
        ("hanging", ParagraphFormat { margin_left: Some(21 * PT), indent: Some(-21 * PT), ..Default::default() }),
        ("bullet", list(ListKind::Bullet)),
        ("square", list(ListKind::Symbol('■'))),
        ("number", list(ListKind::Numbered)),
        ("roman", list(ListKind::Scheme(NumberScheme::RomanUcPeriod))),
    ];
    for (what, format) in &settings {
        for paragraph in 0..3 {
            kept(&format!("{what}, paragraph {paragraph}"), &bytes, |body| give(body, paragraph, paragraph + 1, format));
        }
    }
}

/// What was set is taken away again, from the file that has it.
#[test]
fn a_setting_taken_away_is_gone_from_the_file() {
    let set = kept("set", &fixture("boxes.docx"), |body| {
        give(body, 0, 3, &ParagraphFormat { line_spacing: Some(Some(LineSpacing::Percent(200_000))), space_before: Some(600), space_after: Some(900), ..Default::default() });
        give(body, 0, 3, &list(ListKind::Numbered));
    });
    let plain = saved(&set, |p| {
        each_text(p, |body| give(body, 1, 2, &ParagraphFormat { line_spacing: Some(None), space_before: Some(0), space_after: Some(0), list: Some(ListKind::None), ..Default::default() }));
    });
    let set_looks = read(&set);
    let first = read(&fixture("boxes.docx"));
    for (i, (now, was)) in read(&plain).iter().zip(&first).enumerate() {
        assert_eq!(now[1], was[1], "box {i}: as before anything was set");
        // The number after it closes up, and nothing else of the others is changed.
        let mut third = set_looks[i][2].clone();
        third.6 = Some(("2.".to_string(), true));
        assert_eq!((&now[0], &now[2], &now[3..]), (&set_looks[i][0], &third, &set_looks[i][3..]), "box {i}: the others");
    }
    // A mark of another kind in its place.
    kept("bullets", &set, |body| give(body, 0, 3, &list(ListKind::Bullet)));
}

/// The numbers of a box count from 1, whatever the box before has, and go on over a paragraph with none.
#[test]
fn the_numbers_of_each_box_are_its_own() {
    let numbered = kept("numbered", &fixture("boxes.docx"), |body| give(body, 0, 3, &list(ListKind::Numbered)));
    for (i, paragraphs) in read(&numbered).iter().enumerate() {
        let marks: Vec<_> = paragraphs[..3].iter().map(|l| l.6.clone().map(|m| m.0)).collect();
        assert_eq!(marks, ["1.", "2.", "3."].map(|m| Some(m.to_string())), "box {i}");
    }
    // Saved with another change, the lists are the same ones.
    let again = kept("again", &numbered, |body| give(body, 0, 1, &ParagraphFormat { space_before: Some(600), ..Default::default() }));
    assert_eq!(part(&again, "word/numbering.xml"), part(&numbered, "word/numbering.xml"), "no list more");
}

/// A numbered paragraph divided (Enter): the second half is the next number, and those after it count on.
#[test]
fn a_numbered_paragraph_divided_goes_on_in_its_list() {
    let numbered = kept("numbered", &fixture("boxes.docx"), |body| give(body, 0, 3, &list(ListKind::Numbered)));
    let out = saved(&numbered, |p| {
        each_text(p, |body| {
            let mut second = body.paragraphs[0].clone();
            let run = &mut body.paragraphs[0].runs[0];
            second.runs[0].text = run.text.split_off(2);
            body.paragraphs.insert(1, second);
        })
    });
    for (i, paragraphs) in read(&out).iter().enumerate() {
        let marks: Vec<_> = paragraphs[..4].iter().map(|l| l.6.clone().map(|m| m.0).unwrap_or_default()).collect();
        assert_eq!(marks, ["1.", "2.", "3.", "4."], "box {i}");
        assert_eq!((paragraphs[0].0.chars().count(), paragraphs[1].0.is_empty()), (2, false), "box {i}: divided");
    }
}

/// The two copies of a box in the file (`mc:Choice`, `mc:Fallback`) are in the same list, one for each box; a list begun again after a paragraph with none is another.
#[test]
fn one_list_for_the_copies_of_a_box() {
    let bytes = fixture("boxes.docx");
    let lists = |b: &[u8]| Package::open(b.to_vec()).unwrap().read("word/numbering.xml").map_or(0, |x| String::from_utf8_lossy(&x).matches("<w:num ").count());
    let boxes = read(&bytes).len();
    let numbered = kept("numbered", &bytes, |body| give(body, 0, 3, &list(ListKind::Numbered)));
    assert_eq!(lists(&numbered) - lists(&bytes), boxes, "a list for each box");
    kept("begun again", &bytes, |body| {
        give(body, 0, 1, &list(ListKind::Numbered));
        give(body, 2, 3, &list(ListKind::Numbered));
    });
}

/// Saved with one paragraph changed, the other paragraphs of the boxes and of the body are the same to the byte.
#[test]
fn the_paragraphs_not_changed_are_as_they_were() {
    let paragraphs = |b: &[u8]| -> Vec<String> {
        let xml = part(b, "word/document.xml");
        let doc = roxmltree::Document::parse(&xml).unwrap();
        // (Those with no paragraph inside: not the ones a box is in.)
        doc.descendants().filter(|n| n.tag_name().name() == "p" && n.descendants().filter(|d| d.tag_name().name() == "p").count() == 1).map(|n| xml[n.range()].to_string()).collect()
    };
    // From a file saved once, so that only this change is between the two.
    let once = kept("once", &fixture("boxes.docx"), |body| give(body, 0, 2, &ParagraphFormat { space_before: Some(600), ..Default::default() }));
    let out = kept("changed", &once, |body| give(body, 2, 3, &list(ListKind::Numbered)));
    let (was, now) = (paragraphs(&once), paragraphs(&out));
    assert_eq!(was.len(), now.len());
    let changed: Vec<_> = was.iter().zip(&now).filter(|(a, b)| a != b).collect();
    assert!(!changed.is_empty());
    for (a, b) in changed {
        assert!(!a.contains("<w:numPr>") && b.contains("<w:numPr>"), "{a}\n{b}");
    }
}

/// A box put in: its bullets and numbers, and those of one with 縦中横, whose paragraphs were written with no formatting at all.
#[test]
fn a_new_box_has_its_bullets_and_numbers() {
    for upright in [false, true] {
        let mut wanted = Vec::new();
        let out = saved(&fixture("boxes.docx"), |p| {
            let flow = Arc::make_mut(p.flow.as_mut().unwrap());
            let mut new = None;
            shapes_of(&mut flow.body, &mut |s| new = new.take().or_else(|| Some(s.clone())));
            let mut new = new.expect("a box");
            new.id = ShapeId(90_001);
            let body = new.text_body_mut().unwrap();
            body.flow = None;
            body.paragraphs.truncate(3);
            give(body, 0, 2, &list(ListKind::Numbered));
            give(body, 2, 3, &list(ListKind::Symbol('■')));
            give(body, 1, 2, &ParagraphFormat { space_before: Some(600), line_spacing: Some(Some(LineSpacing::Percent(150_000))), ..Default::default() });
            if upright {
                body.paragraphs[0].runs[0].style.tate_chu_yoko = Some(ibis_doc_model::TateChuYoko::Fit);
            }
            let Some(Block::Paragraph(first)) = flow.body.iter_mut().find(|b| matches!(b, Block::Paragraph(_))) else { panic!("a paragraph") };
            let mut run = first.runs.iter().find(|r| matches!(r.kind, FlowRunKind::Shape(_))).cloned().unwrap_or_default();
            run.kind = FlowRunKind::Shape(Box::new(new));
            first.runs.push(run);
            wanted = looks(p);
        });
        let mut now = read(&out);
        now.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
        wanted.sort_by(|a, b| format!("{a:?}").cmp(&format!("{b:?}")));
        assert_eq!(now, wanted, "縦中横: {upright}");
    }
}

/// A row of a table in a box is one line: its spacing goes to all its cells, its mark to its first paragraph.
#[test]
fn a_row_of_a_table_in_a_box_has_what_was_set() {
    let bytes = fixture("table.docx");
    let mut rows = 0;
    each_text(&mut ibis_formats::read(&bytes).unwrap(), |body| rows += body.paragraphs.iter().filter(|p| p.table_row).count());
    assert!(rows > 0, "setup: a table in a box");
    for format in [ParagraphFormat { space_before: Some(600), line_spacing: Some(Some(LineSpacing::Percent(200_000))), ..Default::default() }, list(ListKind::Numbered), list(ListKind::Bullet)] {
        kept(&format!("{format:?}"), &bytes, |body| {
            if let Some(row) = body.paragraphs.iter().position(|p| p.table_row) {
                give(body, row, row + 1, &format);
            }
        });
    }
}
