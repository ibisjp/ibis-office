// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #351: a file whose structure is nested without end (a hostile or damaged one) is read in the stack a thread has by default (2 MiB here, the size Rust gives a thread),
//! and ends with a result or with a reason; it does not overflow the stack (the whole program is gone then, not the file alone). One test for each kind of nesting a reader follows; a
//! stack overflow aborts the test process, so a reader that follows a nest without a limit shows as the process that ends.
use std::sync::mpsc;
use std::time::Duration;

const DEPTH: usize = 20_000;

fn within(data: Vec<u8>, what: &'static str) {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let _ = send.send(ibis_formats::read(&data).is_ok());
        })
        .unwrap();
    if receive.recv_timeout(Duration::from_secs(60)).is_err() {
        panic!("{what}: not read in 60 s");
    }
}

fn mutate(kind: ibis_formats::Kind, part: &str, change: impl FnOnce(String) -> String) -> Vec<u8> {
    let blank = ibis_formats::blank_file(kind).expect("a blank file");
    let mut package = ibis_formats::ibis_ooxml::Package::open(blank).expect("opens");
    let text = String::from_utf8(package.read(part).expect("the part")).expect("text");
    package.set_bytes(part, change(text).into_bytes());
    package.save(ibis_formats::ibis_ooxml::SaveOptions::default()).expect("saved")
}

fn docx_body(inner: impl FnOnce() -> String) -> Vec<u8> {
    mutate(ibis_formats::Kind::Document, "word/document.xml", |d| {
        let start = d.find("<w:body>").unwrap() + "<w:body>".len();
        let end = d.rfind("<w:sectPr").unwrap();
        format!("{}{}{}", &d[..start], inner(), &d[end..])
    })
}

fn nest(open: &str, close: &str, core: &str) -> String {
    format!("{}{core}{}", open.repeat(DEPTH), close.repeat(DEPTH))
}

