// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0273: the rows added to `TYPEFACE_ALIASES` after 0.8.12 must not change the metrics of a typeface the PC lacks, nor what a presentation and a workbook draw it with
//! (`tasks/doc/test-design/K0273-metrics.md`, T01-T10, T12, T13). What is wanted is 0.8.12's path (the released 2024fe4203): such a typeface is any missing typeface, so its values are
//! the table of the typefaces Office ships or those of an invented name of the same kind. Run on each OS: the names the PC has are left out, and the test says which it looked at.

use crate::docx::ext::*;
use crate::render::font_metrics::{WinRowMetrics, office_decoration_metrics, office_face_decoration_metrics, office_font_face, office_metrics};
use crate::render::metafile_fonts;
use crate::shell::scenario::{Scenario, repo_root, write_input};
use ibis_doc_model::TextStyle;
use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0273m_t01_every_name_of_the_table_is_looked_at", t01_every_name),
        ("shell::k0273m_t02_no_metrics_of_a_stand_in", t02_metrics),
        ("shell::k0273m_t03_no_file_of_a_stand_in_for_pictures_and_rows", t03_files),
        ("shell::k0273m_t04_word_superscript_and_subscript", t04_rise),
        ("shell::k0273m_t05_word_line_pitch", t05_pitch),
        ("shell::k0273m_t06_sheet_rows", t06_rows),
        ("shell::k0273m_t07_the_typeface_drawn_and_its_widths", t07_drawn),
        ("shell::k0273m_t08_chart_shape_and_cells_in_the_pdf", t08_pdf),
        ("shell::k0273m_t09_other_names_of_the_same_typeface_stay", t09_same_typeface),
        ("shell::k0273m_t10_the_font_a_file_brings_is_used", t10_embedded),
        ("shell::k0273m_t12_the_list_of_missing_fonts", t12_missing_list),
        ("shell::k0273m_t13_a_chinese_file_is_not_drawn_in_a_japanese_typeface", t13_chinese_files),
    ]
}

/// The names asked for that 0.8.12's table had.
const OLD_NAMES: &[&str] = &[
    "游ゴシック", "Yu Gothic", "游明朝", "ヒラギノ角ゴ Pro", "ヒラギノ角ゴ ProN", "ヒラギノ角ゴ Std", "ヒラギノ角ゴ StdN", "ヒラギノ角ゴシック", "ヒラギノ丸ゴ Pro", "ヒラギノ丸ゴ ProN", // i18n-ok（フォント名）
    "ヒラギノ明朝 Pro", "ヒラギノ明朝 ProN", "Yu Mincho", "Century", "Calibri", "Cambria Math", "BIZ UDゴシック", "BIZ UDPゴシック", "BIZ UD明朝", "BIZ UDP明朝", "BIZ UD明朝 Medium", // i18n-ok（フォント名）
    "BIZ UDP明朝 Medium", "メイリオ", "ＭＳ Ｐゴシック", "ＭＳ ゴシック", "ＭＳ Ｐ明朝", "ＭＳ 明朝", "Helvetica", "Times", "Times New Roman", "Arial", "Arial Narrow", "Courier New", "Cambria", // i18n-ok（フォント名）
];

/// The names whose rows came after 0.8.12, with an invented name that 0.8.12 treated as it does them: East Asian by its `is_east_asian_typeface` (Hiragino, Noto Sans JP, Noto Sans CJK)
/// or not (Microsoft YaHei and JhengHei, PingFang, Apple SD Gothic Neo and Noto Sans SC, TC, KR, which it did not list), and of the beginning its rules read (Noto Sans: the digits' width).
const NEW_NAMES: &[(&str, &str)] = &[
    ("Helvetica Neue", "Zzqx Foo"),
    ("Segoe UI", "Zzqx Foo"),
    ("Roboto", "Zzqx Foo"),
    ("PingFang SC", "Zzqx Foo"),
    ("PingFang TC", "Zzqx Foo"),
    ("Apple SD Gothic Neo", "Zzqx Foo"),
    ("Microsoft YaHei", "Zzqx Foo"),
    ("Microsoft JhengHei", "Zzqx Foo"),
    ("Hiragino Sans", "Hiragino Sans Zzqx"),
    ("Noto Sans", "Noto Sans Zzqx"),
    ("Noto Sans SC", "Noto Sans Zzqx"),
    ("Noto Sans TC", "Noto Sans Zzqx"),
    ("Noto Sans KR", "Noto Sans Zzqx"),
    ("Noto Sans JP", "Noto Sans JP Zzqx"),
    ("Noto Sans CJK JP", "Noto Sans CJK Zzqx"),
    ("Noto Sans CJK SC", "Noto Sans CJK Zzqx"),
    ("Noto Sans CJK TC", "Noto Sans CJK Zzqx"),
    ("Noto Sans CJK KR", "Noto Sans CJK Zzqx"),
    // #446.
    ("Bookman Old Style", "Zzqx Foo"),
    ("Palatino Linotype", "Zzqx Foo"),
    ("Palatino", "Zzqx Foo"),
    ("Century Schoolbook", "Zzqx Foo"),
    ("New Century Schoolbook", "Zzqx Foo"),
    ("Georgia", "Zzqx Foo"),
    // #400 (771dd3c25e): Lucida Sans Unicode in macOS' Lucida Grande, the same design (measured by the table of Office's typefaces, as Segoe UI).
    ("Lucida Sans Unicode", "Zzqx Foo"),
    // An old name whose row 0.8.12 did not follow further: Hiragino Sans, and from it now Yu Gothic.
    ("ヒラギノ角ゴシック", "ヒラギノ角ゴシック Zzqx"), // i18n-ok（フォント名）
];

/// #446's rows, whose drawing is meant (a typeface of the same widths): only their metrics are looked at.
const ISSUE_446: &[&str] = &["Bookman Old Style", "Palatino Linotype", "Palatino", "Century Schoolbook", "New Century Schoolbook", "Georgia"];

