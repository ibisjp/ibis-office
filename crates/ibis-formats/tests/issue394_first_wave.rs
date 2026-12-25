// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #394, the first wave (what #404 did not do): the tests of `tasks/doc/test-design/issue-394.md`. A deck is written in
//! Markdown here and opened as ibisOffice opens a `.md`; the tests look at the slides it makes and the `.pptx` it saves, not at how.
//! Implemented on the branch mac-394 (2026-12-21): every test runs; those named `*_stays` and B02・L06 guard what #404 did.

use ibis_doc_model::flow::{Block, FlowRunKind};
use ibis_doc_model::{ChartType, EmuRect, Fill, MediaFormat, Presentation, Shape, ShapeKind, Slide, TextAlign};
use ibis_formats::markdown::open_markdown_file;
use ibis_formats::SaveOptions;

/// The folder of the pictures (`issue404-blue.png`, a blue 4:3 picture).
fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue404")
}

fn deck(md: &str) -> Presentation {
    let text = format!("---\nmarp: true\n---\n\n{md}");
    let opened = open_markdown_file(text.into_bytes(), Some(&dir())).expect("the deck opens");
    assert!(opened.presentation.marp.is_some(), "a Marp deck");
    opened.presentation
}

fn text_of(shape: &Shape) -> String {
    shape.text_body().map(|b| b.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

/// The shape whose text has `label`, the smallest of them (a card's own box, not a frame round all).
fn shape_with<'a>(slide: &'a Slide, label: &str) -> &'a Shape {
    slide
        .shapes
        .iter()
        .filter(|s| text_of(s).contains(label))
        .min_by_key(|s| s.frame.width * s.frame.height)
        .unwrap_or_else(|| panic!("no shape has {label:?}: {:?}", slide.shapes.iter().map(text_of).collect::<Vec<_>>()))
}

fn center(r: &EmuRect) -> (f64, f64) {
    ((r.x + r.width / 2) as f64, (r.y + r.height / 2) as f64)
}

fn inside(r: &EmuRect, w: i64, h: i64) -> bool {
    r.x >= 0 && r.y >= 0 && r.x + r.width <= w && r.y + r.height <= h
}

fn overlap(a: &EmuRect, b: &EmuRect) -> bool {
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
}

fn pictures(slide: &Slide) -> Vec<&Shape> {
    slide.shapes.iter().filter(|s| matches!(s.kind, ShapeKind::Picture(_))).collect()
}

/// A slide of a title and four items, each an H3 heading and a line, under `layout` (or none).
fn four_items(layout: Option<&str>) -> String {
    let directive = layout.map(|l| format!("<!-- _layout: {l} -->\n\n")).unwrap_or_default();
    format!("{directive}# 四つの項目\n\n### Item 1\n\nOne\n\n### Item 2\n\nTwo\n\n### Item 3\n\nThree\n\n### Item 4\n\nFour\n")
}

fn items(slide: &Slide) -> Vec<EmuRect> {
    (1..=4).map(|n| shape_with(slide, &format!("Item {n}")).frame).collect()
}

/// The items are on the slide and apart.
fn apart_and_inside(p: &Presentation, slide: &Slide, what: &str) {
    let size = p.size_of(slide);
    let r = items(slide);
    for (i, a) in r.iter().enumerate() {
        assert!(inside(a, size.width, size.height), "{what}: item {} is off the slide: {a:?}", i + 1);
        for b in &r[i + 1..] {
            assert!(!overlap(a, b), "{what}: items overlap: {a:?} {b:?}");
        }
    }
}

fn near(a: f64, b: f64, of: f64, tol: f64) -> bool {
    (a - b).abs() <= of * tol
}

// L: the layouts #404 does not have ------------------------------------------------------------------------------------------

/// L01 `_layout: matrix`: the four items in two rows of two, in reading order.
#[test]
fn l01_matrix_is_two_by_two() {
    let p = deck(&four_items(Some("matrix")));
    let s = &p.slides[0];
    apart_and_inside(&p, s, "L01");
    let c: Vec<(f64, f64)> = items(s).iter().map(center).collect();
    let w = p.size_of(s).width as f64;
    assert!(near(c[0].1, c[1].1, w, 0.01) && near(c[2].1, c[3].1, w, 0.01) && c[2].1 > c[0].1, "L01: two rows: {c:?}");
    assert!(near(c[0].0, c[2].0, w, 0.01) && near(c[1].0, c[3].0, w, 0.01) && c[1].0 > c[0].0, "L01: two columns: {c:?}");
}

