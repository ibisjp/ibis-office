// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #381: with columns (段組み) the text boundary marks (余白マーカー) were drawn at the first column's edges (the bottom pair at
//! the end of the first column of a vertical page). Word 365 on Windows (`tasks/doc/requests/2026-12-07-381-word-marks-result.md`) draws its
//! crop marks (裁ちトンボ) at the page margins' four corners, one set whatever the columns, the sections of a page or a first page header
//! that pushes the body down; its ruler shades the spaces between the columns. The expected corners are worked out here from the file's
//! `w:pgSz`, `w:pgMar` and gutter (twips), not by the layout's own functions. Test design: `tasks/doc/test-design/issue-381-column-margin-marker.md`.

use crate::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue381_t01_t11_the_marks_are_at_the_margins_whatever_the_columns", shapes as fn()),
        ("docx::issue381_t20_t25_the_marks_follow_the_page_setup", page_setups),
        ("docx::issue381_t30_t31_sections_on_a_page_and_from_the_next_page", sections),
        ("docx::issue381_t40_t46_the_marks_are_drawn_at_the_margins", drawn),
        ("docx::issue381_t43_the_header_lines_are_at_the_margins", header_lines),
        ("docx::issue381_t44_t45_the_rulers_shade_the_margins_and_the_columns_spaces", rulers),
        ("docx::issue381_t50_t51_t55_columns_and_typing_leave_the_marks", operations),
        ("docx::issue381_t53_t56_t57_margins_changed_saved_and_read_again", margins_changed),
        ("docx::issue381_t60_a_box_and_a_table_keep_to_their_column", in_columns),
    ]
}

/// A4 portrait (twips).
const A4: (i32, i32) = (11906, 16838);

/// What a test document is made of.
struct Doc {
    /// The body's paragraphs (each a line of text, repeated).
    paragraphs: usize,
    /// The section properties (`w:sectPr`'s children).
    sect: String,
    /// More body before the last section: whole paragraphs (with their own `w:sectPr`).
    before: String,
    /// The first page header (`titlePg`), 8 lines high.
    first_header: bool,
    /// 見開きページ (`w:mirrorMargins` in the settings).
    mirror: bool,
    /// とじしろを上に (`w:gutterAtTop` in the settings).
    gutter_at_top: bool,
}

const TEXT: &str = "これは段組みの余白の印を確かめるための架空の文です。これは段組みの余白の印を確かめるための架空の文です。これは段組みの余白の印を確かめるための架空の文です。";

fn paragraphs(n: usize) -> String {
    (0..n).map(|_| format!("<w:p><w:r><w:t>{TEXT}</w:t></w:r></w:p>")).collect()
}

