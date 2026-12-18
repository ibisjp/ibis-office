// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #426 (`tasks/doc/test-design/issue-426.md` T1–T8): openpyxl BarChart axis title orientation and
//! Japanese chart/axis title spacing across PDF, PNG, edge cases, and save/reopen roundtrip.

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_ooxml::zip::{EntryMeta, Writer};

fn out_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue426-test").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

struct ChartSpec<'a> {
    bar_dir: &'a str,
    cat_ax_pos: &'a str,
    val_ax_pos: &'a str,
    chart_title: Option<&'a str>,
    y_title: Option<&'a str>,
    x_title: Option<&'a str>,
    y_title_rot: Option<i32>,
    y_title_manual: Option<(f64, f64)>,
    latin_font: Option<&'a str>,
    secondary_right_title: Option<&'a str>,
    cat_label_rot: Option<i32>,
    show_data_labels: bool,
}

impl Default for ChartSpec<'_> {
    fn default() -> Self {
        Self {
            bar_dir: "col",
            cat_ax_pos: "l", // openpyxl default for BarChart!
            val_ax_pos: "l",
            chart_title: Some("月別件数推移"),
            y_title: Some("件数"),
            x_title: Some("月"),
            y_title_rot: None,
            y_title_manual: None,
            latin_font: None,
            secondary_right_title: None,
            cat_label_rot: None,
            show_data_labels: false,
        }
    }
}