/// The typefaces a PC with Office has: a document keeps today's drawing of them (the commander's decision of 2026-12-17: Segoe UI is drawn with Arial, nearer to its widths than 0.8.12's Calibri).
const OFFICE_PC: &[&str] = &["Segoe UI", "Microsoft YaHei", "Microsoft JhengHei"];

/// The other names a typeface is listed under.
const SAME: &[(&str, &str)] = &[("Microsoft YaHei", "微软雅黑"), ("Microsoft JhengHei", "微軟正黑體"), ("ヒラギノ角ゴシック", "Hiragino Sans"), ("Hiragino Sans", "ヒラギノ角ゴシック")]; // i18n-ok（フォント名）

/// Whether Word draws `name` in a typeface of its own choosing (`data/word-name-stand-ins.tsv`, read by `typeface_lookup::word_name_stand_in`: Windows Word's PDFs of
/// #400's bench, 1e47e82a85, after 0.8.12): Helvetica Neue in Arial, Palatino in Palatino Linotype. A document draws and measures such a name as that typeface, as Word
/// does, not as any missing typeface: not a row of the alias tables, so not what this test keeps as 0.8.12 had it.
fn word_names_a_stand_in(name: &str) -> bool {
    static NAMES: std::sync::OnceLock<Vec<(String, String, String)>> = std::sync::OnceLock::new();
    let rows = NAMES.get_or_init(|| {
        std::fs::read_to_string(repo_root().join("crates/ibis-office-render/data/word-name-stand-ins.tsv"))
            .expect("word-name-stand-ins.tsv")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| {
                let mut f = l.split('\t');
                Some((f.next()?.to_string(), f.next()?.to_string(), f.next()?.to_string()))
            })
            .collect()
    });
    rows.iter().any(|(n, windows, mac)| n.eq_ignore_ascii_case(name) && if cfg!(target_os = "macos") { mac != "itself" } else { !windows.is_empty() })
}

/// The names of `NEW_NAMES` this PC lacks.
fn missing(s: &mut Scenario) -> Vec<(&'static str, &'static str)> {
    let here: std::collections::HashSet<String> = s.with(|e, _| e.resources.text_system().all_font_names()).into_iter().map(|n| n.to_lowercase()).collect();
    let has = |n: &str| here.contains(&n.to_lowercase()) || SAME.iter().any(|(a, b)| *a == n && here.contains(&b.to_lowercase()));
    let (there, lacks): (Vec<_>, Vec<_>) = NEW_NAMES.iter().copied().partition(|(n, _)| has(n));
    eprintln!("k0273m: not on this PC, looked at: {:?}; on this PC, left out: {:?}", lacks.iter().map(|x| x.0).collect::<Vec<_>>(), there.iter().map(|x| x.0).collect::<Vec<_>>());
    assert!(lacks.len() >= 5, "this PC has nearly all the typefaces: nothing is tested");
    lacks
}

/// The names K0275 section 7 takes for a typeface Word lacks (`Fonts::word_lacks`: a Japanese typeface of another system): a line of Latin text is Cambria's, 12.3 pt at 10.5 pt, as Word 365 sets
/// it (K0275's T19), on a PC without Cambria too, where an invented name's line is that of the typeface it is drawn with.
const WORD_LACKS: &[&str] = &["Hiragino Sans", "Noto Sans JP", "Noto Sans CJK JP"];

