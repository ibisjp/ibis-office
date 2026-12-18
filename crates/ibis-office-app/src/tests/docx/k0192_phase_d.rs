// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 / #400 Phase D end-to-end layout, PDF export, roundtrip, and Word 365 COM self-verification tests (T01-T23).
//! All fixtures (`pd01`-`pd10` and edge cases) are 100% original synthetic OOXML with fictional text.

use crate::export::{Format, Options, export};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_office_pdf::ibis_pdf::{CharBox, PdfContainer, interpret};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REL_NUMBERING: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";

struct PdfPage {
    width_pt: f32,
    height_pt: f32,
    chars: Vec<CharBox>,
}

impl PdfPage {
    fn compact(&self) -> String {
        self.chars.iter().map(|c| c.ch).filter(|c| !c.is_whitespace()).collect()
    }
    fn non_space_count(&self) -> usize {
        self.chars.iter().filter(|c| !c.ch.is_whitespace()).count()
    }
    /// Find the first occurrence of `needle` (whitespace stripped) and return its first char's `(x0, y0)` in top-down PDF points.
    fn find_xy(&self, needle: &str) -> Option<(f32, f32)> {
        let target: Vec<char> = needle.chars().filter(|c| !c.is_whitespace()).collect();
        let non_ws: Vec<&CharBox> = self.chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
        if target.is_empty() || non_ws.len() < target.len() {
            return None;
        }
        for i in 0..=non_ws.len() - target.len() {
            if non_ws[i..i + target.len()].iter().zip(&target).all(|(c, &t)| c.ch == t) {
                let b = non_ws[i].rect_pt;
                return Some((b.x0, b.y0));
            }
        }
        None
    }
}

fn read_pdf(pdf: &[u8]) -> Vec<PdfPage> {
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let mut pages = Vec::new();
    interpret::visit_export_scenes(&mut container, |scene| {
        pages.push(PdfPage {
            width_pt: scene.info.media_box.width(),
            height_pt: scene.info.media_box.height(),
            chars: scene.text_index.chars,
        });
        Ok(())
    })
    .expect("visit PDF scenes");
    pages
}

fn export_pdf(docx: &[u8], name: &str) -> Vec<PdfPage> {
    let presentation = ibis_formats::read(docx).expect("read docx");
    let out_dir = crate::test_support::private_dir(&format!("k0192_pd_{name}"));
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.to_string(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{name}.docx")),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("export PDF");
    read_pdf(&std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("read exported PDF"))
}

fn build_docx(body: &str, styles: Option<&str>, numbering: Option<&str>, settings: Option<&str>) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank");
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}"><w:body>{body}</w:body></w:document>"#
    );
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    if let Some(s) = styles {
        pkg.set_bytes("word/styles.xml", s.as_bytes().to_vec());
    }
    if let Some(n) = numbering {
        let has_num_rel = pkg
            .relationships("word/document.xml")
            .unwrap_or_default()
            .iter()
            .any(|r| r.kind.ends_with("/numbering"));
        if !has_num_rel {
            let _ = pkg.add_relationship("word/document.xml", REL_NUMBERING, "numbering.xml", false);
        }
        let _ = pkg.set_override(
            "word/numbering.xml",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml",
        );
        pkg.set_bytes("word/numbering.xml", n.as_bytes().to_vec());
    }
    if let Some(set) = settings {
        pkg.set_bytes("word/settings.xml", set.as_bytes().to_vec());
    }
    pkg.save(SaveOptions::default()).expect("save docx")
}

fn calibri_styles(sz_half_pt: u32) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="{sz_half_pt}"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
</w:styles>"#
    )
}

fn probe_pd01() -> Vec<u8> {
    let mut body = String::new();
    for i in 1..=55 {
        body.push_str(&format!("<w:p><w:r><w:t>Line {i:02} alpha beta gamma.</w:t></w:r></w:p>"));
    }
    body.push_str("<w:sectPr/>");
    build_docx(&body, Some(&calibri_styles(22)), None, None)
}

fn probe_pd02() -> Vec<u8> {
    let settings = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}"><w:evenAndOddHeaders/></w:settings>"#);
    let body = r#"
      <w:p><w:r><w:t>Section one opening text on physical page one.</w:t></w:r></w:p>
      <w:p><w:pPr><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr></w:p>
      <w:p><w:r><w:t>Section two odd-page start text on physical page three.</w:t></w:r></w:p>
      <w:p><w:pPr><w:sectPr><w:type w:val="oddPage"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr></w:p>
      <w:p><w:r><w:t>Section three restarted at page one on physical page five.</w:t></w:r></w:p>
      <w:sectPr><w:type w:val="nextPage"/><w:pgNumType w:start="1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    build_docx(body, Some(&calibri_styles(22)), None, Some(&settings))
}