/// L02 `_layout: layers`: the items as bands one under another, as wide as each other.
#[test]
fn l02_layers_are_bands() {
    let p = deck(&four_items(Some("layers")));
    let s = &p.slides[0];
    apart_and_inside(&p, s, "L02");
    let r = items(s);
    let w = p.size_of(s).width as f64;
    for pair in r.windows(2) {
        assert!(pair[1].y > pair[0].y, "L02: one under another: {r:?}");
        assert!(near(pair[0].width as f64, pair[1].width as f64, w, 0.02) && near(center(&pair[0]).0, center(&pair[1]).0, w, 0.02), "L02: as wide, one over another: {r:?}");
    }
    assert!(r[0].width as f64 > w * 0.5, "L02: bands across the slide: {r:?}");
}

/// L03 `_layout: funnel`: one under another, each narrower than the one above, centred.
#[test]
fn l03_funnel_narrows() {
    let p = deck(&four_items(Some("funnel")));
    let s = &p.slides[0];
    apart_and_inside(&p, s, "L03");
    let r = items(s);
    let w = p.size_of(s).width as f64;
    for pair in r.windows(2) {
        assert!(pair[1].y > pair[0].y && pair[1].width < pair[0].width, "L03: narrower below: {r:?}");
        assert!(near(center(&pair[0]).0, center(&pair[1]).0, w, 0.02), "L03: centred: {r:?}");
    }
}

fn visual(layout: &str) -> (Presentation, EmuRect, EmuRect) {
    let p = deck(&format!("<!-- _layout: {layout} -->\n\n# 図と文\n\n![](issue404-blue.png)\n\n- 一つ目の点\n- 二つ目の点\n"));
    let s = &p.slides[0];
    let pic = pictures(s).first().map(|s| s.frame).expect("a picture");
    let text = shape_with(s, "一つ目の点").frame;
    (p, pic, text)
}

/// L04 `_layout: visual-left`: the picture on the left half, the text on the right, apart.
#[test]
fn l04_visual_left() {
    let (p, pic, text) = visual("visual-left");
    let size = p.size_of(&p.slides[0]);
    assert!(center(&pic).0 < size.width as f64 / 2. && center(&text).0 > size.width as f64 / 2., "L04: {pic:?} {text:?}");
    assert!(!overlap(&pic, &text) && pic.height as f64 > size.height as f64 * 0.4, "L04: apart, the picture big: {pic:?} {text:?}");
}

/// L05 `_layout: visual-top`: the picture above, wide, the text under it.
#[test]
fn l05_visual_top() {
    let (p, pic, text) = visual("visual-top");
    let size = p.size_of(&p.slides[0]);
    assert!(pic.y + pic.height <= text.y && pic.width as f64 > size.width as f64 * 0.6, "L05: {pic:?} {text:?}");
}

/// L06 `_layout: center`: the text in the middle of the slide.
/// (Passes on main, 2026-12-16: a guard.)
#[test]
fn l06_center() {
    let p = deck("<!-- _layout: center -->\n\n# 真ん中\n\n一言だけ\n");
    let s = &p.slides[0];
    let size = p.size_of(s);
    let (x, y) = center(&shape_with(s, "一言だけ").frame);
    assert!(near(x, size.width as f64 / 2., size.width as f64, 0.05) && near(y, size.height as f64 / 2., size.height as f64, 0.15), "L06: ({x}, {y}) of {size:?}");
    let body = shape_with(s, "一言だけ").text_body().unwrap();
    assert!(body.paragraphs.iter().all(|p| p.align == Some(TextAlign::Center)), "L06: the lines centred");
}

/// L07 `_layout: vertical`: the text runs top to bottom (East Asian vertical writing), on the slide.
#[test]
fn l07_vertical() {
    let p = deck("<!-- _layout: vertical -->\n\n# 縦書き\n\n春はあけぼの。やうやう白くなりゆく山ぎは。\n");
    let s = &p.slides[0];
    let body = shape_with(s, "春はあけぼの");
    assert!(body.text_body().unwrap().vertical, "L07: vertical writing");
    let size = p.size_of(s);
    assert!(inside(&body.frame, size.width, size.height), "L07: on the slide");
}

