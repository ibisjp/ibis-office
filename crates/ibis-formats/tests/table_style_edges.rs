// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The lines of a slide table's cells, as its style and cells state them (`tasks/doc/test-design/odp-render-a-b-d.md` E1 to E5, T14 and T18 to T20). The tables are those
//! of `odp-render-a-b-d-data/make_e.py` and `make_bd.py`; what PowerPoint drew of each is read from `e-measure.tsv` (a line darker than 0x80 is a line, else the fill shows).
use ibis_doc_model::{Presentation, ShapeKind, Stroke, Table};
use ibis_ooxml::{Package, SaveOptions};

const BUILTIN: &str = "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}";
const MADE: &str = "{11111111-2222-3333-4444-555555555555}";
const WHITE_LINE: &str = r#"<a:ln w="12701"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:ln>"#;

fn white(edge: &str) -> String {
    format!("<a:{edge}>{WHITE_LINE}</a:{edge}>")
}

fn outer() -> String {
    ["left", "right", "top", "bottom"].map(white).concat()
}

fn inside() -> String {
    ["insideH", "insideV"].map(white).concat()
}

/// A 4 x 2 table with empty cell properties on the public deck's first slide; `style`: the id and the borders written for it in `ppt/tableStyles.xml` (none: no
/// style); `merged`: the second column's first two cells are one.
fn deck(style: Option<(&str, &str)>, merged: bool) -> Presentation {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing");
    let mut package = Package::open(std::fs::read(root.join("pptx-chart-inserted-by-powerpoint.pptx")).unwrap()).unwrap();
    let cell = |t: &str, extra: &str| format!(r#"<a:tc{extra}><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>{t}</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>"#);
    let rows: String = (1..=4)
        .map(|r| {
            let second = match (merged, r) {
                (true, 1) => cell("r1c2", r#" rowSpan="2""#),
                (true, 2) => cell("", r#" vMerge="1""#),
                _ => cell(&format!("r{r}c2"), ""),
            };
            format!(r#"<a:tr h="500000">{}{second}</a:tr>"#, cell(&format!("r{r}c1"), ""))
        })
        .collect();
    let id = style.map_or(String::new(), |(id, _)| format!("<a:tableStyleId>{id}</a:tableStyleId>"));
    let table = format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="912" name="probe"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="2000000" y="1000000"/><a:ext cx="4000000" cy="2000000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr>{id}</a:tblPr><a:tblGrid><a:gridCol w="2000000"/><a:gridCol w="2000000"/></a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#
    );
    let slide = "ppt/slides/slide1.xml";
    let s = String::from_utf8(package.read(slide).unwrap()).unwrap();
    package.set_bytes(slide, s.replacen("</p:spTree>", &(table + "</p:spTree>"), 1).into_bytes());
    if let Some((id, borders)) = style {
        let styles = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{id}"><a:tblStyle styleId="{id}" styleName="T"><a:wholeTbl><a:tcTxStyle><a:srgbClr val="000000"/></a:tcTxStyle><a:tcStyle><a:tcBdr>{borders}</a:tcBdr><a:fill><a:solidFill><a:srgbClr val="F3F9FA"/></a:solidFill></a:fill></a:tcStyle></a:wholeTbl></a:tblStyle></a:tblStyleLst>"#
        );
        package.set_bytes("ppt/tableStyles.xml", styles.into_bytes());
    }
    ibis_formats::read(&package.save(SaveOptions::default()).unwrap()).unwrap()
}

fn probe(p: &Presentation) -> &Table {
    let slide = &p.slides[0];
    let id = slide.shape_names.iter().find(|(_, n)| n.as_str() == "probe").map(|(id, _)| *id).expect("the probe table");
    match &slide.shape(id).expect("its shape").kind {
        ShapeKind::Table(t) => t,
        _ => panic!("not a table"),
    }
}

/// Whether an edge is a dark line (PowerPoint's black), a light one (the white of the style, which shows as the fill), or none.
fn dark(edge: &Option<Stroke>) -> bool {
    edge.as_ref().is_some_and(|s| s.color.rgb.0 >> 16 < 0x80 && s.color.alpha.is_opaque())
}

/// What PowerPoint drew of document `name` (`e-measure.tsv`): the class (dark line or not) of its inner row lines of both columns, its inner column line, and
/// its outer top and left lines.
fn measured(name: &str) -> (Vec<bool>, bool, bool, bool) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tasks/doc/test-design/odp-render-a-b-d-data/e-measure.tsv");
    let text = std::fs::read_to_string(path).unwrap();
    let line = text.lines().find(|l| l.starts_with(&format!("{name}\t"))).expect("measured");
    let colours = |key: &str| -> Vec<bool> {
        let at = line.find(&format!("\"{key}\": ")).expect(key) + key.len() + 4;
        let rest = &line[at..];
        let end = if rest.starts_with('[') { rest.find(']').unwrap() + 1 } else { rest.find([',', '}']).unwrap() };
        rest[..end].split(',').map(|c| c.trim_matches(|c: char| !c.is_ascii_hexdigit())).map(|c| u32::from_str_radix(&c[..2], 16).unwrap() < 0x80).collect()
    };
    let mut rows = colours("inner_rows_col1");
    rows.extend(colours("inner_rows_col2"));
    (rows, colours("inner_col")[0], colours("outer_top")[0], colours("outer_left")[0])
}

/// Ours, in the shape of `measured`: the bottom edges of rows 1 to 3 in each column, the right edge of column 1 in row 1, the top of row 1, the left of column 1.
fn ours(t: &Table) -> (Vec<bool>, bool, bool, bool) {
    let mut rows = Vec::new();
    for c in 0..2 {
        for r in 0..3 {
            // None inside a span (the cell below is covered); below a covered cell, the bottom of the cell spanning it (as `table_view` draws it).
            let line = if t.rows[r + 1].cells[c].merged {
                None
            } else {
                let owner = (0..=r).rev().find(|&i| !t.rows[i].cells[c].merged).unwrap_or(r);
                t.rows[owner].cells[c].borders.bottom.clone()
            };
            rows.push(dark(&line));
        }
    }
    let first = &t.rows[0].cells[0].borders;
    (rows, dark(&first.right), dark(&first.top), dark(&first.left))
}

fn same_as_powerpoint(name: &str, style: Option<(&str, &str)>, merged: bool) {
    let p = deck(style, merged);
    assert_eq!(ours(probe(&p)), measured(name), "{name}: inner row lines (column 1, then 2), inner column line, outer top, outer left (dark?)");
}

/// T14 (E1, E2): the whole table's left, right, top and bottom are its outer edges only; inside, insideH and insideV.
#[test]
fn table_style_edges_are_outer_inside_lines_are_inner() {
    if !fixtures_present() {
        return;
    }
    same_as_powerpoint("e01-builtin-outer", Some((BUILTIN, &outer())), false);
    same_as_powerpoint("e02-builtin-outer-inside", Some((BUILTIN, &(outer() + &inside()))), false);
    same_as_powerpoint("e04-made-outer", Some((MADE, &outer())), false);
    same_as_powerpoint("e05-made-outer-inside", Some((MADE, &(outer() + &inside()))), false);
}

/// T18 (E3): an edge no one states is a black line of 1 pt, outside and inside, with a style or without one.
#[test]
fn an_unstated_table_border_is_a_thin_black_line() {
    if !fixtures_present() {
        return;
    }
    same_as_powerpoint("e03-builtin-none", Some((BUILTIN, "")), false);
    same_as_powerpoint("e06-made-none", Some((MADE, "")), false);
    // With no style at all (d03): every edge is the black line.
    let p = deck(None, false);
    for row in &probe(&p).rows {
        for cell in &row.cells {
            for edge in [&cell.borders.left, &cell.borders.right, &cell.borders.top, &cell.borders.bottom] {
                let line = edge.as_ref().expect("a line");
                assert_eq!((line.color.rgb.0, line.width), (0x000000, 12_700), "black, 1 pt");
            }
        }
    }
}

/// T19 (E4): a built-in style's id takes the style the file writes, not the built-in definition.
#[test]
fn a_built_in_style_id_uses_the_written_style() {
    if !fixtures_present() {
        return;
    }
    for (borders, merged) in [(outer(), false), (outer() + &inside(), false), (String::new(), false)] {
        let (a, b) = (deck(Some((BUILTIN, &borders)), merged), deck(Some((MADE, &borders)), merged));
        assert_eq!(probe(&a).rows, probe(&b).rows, "the same cells for {borders:?}");
    }
}

/// T20 (E5): no line inside merged cells; the lines around them stay.
#[test]
fn no_line_inside_a_merged_cell() {
    if !fixtures_present() {
        return;
    }
    same_as_powerpoint("e07-builtin-outer-merged", Some((BUILTIN, &outer())), true);
    same_as_powerpoint("e08-made-outer-merged", Some((MADE, &outer())), true);
    // The spanning cell's bottom is that of the cells it covers: inner, so black.
    let p = deck(Some((MADE, &outer())), true);
    assert!(dark(&probe(&p).rows[0].cells[1].borders.bottom), "the merged cell's bottom edge");
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}

/// The style of a table of `n-make.py`: none, the built-in id with a written style of no borders, that with a last row whose top is a red line of 3 pt,
/// and that with white inner row lines too.
#[derive(Clone, Copy, PartialEq)]
enum NStyle {
    None,
    NoBorders,
    LastRowTop,
    LastRowTopInsideH,
}

/// A 3 x 3 table of `n-make.py` (`odp-render-a-b-d-data`): `lines` the cell properties of some cells, `spans` the merge attributes.
fn shared_edge_deck(lines: &[((usize, usize), String)], spans: &[((usize, usize), &str)], styled: NStyle) -> Presentation {
    ibis_formats::read(&shared_edge_file(lines, spans, styled)).unwrap()
}

fn shared_edge_file(lines: &[((usize, usize), String)], spans: &[((usize, usize), &str)], styled: NStyle) -> Vec<u8> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing");
    let mut package = Package::open(std::fs::read(root.join("pptx-chart-inserted-by-powerpoint.pptx")).unwrap()).unwrap();
    let rows: String = (0..3)
        .map(|r| {
            let cells: String = (0..3)
                .map(|c| {
                    let extra = spans.iter().find(|(at, _)| *at == (r, c)).map_or("", |(_, s)| *s);
                    let pr = lines.iter().find(|(at, _)| *at == (r, c)).map_or("", |(_, s)| s.as_str());
                    format!(r#"<a:tc{extra}><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>r{r}c{c}</a:t></a:r></a:p></a:txBody><a:tcPr>{pr}</a:tcPr></a:tc>"#)
                })
                .collect();
            format!(r#"<a:tr h="600000">{cells}</a:tr>"#)
        })
        .collect();
    let id = if styled == NStyle::None { String::new() } else { format!("<a:tableStyleId>{BUILTIN}</a:tableStyleId>") };
    let last = if matches!(styled, NStyle::LastRowTop | NStyle::LastRowTopInsideH) { r#" lastRow="1""# } else { "" };
    let table = format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="912" name="probe"/><p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="2000000" y="1000000"/><a:ext cx="6000000" cy="1800000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr{last}>{id}</a:tblPr><a:tblGrid><a:gridCol w="2000000"/><a:gridCol w="2000000"/><a:gridCol w="2000000"/></a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#
    );
    let slide = "ppt/slides/slide1.xml";
    let s = String::from_utf8(package.read(slide).unwrap()).unwrap();
    package.set_bytes(slide, s.replacen("</p:spTree>", &(table + "</p:spTree>"), 1).into_bytes());
    if styled != NStyle::None {
        let inside = if styled == NStyle::LastRowTopInsideH { r#"<a:insideH><a:ln w="12700"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:ln></a:insideH>"# } else { "" };
        let last_row = if last.is_empty() { "" } else { r#"<a:lastRow><a:tcStyle><a:tcBdr><a:top><a:ln w="38100"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:ln></a:top></a:tcBdr></a:tcStyle></a:lastRow>"# };
        let styles = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{BUILTIN}"><a:tblStyle styleId="{BUILTIN}" styleName="T"><a:wholeTbl><a:tcStyle><a:tcBdr>{inside}</a:tcBdr><a:fill><a:solidFill><a:srgbClr val="F3F9FA"/></a:solidFill></a:fill></a:tcStyle></a:wholeTbl>{last_row}</a:tblStyle></a:tblStyleLst>"#
        );
        package.set_bytes("ppt/tableStyles.xml", styles.into_bytes());
    }
    package.save(SaveOptions::default()).unwrap()
}

/// ODP-41 fix: an edge two cells share is the upper cell's bottom or the left cell's right, a covered cell's too; the lower cell's top and the right cell's
/// left there count for nothing (`n-measure.tsv`: what PowerPoint drew over the middle of each inner edge, the colour or none). Both cells of the edge
/// carry that line, so a renderer drawing either one draws PowerPoint's.
#[test]
fn a_shared_table_edge_is_the_upper_or_left_cells() {
    if !fixtures_present() {
        return;
    }
    let ln = |tag: &str, colour: &str| format!(r#"<a:{tag} w="12700"><a:solidFill><a:srgbClr val="{colour}"/></a:solidFill></a:{tag}>"#);
    let (o, b) = ("ED7D31", "4472C4");
    let h_span = [((0, 0), r#" gridSpan="2""#), ((0, 1), r#" hMerge="1""#)];
    let v_span = [((0, 0), r#" rowSpan="2""#), ((1, 0), r#" vMerge="1""#)];
    let cases: Vec<(&str, Vec<((usize, usize), String)>, &[((usize, usize), &str)], NStyle)> = vec![
        ("n01-upper-lnB", vec![((0, 1), ln("lnB", o))], &[], NStyle::None),
        ("n02-lower-lnT", vec![((1, 1), ln("lnT", o))], &[], NStyle::None),
        ("n03-both-h", vec![((0, 1), ln("lnB", o)), ((1, 1), ln("lnT", b))], &[], NStyle::None),
        ("n04-left-lnR", vec![((1, 0), ln("lnR", o))], &[], NStyle::None),
        ("n05-right-lnL", vec![((1, 1), ln("lnL", o))], &[], NStyle::None),
        ("n06-both-v", vec![((1, 0), ln("lnR", o)), ((1, 1), ln("lnL", b))], &[], NStyle::None),
        ("n07-merge-h-lnB", vec![((0, 0), ln("lnB", o))], &h_span, NStyle::None),
        ("n08-merge-v-lnR", vec![((0, 0), ln("lnR", o))], &v_span, NStyle::None),
        ("n09-under-merge-lnT", vec![((1, 0), ln("lnT", o))], &h_span, NStyle::None),
        ("n10-upper-nofill", vec![((0, 1), "<a:lnB><a:noFill/></a:lnB>".to_string())], &[], NStyle::None),
        ("n11-style-upper-lnB", vec![((0, 1), ln("lnB", o))], &[], NStyle::NoBorders),
        ("n12-style-lastrow-top", vec![], &[], NStyle::LastRowTop),
        ("n13-style-lastrow-top-insideH", vec![], &[], NStyle::LastRowTopInsideH),
    ];
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tasks/doc/test-design/odp-render-a-b-d-data/n-measure.tsv");
    let text = std::fs::read_to_string(path).unwrap();
    // (White, n13's inner row line, is measured as no line: `n-measure.py` does not tell it from the fill.)
    let colour = |s: &Option<Stroke>| s.as_ref().map(|s| format!("{:06X}", s.color.rgb.0)).filter(|c| c != "FFFFFF");
    for (name, lines, spans, styled) in cases {
        let line = text.lines().find(|l| l.starts_with(&format!("{name}\t"))).expect("measured");
        let drawn = |key: &str| -> Option<String> {
            let at = line.find(&format!("\"{key}\": ")).expect(key) + key.len() + 4;
            let rest = &line[at..];
            let value = &rest[..rest.find([',', '}']).unwrap()];
            (value != "null").then(|| value.trim_matches('"').to_string())
        };
        let p = shared_edge_deck(&lines, spans, styled);
        let t = probe(&p);
        let cell = |r: usize, c: usize| &t.rows[r].cells[c].borders;
        for r in 0..2 {
            for c in 0..3 {
                let key = format!("h{r}{}c{c}", r + 1);
                // A line inside a merged cell PowerPoint does not draw (measured as none): no edge of the grid to compare.
                if t.rows[r + 1].cells[c].merged && spans.iter().any(|(at, s)| *at == (r, c) && s.contains("rowSpan")) {
                    continue;
                }
                assert_eq!(colour(&cell(r, c).bottom), drawn(&key), "{name} {key}: the upper cell's bottom");
                assert_eq!(colour(&cell(r + 1, c).top), drawn(&key), "{name} {key}: the lower cell's top");
            }
        }
        for c in 0..2 {
            for r in 0..3 {
                let key = format!("v{c}{}r{r}", c + 1);
                if t.rows[r].cells[c + 1].merged && spans.iter().any(|(at, s)| *at == (r, c) && s.contains("gridSpan")) {
                    continue;
                }
                assert_eq!(colour(&cell(r, c).right), drawn(&key), "{name} {key}: the left cell's right");
                assert_eq!(colour(&cell(r, c + 1).left), drawn(&key), "{name} {key}: the right cell's left");
            }
        }
    }
}

/// ODP-41 fix: a file opened and saved with a cell's fill changed keeps the lower cell's `a:lnT` and the right cell's `a:lnL` as written, though the
/// reader makes the shared edges the upper and left cells' (saving writes only the edges that changed).
#[test]
fn a_shared_edge_keeps_its_written_sides_when_saved() {
    if !fixtures_present() {
        return;
    }
    let ln = |tag: &str, colour: &str| format!(r#"<a:{tag} w="12700"><a:solidFill><a:srgbClr val="{colour}"/></a:solidFill></a:{tag}>"#);
    let file = shared_edge_file(&[((0, 1), ln("lnB", "ED7D31")), ((1, 1), ln("lnT", "4472C4") + &ln("lnL", "70AD47"))], &[], NStyle::None);
    let opened = ibis_formats::open(file).unwrap();
    let mut p = opened.presentation.clone();
    let slide = &mut p.slides[0];
    let id = slide.shape_names.iter().find(|(_, n)| n.as_str() == "probe").map(|(id, _)| *id).unwrap();
    let ShapeKind::Table(t) = &mut slide.shapes.iter_mut().find(|s| s.id == id).unwrap().kind else { panic!("a table") };
    t.rows[2].cells[2].fill = ibis_doc_model::Fill::Solid(ibis_doc_model::drawing::Color::opaque(ibis_doc_model::Rgb(0x112233)));
    let saved = opened.source.save(&p, ibis_formats::SaveOptions::default()).unwrap();
    let slide_xml = String::from_utf8(Package::open(saved).unwrap().read("ppt/slides/slide1.xml").unwrap()).unwrap();
    for written in ["4472C4", "70AD47", "ED7D31", "112233"] {
        assert!(slide_xml.contains(written), "{written} is in the saved slide");
    }
}

/// ODP-41 fix: a cell's top (or left) changed in ibisOffice is saved as the upper (or left) cell's bottom (or right) too, which PowerPoint draws (it does
/// not draw an `a:lnT` or `a:lnL` between two cells, n02 and n05 of `n-measure.tsv`): read again, the edge is the new line on both sides.
#[test]
fn a_changed_top_or_left_is_saved_on_the_neighbour_too() {
    if !fixtures_present() {
        return;
    }
    let green = Stroke::solid(ibis_doc_model::drawing::Color::opaque(ibis_doc_model::Rgb(0x70AD47)), 25_400);
    let file = shared_edge_file(&[], &[], NStyle::None);
    let opened = ibis_formats::open(file).unwrap();
    let mut p = opened.presentation.clone();
    let slide = &mut p.slides[0];
    let id = slide.shape_names.iter().find(|(_, n)| n.as_str() == "probe").map(|(id, _)| *id).unwrap();
    let ShapeKind::Table(t) = &mut slide.shapes.iter_mut().find(|s| s.id == id).unwrap().kind else { panic!("a table") };
    t.rows[1].cells[1].borders.top = Some(green.clone());
    t.rows[2].cells[1].borders.left = Some(green.clone());
    t.rows[0].cells[2].borders.bottom = None;
    let saved = opened.source.save(&p, ibis_formats::SaveOptions::default()).unwrap();
    let again = ibis_formats::read(&saved).unwrap();
    let t = probe(&again);
    let rgb = |s: &Option<Stroke>| s.as_ref().map(|s| (s.color.rgb.0, s.width));
    assert_eq!(rgb(&t.rows[0].cells[1].borders.bottom), Some((0x70AD47, 25_400)), "the upper cell's bottom");
    assert_eq!(rgb(&t.rows[1].cells[1].borders.top), Some((0x70AD47, 25_400)), "the lower cell's top");
    assert_eq!(rgb(&t.rows[2].cells[0].borders.right), Some((0x70AD47, 25_400)), "the left cell's right");
    assert_eq!(rgb(&t.rows[2].cells[1].borders.left), Some((0x70AD47, 25_400)), "the right cell's left");
    assert_eq!(rgb(&t.rows[1].cells[2].borders.top), None, "a bottom made none is none on the lower cell's top too");

    // The same with a row added in the same save (the table's shape changes): the new row's top is written as the upper row's bottom too.
    let opened = ibis_formats::open(shared_edge_file(&[], &[], NStyle::None)).unwrap();
    let mut p = opened.presentation.clone();
    let slide = &mut p.slides[0];
    let ShapeKind::Table(t) = &mut slide.shapes.iter_mut().find(|s| s.id == id).unwrap().kind else { panic!("a table") };
    let mut added = t.rows[2].clone();
    added.source = None;
    t.rows.push(added);
    t.rows[3].cells[1].borders.top = Some(green.clone());
    let saved = opened.source.save(&p, ibis_formats::SaveOptions::default()).unwrap();
    let again = ibis_formats::read(&saved).unwrap();
    let t = probe(&again);
    assert_eq!(t.rows.len(), 4, "the row is added");
    assert_eq!(rgb(&t.rows[2].cells[1].borders.bottom), Some((0x70AD47, 25_400)), "the upper row's bottom, with a row added");
    assert_eq!(rgb(&t.rows[3].cells[1].borders.top), Some((0x70AD47, 25_400)), "the added row's top");
}

/// The table of `shared_edge_file` whose edges two cells share were written differently on the two sides (n03 and n06 of `n-measure.tsv`: an upper
/// `a:lnB` orange over a lower `a:lnT` blue, a left `a:lnR` orange beside a right `a:lnL` blue), and its shape's id.
fn written_apart() -> (Vec<u8>, ibis_doc_model::ShapeId) {
    let ln = |tag: &str, colour: &str| format!(r#"<a:{tag} w="12700"><a:solidFill><a:srgbClr val="{colour}"/></a:solidFill></a:{tag}>"#);
    let file = shared_edge_file(&[((0, 1), ln("lnB", "ED7D31")), ((1, 0), ln("lnR", "ED7D31")), ((1, 1), ln("lnT", "4472C4") + &ln("lnL", "4472C4"))], &[], NStyle::None);
    let p = ibis_formats::read(&file).unwrap();
    let id = p.slides[0].shape_names.iter().find(|(_, n)| n.as_str() == "probe").map(|(id, _)| *id).unwrap();
    (file, id)
}

/// Each cell's `a:tcPr` of a saved slide, in the order of the table.
fn cell_properties(pptx: &[u8]) -> Vec<String> {
    let slide = String::from_utf8(Package::open(pptx.to_vec()).unwrap().read("ppt/slides/slide1.xml").unwrap()).unwrap();
    let table = &slide[slide.find("<a:tbl>").unwrap()..];
    table.split("<a:tcPr").skip(1).map(|t| t[..t.find("</a:tcPr>").or_else(|| t.find("/>")).unwrap()].to_string()).collect()
}

/// Each cell's borders (`fo:border*` of its automatic style) of an .odp's table, in the order of the table.
fn odp_cell_borders(odp: &[u8]) -> Vec<String> {
    let archive = ibis_ooxml::zip::Archive::new(odp.to_vec().into()).unwrap();
    let entry = archive.entries().iter().find(|e| e.name == "content.xml").unwrap();
    let content = String::from_utf8(archive.read(entry).unwrap()).unwrap();
    let style_of = |name: &str| -> String {
        let at = content.find(&format!(r#"style:name="{name}""#)).unwrap_or(0);
        let style = &content[at..];
        let style = &style[..style.find("</style:style>").unwrap_or(style.len())];
        let value = |key: &str| style.split(&format!(r#" {key}=""#)).nth(1).map_or("", |v| &v[..v.find('"').unwrap()]);
        ["fo:border-left", "fo:border-right", "fo:border-top", "fo:border-bottom"].map(value).join(" | ")
    };
    let table = &content[content.find("<table:table>").unwrap()..];
    table.split("<table:table-cell").skip(1).map(|c| c.split(r#"table:style-name=""#).nth(1).map(|s| style_of(&s[..s.find('"').unwrap()])).unwrap_or_default()).collect()
}

fn probe_of(p: &Presentation, id: ibis_doc_model::ShapeId) -> Table {
    match &p.slides[0].shapes.iter().find(|s| s.id == id).unwrap().kind {
        ShapeKind::Table(t) => (**t).clone(),
        _ => panic!("a table"),
    }
}

/// 0.8.13 (pptx_edit's `table_cell_text`): a character typed in a cell and saved leaves every cell's lines as written, in a .pptx (`a:tcPr`) and in an
/// .odp (each cell's borders), though the two sides of a shared edge were written differently.
#[test]
fn a_typed_character_keeps_every_cells_lines() {
    if !fixtures_present() {
        return;
    }
    use ibis_doc_model::{Command, Document};
    let (file, id) = written_apart();
    let type_one = |p: &Presentation| -> Presentation {
        let mut doc = Document::new(p.clone());
        let slide = p.slides[0].id;
        // (The .odp read back numbers its shapes anew: the table by its kind.)
        let id = p.slides[0].shapes.iter().find(|s| matches!(s.kind, ShapeKind::Table(_))).map_or(id, |s| s.id);
        let edit = Command::ReplaceTextRange { slide, shape: id, at: 0, remove: 0, insert: "x".into() };
        doc.execute(vec![Command::InCell { row: 2, column: 2, command: Box::new(edit) }]).unwrap();
        doc.presentation().clone()
    };
    // .pptx
    let opened = ibis_formats::open(file.clone()).unwrap();
    let saved = opened.source.save(&type_one(&opened.presentation), ibis_formats::SaveOptions::default()).unwrap();
    assert_eq!(cell_properties(&saved), cell_properties(&file), "every a:tcPr as written");
    // .odp
    let odp = ibis_odf::write_odp(&opened.presentation).unwrap();
    let again = ibis_odf::write_odp(&type_one(&ibis_odf::read(&odp).unwrap())).unwrap();
    assert!(odp_cell_borders(&odp).iter().any(|b| b.to_ascii_uppercase().contains("ED7D31")), "the .odp's cells carry the written lines: {:?}", odp_cell_borders(&odp));
    assert_eq!(odp_cell_borders(&again), odp_cell_borders(&odp), "every cell's borders as written");
}

/// 0.8.13 (pptx_edit's `table_cell_text`): a cell's line changed by a command is the line of the edge it shares in the model at once (the neighbour's side
/// too), as it is drawn and as it reads back after saving; the cells that share no edge with it keep their `a:tcPr`; one undo puts both cells back.
#[test]
fn a_changed_line_is_the_neighbours_too_and_undoes_on_both() {
    if !fixtures_present() {
        return;
    }
    use ibis_doc_model::{Command, Document};
    let (file, id) = written_apart();
    let opened = ibis_formats::open(file.clone()).unwrap();
    let before = probe_of(&opened.presentation, id);
    let mut doc = Document::new(opened.presentation.clone());
    let green = Some(Stroke::solid(ibis_doc_model::drawing::Color::opaque(ibis_doc_model::Rgb(0x70AD47)), 25_400));
    let mut t = before.clone();
    t.rows[2].cells[2].borders.top = green.clone();
    t.rows[1].cells[2].borders.left = green.clone();
    let slide = opened.presentation.slides[0].id;
    doc.execute(vec![Command::SetShapeKind { slide, shape: id, kind: Box::new(ShapeKind::Table(Box::new(t))) }]).unwrap();
    let edited = probe_of(doc.presentation(), id);
    assert_eq!(edited.rows[1].cells[2].borders.bottom, green, "the upper cell's bottom is the lower cell's new top");
    assert_eq!(edited.rows[1].cells[1].borders.right, green, "the left cell's right is the right cell's new left");
    let saved = opened.source.save(doc.presentation(), ibis_formats::SaveOptions::default()).unwrap();
    assert_eq!(probe_of(&ibis_formats::read(&saved).unwrap(), id), edited, "what the model holds reads back");
    let (was, now) = (cell_properties(&file), cell_properties(&saved));
    for (i, (a, b)) in was.iter().zip(&now).enumerate() {
        // Cells (1, 1), (1, 2) and (2, 2) hold the changed edges.
        if ![4, 5, 8].contains(&i) {
            assert_eq!(a, b, "cell {} {}: its a:tcPr as written", i / 3, i % 3);
        }
    }
    assert!(doc.undo());
    assert_eq!(probe_of(doc.presentation(), id), before, "one undo puts the edited cells and their neighbours back");
}