fn probe_pd03() -> Vec<u8> {
    let settings = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}"><w:compat><w:adjustLineHeightInTable/></w:compat></w:settings>"#);
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Yu Mincho" w:hAnsi="Yu Mincho" w:eastAsia="Yu Mincho"/><w:sz w:val="21"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
</w:styles>"#
    );
    let mut rows = String::new();
    for i in 1..=55 {
        rows.push_str(&format!("<w:tr><w:tc><w:tcPr><w:tcW w:w=\"9000\" w:type=\"dxa\"/></w:tcPr><w:p><w:r><w:t>GridRow{i:02}</w:t></w:r></w:p></w:tc></w:tr>"));
    }
    let body = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="9000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="9000"/></w:tblGrid>{rows}</w:tbl>
           <w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/><w:docGrid w:type="lines" w:linePitch="360"/></w:sectPr>"#
    );
    build_docx(&body, Some(&styles), None, Some(&settings))
}

fn probe_pd04() -> Vec<u8> {
    let borders = r#"<w:tblBorders><w:top w:val="single" w:sz="4" w:color="000000"/><w:left w:val="single" w:sz="4" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:color="000000"/><w:right w:val="single" w:sz="4" w:color="000000"/><w:insideH w:val="single" w:sz="4" w:color="000000"/><w:insideV w:val="single" w:sz="4" w:color="000000"/></w:tblBorders>"#;
    let mut rows = String::new();
    for i in 1..=8 {
        rows.push_str(&format!(
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="4680" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>ColA Row{i}</w:t></w:r></w:p></w:tc><w:tc><w:tcPr><w:tcW w:w="4680" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>ColB Row{i}</w:t></w:r></w:p></w:tc></w:tr>"#
        ));
    }
    let body = format!(
        r#"<w:tbl><w:tblPr><w:tblW w:w="9360" w:type="dxa"/><w:tblCellSpacing w:w="80" w:type="dxa"/>{borders}</w:tblPr><w:tblGrid><w:gridCol w:w="4680"/><w:gridCol w:w="4680"/></w:tblGrid>{rows}</w:tbl>
           <w:p><w:r><w:t>After Table A</w:t></w:r></w:p>
           <w:tbl><w:tblPr><w:tblW w:w="9360" w:type="dxa"/>{borders}</w:tblPr><w:tblGrid><w:gridCol w:w="9360"/></w:tblGrid>
             <w:tr><w:tc><w:tcPr><w:tcW w:w="9360" w:type="dxa"/></w:tcPr>
               <w:p><w:r><w:t>OuterTop</w:t></w:r></w:p>
               <w:tbl><w:tblPr><w:tblW w:w="6000" w:type="dxa"/>{borders}</w:tblPr><w:tblGrid><w:gridCol w:w="6000"/></w:tblGrid>
                 <w:tr><w:tc><w:p><w:r><w:t>Inner1</w:t></w:r></w:p></w:tc></w:tr>
                 <w:tr><w:tc><w:p><w:r><w:t>Inner2</w:t></w:r></w:p></w:tc></w:tr>
               </w:tbl>
               <w:p><w:r><w:t>OuterBot</w:t></w:r></w:p>
             </w:tc></w:tr>
           </w:tbl>
           <w:p><w:r><w:t>After Nested</w:t></w:r></w:p>
           <w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
    );
    build_docx(&body, Some(&calibri_styles(22)), None, None)
}

fn probe_pd05() -> Vec<u8> {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:styleId="BoxedStyle">
    <w:name w:val="BoxedStyle"/>
    <w:pPr>
      <w:pBdr>
        <w:top w:val="single" w:sz="6" w:space="10" w:color="333333"/>
        <w:left w:val="single" w:sz="6" w:space="10" w:color="333333"/>
        <w:bottom w:val="single" w:sz="6" w:space="10" w:color="333333"/>
        <w:right w:val="single" w:sz="6" w:space="10" w:color="333333"/>
        <w:between w:val="single" w:sz="4" w:space="4" w:color="888888"/>
      </w:pBdr>
      <w:spacing w:before="200" w:after="200"/>
    </w:pPr>
  </w:style>
</w:styles>"#
    );
    let body = r#"
      <w:p><w:pPr><w:pStyle w:val="BoxedStyle"/></w:pPr><w:r><w:t>BoxLine1</w:t></w:r></w:p>
      <w:p><w:pPr><w:pStyle w:val="BoxedStyle"/></w:pPr><w:r><w:t>BoxLine2</w:t></w:r></w:p>
      <w:p><w:pPr><w:pStyle w:val="BoxedStyle"/></w:pPr><w:r><w:t>BoxLine3</w:t></w:r></w:p>
      <w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="10" w:color="000000"/></w:pBdr><w:spacing w:after="200"/></w:pPr><w:r><w:t>BotLine1</w:t></w:r></w:p>
      <w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="10" w:color="000000"/></w:pBdr><w:spacing w:after="200"/></w:pPr><w:r><w:t>BotLine2</w:t></w:r></w:p>
      <w:p><w:pPr><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="10" w:color="000000"/></w:pBdr><w:spacing w:after="200"/></w:pPr><w:r><w:t>BotLine3</w:t></w:r></w:p>
      <w:p><w:pPr><w:pStyle w:val="BoxedStyle"/><w:pBdr><w:top w:val="nil"/><w:left w:val="nil"/><w:bottom w:val="nil"/><w:right w:val="nil"/><w:between w:val="nil"/></w:pBdr></w:pPr><w:r><w:t>ClearedLine1</w:t></w:r></w:p>
      <w:p><w:pPr><w:pStyle w:val="BoxedStyle"/><w:pBdr><w:top w:val="none"/><w:left w:val="none"/><w:bottom w:val="none"/><w:right w:val="none"/><w:between w:val="none"/></w:pBdr></w:pPr><w:r><w:t>ClearedLine2</w:t></w:r></w:p>
      <w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    build_docx(body, Some(&styles), None, None)
}