/// L08 the layouts found by the structure, with no directive: "Before"/"After" side by side with an arrow between; "Step 1..N" in order
/// left to right; strengths, weaknesses, opportunities and threats in two by two.
#[test]
fn l08_found_by_structure() {
    let p = deck(
        "# 変える前と後\n\n### Before\n\n手で入力\n\n### After\n\n自動で入力\n\n---\n\n# 進め方\n\n### Step 1\n\n集める\n\n### Step 2\n\n分ける\n\n### Step 3\n\n直す\n\n---\n\n# SWOT\n\n### Strengths\n\nA\n\n### Weaknesses\n\nB\n\n### Opportunities\n\nC\n\n### Threats\n\nD\n",
    );
    let compare = &p.slides[0];
    let (b, a) = (shape_with(compare, "Before").frame, shape_with(compare, "After").frame);
    assert!(center(&b).0 < center(&a).0 && !overlap(&a, &b), "L08: Before left of After: {b:?} {a:?}");
    assert!(compare.shapes.iter().any(|s| matches!(&s.kind, ShapeKind::Line(_)) || matches!(&s.kind, ShapeKind::Auto(auto) if format!("{:?}", auto.geometry).to_lowercase().contains("arrow"))), "L08: an arrow from Before to After");
    let steps = &p.slides[1];
    let xs: Vec<f64> = (1..=3).map(|n| center(&shape_with(steps, &format!("Step {n}")).frame).0).collect();
    assert!(xs[0] < xs[1] && xs[1] < xs[2], "L08: steps in order: {xs:?}");
    let swot = &p.slides[2];
    let c: Vec<(f64, f64)> = ["Strengths", "Weaknesses", "Opportunities", "Threats"].iter().map(|l| center(&shape_with(swot, l).frame)).collect();
    assert!(c[0].1 < c[2].1 && c[1].1 < c[3].1 && c[0].0 < c[1].0 && c[2].0 < c[3].0, "L08: two by two: {c:?}");
}

/// L09 (no regression): a slide with no new directive is laid out as now: the heading above the body, both on the slide.
#[test]
fn l09_a_plain_slide_stays() {
    let p = deck("# 見出し\n\n- 一つ目\n- 二つ目\n");
    let s = &p.slides[0];
    let (h, b) = (shape_with(s, "見出し").frame, shape_with(s, "一つ目").frame);
    assert!(h.y + h.height <= b.y, "L09: heading above body: {h:?} {b:?}");
}

/// L10 an unknown layout name is no error: the slide is laid out as with none, and the deck opens.
#[test]
fn l10_an_unknown_layout_stays() {
    let p = deck("<!-- _layout: no-such-layout -->\n\n# 見出し\n\n本文\n");
    assert_eq!(p.slides.len(), 1);
    shape_with(&p.slides[0], "本文");
}

// B: background pictures ---------------------------------------------------------------------------------------------------

/// B01 `![bg](…)`: the picture fills the slide behind the text, and the text over it is light (white) on a dark picture.
#[test]
fn b01_background_fills_the_slide() {
    let p = deck("![bg](issue404-blue.png)\n\n# 背景の上の見出し\n");
    let s = &p.slides[0];
    let size = p.size_of(s);
    let pic = pictures(s).into_iter().next().expect("B01: the picture is on the slide");
    assert!(pic.frame.x <= 0 && pic.frame.y <= 0 && pic.frame.x + pic.frame.width >= size.width && pic.frame.y + pic.frame.height >= size.height, "B01: fills: {:?}", pic.frame);
    let pic_z = s.shapes.iter().position(|x| x.id == pic.id).unwrap();
    let title_z = s.shapes.iter().position(|x| text_of(x).contains("背景の上の見出し")).unwrap();
    assert!(pic_z < title_z, "B01: behind the text");
    let title = shape_with(s, "背景の上の見出し");
    let run = title.text_body().unwrap().paragraphs.iter().flat_map(|p| &p.runs).next().unwrap();
    let color = run.style.color.expect("B01: the text has its colour");
    assert!(u32::from(color.r()) + u32::from(color.g()) + u32::from(color.b()) > 600, "B01: light text over the picture: {color:?}");
}

