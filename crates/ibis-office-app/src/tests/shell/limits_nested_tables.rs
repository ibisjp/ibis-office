// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #351 (downstream): a document with tables nested deep is opened in a window, drawn and written to a PDF in a time that grows with the depth, not for ever. The time of each step
//! is printed (`LIMITS-NESTED`), so the limit of the nest that is read (`MAX_TABLE_NESTING`) is chosen from what the drawing and the PDF take.
use super::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::limits_nested_tables_open_draw_and_write_a_pdf_in_time", nested_tables_in_time as fn())]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::limits_nested_tables_measure", measure as fn())]
}

fn nested_docx(depth: usize) -> Vec<u8> {
    let mut body = String::from("<w:p><w:r><w:t>core</w:t></w:r></w:p>");
    for _ in 0..depth {
        body = format!("<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"2000\"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w=\"2000\" w:type=\"dxa\"/></w:tcPr>{body}<w:p/></w:tc></w:tr></w:tbl>");
    }
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("a blank document");
    let mut package = ibis_formats::ibis_ooxml::Package::open(blank).expect("opens");
    let document = String::from_utf8(package.read("word/document.xml").expect("a body")).expect("text");
    let start = document.find("<w:body>").expect("a body") + "<w:body>".len();
    let end = document.rfind("<w:sectPr").expect("a section");
    package.set_bytes("word/document.xml", format!("{}{body}{}", &document[..start], &document[end..]).into_bytes());
    package.save(ibis_formats::ibis_ooxml::SaveOptions::default()).expect("saved")
}

/// Opens a document of `depth` nested tables, draws it, writes its PDF; the seconds each took.
fn steps(depth: usize) -> (f64, f64, f64) {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("nested-{depth}.docx"));
    crate::shell::scenario::write_input(&path, nested_docx(depth)).unwrap();
    let relative = format!("target/scenario-input/nested-{depth}.docx");
    let t0 = std::time::Instant::now();
    let mut s = Scenario::open(&relative);
    s.size(1200., 900.);
    let opened = t0.elapsed().as_secs_f64();
    let t1 = std::time::Instant::now();
    s.settle();
    s.render_frame();
    let drawn = t1.elapsed().as_secs_f64();
    let t2 = std::time::Instant::now();
    let out = dir.join(format!("nested-{depth}.pdf"));
    let job = s.with(|e, _| e.write_pdf(out.clone())).expect("a job");
    job().expect("the PDF is written");
    let written = t2.elapsed().as_secs_f64();
    assert!(std::fs::read(&out).unwrap().starts_with(b"%PDF"));
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&path);
    eprintln!("LIMITS-NESTED depth {depth}: open {opened:.2} s, draw {drawn:.2} s, pdf {written:.2} s");
    (opened, drawn, written)
}

fn measure() {
    for depth in [1usize, 10, 64, 200, 500] {
        steps(depth);
    }
}

/// Tables nested 1, 10, 30 and 64 deep, and 80 (read as 64; deeper is refused by the element limit): each is opened, drawn and written as a PDF, each step in under a minute.
fn nested_tables_in_time() {
    for depth in [1usize, 10, 30, 64, 80] {
        let (opened, drawn, written) = steps(depth);
        assert!(opened < 60. && drawn < 60. && written < 60., "depth {depth}: open {opened:.1} s, draw {drawn:.1} s, pdf {written:.1} s");
    }
}