/// The invented name a document's `name` is compared with: one in Japanese letters for one in Japanese letters (Word draws it with Yu Gothic: K0275's T15), any other for the rest, whatever 0.8.12
/// took them for (K0275 section 7, measured with Word, came after it and stays).
fn word_like(like: &'static str) -> &'static str {
    if like.is_ascii() { "Zzqx Foo" } else { like }
}

fn report(what: &str, wrong: Vec<String>) {
    assert!(wrong.is_empty(), "{what}: {} not as in 0.8.12:\n{}", wrong.len(), wrong.join("\n"));
}

/// Every name of the table is an old one or one of `NEW_NAMES`: a row added later is looked at too.
fn t01_every_name() {
    let source = std::fs::read_to_string(repo_root().join("crates/ibis-office-render/src/typeface_lookup.rs")).expect("the table's source").replace("\r\n", "\n");
    // The rows are in four tables since K0273's metrics (the same typeface's names, 0.8.12's stand-ins, #446's, K0273's): every row of the tables, the lines of four spaces
    // before the tests.
    let tables = source.split("#[cfg(test)]").next().expect("the tables");
    let names: std::collections::BTreeSet<&str> = tables.lines().filter(|l| l.starts_with("    (\"")).filter_map(|l| l.trim().strip_prefix("(\"")?.split('"').next()).collect();
    assert!(names.len() > 40, "the table was read: {}", names.len());
    let wrong: Vec<String> = names.iter().filter(|n| !OLD_NAMES.contains(n) && !NEW_NAMES.iter().any(|(m, _)| m == *n)).map(|n| format!("{n} is not in the list of this test")).collect();
    report("the names of TYPEFACE_ALIASES", wrong);
}

const DOCX: &str = "word";
const XLSX: &str = "sheet";
const PPTX: &str = "slides";

fn save(file: &str, parts: &[(&str, String)]) -> String {
    let mut z = Writer::new();
    for (path, xml) in parts {
        z.add(path, EntryMeta::new(), format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>{xml}").as_bytes()).expect("add a part");
    }
    let dir = repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).expect("target/scenario-input");
    write_input(dir.join(file), z.finish().expect("the zip")).expect("write the file");
    format!("target/scenario-input/{file}")
}

const OD: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG: &str = "http://schemas.openxmlformats.org/package/2006";
const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const CT: &str = "application/vnd.openxmlformats-officedocument";

fn rels(rows: &[(&str, &str)]) -> String {
    let rows: String = rows.iter().enumerate().map(|(i, (kind, target))| format!(r#"<Relationship Id="rId{}" Type="{OD}/{kind}" Target="{target}"/>"#, i + 1)).collect();
    format!(r#"<Relationships xmlns="{PKG}/relationships">{rows}</Relationships>"#)
}

fn types(rows: &[(&str, &str)]) -> String {
    let rows: String = rows.iter().map(|(part, kind)| format!(r#"<Override PartName="{part}" ContentType="{CT}.{kind}+xml"/>"#)).collect();
    format!(r#"<Types xmlns="{PKG}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>{rows}</Types>"#)
}

fn file_name(kind: &str, name: &str, extension: &str) -> String {
    format!("k0273m-{kind}-{}.{extension}", name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>())
}

/// A document in typeface `name`: a paragraph of three lines or more, and one of "a", `vert` "QZ" and "a".
fn document(name: &str, half_points: u32, vert: &str) -> String {
    let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let fonts = format!(r#"<w:rFonts w:ascii="{name}" w:hAnsi="{name}" w:eastAsia="{name}" w:cs="{name}"/><w:sz w:val="{half_points}"/>"#);
    let run = |extra: &str, text: &str| format!(r#"<w:r><w:rPr>{fonts}{extra}</w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#);
    let p = |runs: String| format!(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0"/><w:rPr>{fonts}</w:rPr></w:pPr>{runs}</w:p>"#);
    let body = p(run("", &"Hamburg 123 ".repeat(30))) + &p(run("", "a") + &run(&format!(r#"<w:vertAlign w:val="{vert}"/>"#), "QZ") + &run("", "a"));
    save(
        &file_name(&format!("{DOCX}-{half_points}-{vert}"), name, "docx"),
        &[
            ("[Content_Types].xml", types(&[("/word/document.xml", "wordprocessingml.document.main"), ("/word/settings.xml", "wordprocessingml.settings")])),
            ("_rels/.rels", rels(&[("officeDocument", "word/document.xml")])),
            ("word/_rels/document.xml.rels", rels(&[("settings", "settings.xml")])),
            ("word/settings.xml", format!(r#"<w:settings xmlns:w="{w}"><w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat></w:settings>"#)),
            ("word/document.xml", format!(r#"<w:document xmlns:w="{w}"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#)),
        ],
    )
}

/// The pitch of the paragraph's lines, and the superscript's (or subscript's) size and distance above the text's baseline.
fn document_measures(file: &str) -> (f32, f32, f32) {
    let mut s = Scenario::open(file);
    let pages = s.with(|e, _| crate::docx::flow_layout::pages(e.flow().expect("a document"), &e.resources));
    let (mut lines, mut script): (Vec<f32>, Option<(f32, f32)>) = (Vec::new(), None);
    for item in &pages.pages[0].items {
        if let crate::docx::flow_layout::Item::Text { text, y, size, .. } = item {
            if text.contains("QZ") {
                script = Some((*y, *size));
            } else if !text.trim().is_empty() && !lines.iter().any(|l| (l - y).abs() < 0.5) {
                lines.push(*y);
            }
        }
    }
    lines.sort_by(f32::total_cmp);
    assert!(lines.len() >= 4, "{file}: {lines:?}");
    let (y, size) = script.expect("the script is drawn");
    (lines[2] - lines[1], size, lines[lines.len() - 1] - y)
}

/// A workbook whose cells (11 pt, 14 pt bold, wrapped, turned by 90 degrees, Japanese), text box and chart are in typeface `name`; the rows have no height of their own.
fn workbook(name: &str) -> String {
    let s = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let c = "http://schemas.openxmlformats.org/drawingml/2006/chart";
    let font = |size: u32, bold: &str| format!(r#"<font>{bold}<sz val="{size}"/><name val="{name}"/></font>"#);
    let xf = |font: u32, inner: &str| format!(r#"<xf numFmtId="0" fontId="{font}" fillId="0" borderId="0" xfId="0" applyFont="1" applyAlignment="1">{inner}</xf>"#);
    let cell = |at: &str, style: u32, text: &str| format!(r#"<c r="{at}" s="{style}" t="inlineStr"><is><t>{text}</t></is></c>"#);
    let drawing = "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
    let place = |from: u32, to: u32, inner: String| {
        format!(r#"<xdr:twoCellAnchor><xdr:from><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{from}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>9</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{to}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>{inner}<xdr:clientData/></xdr:twoCellAnchor>"#)
    };
    let face = format!(r#"<a:latin typeface="{name}"/><a:ea typeface="{name}"/><a:cs typeface="{name}"/>"#);
    let shape = format!(r#"<xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="3" name="Box"/><xdr:cNvSpPr txBox="1"/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="3000000" cy="1500000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr><xdr:txBody><a:bodyPr wrap="square"/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US" sz="1400">{face}</a:rPr><a:t>Box one</a:t></a:r></a:p><a:p><a:r><a:rPr lang="en-US" sz="1400" u="sng">{face}</a:rPr><a:t>Box two 456</a:t></a:r></a:p></xdr:txBody></xdr:sp>"#);
    let frame = format!(r#"<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="2" name="Chart"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="{c}"><c:chart xmlns:c="{c}" r:id="rId1"/></a:graphicData></a:graphic></xdr:graphicFrame>"#);
    let points = |kind: &str, values: [&str; 2]| format!(r#"<c:{kind}><c:ptCount val="2"/><c:pt idx="0"><c:v>{}</c:v></c:pt><c:pt idx="1"><c:v>{}</c:v></c:pt></c:{kind}>"#, values[0], values[1]);
    let axis = |kind: &str, id: u32, cross: u32, at: &str| format!(r#"<c:{kind}><c:axId val="{id}"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="{at}"/><c:tickLblPos val="nextTo"/><c:crossAx val="{cross}"/></c:{kind}>"#);
    let chart = format!(
        r#"<c:chartSpace xmlns:c="{c}" xmlns:a="{A}"><c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:rPr lang="en-US" sz="1400">{face}</a:rPr><a:t>Title of chart</a:t></a:r></a:p></c:rich></c:tx><c:overlay val="0"/></c:title><c:autoTitleDeleted val="0"/><c:plotArea><c:layout/><c:barChart><c:barDir val="col"/><c:grouping val="clustered"/><c:ser><c:idx val="0"/><c:order val="0"/><c:tx><c:v>Number</c:v></c:tx><c:dLbls><c:showLegendKey val="0"/><c:showVal val="1"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls><c:cat><c:strRef><c:f>Data!$A$1:$A$2</c:f>{}</c:strRef></c:cat><c:val><c:numRef><c:f>Data!$C$1:$C$2</c:f>{}</c:numRef></c:val></c:ser><c:gapWidth val="150"/><c:axId val="10"/><c:axId val="100"/></c:barChart>{}{}</c:plotArea><c:legend><c:legendPos val="r"/></c:legend><c:plotVisOnly val="1"/></c:chart><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz="1000">{face}</a:defRPr></a:pPr><a:endParaRPr lang="en-US"/></a:p></c:txPr></c:chartSpace>"#,
        points("strCache", ["January", "February"]),
        points("numCache", ["10", "25"]),
        axis("catAx", 10, 100, "b"),
        axis("valAx", 100, 10, "l")
    );
    let styles = format!(
        r#"<styleSheet xmlns="{s}"><fonts count="3"><font><sz val="11"/><name val="Calibri"/></font>{}{}</fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border/></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="5">{}{}{}{}{}</cellXfs></styleSheet>"#,
        font(11, ""),
        font(14, "<b/>"),
        xf(0, ""),
        xf(1, ""),
        xf(2, ""),
        xf(1, r#"<alignment wrapText="1"/>"#),
        xf(1, r#"<alignment textRotation="90"/>"#)
    );
    let sheet = format!(
        r#"<worksheet xmlns="{s}" xmlns:r="{OD}"><sheetData><row r="1">{}<c r="C1"><v>10</v></c></row><row r="2">{}<c r="C2"><v>25</v></c></row><row r="3">{}</row><row r="4">{}</row><row r="5">{}</row></sheetData><drawing r:id="rId1"/></worksheet>"#,
        cell("A1", 1, "Plain 123"),
        cell("A2", 2, "Bold 456"),
        cell("A3", 3, "Wrapped words of three lines"),
        cell("A4", 4, "Turned"),
        cell("A5", 1, "\u{65e5}\u{672c}\u{8a9e} 789")
    );
    let parts = [("/xl/workbook.xml", "spreadsheetml.sheet.main"), ("/xl/worksheets/sheet1.xml", "spreadsheetml.worksheet"), ("/xl/styles.xml", "spreadsheetml.styles"), ("/xl/drawings/drawing1.xml", "drawing"), ("/xl/charts/chart1.xml", "drawingml.chart")];
    save(
        &file_name(XLSX, name, "xlsx"),
        &[
            ("[Content_Types].xml", types(&parts)),
            ("_rels/.rels", rels(&[("officeDocument", "xl/workbook.xml")])),
            ("xl/workbook.xml", format!(r#"<workbook xmlns="{s}" xmlns:r="{OD}"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#)),
            ("xl/_rels/workbook.xml.rels", rels(&[("worksheet", "worksheets/sheet1.xml"), ("styles", "styles.xml")])),
            ("xl/styles.xml", styles),
            ("xl/worksheets/sheet1.xml", sheet),
            ("xl/worksheets/_rels/sheet1.xml.rels", rels(&[("drawing", "../drawings/drawing1.xml")])),
            ("xl/drawings/drawing1.xml", format!(r#"<xdr:wsDr xmlns:xdr="{drawing}" xmlns:a="{A}" xmlns:r="{OD}">{}{}</xdr:wsDr>"#, place(0, 5, shape), place(7, 24, frame))),
            ("xl/drawings/_rels/drawing1.xml.rels", rels(&[("chart", "../charts/chart1.xml")])),
            ("xl/charts/chart1.xml", chart),
        ],
    )
}

/// The one-slide presentation of `missing-font-substitute-arial.pptx` (its text in an invented typeface), in typeface `name`.
fn presentation(name: &str) -> String {
    let source = std::fs::read(repo_root().join("test/corpus-report/pptx/missing-font-substitute-arial.pptx")).expect("the presentation");
    let mut package = ibis_formats::ibis_ooxml::Package::open(source).expect("a package");
    let part = "ppt/slides/slide1.xml";
    let slide = String::from_utf8(package.read(part).expect("the slide")).expect("XML");
    assert!(slide.contains("Zzqx Missing Sans"), "the slide names the invented typeface");
    package.set_bytes(part, slide.replace("Zzqx Missing Sans", name).into_bytes());
    let file = file_name(PPTX, name, "pptx");
    let dir = repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).expect("target/scenario-input");
    write_input(dir.join(&file), package.save(ibis_formats::ibis_ooxml::SaveOptions::default()).expect("saved")).expect("write the file");
    format!("target/scenario-input/{file}")
}

/// T02: what the layouts ask of a typeface's file is not a stand-in's: the Windows metrics, Excel's rows, the line of a sheet's shape, the underline, the bitmaps and whether it is Japanese.
fn t02_metrics() {
    let mut wrong = Vec::new();
    for (kind, file) in [(DOCX, document("Zzqx Foo", 21, "superscript")), (XLSX, workbook("Zzqx Foo")), (PPTX, presentation("Zzqx Foo"))] {
        let mut s = Scenario::open(&file);
        let names = missing(&mut s);
        wrong.extend(s.with(move |e, _| {
            let res = &e.resources;
            let mut wrong = Vec::new();
            for (name, _) in names {
                for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
                    if let Some(m) = res.win_row_metrics_styled(name, bold, italic) {
                        wrong.push(format!("{kind}: {name} (bold {bold}, italic {italic}): the metrics of a file, {}+{} of {}", m.win_ascent, m.win_descent, m.units_per_em));
                    }
                }
                let key = |m: &WinRowMetrics| (m.win_ascent, m.win_descent, m.hhea_ascent, m.hhea_descent, m.hhea_line_gap, m.units_per_em);
                let (row, table) = (res.excel_row_metrics(name).map(|m| key(&m)), office_font_face(name, false, false).map(|m| key(&m)));
                if row != table {
                    wrong.push(format!("{kind}: {name}: Excel's row by {row:?}, Office's table {table:?}"));
                }
                for bold in [false, true] {
                    // (Word for Mac draws a document's typeface the Mac lacks with its own copy of an Office typeface: any face of the table, #400 item 5.)
                    let table = if kind == DOCX && cfg!(target_os = "macos") { office_face_decoration_metrics(name, bold).or_else(|| office_decoration_metrics(name, bold)) } else { office_decoration_metrics(name, bold) };
                    let (got, want) = (res.decoration_metrics(name, bold), table);
                    if format!("{got:?}") != format!("{want:?}") {
                        wrong.push(format!("{kind}: {name} (bold {bold}): the underline of {got:?}, wanted {want:?}"));
                    }
                }
                if let Some(japanese) = res.is_japanese_typeface(name) {
                    wrong.push(format!("{kind}: {name}: its file says Japanese {japanese}"));
                }
                if let Some(at) = (6..40).find(|&p| res.has_bitmaps_at(name, p)) {
                    wrong.push(format!("{kind}: {name}: bitmaps at {at}"));
                }
                let wanted = if office_font_face(name, false, false).is_some() { name } else { "Drawn" };
                let line = res.line_typeface(Some(name), "Drawn");
                if line != wanted {
                    wrong.push(format!("{kind}: {name}: the line of a shape is {line}'s, wanted {wanted}'s"));
                }
            }
            wrong
        }));
    }
    report("the metrics of a typeface this PC lacks", wrong);
}

/// T03: the other door to the fonts (`metafile_fonts`): the text of an EMF picture, and GDI's metrics of a sheet's rows on the systems with no GDI.
fn t03_files() {
    let mut s = Scenario::open(&workbook("Zzqx Foo"));
    let mut wrong = Vec::new();
    for (name, _) in missing(&mut s) {
        if metafile_fonts::face_file(name).is_some() {
            wrong.push(format!("{name}: the file of another typeface"));
        }
        let (got, want) = (metafile_fonts::metrics(name, false, false), office_metrics(name).map(|(a, d)| (f64::from(a), f64::from(d))));
        if got != want {
            wrong.push(format!("{name}: the text of a picture by {got:?}, wanted {want:?}"));
        }
    }
    let known = if cfg!(target_os = "linux") { "Liberation Sans" } else { "Arial" };
    assert!(metafile_fonts::face_file("Zzqx Foo").is_none() && metafile_fonts::face_file(known).is_some(), "the fonts are handed over");
    report("the files of typefaces this PC lacks", wrong);
}

/// T04: Word's superscript and subscript, their size and how far they are raised: the table's where Office ships the typeface (Segoe UI 24 pt: 9.0 and 2.0 pt in Word's XPS,
/// `tasks/doc/requests/2026-11-16-192-rise-result.md`), those of any missing typeface for the others.
fn t04_rise() {
    let names = missing(&mut Scenario::open(&document("Zzqx Foo", 21, "superscript")));
    let mut wrong = Vec::new();
    for (half_points, vert) in [(21, "superscript"), (48, "superscript"), (48, "subscript")] {
        for (name, like) in names.iter().filter(|(n, _)| !word_names_a_stand_in(n)) {
            let (_, size, up) = document_measures(&document(word_like(like), half_points, vert));
            let (_, got_size, got_up) = document_measures(&document(name, half_points, vert));
            let (want_size, want_up) = match (*name, half_points, vert) {
                ("Segoe UI", 48, "superscript") => (got_size, 9.0),
                ("Segoe UI", 48, "subscript") => (got_size, -2.0),
                (n, ..) if office_font_face(n, false, false).is_some() => continue,
                _ => (size, up),
            };
            if (got_size - want_size).abs() > 0.05 || (got_up - want_up).abs() > 0.13 {
                wrong.push(format!("{name} {} pt {vert}: {got_size} pt raised {got_up:.2}, wanted {want_size} and {want_up:.2}", half_points as f32 / 2.0));
            }
        }
    }
    report("Word's superscript and subscript", wrong);
}

/// T05: the pitch of a document's lines: the table's where Office ships the typeface, that of any missing typeface (Word's Cambria, K0275 section 7) for the others. Not Microsoft YaHei and JhengHei
/// where they are missing (a document keeps today's drawing of them, and the table does not have them), nor #446's rows the table does not have (they are drawn with a typeface of the same
/// widths, whose line it is).
fn t05_pitch() {
    let names = missing(&mut Scenario::open(&document("Zzqx Foo", 21, "superscript")));
    let mut wrong = Vec::new();
    for half_points in [21, 48] {
        let size = half_points as f32 / 2.0;
        for (name, like) in names.iter().filter(|(n, _)| !n.starts_with("Microsoft") && !word_names_a_stand_in(n) && (!ISSUE_446.contains(n) || office_font_face(n, false, false).is_some())) {
            let (got, ..) = document_measures(&document(name, half_points, "superscript"));
            let (pitch, ..) = document_measures(&document(word_like(like), half_points, "superscript"));
            let table = if WORD_LACKS.contains(name) { "Cambria" } else { name };
            let want = office_font_face(table, false, false).map_or(pitch, |m| { let (ascent, descent, gap) = m.word_line(); (ascent + descent + gap) * size });
            if (got - want).abs() > 0.25 {
                wrong.push(format!("{name} {size} pt: a line of {got:.2} pt, wanted {want:.2}"));
            }
        }
    }
    report("the lines of a document", wrong);
}

/// The heights of the workbook's first five rows, in points.
fn rows(file: &str) -> Vec<f32> {
    let mut s = Scenario::open(file);
    s.with(|e, _| ibis_doc_model::sheet_calc::sheet_of_slide(e.slide()).expect("a sheet").rows[..5].iter().map(|r| *r as f32 / ibis_doc_model::EMU_PER_POINT as f32).collect())
}

/// T06: the rows Excel fits to a cell in a typeface the PC lacks: as any missing typeface's.
fn t06_rows() {
    let names = missing(&mut Scenario::open(&workbook("Zzqx Foo")));
    let mut wrong = Vec::new();
    for (name, like) in names.into_iter().filter(|(n, _)| office_font_face(n, false, false).is_none()) {
        let (got, want) = (rows(&workbook(name)), rows(&workbook(like)));
        if got.iter().zip(&want).any(|(a, b)| (a - b).abs() > 0.05) {
            wrong.push(format!("{name}: rows of {got:?} pt, wanted {want:?} ({like})"));
        }
    }
    report("the rows of a sheet", wrong);
}

/// T07: what a typeface the PC lacks is drawn with, and its widths: as any missing typeface (PowerPoint: Calibri, Excel: Arial, and their Gothic for the names 0.8.12 took for East Asian ones; Word, for
/// a typeface a PC with Office lacks too: Cambria, its East Asian text aside, whatever the name: K0275 section 7). Not #446's rows: their drawing is meant.
fn t07_drawn() {
    let text = "Hamburg 0123456789 fi (A) ";
    let mut wrong = Vec::new();
    let kinds = [(document("Zzqx Foo", 21, "superscript"), ["Cambria", "Times New Roman"]), (presentation("Zzqx Foo"), ["Calibri", "Carlito"]), (workbook("Zzqx Foo"), ["Arial", "Liberation Sans"])];
    for (file, latin) in kinds {
        let word = file.ends_with(".docx");
        let mut s = Scenario::open(&file);
        let names = missing(&mut s);
        wrong.extend(s.with(move |e, _| {
            let res = &e.resources;
            let mut wrong = Vec::new();
            for (name, like) in names.into_iter().filter(|(n, _)| !ISSUE_446.contains(n) && !(word && (OFFICE_PC.contains(n) || word_names_a_stand_in(n)))) {
                let like = if word { word_like(like) } else { like };
                let font = |n: &str, bold: bool, italic: bool| res.font(&TextStyle { font: Some(n.into()), font_size: 1100, bold, italic, ..TextStyle::default() });
                for (bold, italic) in [(false, false), (true, false), (false, true)] {
                    let (got, want) = (font(name, bold, italic), font(like, bold, italic));
                    if like == "Zzqx Foo" && !(word && !cfg!(windows)) {
                        assert!(latin.contains(&want.family.as_ref()), "an invented typeface is drawn with {}", want.family);
                    }
                    let (a, b) = (res.text_width(text, &got, 100.0), res.text_width(text, &want, 100.0));
                    if got.family != want.family || got.weight != want.weight || (a - b).abs() > 0.01 {
                        wrong.push(format!("{latin:?}: {name} (bold {bold}, italic {italic}): {} {:?}, {a:.1} wide; wanted {} {:?}, {b:.1} ({like})", got.family, got.weight, want.family, want.weight));
                    }
                }
                let digits = |n: &str| res.substitute_scale(Some(n), &font(n, false, false));
                if (digits(name) - digits(like)).abs() > 0.001 {
                    wrong.push(format!("{latin:?}: {name}: its digits at {} of their size, wanted {}", digits(name), digits(like)));
                }
            }
            wrong
        }));
    }
    report("the typeface drawn and its widths", wrong);
}

/// Every character of the PDF of `file`, with its place, and the names of the fonts the PDF holds (without the tag of a subset).
fn pdf(file: &str) -> (Vec<(char, [f32; 4])>, std::collections::BTreeSet<String>) {
    use ibis_office_pdf::ibis_pdf::{PdfContainer, interpret};
    let bytes = std::fs::read(repo_root().join(file)).expect("the file");
    let name = std::path::Path::new(file).file_stem().and_then(|n| n.to_str()).expect("a name").to_string();
    let dir = repo_root().join("target/scenario-input/k0273m-pdf");
    std::fs::create_dir_all(&dir).expect("the folder");
    let args = crate::parse_args_from(vec!["--export".into(), "pdf".into(), file.into()]).expect("arguments");
    let options = crate::export_options(&args, crate::export::Format::Pdf, dir.clone(), name.clone(), Some(file.into()), &bytes).expect("options");
    let presentation = ibis_formats::read(&bytes).expect("a file");
    std::thread::Builder::new().stack_size(32 << 20).spawn(move || crate::export::export(presentation, &options)).expect("a thread").join().expect("the export").expect("a PDF");
    let written = std::fs::read(dir.join(format!("{name}.pdf"))).expect("the PDF");
    let fonts = String::from_utf8_lossy(&written)
        .split("/BaseFont")
        .skip(1)
        .filter_map(|rest| rest.trim_start().strip_prefix('/')?.split(|c: char| c.is_whitespace() || "/<>[]()".contains(c)).next().map(|n| n.split_once('+').map_or(n, |(_, n)| n).to_string()))
        .collect();
    let mut container = PdfContainer::from_bytes(written).expect("a PDF");
    let mut chars = Vec::new();
    interpret::visit_export_scenes(&mut container, |scene| {
        chars.extend(scene.text_index.chars.iter().filter(|c| !c.ch.is_whitespace()).map(|c| (c.ch, [c.rect_pt.x0, c.rect_pt.y0, c.rect_pt.x1, c.rect_pt.y1])));
        Ok(())
    })
    .expect("the PDF is read");
    (chars, fonts)
}

/// T08: the cells, the text box and the chart of a sheet and the text of a slide, in the PDF: every character where it is for any missing typeface, and
/// the PDF holds the same fonts.
fn t08_pdf() {
    let names = missing(&mut Scenario::open(&workbook("Zzqx Foo")));
    let mut wrong = Vec::new();
    for (name, like) in names.into_iter().filter(|(n, _)| !ISSUE_446.contains(n) && office_font_face(n, false, false).is_none()) {
        for (what, make) in [("sheet", workbook as fn(&str) -> String), ("slide", presentation as fn(&str) -> String)] {
            let ((got, got_fonts), (want, want_fonts)) = (pdf(&make(name)), pdf(&make(like)));
            assert!(!want_fonts.is_empty(), "{what}: the names of the PDF's fonts are read");
            if got_fonts != want_fonts {
                wrong.push(format!("{what} in {name}: the PDF holds {got_fonts:?}, wanted {want_fonts:?} ({like})"));
            }
            let text = |v: &[(char, [f32; 4])]| v.iter().map(|c| c.0).collect::<String>();
            assert!(want.len() > 10, "{what}: {:?}", text(&want));
            assert!(what == "slide" || ["Titleofchart", "Boxtwo456", "February", "Plain123"].iter().all(|w| text(&want).contains(w)), "the sheet's parts are drawn: {}", text(&want));
            let elsewhere = |(a, b): &(&(char, [f32; 4]), &(char, [f32; 4]))| a.0 != b.0 || a.1.iter().zip(&b.1).any(|(x, y)| (x - y).abs() > 0.05);
            let moved = got.iter().zip(&want).filter(elsewhere).count();
            if got.len() != want.len() || moved > 0 {
                let first = got.iter().zip(&want).find(elsewhere);
                wrong.push(format!("{what} in {name}: {moved} of {} characters elsewhere, the first {first:?} ({like})", want.len()));
            }
        }
    }
    report("the characters of the PDF", wrong);
}

/// T09: a name that is another name of a typeface this PC has, or one 0.8.12's table gave a typeface to, keeps that typeface's metrics.
fn t09_same_typeface() {
    let pairs: &'static [(&'static str, &'static str)] = if cfg!(target_os = "macos") {
        &[("ヒラギノ角ゴシック", "Hiragino Sans"), ("ヒラギノ明朝 ProN", "Hiragino Mincho ProN"), ("Yu Gothic", "YuGothic")] // i18n-ok（フォント名）
    } else if cfg!(windows) {
        &[("游ゴシック", "Yu Gothic"), ("ＭＳ 明朝", "MS Mincho"), ("メイリオ", "Meiryo"), ("Helvetica", "Arial"), ("Times", "Times New Roman")] // i18n-ok（フォント名）
    } else {
        &[("Arial", "Liberation Sans"), ("Times New Roman", "Liberation Serif"), ("Helvetica", "Liberation Sans")]
    };
    let mut wrong = Vec::new();
    for file in [document("Zzqx Foo", 21, "superscript"), workbook("Zzqx Foo"), presentation("Zzqx Foo")] {
        let mut s = Scenario::open(&file);
        let here = s.with(|e, _| e.resources.text_system().all_font_names());
        wrong.extend(s.with(move |e, _| {
            let mut wrong = Vec::new();
            for (name, own) in pairs.iter().filter(|(a, b)| here.iter().any(|h| h == a || h == b)) {
                let key = |n: &str| e.resources.win_row_metrics(n).map(|m| (m.win_ascent, m.win_descent, m.units_per_em));
                if key(name).is_none() || key(name) != key(own) {
                    wrong.push(format!("{name}: {:?}, {own}: {:?}", key(name), key(own)));
                }
            }
            wrong
        }));
    }
    report("the other names of a typeface", wrong);
}

/// `file` (a document or a presentation made here) with a font of its own for typeface `name`: the file of IBM Plex Sans (OFL, the app's own), as a document's obfuscated part (ECMA-376 Part 1
/// 17.8.1, with a key of zeros) or as a presentation's `p:embeddedFontLst`.
fn with_own_font(file: &str, name: &str) -> String {
    let data = std::fs::read(repo_root().join("crates/ibis-office-app/fonts/IBMPlexSans-Regular.ttf")).expect("a font the app has");
    let mut package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(repo_root().join(file)).expect("the file")).expect("a package");
    let font = format!("{OD}/font");
    if file.ends_with(".docx") {
        package.add_relationship("word/document.xml", &format!("{OD}/fontTable"), "fontTable.xml", false).expect("a relationship");
        package.set_bytes("word/fontTable.xml", b"<w:fonts/>".to_vec());
        let id = package.add_relationship("word/fontTable.xml", &font, "fonts/font1.odttf", false).expect("a relationship");
        package.set_bytes("word/fonts/font1.odttf", data);
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let table = format!(r#"<w:fonts xmlns:w="{w}" xmlns:r="{OD}"><w:font w:name="{name}"><w:charset w:val="00"/><w:family w:val="swiss"/><w:embedRegular r:id="{id}" w:fontKey="{{00000000-0000-0000-0000-000000000000}}"/></w:font></w:fonts>"#);
        package.set_bytes("word/fontTable.xml", table.into_bytes());
    } else {
        let part = "ppt/presentation.xml";
        let id = package.add_relationship(part, &font, "fonts/font1.fntdata", false).expect("a relationship");
        package.set_bytes("ppt/fonts/font1.fntdata", data);
        let xml = String::from_utf8(package.read(part).expect("the presentation")).expect("XML");
        let list = format!(r#"<p:embeddedFontLst><p:embeddedFont><p:font typeface="{name}"/><p:regular xmlns:r="{OD}" r:id="{id}"/></p:embeddedFont></p:embeddedFontLst>"#);
        let at = xml.find("<p:notesSz").and_then(|i| xml[i..].find("/>").map(|j| i + j + 2)).unwrap_or_else(|| xml.find("</p:presentation>").expect("the end"));
        package.set_bytes(part, format!("{}{list}{}", &xml[..at], &xml[at..]).into_bytes());
    }
    let (stem, extension) = file.rsplit_once('.').expect("an extension");
    let out = format!("{stem}-own-font.{extension}");
    write_input(repo_root().join(&out), package.save(ibis_formats::ibis_ooxml::SaveOptions::default()).expect("saved")).expect("write the file");
    out
}

/// T10: the font a file brings with it for a typeface the PC lacks is the one it is drawn with, in a document and a presentation (`Fonts::add_embedded` leaves it out where the typeface is
/// installed, and a stand-in is not the typeface).
fn t10_embedded() {
    let names = missing(&mut Scenario::open(&presentation("Zzqx Foo")));
    let mut wrong = Vec::new();
    for name in ["Zzqx Foo"].into_iter().chain(names.into_iter().map(|n| n.0)) {
        for file in [document(name, 21, "superscript"), presentation(name)] {
            let mut s = Scenario::open(&with_own_font(&file, name));
            let family = s.with(move |e, _| e.resources.font(&TextStyle { font: Some(name.into()), ..TextStyle::default() }).family);
            let same = family.as_ref() == "IBM Plex Sans";
            assert!(same || name != "Zzqx Foo", "{file}: the font of the file is not read: {family}");
            if !same {
                wrong.push(format!("{file}: {name} is drawn with {family}, not with the font of the file"));
            }
        }
    }
    report("the fonts of the files", wrong);
}

/// T12: 不足しているフォント of the panel フォントの置換 names every typeface the PC lacks, a stand-in or not (its own path to the table: `is_presentation_font_available`), with a weight in the
/// name too; not a typeface the PC has under another name, nor one 0.8.12 already took for there (Helvetica where Arial is).
fn t12_missing_list() {
    let names = missing(&mut Scenario::open(&presentation("Zzqx Foo")));
    let listed = |name: &str| {
        let mut s = Scenario::open(&presentation(name));
        let (used, list) = s.with(|e, _| (crate::shell::replace_fonts::presentation_used_fonts(e.presentation()), e.missing_fonts()));
        assert!(used.iter().any(|f| f == name), "the slides use {name}: {used:?}");
        list.iter().any(|f| f == name)
    };
    let mut wrong = Vec::new();
    for name in ["Zzqx Foo"].into_iter().chain(names.iter().map(|n| n.0)) {
        for name in [name.to_string(), format!("{name} Light")] {
            if !listed(&name) {
                wrong.push(format!("{name} is not on this PC and not in the list"));
            }
        }
    }
    let here = Scenario::open(&presentation("Zzqx Foo")).with(|e, _| e.resources.text_system().all_font_names());
    let there = [
        ("游ゴシック", ["Yu Gothic", "YuGothic"]), // i18n-ok（フォント名）
        ("ＭＳ 明朝", ["MS Mincho", "ＭＳ 明朝"]), // i18n-ok（フォント名）
        ("ヒラギノ角ゴシック", ["Hiragino Sans", "ヒラギノ角ゴシック"]), // i18n-ok（フォント名）
        ("Helvetica", ["Arial", "Liberation Sans"]),
        ("Times", ["Times New Roman", "Times"]),
        ("Arial", ["Arial", "Liberation Sans"]),
    ];
    let there: Vec<&str> = there.iter().filter(|(_, own)| own.iter().any(|o| here.iter().any(|h| h == o))).map(|x| x.0).collect();
    assert!(there.len() >= 2, "{there:?}");
    for name in there {
        if listed(name) {
            wrong.push(format!("{name} is on this PC and in the list"));
        }
    }
    report("the list of missing fonts", wrong);
}

/// T13: a new workbook and a new presentation of the Chinese screens (#434: DengXian, Microsoft JhengHei), on a PC without the typeface: their Chinese text is all in the PDF, and not in
/// the typefaces that stand in for a Japanese one (ＭＳ ゴシック, 游ゴシック; what the system itself picks for a letter is left to it). A typeface this PC has is written
/// with a word after its name: no PC has it, and it is taken for Chinese by the same words of its name.
fn t13_chinese_files() {
    let here = Scenario::open(&presentation("Zzqx Foo")).with(|e, _| e.resources.text_system().all_font_names());
    let mut wrong = Vec::new();
    for (locale, own, text) in [("zh-Hans", "DengXian", "中文表格你们说这门课很难骨直角"), ("zh-Hant", "Microsoft JhengHei", "中文表格你們說這門課很難骨直角")] { // i18n-ok（試験の文字）
        let has = here.iter().any(|h| h == own || SAME.iter().any(|(a, b)| *a == own && b == h));
        let name = if has { format!("{own} Zzqx") } else { own.to_string() };
        for (kind, part, extension) in [(ibis_formats::Kind::Workbook, "xl/worksheets/sheet1.xml", "xlsx"), (ibis_formats::Kind::Presentation, "ppt/slides/slide1.xml", "pptx")] {
            let mut package = ibis_formats::ibis_ooxml::Package::open(ibis_formats::blank_file_for_locale(kind, locale).expect("a new file")).expect("a package");
            let parts: Vec<String> = package.names().map(str::to_string).filter(|p| p.ends_with(".xml")).collect();
            let mut named = false;
            for p in parts {
                let xml = String::from_utf8(package.read(&p).expect("a part")).expect("XML");
                named |= xml.contains(own);
                let mut xml = xml.replace(own, &name);
                if p == part {
                    let before = xml.clone();
                    xml = if extension == "xlsx" {
                        let row = format!(r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>{text}</t></is></c></row></sheetData>"#);
                        xml.replacen("<sheetData></sheetData>", &row, 1)
                    } else {
                        xml.replacen("<a:endParaRPr", &format!(r#"<a:r><a:rPr lang="{locale}"/><a:t>{text}</a:t></a:r><a:endParaRPr"#), 1)
                    };
                    assert_ne!(xml, before, "{p}: the text is put in");
                }
                package.set_bytes(&p, xml.into_bytes());
            }
            assert!(named, "a new {extension} of {locale} names {own}");
            let file = format!("target/scenario-input/k0273m-new-{locale}.{extension}");
            write_input(repo_root().join(&file), package.save(ibis_formats::ibis_ooxml::SaveOptions::default()).expect("saved")).expect("write the file");
            let (chars, fonts) = pdf(&file);
            eprintln!("k0273m: {file} in {name}: {fonts:?}");
            let lost: String = text.chars().filter(|c| !chars.iter().any(|(d, _)| d == c)).collect();
            if !lost.is_empty() {
                wrong.push(format!("{file}: {lost} not in the PDF"));
            }
            if let Some(japanese) = fonts.iter().find(|f| ["MS-", "YuGothic-", "YuMincho", "Meiryo", "HiraginoSans", "NotoSansJP"].iter().any(|j| f.starts_with(j))).filter(|_| cfg!(windows)) {
                wrong.push(format!("{file}: drawn in {japanese}"));
            }
        }
    }
    report("the Chinese files", wrong);
}