/// B02 `![bg left:40%](…)` and `![bg right:45%](…)`: the picture takes that part of the width, the whole height; the text the rest.
/// (Passes on main, 2026-12-16: a guard.)
#[test]
fn b02_split_background() {
    let p = deck("![bg left:40%](issue404-blue.png)\n\n# 左に絵\n\n本文の左\n\n---\n\n![bg right:45%](issue404-blue.png)\n\n# 右に絵\n\n本文の右\n");
    for (i, (left, share, label)) in [(true, 0.40, "本文の左"), (false, 0.45, "本文の右")].into_iter().enumerate() {
        let s = &p.slides[i];
        let size = p.size_of(s);
        let pic = pictures(s).into_iter().next().expect("B02: the picture").frame;
        let text = shape_with(s, label).frame;
        assert!(near(pic.width as f64, size.width as f64 * share, size.width as f64, 0.01) && pic.y <= 0 && pic.height >= size.height, "B02 {i}: {pic:?}");
        assert!(if left { pic.x <= 0 && text.x >= pic.width } else { pic.x + pic.width >= size.width && text.x + text.width <= pic.x }, "B02 {i}: the text beside: {pic:?} {text:?}");
    }
}

// M: motion ---------------------------------------------------------------------------------------------------------------

/// M01 `_animate: bullets`: each point of the list comes in on its own, in order.
#[test]
fn m01_bullets_come_in_one_by_one() {
    let p = deck("<!-- _animate: bullets -->\n\n# 順に出る\n\n- 一\n- 二\n- 三\n");
    let s = &p.slides[0];
    let body = shape_with(s, "一");
    let mine: Vec<_> = s.animations.iter().filter(|a| a.shape == body.id).collect();
    assert_eq!(mine.len(), 3, "M01: one effect for each point: {:?}", s.animations);
    let paragraphs: Vec<Option<(u32, u32)>> = mine.iter().map(|a| a.paragraph).collect();
    assert_eq!(paragraphs, vec![Some((0, 0)), Some((1, 1)), Some((2, 2))], "M01: point by point, in order");
}

/// M02 `_animate: cards`: each card (the items of the cards layout) comes in on its own, in reading order.
#[test]
fn m02_cards_come_in_one_by_one() {
    let p = deck(&format!("<!-- _animate: cards -->\n{}", four_items(Some("cards"))));
    let s = &p.slides[0];
    let ids: Vec<_> = (1..=4).map(|n| shape_with(s, &format!("Item {n}")).id).collect();
    let order: Vec<_> = s.animations.iter().map(|a| a.shape).filter(|id| ids.contains(id)).collect();
    assert_eq!(order, ids, "M02: the cards in order");
}

/// M03 `_transition: morph 650ms`: the slide comes in by Morph taking 650 ms, and a shape with the same text on the slides before and
/// after has the same `!!` name, so that Morph moves it.
#[test]
fn m03_morph_and_names() {
    let p = deck("# 動く見出し\n\n前\n\n---\n\n<!-- _transition: morph 650ms -->\n\n# 動く見出し\n\n後\n");
    let t = p.slides[1].transition.as_ref().expect("M03: a transition");
    assert!(t.effect.to_lowercase().contains("morph") && t.duration == 650, "M03: {t:?}");
    let name = |s: &Slide| s.shape_names.get(&shape_with(s, "動く見出し").id).cloned().unwrap_or_default();
    let (a, b) = (name(&p.slides[0]), name(&p.slides[1]));
    assert!(a.starts_with("!!") && a == b, "M03: the same !! name: {a:?} {b:?}");
}

// D: diagrams and SVG ------------------------------------------------------------------------------------------------------

const SVG: &str = "```svg\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"200\" height=\"100\"><rect x=\"10\" y=\"10\" width=\"180\" height=\"80\" fill=\"#3366cc\"/></svg>\n```\n";