/// `w:pgSz`, `w:pgMar` (top, bottom, left, right, gutter) and more of a section.
fn sect(size: (i32, i32), (t, b, l, r, g): (i32, i32, i32, i32, i32), more: &str) -> String {
    let orient = if size.0 > size.1 { r#" w:orient="landscape""# } else { "" };
    format!(r#"<w:pgSz w:w="{}" w:h="{}"{orient}/><w:pgMar w:top="{t}" w:right="{r}" w:bottom="{b}" w:left="{l}" w:header="567" w:footer="567" w:gutter="{g}"/>{more}"#, size.0, size.1)
}

fn cols(n: usize, space_pt: i32) -> String {
    format!(r#"<w:cols w:num="{n}" w:space="{}"/>"#, space_pt * 20)
}

/// Columns of their own widths and spaces (points).
fn cols_of(widths: &[i32], spaces: &[i32], separator: bool) -> String {
    let each: String = widths.iter().enumerate().map(|(i, w)| match spaces.get(i) { Some(s) => format!(r#"<w:col w:w="{}" w:space="{}"/>"#, w * 20, s * 20), None => format!(r#"<w:col w:w="{}"/>"#, w * 20) }).collect();
    format!(r#"<w:cols w:num="{}" w:equalWidth="0"{}>{each}</w:cols>"#, widths.len(), if separator { r#" w:sep="1""# } else { "" })
}

fn make(name: &str, d: &Doc) -> String {
    use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rH1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/><Relationship Id="rS1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#;
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape""#;
    let header: String = (0..8).map(|i| format!("<w:p><w:r><w:t>見出しの行 {i}</w:t></w:r></w:p>")).collect();
    let header = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr {ns}>{header}</w:hdr>"#);
    let settings = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings {ns}>{}</w:settings>"#, format!("{}{}", if d.mirror { "<w:mirrorMargins/>" } else { "" }, if d.gutter_at_top { "<w:gutterAtTop/>" } else { "" }));
    let title = if d.first_header { r#"<w:headerReference w:type="first" r:id="rH1"/>"# } else { "" };
    let title_pg = if d.first_header { "<w:titlePg/>" } else { "" };
    let document = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {ns}><w:body>{}{}<w:sectPr>{title}{}{title_pg}</w:sectPr></w:body></w:document>"#, d.before, paragraphs(d.paragraphs), d.sect);
    let mut z = Writer::new();
    z.add("[Content_Types].xml", EntryMeta::new(), ct.as_bytes()).unwrap();
    z.add("_rels/.rels", EntryMeta::new(), rels.as_bytes()).unwrap();
    z.add("word/_rels/document.xml.rels", EntryMeta::new(), doc_rels.as_bytes()).unwrap();
    z.add("word/document.xml", EntryMeta::new(), document.as_bytes()).unwrap();
    z.add("word/header1.xml", EntryMeta::new(), header.as_bytes()).unwrap();
    z.add("word/settings.xml", EntryMeta::new(), settings.as_bytes()).unwrap();
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    crate::shell::scenario::write_input(dir.join(format!("issue381-{name}.docx")), z.finish().unwrap()).unwrap();
    format!("target/scenario-input/issue381-{name}.docx")
}

fn doc(paragraphs: usize, sect: String) -> Doc {
    Doc { paragraphs, sect, before: String::new(), first_header: false, mirror: false, gutter_at_top: false }
}

/// The corners expected on a page (points: left, top, right, bottom) from the file's twips: the paper `size`, the margins and the gutter
/// (`at_top`: `w:gutterAtTop`). A down page (`tbRl`) has its gutter on the paper's right, or the top with `at_top` (Word, 2026-11-25).
fn expected(size: (i32, i32), (t, b, l, r, g): (i32, i32, i32, i32, i32), at_top: bool, vertical: bool) -> [f32; 4] {
    let (w, h) = (size.0 as f32 / 20.0, size.1 as f32 / 20.0);
    let p = |v: i32| v as f32 / 20.0;
    let (gl, gt, gr) = match (vertical, at_top) {
        (_, true) => (0, g, 0),
        (false, false) => (g, 0, 0),
        (true, false) => (0, 0, g),
    };
    [p(l + gl), p(t + gt), w - p(r + gr), h - p(b)]
}

/// Each page's text area (the marks' corners).
fn areas(s: &mut Scenario) -> Vec<[f32; 4]> {
    s.with(|e, _| crate::flow_layout::pages(e.flow().expect("a document"), &e.resources).pages.iter().map(|p| p.text_area).collect())
}

fn near(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 0.5)
}

/// Opens `name` and checks each page's corners against `want(page index)`; the misses go to `failures`. Returns the number of pages.
fn check(name: &str, d: &Doc, want: &dyn Fn(usize) -> [f32; 4], failures: &mut Vec<String>) -> usize {
    let mut s = Scenario::open(&make(name, d));
    let got = areas(&mut s);
    for (i, a) in got.iter().enumerate() {
        let w = want(i);
        if !near(*a, w) {
            failures.push(format!("{name} page {}: marks at {a:?}, the margins are {w:?}", i + 1));
        }
    }
    got.len()
}

fn mm(v: f32) -> i32 {
    (v / 25.4 * 1440.0).round() as i32
}

/// Margins (twips) of the issue's look: top 20, bottom 50, left 30, right 70 mm, so that a column's edge is never a margin.
fn uneven() -> (i32, i32, i32, i32, i32) {
    (mm(20.0), mm(50.0), mm(30.0), mm(70.0), 0)
}

/// T01–T11: the shapes of the columns, across and down.
fn shapes() {
    let m = uneven();
    let mut failures = Vec::new();
    let cases: Vec<(&str, usize, String, Option<&str>, bool)> = vec![
        ("t01", 40, cols(2, 21), Some("tbRl"), true),
        ("t02", 40, cols(2, 21), None, true),
        ("t03", 10, cols(3, 0), None, false),
        ("t04", 20, cols(3, 72), Some("tbRl"), false),
        ("t05", 20, cols_of(&[90, 200], &[22], false), None, false),
        ("t06", 20, cols_of(&[200, 90], &[22], false), Some("tbRl"), false),
        ("t07", 30, cols_of(&[40, 80, 60, 70], &[10, 20, 30], true), None, false),
        ("t08-across", 2, cols(2, 21), None, false),
        ("t08-down", 2, cols(2, 21), Some("tbRl"), false),
        ("t09-across", 4, cols(1, 0), None, false),
        ("t09-down", 4, cols(1, 0), Some("tbRl"), false),
        ("t10", 30, cols(2, 21), Some("btLr"), false),
        ("t11", 20, cols(2, 21), None, false),
    ];
    for (name, n, c, dir, two_pages) in cases {
        let more = format!("{c}{}{}", dir.map_or(String::new(), |d| format!(r#"<w:textDirection w:val="{d}"/>"#)), if name == "t11" { "<w:bidi/>" } else { "" });
        let pages = check(name, &doc(n, sect(A4, m, &more)), &|_| expected(A4, m, false, dir.is_some()), &mut failures);
        if two_pages && pages < 2 {
            failures.push(format!("{name}: {pages} page, the text should go on to page 2"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// T20–T25: landscape, gutters, mirrored pages, a first page header that pushes the body down (D5: Word keeps the marks at the
/// margin), four margins all different; two columns, across and down.
fn page_setups() {
    let mut failures = Vec::new();
    let landscape = (A4.1, A4.0);
    for (dir, tag) in [(None, "across"), (Some("tbRl"), "down")] {
        let vertical = dir.is_some();
        let td = dir.map_or(String::new(), |d| format!(r#"<w:textDirection w:val="{d}"/>"#));
        let two = format!("{}{td}", cols(2, 21));
        let m = uneven();
        check(&format!("t20-{tag}"), &doc(30, sect(landscape, m, &two)), &|_| expected(landscape, m, false, vertical), &mut failures);
        let g = (m.0, m.1, m.2, m.3, 720);
        check(&format!("t21-{tag}"), &doc(30, sect(A4, g, &two)), &|_| expected(A4, g, false, vertical), &mut failures);
        let mut d = doc(30, sect(A4, g, &two));
        d.gutter_at_top = true;
        check(&format!("t22-{tag}"), &d, &|_| expected(A4, g, true, vertical), &mut failures);
        if !vertical {
            // 見開きページ: inside 72, outside 36 pt; page 2 has its inside on the right.
            let mirrored = (mm(20.0), mm(20.0), 1440, 720, 0);
            let mut d = doc(60, sect(A4, mirrored, &two));
            d.mirror = true;
            let pages = check(&format!("t23-{tag}"), &d, &|i| if i % 2 == 0 { expected(A4, mirrored, false, false) } else { expected(A4, (mirrored.0, mirrored.1, 720, 1440, 0), false, false) }, &mut failures);
            if pages < 2 {
                failures.push(format!("t23: {pages} page"));
            }
        }
        let small_top = (mm(15.0), mm(20.0), mm(20.0), mm(20.0), 0);
        let mut d = doc(40, sect(A4, small_top, &two));
        d.first_header = true;
        check(&format!("t24-{tag}"), &d, &|_| expected(A4, small_top, false, vertical), &mut failures);
        check(&format!("t25-{tag}"), &doc(30, sect(A4, m, &two)), &|_| expected(A4, m, false, vertical), &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// T30: one column, then two from 現在の位置から, then one again, on one page (D2: Word draws one set at the page's margins). T31: two
/// columns, then three on the next page with other margins: each page its section's margins.
fn sections() {
    let mut failures = Vec::new();
    let m = uneven();
    let one = sect(A4, m, &cols(1, 0));
    let two = sect(A4, m, &format!(r#"<w:type w:val="continuous"/>{}"#, cols(2, 21)));
    let mut d = doc(2, sect(A4, m, &format!(r#"<w:type w:val="continuous"/>{}"#, cols(1, 0))));
    d.before = format!("{}<w:p><w:pPr><w:sectPr>{one}</w:sectPr></w:pPr></w:p>{}<w:p><w:pPr><w:sectPr>{two}</w:sectPr></w:pPr></w:p>", paragraphs(2), paragraphs(4));
    let pages = check("t30", &d, &|_| expected(A4, m, false, false), &mut failures);
    if pages != 1 {
        failures.push(format!("t30: {pages} pages, all should be on one"));
    }
    let other = (mm(25.0), mm(25.0), mm(15.0), mm(40.0), 0);
    let mut d = doc(30, sect(A4, other, &format!(r#"<w:type w:val="nextPage"/>{}"#, cols(3, 12))));
    d.before = format!("{}<w:p><w:pPr><w:sectPr>{}</w:sectPr></w:pPr></w:p>", paragraphs(4), sect(A4, m, &cols(2, 21)));
    let mut s = Scenario::open(&make("t31", &d));
    let got = s.with(|e, _| crate::flow_layout::pages(e.flow().expect("a document"), &e.resources).pages.iter().map(|p| (p.section, p.text_area)).collect::<Vec<_>>());
    for (i, (section, a)) in got.iter().enumerate() {
        let w = if *section == 0 { expected(A4, m, false, false) } else { expected(A4, other, false, false) };
        if !near(*a, w) {
            failures.push(format!("t31 page {} (section {section}): marks at {a:?}, the margins are {w:?}", i + 1));
        }
    }
    if !got.iter().any(|(s, _)| *s == 1) {
        failures.push("t31: the second section has no page".into());
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The window's width the drawn scenarios use (points).
const WIDTH: f32 = 1200.0;

/// Whether the mark of a corner is drawn: within 1 pixel of each arm's middle, a pixel of the marks' grey (light #A6A6A6, dark #8C8C8C;
/// blended with the page where the line falls between pixels: grey, neither the page's white nor the text's black).
fn mark_drawn(s: &mut Scenario, page: usize, (x, y): (f32, f32), (dx, dy): (f32, f32), dark: bool) -> Result<(), String> {
    let (origin, k) = s.with(|e, _| e.page_origin(page)).expect("the page shown");
    let (width, pixels) = s.picture();
    let scale = width as f32 / WIDTH;
    let height = pixels.len() / 4 / width as usize;
    let grey = |px: i64, py: i64| -> bool {
        if px < 0 || py < 0 || px >= width as i64 || py >= height as i64 {
            return false;
        }
        let i = (py as usize * width as usize + px as usize) * 4;
        let (r, g, b) = (pixels[i] as i32, pixels[i + 1] as i32, pixels[i + 2] as i32);
        let (lo, hi) = if dark { (0x50, 0xA0) } else { (0x90, 0xE8) };
        (r - g).abs() < 8 && (g - b).abs() < 8 && (lo..=hi).contains(&r)
    };
    let at = |x: f32, y: f32| (((f32::from(origin.x) + x * k) * scale).round() as i64, ((f32::from(origin.y) + y * k) * scale).round() as i64);
    for (ax, ay, across) in [(x + dx * 4.5, y, true), (x, y + dy * 4.5, false)] {
        let (cx, cy) = at(ax, ay);
        let found = (-2..=2).any(|d| if across { grey(cx, cy + d) } else { grey(cx + d, cy) });
        if !found {
            return Err(format!("page {}: no mark's arm at ({ax:.1}, {ay:.1}) pt = pixel ({cx}, {cy})", page + 1));
        }
    }
    Ok(())
}

/// The four marks of a page at `area`'s corners (the arms away from the text).
fn marks_at(s: &mut Scenario, page: usize, area: [f32; 4], dark: bool, failures: &mut Vec<String>, label: &str) {
    let [l, t, r, b] = area;
    for (corner, d) in [((l, t), (-1.0, -1.0)), ((r, t), (1.0, -1.0)), ((l, b), (-1.0, 1.0)), ((r, b), (1.0, 1.0))] {
        s.update(|e, _, cx| e.scroll_into_view(page, corner.1 - 20.0, 40.0, cx));
        s.settle();
        if let Err(e) = mark_drawn(s, page, corner, d, dark) {
            failures.push(format!("{label}: {e}"));
        }
    }
}

/// T40 (the issue's look and two columns across), T41 (zooms, the view of many pages, pages side to side), T42 (page 2), T46 (dark).
fn drawn() {
    let mut failures = Vec::new();
    let m = uneven();
    for (name, dir) in [("t40-down", Some("tbRl")), ("t40-across", None)] {
        let more = format!("{}{}", cols(2, 21), dir.map_or(String::new(), |d| format!(r#"<w:textDirection w:val="{d}"/>"#)));
        let mut s = Scenario::open(&make(name, &doc(40, sect(A4, m, &more))));
        s.size(WIDTH, 900.0);
        s.settle();
        let want = expected(A4, m, false, dir.is_some());
        marks_at(&mut s, 0, want, false, &mut failures, &format!("{name} 141%"));
        s.screenshot(&format!("issue381-{name}"));
        marks_at(&mut s, 1, want, false, &mut failures, &format!("{name} page 2"));
        for zoom in [0.5, 1.0, 2.0] {
            s.update(|e, window, cx| e.set_zoom(Some(zoom), window, cx));
            s.settle();
            marks_at(&mut s, 0, want, false, &mut failures, &format!("{name} {}%", zoom * 100.0));
        }
        for view in ["docx.view.page-width", "docx.view.multiple-pages", "docx.view.one-page"] {
            s.menu(view);
            s.settle();
            marks_at(&mut s, 0, want, false, &mut failures, &format!("{name} {view}"));
        }
        s.update(|e, window, cx| e.set_zoom(Some(1.0), window, cx));
        s.menu("docx.view.dark-page");
        s.settle();
        marks_at(&mut s, 0, want, true, &mut failures, &format!("{name} dark"));
        s.screenshot(&format!("issue381-{name}-dark"));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// T43: in the header and footer mode the blue lines run the paper's width at the margins' top and bottom (not at a column's end).
fn header_lines() {
    let mut failures = Vec::new();
    let m = uneven();
    for (name, dir) in [("t43-down", Some("tbRl")), ("t43-across", None)] {
        let more = format!("{}{}", cols(2, 21), dir.map_or(String::new(), |d| format!(r#"<w:textDirection w:val="{d}"/>"#)));
        let mut s = Scenario::open(&make(name, &doc(40, sect(A4, m, &more))));
        s.size(WIDTH, 900.0);
        s.update(|e, window, cx| e.set_zoom(Some(0.5), window, cx));
        s.menu("docx.header-footer");
        s.settle();
        let [_, t, _, b] = expected(A4, m, false, dir.is_some());
        let paper_w = A4.0 as f32 / 20.0;
        let (origin, k) = s.with(|e, _| e.page_origin(0)).expect("the page shown");
        let (width, pixels) = s.picture();
        let scale = width as f32 / WIDTH;
        let height = pixels.len() / 4 / width as usize;
        for (y, edge) in [(t, "top"), (b, "bottom")] {
            for x in [paper_w * 0.1, paper_w * 0.5, paper_w * 0.9] {
                let (px, py) = (((f32::from(origin.x) + x * k) * scale).round() as i64, ((f32::from(origin.y) + y * k) * scale).round() as i64);
                let blue = (-2..=2).any(|d: i64| {
                    let yy = py + d;
                    if yy < 0 || yy as usize >= height {
                        return false;
                    }
                    let i = (yy as usize * width as usize + px as usize) * 4;
                    pixels[i + 2] as i32 > pixels[i] as i32 + 40
                });
                if !blue {
                    failures.push(format!("{name}: no blue line at the {edge} margin ({x:.0}, {y:.1}) pt"));
                }
            }
        }
        s.screenshot(&format!("issue381-{name}"));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// T44: the horizontal ruler's white is between the marks' left and right, and the spaces between the columns are shaded (D3: Word
/// shades them). T45: the vertical ruler's white is between the marks' top and bottom, the page's own.
fn rulers() {
    let mut failures = Vec::new();
    let m = uneven();
    for (name, dir, n) in [("t44-across", None, 2usize), ("t44-three", None, 3), ("t45-down", Some("tbRl"), 2)] {
        let more = format!("{}{}", cols(n, 21), dir.map_or(String::new(), |d| format!(r#"<w:textDirection w:val="{d}"/>"#)));
        let mut s = Scenario::open(&make(name, &doc(40, sect(A4, m, &more))));
        let want = expected(A4, m, false, dir.is_some());
        let ((l, r), gaps) = s.with(|e, _| e.ruler_margins());
        let emu = |pt: f32| pt * 12_700.0;
        if (l - emu(want[0])).abs() > emu(0.5) || (r - emu(want[2])).abs() > emu(0.5) {
            failures.push(format!("{name}: the ruler's white is {:.1}..{:.1} pt, the marks' {:.1}..{:.1}", l / 12_700.0, r / 12_700.0, want[0], want[2]));
        }
        // The spaces: equal columns of the text's width with 21 pt between (across only).
        let want_gaps: Vec<(f32, f32)> = if dir.is_none() {
            let w = (want[2] - want[0] - 21.0 * (n - 1) as f32) / n as f32;
            (1..n).map(|i| (want[0] + i as f32 * w + (i - 1) as f32 * 21.0, want[0] + i as f32 * (w + 21.0))).collect()
        } else {
            Vec::new()
        };
        let got_gaps: Vec<(f32, f32)> = gaps.iter().map(|(a, b)| (a / 12_700.0, b / 12_700.0)).collect();
        if got_gaps.len() != want_gaps.len() || got_gaps.iter().zip(&want_gaps).any(|(g, w)| (g.0 - w.0).abs() > 0.5 || (g.1 - w.1).abs() > 0.5) {
            failures.push(format!("{name}: the ruler's shaded spaces are {got_gaps:?}, the columns' {want_gaps:?}"));
        }
        let vertical = s.with(|e, _| e.vertical_ruler_margins());
        let paper_h = A4.1 as f32 / 20.0;
        for (i, (t, b)) in vertical.iter().enumerate() {
            if (t - emu(want[1])).abs() > emu(0.5) || (b - emu(paper_h - want[3])).abs() > emu(0.5) {
                failures.push(format!("{name} page {}: the vertical ruler's margins are {:.1} and {:.1} pt, the marks' {:.1} and {:.1}", i + 1, t / 12_700.0, b / 12_700.0, want[1], paper_h - want[3]));
            }
        }
        s.screenshot(&format!("issue381-{name}"));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// T50: 段組み > 2 段 on a page of one column, undone and done again: the marks stay. T51: three columns with a line between (ページ設定's
/// columns and 段組み > 境界線): they stay. T55: typing into the first column until the text goes on to the second, and deleting it: they stay.
fn operations() {
    let m = uneven();
    let mut s = Scenario::open(&make("t50", &doc(6, sect(A4, m, &cols(1, 0)))));
    s.size(WIDTH, 900.0);
    let want = expected(A4, m, false, false);
    let first = |s: &mut Scenario| areas(s)[0];
    assert!(near(first(&mut s), want), "T50 one column: {:?}", first(&mut s));
    s.menu("docx.columns.2");
    s.settle();
    assert_eq!(s.with(|e, _| e.flow().expect("a document").page.columns.count), 2, "T50: two columns");
    assert!(near(first(&mut s), want), "T50 two columns: {:?}, the margins {want:?}", first(&mut s));
    s.key("cmd-z");
    s.settle();
    assert_eq!(s.with(|e, _| e.flow().expect("a document").page.columns.count), 1, "T50: undone");
    assert!(near(first(&mut s), want), "T50 undone: {:?}", first(&mut s));
    s.key("cmd-shift-z");
    s.settle();
    assert_eq!(s.with(|e, _| e.flow().expect("a document").page.columns.count), 2, "T50: done again");
    assert!(near(first(&mut s), want), "T50 done again: {:?}", first(&mut s));
    s.menu("docx.columns.3");
    s.menu("docx.columns.separator");
    s.settle();
    let page = s.with(|e, _| e.flow().expect("a document").page);
    assert!(page.columns.count == 3 && page.columns.separator, "T51: three columns with a line: {:?}", page.columns);
    assert!(near(first(&mut s), want), "T51: {:?}", first(&mut s));
    // T55: two columns; text typed at the end runs on into the second column, then goes again.
    s.menu("docx.columns.2");
    s.settle();
    s.key("cmd-end");
    let more = "段組みの二段目まで流れるように字を打ちます。".repeat(30);
    s.type_text(&more);
    s.settle();
    assert!(near(first(&mut s), want), "T55 typed: {:?}", first(&mut s));
    for _ in 0..more.chars().count() {
        s.key("backspace");
    }
    s.settle();
    assert!(near(first(&mut s), want), "T55 deleted: {:?}", first(&mut s));
}

/// T53: ページ設定 > 余白 changed on a page of two columns: the marks move to the new margins. T56: the saved `w:pgMar` is the page
/// setup's, columns or not. T57: saved and read again, the marks are where they were (T01, T02, T05).
fn margins_changed() {
    let m = uneven();
    let mut s = Scenario::open(&make("t53", &doc(30, sect(A4, m, &cols(2, 21)))));
    s.size(1200.0, 1000.0);
    s.menu("docx.page.setup");
    for (i, v) in [(0, "25"), (1, "30"), (2, "35"), (3, "15")] {
        s.update(|e, window, cx| {
            let f = e.doc_state().unwrap().helper.page_setup.as_ref().expect("the panel").fields[i].clone();
            f.update(cx, |i, cx| i.focus(window, cx));
        });
        s.key("cmd-a");
        s.type_text(v);
    }
    let b = s.with(|e, _| *e.doc_state().unwrap().helper.page_setup.as_ref().expect("the panel").ui.borrow().get("apply").expect("OK"));
    s.click((f32::from(b.origin.x + b.size.width / 2.0), f32::from(b.origin.y + b.size.height / 2.0)));
    s.settle();
    let tw = |v: f32| mm(v);
    let new = (tw(25.0), tw(30.0), tw(35.0), tw(15.0), 0);
    let want = expected(A4, new, false, false);
    assert!(near(areas(&mut s)[0], want), "T53: the marks at {:?}, the new margins {want:?}", areas(&mut s)[0]);
    assert_eq!(s.with(|e, _| e.flow().expect("a document").page.columns.count), 2, "T53: still two columns");
    s.key("cmd-z");
    s.settle();
    assert!(near(areas(&mut s)[0], expected(A4, m, false, false)), "T53 undone: {:?}", areas(&mut s)[0]);
    drop(s);
    // T56, T57.
    for (name, more, vertical) in [("t57-t01", format!(r#"{}<w:textDirection w:val="tbRl"/>"#, cols(2, 21)), true), ("t57-t02", cols(2, 21), false), ("t57-t05", cols_of(&[90, 200], &[22], false), false)] {
        let mut s = Scenario::open(&make(name, &doc(30, sect(A4, m, &more))));
        let before = areas(&mut s);
        let saved = s.save_as(&format!("{name}-saved.docx"));
        let xml = {
            let z = ibis_formats::ibis_ooxml::zip::Archive::open_file(&saved).expect("a zip");
            let entry = z.entries().iter().find(|e| e.name == "word/document.xml").expect("the document").clone();
            String::from_utf8(z.read(&entry).expect("the document")).expect("utf-8")
        };
        let mar = xml.split("<w:pgMar").nth(1).and_then(|r| r.split("/>").next()).unwrap_or_default().to_string();
        for (attr, v) in [("w:top", m.0), ("w:bottom", m.1), ("w:left", m.2), ("w:right", m.3)] {
            assert!(mar.contains(&format!(r#"{attr}="{v}""#)), "T56 {name}: the saved w:pgMar {mar} has {attr}=\"{v}\"");
        }
        drop(s);
        let mut again = Scenario::open(&saved.to_string_lossy());
        let after = areas(&mut again);
        let want = expected(A4, m, false, vertical);
        assert!(before.len() == after.len() && before.iter().zip(&after).all(|(a, b)| near(*a, *b) && near(*b, want)), "T57 {name}: before {before:?}, after {after:?}, the margins {want:?}");
    }
}

/// A paragraph with a floating text box that does not wrap and fits its text (`wrap="none"`, `spAutoFit`, as #309's), `left` points from
/// its column's left, of `text` at 18 pt.
fn box_paragraph(id: u32, left: f32, text: &str) -> String {
    let x = (left * 12_700.0) as i64;
    format!(
        r#"<w:p><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="{id}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>{x}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="914400" cy="457200"/><wp:wrapNone/><wp:docPr id="{id}" name="b{id}"/><a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="457200"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></wps:spPr><wps:txbx><w:txbxContent><w:p><w:r><w:rPr><w:sz w:val="36"/></w:rPr><w:t>{text}</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr wrap="none" lIns="91440" tIns="45720" rIns="91440" bIns="45720"><a:spAutoFit/></wps:bodyPr></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>"#
    )
}

/// T60 (what else read the text area, #381): with two columns across, a text box that fits its text is no wider than the column it is in, and
/// a table's last column is dragged up to its own column's right edge at most (the first column's as before, the second's).
fn in_columns() {
    let m = (mm(20.0), mm(20.0), mm(20.0), mm(20.0), 0);
    let two = cols(2, 18);
    let long = "段の右端で折り返す長さの字".repeat(3);
    let table = r#"<w:tbl><w:tblPr><w:tblW w:w="0" w:type="auto"/><w:tblBorders><w:top w:val="single" w:sz="4"/><w:left w:val="single" w:sz="4"/><w:bottom w:val="single" w:sz="4"/><w:right w:val="single" w:sz="4"/><w:insideH w:val="single" w:sz="4"/><w:insideV w:val="single" w:sz="4"/></w:tblBorders></w:tblPr><w:tblGrid><w:gridColumn w:w="1500"/><w:gridColumn w:w="1500"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>表</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="1500" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>表</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;
    let break_column = r#"<w:p><w:r><w:br w:type="column"/></w:r></w:p>"#;
    let mut d = doc(1, sect(A4, m, &two));
    // A4 210 mm, margins 20 mm: the text 170 mm = 481.9 pt wide, the columns (481.9 - 18) / 2 = 231.9 pt each: the first from 56.7 to 288.6, the second from 306.6 to 538.6.
    d.before = format!("{}{table}<w:p/>{break_column}{}{table}<w:p/>", box_paragraph(1, 40.0, &long), box_paragraph(2, 40.0, &long));
    let mut s = Scenario::open(&make("t60", &d));
    let (first_right, second_left, second_right) = (56.7 + 231.95, 56.7 + 231.95 + 18.0, 538.6);
    let (boxes, cells) = s.with(|e, _| {
        let p = crate::flow_layout::pages(e.flow().expect("a document"), &e.resources);
        let page = &p.pages[0];
        let boxes: Vec<(f32, f32)> = page.items.iter().filter_map(|it| if let crate::flow_layout::Item::Shape { x, w, .. } = it { Some((*x, *w)) } else { None }).collect();
        let cells: Vec<(u32, f32, f32, f32)> = page.items.iter().filter_map(|it| if let crate::flow_layout::Item::Cell { table, x, y, w, h, .. } = it { Some((*table, *x + *w, *y + *h / 2.0, *x)) } else { None }).collect();
        (boxes, cells)
    });
    assert_eq!(boxes.len(), 2, "two boxes: {boxes:?}");
    // Its text breaks at the column's width, wherever the box begins: 40 pt in, it goes 40 pt over the column's right edge (Windows Word's PDFs of 2026-12-16: boxes 0, 40 and 100 pt
    // in from the edge of columns of 225 pt are 225 pt wide and the outline; it was held within the column's right edge before).
    for (k, (x, w)) in boxes.iter().enumerate() {
        let left = if k == 0 { 56.7 } else { second_left };
        assert!((x - left - 40.0).abs() < 0.5 && *w <= 231.95 + 0.5 && *w > 200.0, "the box at {x:.1} is {w:.1} wide: no wider than its column, 231.95");
    }
    let mut tables: Vec<u32> = cells.iter().map(|c| c.0).collect();
    tables.dedup();
    assert_eq!(tables.len(), 2, "two tables: {cells:?}");
    for t in tables {
        let (_, right, mid, _) = *cells.iter().filter(|c| c.0 == t).max_by(|a, b| a.1.total_cmp(&b.1)).expect("its cells");
        let left = cells.iter().filter(|c| c.0 == t).map(|c| c.3).fold(f32::MAX, f32::min);
        let hit = s.with(|e, _| e.table_border_at(0, right, mid, 3.0)).expect("the table's right border");
        let want = if left < second_left { first_right } else { second_right };
        assert!((hit.max - want).abs() < 0.5, "the table at {left:.1}: its last column goes to {:.1} at most, its column's right edge is {want:.1}", hit.max);
    }
}