fn probe_pd06() -> Vec<u8> {
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{W_NS}">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/><w:numFmt w:val="upperRoman"/><w:lvlText w:val="%1."/>
      <w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>
    </w:lvl>
    <w:lvl w:ilvl="1">
      <w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlRestart w:val="0"/><w:isLgl/><w:lvlText w:val="%1.%2."/>
      <w:pPr><w:ind w:left="1440" w:hanging="360"/></w:pPr>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
  <w:num w:numId="2">
    <w:abstractNumId w:val="0"/>
    <w:lvlOverride w:ilvl="0">
      <w:lvl w:ilvl="0">
        <w:start w:val="1"/><w:numFmt w:val="upperLetter"/><w:lvlText w:val="(%1)"/>
        <w:pPr><w:ind w:left="1440" w:hanging="360"/></w:pPr>
      </w:lvl>
    </w:lvlOverride>
  </w:num>
</w:numbering>"#
    );
    let body = r#"
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>TopOne</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>SubOne</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>SubTwo</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>TopTwo</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="1"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>SubThree</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>OvrThree</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>OvrFour</w:t></w:r></w:p>
      <w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    build_docx(body, Some(&calibri_styles(22)), Some(&numbering), None)
}

fn probe_pd07() -> Vec<u8> {
    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="numbering" w:styleId="MyListStyle">
    <w:name w:val="MyListStyle"/>
    <w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr>
  </w:style>
  <w:style w:type="paragraph" w:styleId="LinkedHeading">
    <w:name w:val="LinkedHeading"/>
  </w:style>
</w:styles>"#
    );
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{W_NS}">
  <w:abstractNum w:abstractNumId="0">
    <w:styleLink w:val="MyListStyle"/>
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1)"/>
      <w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>
    </w:lvl>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="1">
    <w:numStyleLink w:val="MyListStyle"/>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="2">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/><w:numFmt w:val="decimal"/><w:pStyle w:val="LinkedHeading"/><w:lvlText w:val="%1."/>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
  <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
  <w:num w:numId="3"><w:abstractNumId w:val="2"/></w:num>
</w:numbering>"#
    );
    let body = r#"
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>StyleLinked1</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>StyleLinked2</w:t></w:r></w:p>
      <w:p><w:pPr><w:pStyle w:val="LinkedHeading"/></w:pPr><w:r><w:t>UnnumberedHeading</w:t></w:r></w:p>
      <w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    build_docx(body, Some(&styles), Some(&numbering), None)
}

fn probe_pd08() -> Vec<u8> {
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{W_NS}">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/>
      <w:pPr><w:tabs><w:tab w:val="num" w:pos="720"/></w:tabs><w:ind w:left="720" w:hanging="360"/></w:pPr>
    </w:lvl>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/>
      <w:pPr/>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
  <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#
    );
    let body = r#"
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>CaseA</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr><w:ind w:left="1440" w:hanging="360"/></w:pPr><w:r><w:t>CaseB</w:t></w:r></w:p>
      <w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>CaseC</w:t></w:r></w:p>
      <w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    build_docx(body, Some(&calibri_styles(22)), Some(&numbering), None)
}

fn probe_pd09() -> Vec<u8> {
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{W_NS}">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="&#xF0B7;"/>
      <w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>
      <w:rPr><w:rFonts w:ascii="Symbol" w:hAnsi="Symbol"/></w:rPr>
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
</w:numbering>"#
    );
    let mut body = String::new();
    for i in 1..=35 {
        body.push_str(&format!(
            r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Bullet item {i:02}</w:t></w:r></w:p>"#
        ));
    }
    body.push_str(r#"<w:p><w:r><w:t>After35Bullets</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#);
    build_docx(&body, Some(&calibri_styles(24)), Some(&numbering), None)
}