/// D01 a ```svg block on a slide is a picture that keeps the SVG (a vector, not a picture of the code).
#[test]
fn d01_svg_block_is_a_vector_picture() {
    let p = deck(&format!("# SVG\n\n{SVG}"));
    let s = &p.slides[0];
    let svg = pictures(s)
        .iter()
        .filter_map(|sh| if let ShapeKind::Picture(pic) = &sh.kind { p.media(pic.media) } else { None })
        .find(|m| m.format == MediaFormat::Svg)
        .expect("D01: an SVG picture");
    assert!(String::from_utf8_lossy(&svg.data).contains("<rect"), "D01: the SVG as written");
    assert!(!s.shapes.iter().any(|sh| text_of(sh).contains("<svg")), "D01: not shown as code");
}

/// D02 an SVG with a script or an outside link is not run nor fetched: the deck opens, and the picture has neither.
#[test]
fn d02_svg_script_and_links_are_dropped() {
    let p = deck("# SVG\n\n```svg\n<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"10\" height=\"10\"><script>alert(1)</script><image xlink:href=\"https://example.com/a.png\" width=\"10\" height=\"10\"/><rect width=\"10\" height=\"10\"/></svg>\n```\n");
    // (The block is a picture, so that the test does not pass where nothing is drawn: the run of 2026-12-16 on main passed for want of one.)
    assert!(!pictures(&p.slides[0]).is_empty(), "D02: the block is a picture still");
    for sh in pictures(&p.slides[0]) {
        if let ShapeKind::Picture(pic) = &sh.kind
            && let Some(m) = p.media(pic.media)
        {
            let t = String::from_utf8_lossy(&m.data).to_lowercase();
            assert!(!t.contains("<script") && !t.contains("https://"), "D02: {t}");
        }
    }
}

/// D03 a document (Markdown that is not a deck) draws ```mermaid, ```svg and ```dot blocks as pictures, as a deck does, not as code.
#[test]
fn d03_a_document_draws_diagrams() {
    let md = format!("# 文書\n\n```mermaid\ngraph TD\n  A[開始] --> B[終了]\n```\n\n{SVG}\n```dot\ndigraph {{ a -> b }}\n```\n");
    let opened = open_markdown_file(md.into_bytes(), Some(&dir())).expect("the document opens");
    assert!(opened.presentation.marp.is_none(), "a document");
    let flow = opened.presentation.flow.as_ref().expect("a flow");
    let mut pictures = 0;
    let mut code = String::new();
    for b in &flow.body {
        if let Block::Paragraph(p) = b {
            for r in &p.runs {
                match &r.kind {
                    FlowRunKind::Picture { .. } | FlowRunKind::Shape(_) => pictures += 1,
                    FlowRunKind::Text(t) => code.push_str(t),
                    _ => {}
                }
            }
        }
    }
    assert_eq!(pictures, 3, "D03: three pictures");
    assert!(!code.contains("graph TD") && !code.contains("<svg") && !code.contains("digraph"), "D03: no code shown: {code}");
}

/// D04 (no regression) a ```mermaid block on a slide is a picture, as #404 made it.
#[test]
fn d04_mermaid_on_a_slide_stays() {
    let p = deck("# 図\n\n```mermaid\ngraph TD\n  A --> B\n```\n");
    assert!(!pictures(&p.slides[0]).is_empty(), "D04: a picture");
}

// F: formulas -------------------------------------------------------------------------------------------------------------

/// F01 `$$…$$` on a slide is an equation PowerPoint can edit (`a14:m` math), and `$…$` one in the line of the text.
#[test]
fn f01_math_is_an_equation() {
    let p = deck("# 数式\n\n$$\nE = mc^2\n$$\n\n面積は $\\pi r^2$ です。\n");
    let runs: Vec<_> = p.slides[0].shapes.iter().filter_map(|s| s.text_body()).flat_map(|b| b.paragraphs.iter().flat_map(|p| &p.runs)).collect();
    assert!(runs.iter().any(|r| r.style.math.is_some() && !r.style.math_inline), "F01: a display equation");
    assert!(runs.iter().any(|r| r.style.math.is_some() && r.style.math_inline), "F01: an equation in the line");
    assert!(!runs.iter().any(|r| r.text.contains("$$")), "F01: no $$ shown");
}

// C: charts and tables ----------------------------------------------------------------------------------------------------