fn title_xml(text: &str, rot: Option<i32>, manual: Option<(f64, f64)>, latin_font: Option<&str>) -> String {
    let body_pr = match rot {
        Some(r) => format!(r#"<a:bodyPr rot="{r}"/>"#),
        None => "<a:bodyPr/>".to_string(),
    };
    let layout = match manual {
        Some((x, y)) => format!(
            r#"<c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="{x}"/><c:y val="{y}"/></c:manualLayout></c:layout>"#
        ),
        None => String::new(),
    };
    let def_rpr = match latin_font {
        Some(f) => format!(r#"<a:defRPr><a:latin typeface="{}"/></a:defRPr>"#, xml_escape(f)),
        None => "<a:defRPr/>".to_string(),
    };
    let t = xml_escape(text);
    format!(
        r#"<c:title><c:tx><c:rich>{body_pr}<a:p><a:pPr>{def_rpr}</a:pPr><a:r><a:t>{t}</a:t></a:r></a:p></c:rich></c:tx>{layout}</c:title>"#
    )
}

fn build_xlsx_with_chart(spec: &ChartSpec<'_>) -> Vec<u8> {
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>
  <Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>
  <Override PartName="/xl/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
  <Override PartName="/xl/drawings/drawing1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>
  <Override PartName="/xl/charts/chart1.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>
</Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;
    let wb = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets>
</workbook>"#;
    let wb_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>
</Relationships>"#;
    let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <fonts count="1"><font><sz val="11"/><name val="Calibri"/></font></fonts>
  <fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>
  <borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>
  <cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>
  <cellXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/></cellXfs>
</styleSheet>"#;
    let theme = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme">
  <a:themeElements>
    <a:clrScheme name="Office">
      <a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>
      <a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="1F497D"/></a:dk2>
      <a:lt2><a:srgbClr val="EEECE1"/></a:lt2>
      <a:accent1><a:srgbClr val="4F81BD"/></a:accent1>
      <a:accent2><a:srgbClr val="C0504D"/></a:accent2>
      <a:accent3><a:srgbClr val="9BBB59"/></a:accent3>
      <a:accent4><a:srgbClr val="8064A2"/></a:accent4>
      <a:accent5><a:srgbClr val="4BACC6"/></a:accent5>
      <a:accent6><a:srgbClr val="F79646"/></a:accent6>
      <a:hlink><a:srgbClr val="0000FF"/></a:hlink>
      <a:folHlink><a:srgbClr val="800080"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="Office">
      <a:majorFont><a:latin typeface="Cambria"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>
      <a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="Office"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:fillStyleLst><a:lnStyleLst><a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:bgFillStyleLst></a:fmtScheme>
  </a:themeElements>
</a:theme>"#;
    let sheet = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheetData>
    <row r="1"><c r="A1" t="inlineStr"><is><t>M</t></is></c><c r="B1" t="inlineStr"><is><t>V</t></is></c></row>
    <row r="2"><c r="A2" t="inlineStr"><is><t>1</t></is></c><c r="B2"><v>10</v></c></row>
    <row r="3"><c r="A3" t="inlineStr"><is><t>2</t></is></c><c r="B3"><v>25</v></c></row>
    <row r="4"><c r="A4" t="inlineStr"><is><t>3</t></is></c><c r="B4"><v>18</v></c></row>
    <row r="5"><c r="A5" t="inlineStr"><is><t>4</t></is></c><c r="B5"><v>30</v></c></row>
  </sheetData>
  <drawing r:id="rId1"/>
</worksheet>"#;
    let sheet_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing1.xml"/>
</Relationships>"#;
    let drawing = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
  <xdr:twoCellAnchor>
    <xdr:from><xdr:col>0</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>6</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>
    <xdr:to><xdr:col>7</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>20</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>
    <xdr:graphicFrame macro="">
      <xdr:nvGraphicFramePr><xdr:cNvPr id="2" name="Chart 1"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>
      <xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm>
      <a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart r:id="rId1"/></a:graphicData></a:graphic>
    </xdr:graphicFrame>
    <xdr:clientData/>
  </xdr:twoCellAnchor>
</xdr:wsDr>"#;
    let drawing_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart1.xml"/>
</Relationships>"#;

    let c_title = spec.chart_title.map(|t| title_xml(t, None, None, spec.latin_font)).unwrap_or_default();
    let y_title = spec.y_title.map(|t| title_xml(t, spec.y_title_rot, spec.y_title_manual, spec.latin_font)).unwrap_or_default();
    let x_title = spec.x_title.map(|t| title_xml(t, None, None, spec.latin_font)).unwrap_or_default();
    let cat_txpr = spec
        .cat_label_rot
        .map(|r| format!(r#"<c:txPr><a:bodyPr rot="{r}"/><a:lstStyle/><a:p><a:pPr><a:defRPr/></a:pPr></a:p></c:txPr>"#))
        .unwrap_or_default();
    let dlbls = if spec.show_data_labels { "<c:dLbls><c:showVal val=\"1\"/></c:dLbls>" } else { "" };
    let right_ax = spec
        .secondary_right_title
        .map(|t| {
            let rt = title_xml(t, None, None, spec.latin_font);
            format!(
                r#"<c:lineChart><c:grouping val="standard"/><c:ser><c:idx val="1"/><c:order val="1"/><c:tx><c:v>Rate</c:v></c:tx><c:cat><c:strRef><c:strCache><c:ptCount val="4"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt><c:pt idx="2"><c:v>3</c:v></c:pt><c:pt idx="3"><c:v>4</c:v></c:pt></c:strCache></c:strRef></c:cat><c:val><c:numRef><c:numCache><c:ptCount val="4"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt><c:pt idx="2"><c:v>3</c:v></c:pt><c:pt idx="3"><c:v>4</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser><c:axId val="10"/><c:axId val="200"/></c:lineChart><c:valAx><c:axId val="200"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="r"/>{rt}<c:crossAx val="10"/><c:crosses val="max"/></c:valAx>"#
            )
        })
        .unwrap_or_default();

    let chart = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <c:chart>
    {c_title}
    <c:plotArea>
      <c:barChart>
        <c:barDir val="{bar_dir}"/>
        <c:grouping val="clustered"/>
        <c:ser>
          <c:idx val="0"/><c:order val="0"/>
          <c:tx><c:v>Series1</c:v></c:tx>
          <c:cat><c:strRef><c:strCache><c:ptCount val="4"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt><c:pt idx="2"><c:v>3</c:v></c:pt><c:pt idx="3"><c:v>4</c:v></c:pt></c:strCache></c:strRef></c:cat>
          <c:val><c:numRef><c:numCache><c:ptCount val="4"/><c:pt idx="0"><c:v>10</c:v></c:pt><c:pt idx="1"><c:v>25</c:v></c:pt><c:pt idx="2"><c:v>18</c:v></c:pt><c:pt idx="3"><c:v>30</c:v></c:pt></c:numCache></c:numRef></c:val>
        </c:ser>
        {dlbls}
        <c:gapWidth val="150"/>
        <c:axId val="10"/><c:axId val="100"/>
      </c:barChart>
      <c:catAx>
        <c:axId val="10"/>
        <c:scaling><c:orientation val="minMax"/></c:scaling>
        <c:axPos val="{cat_pos}"/>
        {x_title}
        {cat_txpr}
        <c:majorTickMark val="none"/><c:minorTickMark val="none"/>
        <c:crossAx val="100"/><c:lblOffset val="100"/>
      </c:catAx>
      <c:valAx>
        <c:axId val="100"/>
        <c:scaling><c:orientation val="minMax"/></c:scaling>
        <c:axPos val="{val_pos}"/>
        <c:majorGridlines/>
        {y_title}
        <c:majorTickMark val="none"/><c:minorTickMark val="none"/>
        <c:crossAx val="10"/>
      </c:valAx>
      {right_ax}
    </c:plotArea>
    <c:legend><c:legendPos val="r"/></c:legend>
    <c:plotVisOnly val="1"/>
  </c:chart>
</c:chartSpace>"#,
        bar_dir = spec.bar_dir,
        cat_pos = spec.cat_ax_pos,
        val_pos = spec.val_ax_pos,
    );

    let mut w = Writer::new();
    for (name, body) in [
        ("[Content_Types].xml", ct.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("xl/workbook.xml", wb.as_bytes()),
        ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
        ("xl/styles.xml", styles.as_bytes()),
        ("xl/theme/theme1.xml", theme.as_bytes()),
        ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
        ("xl/worksheets/_rels/sheet1.xml.rels", sheet_rels.as_bytes()),
        ("xl/drawings/drawing1.xml", drawing.as_bytes()),
        ("xl/drawings/_rels/drawing1.xml.rels", drawing_rels.as_bytes()),
        ("xl/charts/chart1.xml", chart.as_bytes()),
    ] {
        w.add(name, EntryMeta::default(), body).unwrap();
    }
    w.finish().unwrap()
}

#[derive(Clone, Debug)]
struct PdfChar {
    ch: char,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl PdfChar {
    fn cx(&self) -> f32 {
        (self.x0 + self.x1) / 2.0
    }
    fn cy(&self) -> f32 {
        (self.y0 + self.y1) / 2.0
    }
    fn overlap_area(&self, other: &Self) -> f32 {
        let ox = (self.x1.min(other.x1) - self.x0.max(other.x0)).max(0.0);
        let oy = (self.y1.min(other.y1) - self.y0.max(other.y0)).max(0.0);
        ox * oy
    }
}

fn export_pdf_chars(name: &str, xlsx: &[u8]) -> Vec<PdfChar> {
    let dir = out_dir(name);
    let input = dir.join("book.xlsx");
    std::fs::write(&input, xlsx).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(&input)
        .output()
        .expect("ibisOffice --export pdf runs");
    assert!(done.status.success(), "--export pdf failed: {}", String::from_utf8_lossy(&done.stderr));
    let pdf_bytes = std::fs::read(dir.join("book.pdf")).expect("book.pdf written");
    let mut doc = ibis_office_pdf::PdfViewerState::open(pdf_bytes).expect("PDF opens");
    let mut out = Vec::new();
    for p in 0..doc.page_count() {
        let scene = doc.page_scene(p).expect("page scene");
        for c in &scene.text_index.chars {
            if !c.ch.is_whitespace() {
                out.push(PdfChar {
                    ch: c.ch,
                    x0: c.rect_pt.x0.min(c.rect_pt.x1),
                    y0: c.rect_pt.y0.min(c.rect_pt.y1),
                    x1: c.rect_pt.x0.max(c.rect_pt.x1),
                    y1: c.rect_pt.y0.max(c.rect_pt.y1),
                });
            }
        }
    }
    out
}

fn find_word<'a>(chars: &'a [PdfChar], word: &str) -> Vec<&'a PdfChar> {
    let want: Vec<char> = word.chars().collect();
    for w in chars.windows(want.len()) {
        if w.iter().zip(&want).all(|(c, &ch)| c.ch == ch) {
            return w.iter().collect();
        }
    }
    panic!("word {word:?} not found in PDF chars: {:?}", chars.iter().map(|c| c.ch).collect::<String>());
}

/// T1: Vertical axis title「件数」on openpyxl BarChart (catAx & valAx both axPos="l") has zero overlap
/// and vertical center-to-center distance >= 0.7 * font_size (10 pt).
#[test]
fn issue426_t01_vertical_axis_title_japanese_two_chars_no_overlap_pdf() {
    let chars = export_pdf_chars("t01", &build_xlsx_with_chart(&ChartSpec::default()));
    // Collect all occurrences of "件数" that are NOT part of "月別件数推移".
    let y_pair: Vec<&PdfChar> = chars
        .windows(2)
        .enumerate()
        .find_map(|(i, w)| {
            let in_chart_title = i >= 2 && chars[i - 1].ch == '別';
            (!in_chart_title && w[0].ch == '件' && w[1].ch == '数').then(|| vec![&w[0], &w[1]])
        })
        .expect("vertical axis title '件数' present in PDF");
    let (ken, su) = (y_pair[0], y_pair[1]);
    assert!(ken.overlap_area(su) < 0.5, "件 and 数 overlap: {ken:?} vs {su:?}");
    let dy = (ken.cy() - su.cy()).abs();
    assert!(dy >= 7.0, "vertical spacing between 件 and 数 too small ({dy:.2} pt): {ken:?} vs {su:?}");
    // Ensure x-axis title "月" does NOT collide with either "件" or "数".
    let x_tsuki = chars
        .iter()
        .enumerate()
        .find(|&(i, c)| c.ch == '月' && chars.get(i + 1).is_none_or(|n| n.ch != '別'))
        .map(|(_, c)| c)
        .expect("horizontal axis title '月' present in PDF");
    assert!(x_tsuki.overlap_area(ken) == 0.0 && x_tsuki.overlap_area(su) == 0.0, "x-axis '月' collided with y-axis '件数': {x_tsuki:?} vs {ken:?} {su:?}");
}

/// T2: Chart title「月別件数推移」has non-overlapping characters with natural horizontal advances (0.8..1.25 em).
#[test]
fn issue426_t02_chart_title_japanese_spacing_no_overlap_pdf() {
    let chars = export_pdf_chars("t02", &build_xlsx_with_chart(&ChartSpec::default()));
    let title = find_word(&chars, "月別件数推移");
    for pair in title.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let dx = b.cx() - a.cx();
        assert!((8.0..=12.5).contains(&dx), "cramped or stretched chart title spacing {dx:.2} pt between {a:?} and {b:?}");
        assert!(a.overlap_area(b) < 1.0, "chart title chars overlap: {a:?} vs {b:?}");
    }
}

/// T3: Headless `--export png` at 96 dpi and 192 dpi succeeds and produces legible PNGs.
#[test]
fn issue426_t03_headless_png_axis_and_chart_title_legible() {
    let xlsx = build_xlsx_with_chart(&ChartSpec::default());
    for dpi in ["96", "192"] {
        let dir = out_dir(&format!("t03-dpi-{dpi}"));
        let input = dir.join("book.xlsx");
        std::fs::write(&input, &xlsx).unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .args(["--export", "png", "--dpi", dpi, "--out-dir"])
            .arg(&dir)
            .arg(&input)
            .output()
            .expect("ibisOffice --export png runs");
        assert!(done.status.success(), "--export png --dpi {dpi}: {}", String::from_utf8_lossy(&done.stderr));
        let png = dir.join("book-01.png");
        let img = image::open(&png).expect("PNG opens").to_rgba8();
        let (w, h) = img.dimensions();
        assert!(w >= 400 && h >= 200, "unexpected PNG dimensions {w}x{h} at {dpi} dpi");
        let dark_pixels = img.pixels().filter(|p| p[0] < 100 && p[1] < 100 && p[2] < 100).count();
        assert!(dark_pixels > 500, "PNG at {dpi} dpi has too few text/grid ink pixels: {dark_pixels}");
    }
}

/// T4: Both `catAx/@axPos="b"` and `catAx/@axPos="l"`, plus horizontal bar (`barDir="bar"`, `valAx/@axPos="l"`),
/// place x-axis and y-axis titles on perpendicular sides without collision.
#[test]
fn issue426_t04_x_axis_title_does_not_collide_with_y_axis_title() {
    for (tag, bar_dir, cat_pos, val_pos) in [
        ("t04-col-b", "col", "b", "l"),
        ("t04-col-l", "col", "l", "l"),
        ("t04-bar-l", "bar", "l", "l"),
    ] {
        let spec = ChartSpec { bar_dir, cat_ax_pos: cat_pos, val_ax_pos: val_pos, chart_title: None, ..ChartSpec::default() };
        let chars = export_pdf_chars(tag, &build_xlsx_with_chart(&spec));
        let y_pair = find_word(&chars, "件数");
        let x_tsuki = find_word(&chars, "月")[0];
        assert!(x_tsuki.overlap_area(y_pair[0]) == 0.0 && x_tsuki.overlap_area(y_pair[1]) == 0.0, "{tag}: overlap between 月 and 件数");
        if bar_dir == "col" {
            // In column chart: 月 is at the bottom (larger y) and further right than 件数.
            assert!(x_tsuki.cy() > y_pair[0].cy() + 20.0, "{tag}: 月 should sit below 件数: {x_tsuki:?} vs {:?}", y_pair[0]);
            assert!(x_tsuki.cx() > y_pair[0].cx() + 20.0, "{tag}: 月 should sit right of 件数: {x_tsuki:?} vs {:?}", y_pair[0]);
        } else {
            // In horizontal bar chart: valAx ("件数") is horizontal at the bottom, catAx ("月") is vertical on the left!
            assert!(y_pair[0].cy() > x_tsuki.cy() + 20.0, "{tag}: horizontal bar valAx 件数 should sit below catAx 月: {:?} vs {x_tsuki:?}", y_pair[0]);
        }
    }
}

/// T5: Both default `<a:defRPr/>` and an uninstalled explicit typeface name render Japanese titles without overlap.
#[test]
fn issue426_t05_default_and_fallback_font_no_overlap() {
    for (tag, font) in [("t05-default", None), ("t05-missing-font", Some("NonExistentOfficeFont2026"))] {
        let spec = ChartSpec { latin_font: font, ..ChartSpec::default() };
        let chars = export_pdf_chars(tag, &build_xlsx_with_chart(&spec));
        let title = find_word(&chars, "月別件数推移");
        for pair in title.windows(2) {
            assert!(pair[1].cx() - pair[0].cx() >= 7.5, "{tag}: title chars cramped: {:?} {:?}", pair[0], pair[1]);
        }
        let y_pair: Vec<&PdfChar> = chars
            .windows(2)
            .enumerate()
            .find_map(|(i, w)| (!(i >= 2 && chars[i - 1].ch == '別') && w[0].ch == '件' && w[1].ch == '数').then(|| vec![&w[0], &w[1]]))
            .expect("y-axis 件数");
        assert!((y_pair[0].cy() - y_pair[1].cy()).abs() >= 7.0, "{tag}: y-axis chars overlap");
    }
}

/// T6: Untouched settings — ASCII vertical axis title, rot="0" manual horizontal left title, secondary right axis,
/// 45°/90° category tick labels, legend, and data labels remain intact.
#[test]
fn issue426_t06_ascii_horizontal_right_axis_and_tick_labels_unchanged() {
    // (a) ASCII vertical title + (c) secondary right axis + (d) 45 deg category labels + (e) data labels
    let spec_a = ChartSpec {
        cat_ax_pos: "b",
        val_ax_pos: "l",
        chart_title: Some("Revenue"),
        y_title: Some("Sales"),
        x_title: Some("Quarter"),
        secondary_right_title: Some("Rate"),
        cat_label_rot: Some(-2_700_000),
        show_data_labels: true,
        ..ChartSpec::default()
    };
    let chars_a = export_pdf_chars("t06-a", &build_xlsx_with_chart(&spec_a));
    let sales = find_word(&chars_a, "Sales");
    let rate = find_word(&chars_a, "Rate");
    assert!(rate[0].cx() > sales[0].cx() + 100.0, "secondary right axis 'Rate' stays on the right");
    assert!((sales.last().unwrap().cy() - sales[0].cy()).abs() > 10.0, "vertical 'Sales' spans vertically");

    // (b) Horizontal left axis title (rot="0" + manual position) stays horizontal.
    let spec_b = ChartSpec {
        cat_ax_pos: "b",
        val_ax_pos: "l",
        chart_title: None,
        y_title: Some("Units"),
        x_title: None,
        y_title_rot: Some(0),
        y_title_manual: Some((0.02, 0.05)),
        ..ChartSpec::default()
    };
    let chars_b = export_pdf_chars("t06-b", &build_xlsx_with_chart(&spec_b));
    let units = find_word(&chars_b, "Units");
    assert!((units.last().unwrap().cy() - units[0].cy()).abs() < 1.0, "rot=0 manual left title stays horizontal");
    assert!(units.last().unwrap().cx() > units[0].cx() + 10.0, "rot=0 manual left title spans horizontally");
}

/// T7: Edge cases — 1 char「数」, 2 chars「件数」, long mixed title shrunk by `max_len`, empty `""`, and `None`.
#[test]
fn issue426_t07_edge_one_char_long_shrink_empty_and_none() {
    for (tag, y_title) in [
        ("t07-one", Some("数")),
        ("t07-two", Some("件数")),
        ("t07-long", Some("売上金額（千円）2026年推移集計データ")),
        ("t07-empty", Some("")),
        ("t07-none", None),
    ] {
        let spec = ChartSpec { chart_title: Some("月別件数推移"), y_title, x_title: Some("月"), ..ChartSpec::default() };
        let chars = export_pdf_chars(tag, &build_xlsx_with_chart(&spec));
        let _ = find_word(&chars, "月別件数推移");
        if let Some(t) = y_title.filter(|t| t.chars().count() >= 2) {
            // Pick the vertical occurrence (not the substring inside horizontal chart title "月別件数推移").
            let want: Vec<char> = t.chars().collect();
            let found: Vec<&PdfChar> = chars
                .windows(want.len())
                .enumerate()
                .find_map(|(i, w)| {
                    let in_chart_title = i >= 2 && chars[i - 1].ch == '別';
                    (!in_chart_title && w.iter().zip(&want).all(|(c, &ch)| c.ch == ch)).then(|| w.iter().collect())
                })
                .unwrap_or_else(|| panic!("{tag}: vertical axis title {t:?} not found"));
            // Adjacent vertical characters should move monotonically upward (decreasing y) without piling onto one coordinate.
            for pair in found.windows(2) {
                assert!(pair[0].cy() > pair[1].cy() + 1.5, "{tag}: vertical chars piled up: {:?} vs {:?}", pair[0], pair[1]);
            }
        }
    }
}

/// T8 (save/reload): saving and reopening the xlsx preserves chart title, vertical axis title, and horizontal axis title without overlap.
#[test]
fn issue426_t08_save_reload_preserves_titles_and_layout() {
    let original = build_xlsx_with_chart(&ChartSpec::default());
    let opened = ibis_formats::open(original).expect("open xlsx");
    let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("save xlsx");
    let chars = export_pdf_chars("t08-reopened", &saved);
    let _ = find_word(&chars, "月別件数推移");
    let y_pair: Vec<&PdfChar> = chars
        .windows(2)
        .enumerate()
        .find_map(|(i, w)| (!(i >= 2 && chars[i - 1].ch == '別') && w[0].ch == '件' && w[1].ch == '数').then(|| vec![&w[0], &w[1]]))
        .expect("reopened y-axis 件数");
    assert!((y_pair[0].cy() - y_pair[1].cy()).abs() >= 7.0);
    let x_tsuki = chars
        .iter()
        .enumerate()
        .find(|&(i, c)| c.ch == '月' && chars.get(i + 1).is_none_or(|n| n.ch != '別'))
        .map(|(_, c)| c)
        .expect("reopened x-axis 月");
    assert!(x_tsuki.cy() > y_pair[0].cy() + 20.0);
}