#[test]
fn markdown_quotes_nested() {
    within(format!("{}text\n", "> ".repeat(DEPTH)).into_bytes(), "markdown quotes");
}
#[test]
fn markdown_lists_nested() {
    let mut s = String::new();
    for i in 0..DEPTH / 10 {
        s.push_str(&" ".repeat(i * 2));
        s.push_str("- item\n");
    }
    within(s.into_bytes(), "markdown lists");
}
/// A Marp deck (GitHub #404) reads its inline marks with a reader of its own (`marp::parse::inlines`).
#[test]
fn marp_emphasis_and_links_nested() {
    let deck = |body: String| format!("---
marp: true
---

# t

{body}
").into_bytes();
    assert!(ibis_formats::marp::is_marp(&deck(String::new())), "the test's text is a deck");
    within(deck(format!("{}x{}", "**a ".repeat(DEPTH / 10), " a**".repeat(DEPTH / 10))), "marp emphasis");
    within(deck(format!("{}x{}", "[".repeat(DEPTH / 10), "](u)".repeat(DEPTH / 10))), "marp links");
}

#[test]
fn markdown_emphasis_nested() {
    within(format!("# t\n\n{}x{}\n", "*a _b ".repeat(DEPTH / 10), "_ *".repeat(DEPTH / 10)).into_bytes(), "markdown emphasis");
}
#[test]
fn docx_sdt_nested() {
    within(docx_body(|| nest("<w:sdt><w:sdtContent>", "</w:sdtContent></w:sdt>", "<w:p><w:r><w:t>x</w:t></w:r></w:p>")), "docx sdt");
}
#[test]
fn docx_ins_nested() {
    within(docx_body(|| format!("<w:p>{}</w:p>", nest("<w:ins w:id=\"1\" w:author=\"a\">", "</w:ins>", "<w:r><w:t>x</w:t></w:r>"))), "docx ins");
}
#[test]
fn docx_hyperlink_nested() {
    within(docx_body(|| format!("<w:p>{}</w:p>", nest("<w:hyperlink>", "</w:hyperlink>", "<w:r><w:t>x</w:t></w:r>"))), "docx hyperlink");
}
#[test]
fn docx_text_boxes_nested() {
    within(docx_body(|| format!("<w:p><w:r><w:pict>{}</w:pict></w:r></w:p>", nest("<v:shape><v:textbox><w:txbxContent><w:p><w:r><w:pict>", "</w:pict></w:r></w:p></w:txbxContent></v:textbox></v:shape>", ""))), "docx textboxes");
}
#[test]
fn pptx_groups_nested() {
    let data = mutate(ibis_formats::Kind::Presentation, "ppt/slides/slide1.xml", |d| {
        let at = d.rfind("</p:spTree>").unwrap();
        let group = |n: usize| nest("<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"2\" name=\"g\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>", "</p:grpSp>", "").replace("DEPTH", &n.to_string());
        format!("{}{}{}", &d[..at], group(DEPTH), &d[at..])
    });
    within(data, "pptx groups");
}

/// A part nested up to the limit (`MAX_ELEMENT_NESTING`) is read, in the stack of a thread, as the nest it is: no overflow (the deepest case each reader follows).
fn at_the_limit(open: &str, close: &str, per_level: usize, body: impl Fn(String) -> String) -> Vec<u8> {
    let levels = (ibis_ooxml::nesting::MAX_ELEMENT_NESTING - 12) / per_level;
    docx_body(|| body(format!("{}{}{}", open.repeat(levels), "<w:r><w:t>x</w:t></w:r>", close.repeat(levels))))
}
#[test]
fn sdt_nesting_at_the_limit_is_read_in_the_stack_a_thread_has() {
    within(at_the_limit("<w:sdt><w:sdtContent>", "</w:sdtContent></w:sdt>", 2, |n| format!("<w:p>{n}</w:p>")), "sdt");
}
#[test]
fn ins_nesting_at_the_limit_is_read_in_the_stack_a_thread_has() {
    within(at_the_limit("<w:ins w:id=\"1\" w:author=\"a\">", "</w:ins>", 1, |n| format!("<w:p>{n}</w:p>")), "ins");
}
#[test]
fn block_sdt_nesting_at_the_limit_is_read_in_the_stack_a_thread_has() {
    let levels = (ibis_ooxml::nesting::MAX_ELEMENT_NESTING - 12) / 2;
    within(docx_body(|| nest_n("<w:sdt><w:sdtContent>", "</w:sdtContent></w:sdt>", levels, "<w:p><w:r><w:t>x</w:t></w:r></w:p>")), "block sdt");
}
fn nest_n(open: &str, close: &str, n: usize, core: &str) -> String {
    format!("{}{core}{}", open.repeat(n), close.repeat(n))
}

#[test]
fn the_scan_counts_elements_not_text() {
    let check = |s: &str, limit| ibis_ooxml::nesting::element_nesting_exceeds(s.as_bytes(), limit);
    assert!(check("<a><b><c/></b></a>", 1) && !check("<a><b><c/></b></a>", 2) && check("<a><b><c></c></b></a>", 2));
    assert!(!check("<a x=\"<b><b><b>\"><!-- <b><b><b> --><![CDATA[<b><b>]]><?p <b><b> ?></a>", 1));
}

fn in_a_thread(what: &'static str, work: impl FnOnce() + Send + 'static) {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            work();
            let _ = send.send(());
        })
        .unwrap();
    if receive.recv_timeout(Duration::from_secs(60)).is_err() {
        panic!("{what}: not done in 60 s");
    }
}

#[test]
fn svg_groups_nested() {
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\">{}</svg>", nest("<g>", "</g>", "<rect width=\"1\" height=\"1\"/>"));
    in_a_thread("svg groups", move || {
        let mut id = 0u32;
        let _ = ibis_formats::svg_convert::convert_svg_to_shapes(|| { id += 1; ibis_doc_model::ShapeId(id as u64) }, svg.as_bytes(), ibis_doc_model::EmuRect { x: 0, y: 0, width: 1000, height: 1000 });
    });
}
#[test]
fn xml_preview_nested() {
    let xml = format!("<?xml version=\"1.0\"?>{}", nest("<a>", "</a>", "x"));
    in_a_thread("xml preview", move || {
        let _ = ibis_formats::xml_preview::read(xml.as_bytes());
    });
}
#[test]
fn law_xml_nested() {
    let xml = format!("<Law>{}</Law>", nest("<Paragraph>", "</Paragraph>", "<Sentence>x</Sentence>"));
    in_a_thread("law xml", move || {
        let _ = ibis_formats::lawtext::parse_law_xml(&xml);
    });
}