/// C01 a ```csv block with `_chart: column "売上"` is a chart PowerPoint can edit: columns, the title, one series per column of numbers.
#[test]
fn c01_csv_is_a_chart() {
    let p = deck("<!-- _chart: column \"売上\" -->\n\n# グラフ\n\n```csv\n月,東,西\n1月,10,20\n2月,15,25\n3月,12,30\n```\n");
    let chart = p.slides[0].shapes.iter().find_map(|s| if let ShapeKind::Chart(c) = &s.kind { Some(c) } else { None }).expect("C01: a chart");
    let g = &chart.groups[0];
    assert!(matches!(g.kind, ChartType::Bar { horizontal: false, .. }), "C01: columns: {:?}", g.kind);
    assert_eq!(g.series.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["東", "西"]);
    assert_eq!(g.series[0].categories, vec!["1月", "2月", "3月"]);
    assert!(format!("{:?}", chart.title).contains("売上"), "C01: the title");
}

/// C02 the same with a Markdown table and with ```tsv, and `bar`, `line`, `pie`.
#[test]
fn c02_table_tsv_and_kinds() {
    let p = deck("<!-- _chart: bar -->\n\n# 表から\n\n| 項目 | 値 |\n| --- | --- |\n| A | 1 |\n| B | 2 |\n\n---\n\n<!-- _chart: line -->\n\n# TSV\n\n```tsv\nx\ty\na\t1\nb\t2\n```\n\n---\n\n<!-- _chart: pie -->\n\n# 円\n\n```csv\nx,y\na,1\nb,2\n```\n");
    let kind = |i: usize| p.slides[i].shapes.iter().find_map(|s| if let ShapeKind::Chart(c) = &s.kind { Some(c.groups[0].kind.clone()) } else { None });
    assert!(matches!(kind(0), Some(ChartType::Bar { horizontal: true, .. })), "C02: bar: {:?}", kind(0));
    assert!(matches!(kind(1), Some(ChartType::Line)), "C02: line: {:?}", kind(1));
    assert!(matches!(kind(2), Some(ChartType::Pie { .. })), "C02: pie: {:?}", kind(2));
}

/// C03 a table: a column of numbers is right-aligned, a wider text gets a wider column, and 完了・進行中・リスク cells have fills of their own.
#[test]
fn c03_smart_table() {
    let p = deck("# 表\n\n| 名前 | 説明 | 数 | 状態 |\n| --- | --- | --- | --- |\n| A | とても長い説明の文がここに入ります | 1200 | 完了 |\n| B | 短い | 35 | 進行中 |\n| C | 中くらいの説明 | 7 | リスク |\n");
    let table = p.slides[0].shapes.iter().find_map(|s| if let ShapeKind::Table(t) = &s.kind { Some(t) } else { None }).expect("C03: a table");
    for row in &table.rows[1..] {
        assert!(row.cells[2].text.paragraphs.iter().all(|p| p.align == Some(TextAlign::Right)), "C03: numbers right-aligned");
    }
    assert!(table.columns[1] > table.columns[0], "C03: the longer column wider: {:?}", table.columns);
    let fills: Vec<&Fill> = table.rows[1..].iter().map(|r| &r.cells[3].fill).collect();
    assert!(fills.iter().all(|f| !matches!(f, Fill::None)), "C03: the states have fills: {fills:?}");
    assert!(fills[0] != fills[1] && fills[1] != fills[2] && fills[0] != fills[2], "C03: each state its own: {fills:?}");
}

/// C04 ```diff: the added lines and the removed ones in colours of their own; `- [x]`/`- [ ]` are boxes, ticked and not; a quote's
/// `— 出典` line right-aligned.
#[test]
fn c04_diff_checklist_and_quote() {
    let p = deck("# 差分\n\n```diff\n same\n-old\n+new\n```\n\n---\n\n# 確認\n\n- [x] 済んだ\n- [ ] まだ\n\n---\n\n# 引用\n\n> よい言葉\n> — 出典\n");
    let colour_of = |slide: &Slide, text: &str| -> Option<ibis_doc_model::Rgb> {
        slide.shapes.iter().filter_map(|s| s.text_body()).flat_map(|b| b.paragraphs.iter()).find(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>().contains(text)).and_then(|p| p.runs.iter().find_map(|r| r.style.color))
    };
    let (same, old, new) = (colour_of(&p.slides[0], "same"), colour_of(&p.slides[0], "old"), colour_of(&p.slides[0], "new"));
    assert!(old.is_some() && new.is_some() && old != new && old != same && new != same, "C04: diff colours: {same:?} {old:?} {new:?}");
    let check = slide_text(&p.slides[1]);
    assert!(!check.contains("[x]") && !check.contains("[ ]") && check.contains('☑') && check.contains('☐'), "C04: boxes: {check}");
    let quote = p.slides[2].shapes.iter().filter_map(|s| s.text_body()).flat_map(|b| b.paragraphs.iter()).find(|p| p.runs.iter().any(|r| r.text.contains("出典"))).expect("C04: the source");
    assert_eq!(quote.align, Some(TextAlign::Right), "C04: the source right-aligned");
}