fn probe_pd10() -> Vec<u8> {
    let body = r#"
      <w:p><w:r><w:t>OddOne</w:t></w:r></w:p>
      <w:p><w:pPr><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr></w:p>
      <w:p><w:r><w:t>OddTwo</w:t></w:r></w:p>
      <w:p><w:pPr><w:sectPr><w:type w:val="oddPage"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr></w:p>
      <w:p><w:r><w:t>OddThree</w:t></w:r></w:p>
      <w:sectPr><w:type w:val="oddPage"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    build_docx(body, Some(&calibri_styles(22)), None, None)
}

#[test]
fn k0192_pd_t01_tbl_cell_spacing_2x_height_and_inset() {
    let pages = export_pdf(&probe_pd04(), "t01_pd04");
    let p0 = &pages[0];
    let (x_a1, y_a1) = p0.find_xy("ColARow1").expect("ColA Row1");
    let (_, y_a2) = p0.find_xy("ColARow2").expect("ColA Row2");
    let (_, y_after_a) = p0.find_xy("AfterTableA").expect("After Table A");
    let (_, y_outer_top) = p0.find_xy("OuterTop").expect("OuterTop");
    let (_, y_after_nested) = p0.find_xy("AfterNested").expect("After Nested");
    let pitch = y_a2 - y_a1;
    assert!(x_a1 >= 79.0 && x_a1 <= 86.5, "Col A X with tblCellSpacing=80 dxa must include 2x spacing inset, got {x_a1}");
    assert!((pitch - 21.7).abs() <= 1.5, "row pitch with 4pt tblCellSpacing must be ~21.7 pt, got {pitch}");
    assert!(y_after_a >= 250.0 && y_after_a <= 275.0, "After Table A Y expected near 267.3 pt (not compressed 222.7), got {y_after_a}");
    assert!(y_after_nested > y_outer_top + 40.0, "nested table height preserved: {} -> {}", y_outer_top, y_after_nested);
}

#[test]
fn k0192_pd_t02_tbl_cell_spacing_sweep_and_trheight() {
    let make = |sp_dxa: u32| {
        let borders = r#"<w:tblBorders><w:top w:val="single" w:sz="4" w:color="000000"/><w:left w:val="single" w:sz="4" w:color="000000"/><w:bottom w:val="single" w:sz="4" w:color="000000"/><w:right w:val="single" w:sz="4" w:color="000000"/><w:insideH w:val="single" w:sz="4" w:color="000000"/><w:insideV w:val="single" w:sz="4" w:color="000000"/></w:tblBorders>"#;
        let rows: String = (1..=4)
            .map(|i| format!(r#"<w:tr><w:trPr><w:trHeight w:val="300" w:hRule="atLeast"/></w:trPr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>Row{i}</w:t></w:r></w:p></w:tc></w:tr>"#))
            .collect();
        let body = format!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/><w:tblCellSpacing w:w="{sp_dxa}" w:type="dxa"/>{borders}</w:tblPr><w:tblGrid><w:gridCol w:w="5000"/></w:tblGrid>{rows}</w:tbl><w:p><w:r><w:t>EndMark</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#
        );
        build_docx(&body, Some(&calibri_styles(22)), None, None)
    };
    let p40 = &export_pdf(&make(40), "t02_sp40")[0];
    let p80 = &export_pdf(&make(80), "t02_sp80")[0];
    let p160 = &export_pdf(&make(160), "t02_sp160")[0];
    let pitch = |p: &PdfPage| p.find_xy("Row2").unwrap().1 - p.find_xy("Row1").unwrap().1;
    let d_40_80 = pitch(p80) - pitch(p40);
    let d_80_160 = pitch(p160) - pitch(p80);
    // 40->80 dxa (+2 pt spacing) increases row pitch by 2*2 = 4 pt; 80->160 (+4 pt) increases by 2*4 = 8 pt.
    assert!((d_40_80 - 4.0).abs() <= 0.5, "40->80 dxa pitch delta must be 4.0 pt, got {d_40_80}");
    assert!((d_80_160 - 8.0).abs() <= 0.5, "80->160 dxa pitch delta must be 8.0 pt, got {d_80_160}");
    // Outer top + bottom spacing also grows by 2*(4+1)=10 pt for +2 pt spacing (5 gaps * 4 pt = 20 pt total).
    let end_delta = p80.find_xy("EndMark").unwrap().1 - p40.find_xy("EndMark").unwrap().1;
    assert!((end_delta - 20.0).abs() <= 1.0, "4-row table has 5 gaps of 2*s -> +20 pt for +2 pt spacing, got {end_delta}");
}

#[test]
fn k0192_pd_t03_pdf_letter_size() {
    let pages = export_pdf(&probe_pd01(), "t03_pd01");
    assert!((pages[0].width_pt - 612.0).abs() < 0.5, "PDF page width must be 612 pt, got {}", pages[0].width_pt);
    assert!((pages[0].height_pt - 792.0).abs() < 0.5, "PDF page height must be 792 pt, got {}", pages[0].height_pt);
}

#[test]
fn k0192_pd_t05_even_odd_headers_restart_inserts_blank_even_page() {
    let pages = export_pdf(&probe_pd02(), "t05_pd02");
    let counts: Vec<usize> = pages.iter().map(PdfPage::non_space_count).collect();
    assert_eq!(pages.len(), 5, "pd02 must produce 5 pages with blank even pages p2 and p4: {counts:?}");
    assert!(counts[0] > 0 && counts[1] == 0 && counts[2] > 0 && counts[3] == 0 && counts[4] > 0, "expected [>0,0,>0,0,>0], got {counts:?}");
}

#[test]
fn k0192_pd_t06_no_spurious_blank_page_when_parity_matches_or_off() {
    let settings_on = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}"><w:evenAndOddHeaders/></w:settings>"#);
    // (a) evenAndOddHeaders ON, Sec 1 ends on physical page 2 (even), Sec 2 starts at 1 (odd) -> phys page 3 (odd), NO blank page (3 pages total).
    let body_a = r#"
      <w:p><w:r><w:t>Sec1Page1</w:t></w:r><w:r><w:br w:type="page"/></w:r><w:r><w:t>Sec1Page2</w:t></w:r></w:p>
      <w:p><w:pPr><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr></w:p>
      <w:p><w:r><w:t>Sec2Start1</w:t></w:r></w:p>
      <w:sectPr><w:type w:val="nextPage"/><w:pgNumType w:start="1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    let pages_a = export_pdf(&build_docx(body_a, Some(&calibri_styles(22)), None, Some(&settings_on)), "t06a");
    assert_eq!(pages_a.len(), 3, "even-ending Sec 1 + start=1 must not insert a blank page");

    // (b) evenAndOddHeaders OFF, Sec 1 ends on page 1 (odd), Sec 2 starts at 1 -> NO blank page (2 pages total).
    let body_b = r#"
      <w:p><w:r><w:t>Sec1Only</w:t></w:r></w:p>
      <w:p><w:pPr><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:pPr></w:p>
      <w:p><w:r><w:t>Sec2Start1</w:t></w:r></w:p>
      <w:sectPr><w:type w:val="nextPage"/><w:pgNumType w:start="1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#;
    let pages_b = export_pdf(&build_docx(body_b, Some(&calibri_styles(22)), None, None), "t06b");
    assert_eq!(pages_b.len(), 2, "without evenAndOddHeaders/mirrorMargins, start=1 must not insert a blank page");
}