/// A worksheet with a drawing whose shape groups nest `DEPTH` deep.
fn xlsx_with_drawing(drawing: String) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Workbook).expect("a blank workbook");
    let mut package = ibis_ooxml::Package::open(blank).expect("opens");
    let sheet = String::from_utf8(package.read("xl/worksheets/sheet1.xml").expect("a sheet")).expect("text");
    let sheet = sheet.replacen("<worksheet ", "<worksheet xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" ", 1).replace("</worksheet>", "<drawing r:id=\"rIdD1\"/></worksheet>");
    package.set_bytes("xl/worksheets/sheet1.xml", sheet.into_bytes());
    package.set_bytes("xl/worksheets/_rels/sheet1.xml.rels", b"<?xml version=\"1.0\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rIdD1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing\" Target=\"../drawings/drawing1.xml\"/></Relationships>".to_vec());
    package.set_bytes("xl/drawings/drawing1.xml", drawing.into_bytes());
    let types = String::from_utf8(package.read("[Content_Types].xml").expect("types")).expect("text");
    package.set_bytes("[Content_Types].xml", types.replace("</Types>", "<Override PartName=\"/xl/drawings/drawing1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawing+xml\"/></Types>").into_bytes());
    package.save(ibis_ooxml::SaveOptions::default()).expect("saved")
}

#[test]
fn xlsx_drawing_groups_nested() {
    let group = nest("<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id=\"2\" name=\"g\"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr/>", "</xdr:grpSp>", "");
    let drawing = format!("<?xml version=\"1.0\"?><xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><xdr:twoCellAnchor><xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>2</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>{group}<xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>");
    within(xlsx_with_drawing(drawing), "xlsx drawing groups");
}

/// GitHub issues #350, #351: every XML part of a document, a workbook and a presentation, one after the other nested without end in place of its own content (styles, theme, settings, workbook, the
/// slide master and layouts, the relationships, a chart or a drawing where the blank file has one), is read in the 2 MiB of a thread: refused with a reason or read, never an overflow. (The rule
/// that every entry of the XML goes through the one check is `tests/xml_entry_rule.rs`.)
#[test]
fn every_xml_part_nested_without_end_is_refused_or_read_in_a_thread() {
    for kind in [ibis_formats::Kind::Document, ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation] {
        let blank = ibis_formats::blank_file(kind).expect("a blank file");
        let package = ibis_formats::ibis_ooxml::Package::open(blank).expect("opens");
        let parts: Vec<String> = package.names().filter(|n| { let l = n.to_ascii_lowercase(); l.ends_with(".xml") || l.ends_with(".rels") }).map(str::to_string).collect();
        assert!(parts.len() >= 5, "{} parts", parts.len());
        for part in parts {
            let data = mutate(kind, &part, |_| format!("<a>{}{}</a>", "<b>".repeat(DEPTH), "</b>".repeat(DEPTH)));
            within(data, "a part nested without end");
        }
    }
}

fn within_import(what: &'static str, work: impl FnOnce() + Send + 'static) {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new().stack_size(2 << 20).spawn(move || {
        work();
        let _ = send.send(());
    }).unwrap();
    if receive.recv_timeout(Duration::from_secs(60)).is_err() {
        panic!("{what}: not read in 60 s");
    }
}

#[test]
fn rtf_groups_nested() {
    within_import("rtf groups", || {
        let text = format!("{{\\rtf1\\ansi {}x{}}}", "{".repeat(DEPTH), "}".repeat(DEPTH));
        let _ = ibis_formats::docx_convert::import_rtf(text.as_bytes());
    });
}

#[test]
fn rtf_tables_nested() {
    within_import("rtf tables", || {
        let text = format!("{{\\rtf1\\ansi {}x{}}}", "\\trowd\\cellx1000\\intbl\\itap2 ".repeat(DEPTH), "\\cell\\row ".repeat(DEPTH));
        let _ = ibis_formats::docx_convert::import_rtf(text.as_bytes());
    });
}

#[test]
fn html_tables_nested() {
    within_import("html tables", || {
        let text = format!("<html><body>{}x{}</body></html>", "<table><tr><td>".repeat(DEPTH), "</td></tr></table>".repeat(DEPTH));
        let _ = ibis_formats::docx_convert::import_html(text.as_bytes());
    });
}