fn slide_text(slide: &Slide) -> String {
    slide.shapes.iter().map(text_of).collect::<Vec<_>>().join("\n")
}

// S: saved ----------------------------------------------------------------------------------------------------------------

/// S01 every new kind saved to a .pptx opens again with the same shapes (charts as charts, equations as equations, pictures as
/// pictures), and the .md saved back keeps its lines.
#[test]
fn s01_saved_and_opened_again() {
    let md = format!(
        "<!-- _layout: matrix -->\n\n# M\n\n### Item 1\n\n1\n\n### Item 2\n\n2\n\n### Item 3\n\n3\n\n### Item 4\n\n4\n\n---\n\n<!-- _chart: column -->\n\n# C\n\n```csv\nx,y\na,1\n```\n\n---\n\n# F\n\n$$\nx^2\n$$\n\n---\n\n# S\n\n{SVG}"
    );
    let text = format!("---\nmarp: true\n---\n\n{md}");
    let opened = open_markdown_file(text.into_bytes(), Some(&dir())).expect("the deck opens");
    let p = opened.presentation.clone();
    let bytes = opened.source.save(&opened.presentation, SaveOptions::default()).expect("S01: saved");
    // (The new kinds are there before the save, so that the test does not pass where none is made: the run of 2026-12-16 on main passed for want of them.)
    assert!(p.slides[1].shapes.iter().any(|sh| matches!(sh.kind, ShapeKind::Chart(_))), "S01: the chart before the save");
    assert!(p.slides[2].shapes.iter().filter_map(|sh| sh.text_body()).flat_map(|b| b.paragraphs.iter().flat_map(|p| &p.runs)).any(|r| r.style.math.is_some()), "S01: the equation before the save");
    assert!(!pictures(&p.slides[3]).is_empty(), "S01: the SVG picture before the save");
    let again = ibis_formats::open(bytes).expect("S01: opens").presentation;
    assert_eq!(again.slides.len(), p.slides.len());
    let kinds = |q: &Presentation| q.slides.iter().map(|s| s.shapes.iter().map(|sh| std::mem::discriminant(&sh.kind)).collect::<Vec<_>>()).collect::<Vec<_>>();
    assert_eq!(kinds(&again), kinds(&p), "S01: the same kinds of shapes");
}

/// F02 (the implementer's, with F01) a slide with equations written anew as Markdown (its title changed) keeps them as `$$ … $$` and
/// `$…$` (in the TeX the equation writes, `mc^{2}`), which read back as equations.
#[test]
fn f02_equations_are_written_back() {
    let mut p = deck("# 数式\n\n$$\nE = mc^2\n$$\n\n面積は $\\pi r^2$ です。\n");
    let slide = p.slides[0].id;
    let title = shape_with(&p.slides[0], "数式").id;
    p.apply(ibis_doc_model::Command::SetText { slide, shape: title, text: "新しい題".into() }).unwrap();
    let saved = ibis_formats::marp::write::write(&p);
    assert!(saved.contains("# 新しい題") && saved.contains("$$\nE=mc^{2}\n$$"), "F02: the display equation: {saved}");
    assert!(saved.contains("$\\pi r^"), "F02: the equation in the line: {saved}");
    let back = open_markdown_file(saved.into_bytes(), Some(&dir())).unwrap().presentation;
    let runs: Vec<_> = back.slides[0].shapes.iter().filter_map(|s| s.text_body()).flat_map(|b| b.paragraphs.iter().flat_map(|p| &p.runs)).collect();
    assert!(runs.iter().any(|r| r.style.math.is_some() && !r.style.math_inline) && runs.iter().any(|r| r.style.math.is_some() && r.style.math_inline), "F02: equations again");
}