#[test]
fn k0192_pd_t07_pborder_space_between_bottom_and_nil_override() {
    let docx = probe_pd05();
    let flow = ibis_formats::read(&docx).expect("read pd05").flow.expect("flow");
    // ClearedLine1 (idx 6) and ClearedLine2 (idx 7) must have all borders cleared (None).
    for idx in [6usize, 7usize] {
        let ibis_doc_model::Block::Paragraph(p) = &flow.body[idx] else { panic!("para") };
        assert!(p.borders.iter().all(Option::is_none), "val=nil/none must clear inherited style borders at idx {idx}: {:?}", p.borders);
    }
    let pages = export_pdf(&docx, "t07_pd05");
    assert_eq!(pages.len(), 1);
    for token in ["BoxLine1", "BoxLine3", "BotLine1", "BotLine3", "ClearedLine1", "ClearedLine2"] {
        assert!(pages[0].find_xy(token).is_some(), "missing {token} in pd05 PDF");
    }
}

#[test]
fn k0192_pd_t08_nested_para_inside_wt_text_recovery_pdf() {
    let body = r#"<w:p><w:r><w:t>LeadText<w:p><w:r><w:t>RecoveredAlpha</w:t></w:r></w:p><w:p><w:r><w:t>RecoveredBeta</w:t></w:r></w:p><w:p><w:r><w:t>RecoveredGamma</w:t></w:r></w:p></w:t></w:r></w:p><w:sectPr/>"#;
    let pages = export_pdf(&build_docx(body, Some(&calibri_styles(22)), None, None), "t08_nested_wt");
    let compact = pages[0].compact();
    for s in ["LeadText", "RecoveredAlpha", "RecoveredBeta", "RecoveredGamma"] {
        assert!(compact.contains(s), "PDF missing {s}: {compact}");
    }
}

#[test]
fn k0192_pd_t09_symbol_bullet_line_height_matches_word() {
    let pages = export_pdf(&probe_pd09(), "t09_pd09");
    let p0 = &pages[0];
    let (_, y1) = p0.find_xy("Bulletitem01").expect("Bullet item 01");
    let (_, y35) = p0.find_xy("Bulletitem35").expect("Bullet item 35");
    let (_, y_after) = p0.find_xy("After35Bullets").expect("After35Bullets");
    let pitch = (y35 - y1) / 34.0;
    assert!((pitch - 15.30).abs() <= 0.35, "Symbol bullet pitch must be ~15.30 pt (not Calibri 14.63), got {pitch:.3}");
    assert!((y_after - 608.0).abs() <= 20.0 && y_after >= 605.0, "35 Symbol bullets must accumulate Symbol line height (not 601.8), got After35Bullets y={y_after:.2}");
}