#[test]
fn html_blocks_nested() {
    within_import("html blocks", || {
        for tag in ["div", "ul", "blockquote", "span", "b"] {
            let text = format!("<html><body>{}x{}</body></html>", format!("<{tag}>").repeat(DEPTH), format!("</{tag}>").repeat(DEPTH));
            let _ = ibis_formats::docx_convert::import_html(text.as_bytes());
        }
    });
}

/// What is read at the limit is also saved and read again in the stack of a thread (the writers follow the nest of the model with calls too).
fn saved_again(data: Vec<u8>, what: &'static str) {
    in_a_thread(what, move || {
        let opened = ibis_formats::open(data).expect("opens");
        let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("saved");
        ibis_formats::open(saved).expect("opens again");
    });
}

#[test]
fn pptx_groups_at_the_limit_are_saved() {
    let levels = (ibis_ooxml::nesting::MAX_ELEMENT_NESTING - 12).min(240);
    let data = mutate(ibis_formats::Kind::Presentation, "ppt/slides/slide1.xml", |d| {
        let at = d.rfind("</p:spTree>").unwrap();
        let open = "<p:grpSp><p:nvGrpSpPr><p:cNvPr id=\"2\" name=\"g\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>";
        let mut n = 0;
        let mut text = String::new();
        for _ in 0..levels {
            n += 1;
            text.push_str(&open.replace("id=\"2\"", &format!("id=\"{}\"", 100 + n)));
        }
        text.push_str(&"</p:grpSp>".repeat(levels));
        format!("{}{}{}", &d[..at], text, &d[at..])
    });
    saved_again(data, "pptx groups saved");
}

#[test]
fn docx_tables_at_the_limit_are_saved() {
    let levels = ibis_doc_model::MAX_TABLE_NESTING;
    let data = docx_body(|| {
        let mut inner = "<w:p><w:r><w:t>x</w:t></w:r></w:p>".to_string();
        for _ in 0..levels {
            inner = format!("<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w=\"1000\"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w=\"1000\" w:type=\"dxa\"/></w:tcPr>{inner}<w:p/></w:tc></w:tr></w:tbl>");
        }
        inner + "<w:p/>"
    });
    saved_again(data, "docx tables saved");
}

/// A diagram of the text of a Mermaid block that nests without end (indented lines, brackets) is drawn or refused in the 2 MiB of a thread.
fn drawn(what: &'static str, text: String) {
    in_a_thread(what, move || {
        let drawn = ibis_formats::mermaid::render_mermaid(&text).is_some();
        eprintln!("MERMAID {what}: drawn {drawn}");
    });
}

#[test]
fn mermaid_mindmap_nested() {
    let mut text = String::from("mindmap\n");
    for i in 0..3000 {
        text.push_str(&format!("{}n{i}\n", " ".repeat(i + 1)));
    }
    drawn("mindmap", text);
}

#[test]
fn mermaid_treemap_nested() {
    let mut text = String::from("treemap-beta\n");
    for i in 0..3000 {
        text.push_str(&format!("{}\"n{i}\"\n", "    ".repeat(i)));
    }
    drawn("treemap", text);
}

#[test]
fn mermaid_flowchart_subgraphs_nested() {
    let n = 3000;
    drawn("subgraphs", format!("flowchart TD\n{}A-->B\n{}", "subgraph s\n".repeat(n), "end\n".repeat(n)));
}

#[test]
fn mermaid_c4_boundaries_nested() {
    let n = 3000;
    drawn("c4", format!("C4Context\n{}Person(a, \"A\")\n{}", "Boundary(b, \"B\") {\n".repeat(n), "}\n".repeat(n)));
}

#[test]
fn mermaid_railroad_nested() {
    let n = 20000;
    drawn("railroad", format!("railroad-beta\nrule = {}\"a\"{} ;\n", "(".repeat(n), ")".repeat(n)));
}

#[test]
fn mermaid_json_in_usecase_nested() {
    let n = 100_000;
    drawn("json", format!("usecase\nactor A {{ \"x\": {}1{} }}\n", "[".repeat(n), "]".repeat(n)));
}

#[test]
fn mermaid_flowchart_chain_of_nodes() {
    let n = 3_000;
    let mut text = String::from("flowchart LR\n");
    for i in 0..n {
        text.push_str(&format!("n{i} --> n{}\n", i + 1));
    }
    drawn("chain", text);
}