#[test]
fn k0192_pd_t10_wingdings_bullet_height_vs_plain_unicode_bullet() {
    let make_bullet = |sym_font: Option<&str>, ch: &str| {
        let rpr = sym_font.map_or(String::new(), |f| format!(r#"<w:rPr><w:rFonts w:ascii="{f}" w:hAnsi="{f}"/></w:rPr>"#));
        let numbering = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{W_NS}">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0">
      <w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="{ch}"/>
      <w:pPr><w:ind w:left="720" w:hanging="360"/></w:pPr>
      {rpr}
    </w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
</w:numbering>"#
        );
        let mut body = String::new();
        for i in 1..=20 {
            body.push_str(&format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>Item{i:02}</w:t></w:r></w:p>"#));
        }
        body.push_str(r#"<w:p><w:r><w:t>TailMark</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>"#);
        build_docx(&body, Some(&calibri_styles(24)), Some(&numbering), None)
    };
    let plain = &export_pdf(&make_bullet(None, "&#x2022;"), "t10_plain")[0];
    let wing = &export_pdf(&make_bullet(Some("Wingdings"), "&#xF0A7;"), "t10_wing")[0];
    let plain_pitch = (plain.find_xy("Item20").unwrap().1 - plain.find_xy("Item01").unwrap().1) / 19.0;
    let wing_pitch = (wing.find_xy("Item20").unwrap().1 - wing.find_xy("Item01").unwrap().1) / 19.0;
    assert!((plain_pitch - 14.63).abs() <= 0.3, "plain Unicode bullet keeps Calibri pitch ~14.63 pt, got {plain_pitch:.3}");
    assert!(wing_pitch > 12.0 && wing_pitch < 22.0, "Wingdings bullet pitch finite and reasonable: {wing_pitch:.3}");
}

#[test]
fn k0192_pd_t11_t15_pdf_labels_and_positions() {
    let p6 = &export_pdf(&probe_pd06(), "t11_pd06")[0];
    let compact6 = p6.compact();
    for expected in ["I.TopOne", "1.1.SubOne", "1.2.SubTwo", "II.TopTwo", "2.3.SubThree", "(C)OvrThree", "(D)OvrFour"] {
        assert!(compact6.contains(expected), "pd06 PDF missing {expected}: {compact6}");
    }
    let (x_c, _) = p6.find_xy("(C)").expect("(C)");
    let (x_ovr_txt, _) = p6.find_xy("OvrThree").expect("OvrThree");
    assert!((x_c - 126.0).abs() <= 1.5, "(C) X must be 126.0 pt, got {x_c}");
    assert!((x_ovr_txt - 144.0).abs() <= 1.5, "OvrThree text X must be 144.0 pt, got {x_ovr_txt}");

    let p7 = &export_pdf(&probe_pd07(), "t15_pd07")[0];
    let compact7 = p7.compact();
    assert!(compact7.contains("1)StyleLinked1"), "pd07 missing 1): {compact7}");
    assert!(compact7.contains("2)StyleLinked2"), "pd07 missing 2): {compact7}");
    assert!(!compact7.contains("1.UnnumberedHeading"), "pd07 LinkedHeading must remain unnumbered: {compact7}");
    let (x_1, _) = p7.find_xy("1)").expect("1)");
    let (x_h, _) = p7.find_xy("UnnumberedHeading").expect("UnnumberedHeading");
    assert!((x_1 - 90.0).abs() <= 1.5, "pd07 1) X must be 90.0 pt, got {x_1}");
    assert!((x_h - 72.0).abs() <= 1.5, "pd07 UnnumberedHeading X must be 72.0 pt, got {x_h}");
}

#[test]
fn k0192_pd_t17_t18_non_regression_pd03_pd08_pd10() {
    let p3 = export_pdf(&probe_pd03(), "t17_pd03");
    assert!(p3.len() >= 2, "pd03 docGrid 55 rows expected >= 2 pages, got {}", p3.len());

    let p10 = export_pdf(&probe_pd10(), "t17_pd10");
    let c10: Vec<usize> = p10.iter().map(PdfPage::non_space_count).collect();
    assert_eq!(p10.len(), 5, "pd10 explicit oddPage must keep 5 pages: {c10:?}");
    assert!(c10[0] > 0 && c10[1] == 0 && c10[2] > 0 && c10[3] == 0 && c10[4] > 0, "pd10 parity pattern: {c10:?}");

    let p8 = &export_pdf(&probe_pd08(), "t18_pd08")[0];
    assert!((p8.find_xy("CaseA").unwrap().0 - 108.0).abs() <= 1.5);
    assert!((p8.find_xy("CaseB").unwrap().0 - 144.0).abs() <= 1.5);
    assert!(p8.find_xy("CaseC").is_some());
}

#[test]
fn k0192_pd_t19_t21_edge_cellspacing_parity_and_missing_symbol() {
    // T19: tblCellSpacing=0 and huge tblCellSpacing=2000 dxa (100 pt) on narrow 1200 dxa column must not panic or produce negative width.
    for sp in [0u32, 2000u32] {
        let body = format!(
            r#"<w:tbl><w:tblPr><w:tblW w:w="2400" w:type="dxa"/><w:tblCellSpacing w:w="{sp}" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="1200"/><w:gridCol w:w="1200"/></w:tblGrid><w:tr><w:tc><w:p><w:r><w:t>L</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>R</w:t></w:r></w:p></w:tc></w:tr></w:tbl><w:sectPr/>"#
        );
        let pages = export_pdf(&build_docx(&body, Some(&calibri_styles(22)), None, None), &format!("t19_sp{sp}"));
        assert!(!pages.is_empty() && pages.len() <= 3);
    }
    // T19: evenAndOddHeaders + start=2 (even restart after 1 odd page -> phys page 2 IS even, so 2 pages total) + 1-page doc.
    let settings_on = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}"><w:evenAndOddHeaders/></w:settings>"#);
    let body_even = r#"
      <w:p><w:r><w:t>PageOne</w:t></w:r></w:p>
      <w:p><w:pPr><w:sectPr/></w:pPr></w:p>
      <w:p><w:r><w:t>PageTwoEven</w:t></w:r></w:p>
      <w:sectPr><w:type w:val="nextPage"/><w:pgNumType w:start="2"/></w:sectPr>"#;
    let pages_even = export_pdf(&build_docx(body_even, Some(&calibri_styles(22)), None, Some(&settings_on)), "t19_even");
    assert_eq!(pages_even.len(), 2);

    // T21: nonexistent symbol font + 120-line multi-page Symbol bullets
    let numbering = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:numbering xmlns:w="{W_NS}">
  <w:abstractNum w:abstractNumId="0">
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="&#xF0B7;"/><w:rPr><w:rFonts w:ascii="NoSuchSymbolFont99" w:hAnsi="NoSuchSymbolFont99"/></w:rPr></w:lvl>
  </w:abstractNum>
  <w:abstractNum w:abstractNumId="1">
    <w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="bullet"/><w:lvlText w:val="&#xF0B7;"/><w:rPr><w:rFonts w:ascii="Symbol" w:hAnsi="Symbol"/></w:rPr></w:lvl>
  </w:abstractNum>
  <w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num>
  <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num>
</w:numbering>"#
    );
    let mut body = String::from(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>MissingSym</w:t></w:r></w:p>"#);
    for i in 1..=120 {
        body.push_str(&format!(r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="2"/></w:numPr></w:pPr><w:r><w:t>LongSym{i:03}</w:t></w:r></w:p>"#));
    }
    body.push_str("<w:sectPr/>");
    let pages_sym = export_pdf(&build_docx(&body, Some(&calibri_styles(24)), Some(&numbering), None), "t21_sym");
    assert!(pages_sym.len() >= 3 && pages_sym.len() <= 5, "120 Symbol bullets must span ~3 pages cleanly, got {}", pages_sym.len());
}

#[test]
fn k0192_pd_t22_roundtrip_phase_d_pdf_matches() {
    for (tag, bytes, marker) in [
        ("pd01", probe_pd01(), "Line01"),
        ("pd02", probe_pd02(), "Sectionthree"),
        ("pd04", probe_pd04(), "AfterTableA"),
        ("pd06", probe_pd06(), "(C)OvrThree"),
        ("pd07", probe_pd07(), "1)StyleLinked1"),
        ("pd09", probe_pd09(), "After35Bullets"),
    ] {
        let opened = ibis_formats::open(bytes.as_slice()).expect("open");
        let saved = opened.source.save(&opened.presentation, SaveOptions::default()).expect("save");
        let before = export_pdf(&bytes, &format!("t22_{tag}_before"));
        let after = export_pdf(&saved, &format!("t22_{tag}_after"));
        assert_eq!(before.len(), after.len(), "{tag}: page count changed across roundtrip");
        assert!((before[0].width_pt - after[0].width_pt).abs() <= 0.5, "{tag}: page width changed");
        let pos_b = before.iter().find_map(|p| p.find_xy(marker)).expect("before marker");
        let pos_a = after.iter().find_map(|p| p.find_xy(marker)).expect("after marker");
        assert!((pos_b.0 - pos_a.0).abs() <= 0.5 && (pos_b.1 - pos_a.1).abs() <= 0.5, "{tag}: marker {marker} moved across roundtrip: {pos_b:?} -> {pos_a:?}");
    }
}

#[test]
fn k0192_pd_t23_word_com_probes_export_and_verify() {
    let probes: [(&str, Vec<u8>); 10] = [
        ("pd01", probe_pd01()),
        ("pd02", probe_pd02()),
        ("pd03", probe_pd03()),
        ("pd04", probe_pd04()),
        ("pd05", probe_pd05()),
        ("pd06", probe_pd06()),
        ("pd07", probe_pd07()),
        ("pd08", probe_pd08()),
        ("pd09", probe_pd09()),
        ("pd10", probe_pd10()),
    ];
    if let Some(dump_dir) = std::env::var_os("IBIS_K0192_PHASE_D_DUMP_DIR") {
        let dir = std::path::PathBuf::from(dump_dir);
        std::fs::create_dir_all(&dir).expect("create dump dir");
        for (name, bytes) in &probes {
            std::fs::write(dir.join(format!("{name}.docx")), bytes).expect("write probe docx");
        }
    }
    let Some(word_dir) = std::env::var_os("IBIS_K0192_PHASE_D_WORD_PDFS") else {
        return;
    };
    let word_dir = std::path::PathBuf::from(word_dir);
    for (name, bytes) in &probes {
        let ibis_pages = export_pdf(bytes, &format!("t23_{name}"));
        let word_pdf = std::fs::read(word_dir.join(format!("{name}.pdf"))).unwrap_or_else(|e| panic!("missing Word PDF for {name}: {e}"));
        let word_pages = read_pdf(&word_pdf);
        assert_eq!(ibis_pages.len(), word_pages.len(), "{name}: page count ibis={} vs word={}", ibis_pages.len(), word_pages.len());
        assert!((ibis_pages[0].width_pt - word_pages[0].width_pt).abs() <= 0.5, "{name}: width ibis={} vs word={}", ibis_pages[0].width_pt, word_pages[0].width_pt);
        assert!((ibis_pages[0].height_pt - word_pages[0].height_pt).abs() <= 0.5, "{name}: height ibis={} vs word={}", ibis_pages[0].height_pt, word_pages[0].height_pt);
        match *name {
            "pd04" => {
                let (_, yi) = ibis_pages[0].find_xy("AfterTableA").unwrap();
                let (_, yw) = word_pages[0].find_xy("AfterTableA").unwrap();
                let (xi, _) = ibis_pages[0].find_xy("ColARow1").unwrap();
                let (xw, _) = word_pages[0].find_xy("ColARow1").unwrap();
                assert!((yi - yw).abs() <= 3.0, "pd04 AfterTableA Y: ibis={yi:.2} vs word={yw:.2}");
                assert!((xi - xw).abs() <= 1.5, "pd04 ColARow1 X: ibis={xi:.2} vs word={xw:.2}");
            }
            "pd05" => {
                for tok in ["BoxLine1", "BoxLine2", "BoxLine3", "BotLine1", "BotLine3", "ClearedLine1", "ClearedLine2"] {
                    let (_, yi) = ibis_pages[0].find_xy(tok).unwrap();
                    let (_, yw) = word_pages[0].find_xy(tok).unwrap();
                    assert!((yi - yw).abs() <= 1.5, "pd05 {tok} Y: ibis={yi:.2} vs word={yw:.2}");
                }
            }
            "pd06" => {
                for tok in ["I.", "1.1.", "1.2.", "II.", "2.3.", "(C)", "(D)"] {
                    let (xi, _) = ibis_pages[0].find_xy(tok).unwrap();
                    let (xw, _) = word_pages[0].find_xy(tok).unwrap();
                    assert!((xi - xw).abs() <= 1.5, "pd06 {tok} X: ibis={xi:.2} vs word={xw:.2}");
                }
            }
            "pd07" => {
                for tok in ["1)", "2)", "UnnumberedHeading"] {
                    let (xi, _) = ibis_pages[0].find_xy(tok).unwrap();
                    let (xw, _) = word_pages[0].find_xy(tok).unwrap();
                    assert!((xi - xw).abs() <= 1.5, "pd07 {tok} X: ibis={xi:.2} vs word={xw:.2}");
                }
            }
            "pd08" => {
                for tok in ["CaseA", "CaseB", "CaseC"] {
                    let (xi, _) = ibis_pages[0].find_xy(tok).unwrap();
                    let (xw, _) = word_pages[0].find_xy(tok).unwrap();
                    assert!((xi - xw).abs() <= 1.5, "pd08 {tok} X: ibis={xi:.2} vs word={xw:.2}");
                }
            }
            "pd09" => {
                let (_, yi) = ibis_pages[0].find_xy("After35Bullets").unwrap();
                let (_, yw) = word_pages[0].find_xy("After35Bullets").unwrap();
                assert!((yi - yw).abs() <= 4.0, "pd09 After35Bullets Y: ibis={yi:.2} vs word={yw:.2}");
            }
            _ => {}
        }
    }
}
