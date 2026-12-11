// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! New, empty files (ファイル > 新規作成): the smallest packages Office opens,
//! written here (not copied from Office's templates), for the editor to
//! open as it opens a file, so a new file saves as an opened one does.

use crate::{Error, Kind};

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// An empty file of `kind`.
pub fn blank_file(kind: Kind) -> Result<Vec<u8>, Error> {
    blank_file_for(kind, false)
}

/// An empty file of `kind` for a user whose UI runs right to left (Hebrew, Arabic; K0129 Q2): a document's paragraphs run right to left (`w:bidi` in the defaults of its paragraphs).
/// A workbook's sheet runs right to left (`sheetView/@rightToLeft`), a presentation's paragraphs do (`a:pPr/@rtl` in its master's text styles).
pub fn blank_file_for(kind: Kind, right_to_left: bool) -> Result<Vec<u8>, Error> {
    match kind {
        Kind::Document => zip(&blank_docx_parts(right_to_left, true)),
        Kind::Workbook => crate::csv::blank_workbook_for(right_to_left),
        Kind::Presentation => crate::new_file::new_presentation_for(right_to_left),
        Kind::Pdf => Ok(b"%PDF-1.4\n%%EOF\n".to_vec()),
        // A drawing has no package of its own to start from here (the `.vsdx` is written from the diagram): a blank document stands for the file's source, as a PDF's does.
        Kind::Diagram => zip(&blank_docx_parts(false, true)),
    }
}

/// The empty document a Markdown text is built on (K0188): the same as [`blank_file`]'s, but its Normal style is left aligned. Markdown has no justified text of its own (a paragraph says
/// `{align=justify}` when the writer means it), and the new-document template's Normal (`w:jc both`, the Japanese Word default) is not what a `.md` means. The one template of every way to open Markdown.
pub fn blank_markdown_file() -> Result<Vec<u8>, Error> {
    zip(&blank_docx_parts(false, false))
}

/// The parts of an empty Word document: one empty paragraph on an A4 page
/// with Word's Japanese defaults (margins 35 mm top and 30 mm elsewhere, a
/// line grid of 18 pt, 10.5 pt text in 游明朝).
fn blank_docx_parts(right_to_left: bool, justified: bool) -> Vec<(&'static str, String)> {
    let content_types = format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/><Override PartName="/word/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/></Types>"#
    );
    let package_rels = format!(r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/></Relationships>"#);
    let document_rels = format!(
        r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{REL}/settings" Target="settings.xml"/><Relationship Id="rId3" Type="{REL}/theme" Target="theme/theme1.xml"/></Relationships>"#
    );
    let document = format!(
        r#"{XML}<w:document xmlns:w="{W}" xmlns:r="{R}"><w:body><w:p/><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1985" w:right="1701" w:bottom="1701" w:left="1701" w:header="851" w:footer="992" w:gutter="0"/><w:cols w:space="425"/><w:docGrid w:type="lines" w:linePitch="360"/></w:sectPr></w:body></w:document>"#
    );
    let ppr_default = if right_to_left { "<w:pPrDefault><w:pPr><w:bidi/></w:pPr></w:pPrDefault>" } else { "<w:pPrDefault/>" };
    let jc = if justified { r#"<w:jc w:val="both"/>"# } else { "" };
    let styles = format!(
        r#"{XML}<w:styles xmlns:w="{W}"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="游明朝" w:eastAsia="游明朝" w:hAnsi="游明朝" w:cs="Times New Roman"/><w:kern w:val="2"/><w:sz w:val="21"/><w:szCs w:val="22"/><w:lang w:val="en-US" w:eastAsia="ja-JP" w:bidi="ar-SA"/></w:rPr></w:rPrDefault>{ppr_default}</w:docDefaults><w:style w:type="paragraph" w:default="1" w:styleId="a"><w:name w:val="Normal"/><w:qFormat/><w:pPr><w:widowControl w:val="0"/>{jc}</w:pPr></w:style><w:style w:type="character" w:default="1" w:styleId="a0"><w:name w:val="Default Paragraph Font"/><w:uiPriority w:val="1"/><w:semiHidden/><w:unhideWhenUsed/></w:style><w:style w:type="table" w:default="1" w:styleId="a1"><w:name w:val="Normal Table"/><w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style><w:style w:type="numbering" w:default="1" w:styleId="a2"><w:name w:val="No List"/><w:uiPriority w:val="99"/><w:semiHidden/><w:unhideWhenUsed/></w:style></w:styles>"#
    );
    let settings = format!(
        r#"{XML}<w:settings xmlns:w="{W}"><w:defaultTabStop w:val="840"/><w:displayHorizontalDrawingGridEvery w:val="0"/><w:displayVerticalDrawingGridEvery w:val="2"/><w:characterSpacingControl w:val="compressPunctuation"/><w:compat><w:spaceForUL/><w:balanceSingleByteDoubleByteWidth/><w:doNotLeaveBackslashAlone/><w:ulTrailSpace/><w:doNotExpandShiftReturn/><w:adjustLineHeightInTable/><w:useFELayout/><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat><w:themeFontLang w:val="en-US" w:eastAsia="ja-JP" w:bidi="ar-SA"/></w:settings>"#
    );
    vec![
        ("[Content_Types].xml", content_types),
        ("_rels/.rels", package_rels),
        ("word/document.xml", document),
        ("word/_rels/document.xml.rels", document_rels),
        ("word/styles.xml", styles),
        ("word/settings.xml", settings),
        ("word/theme/theme1.xml", crate::new_file::theme_365()),
    ]
}

fn zip(parts: &[(&str, String)]) -> Result<Vec<u8>, Error> {
    let mut writer = ibis_ooxml::zip::Writer::new();
    for (name, xml) in parts {
        writer.add(name, ibis_ooxml::zip::EntryMeta::default(), xml.as_bytes()).map_err(|e| Error::new(format!("{e}")))?;
    }
    writer.finish().map_err(|e| Error::new(format!("{e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub issue #388 T17: a new document's 禁則処理 is Word's new document's: 標準 (no `w:strictFirstAndLastChars`) and the standard lists
    /// (no `w:noLineBreaksBefore`/`After`). Word 365 16.0.20625's `Documents.Add()`: FarEastLineBreakLevel 0 and a settings part without them
    /// (`scripts/corpus/issue388_word_kinsoku_win.ps1`).
    #[test]
    fn issue388_t17_blank_settings_match_word() {
        let settings = blank_docx_parts(false, true).into_iter().find(|(name, _)| *name == "word/settings.xml").expect("settings.xml").1;
        for element in ["strictFirstAndLastChars", "noLineBreaksBefore", "noLineBreaksAfter"] {
            assert!(!settings.contains(element), "a new document has no w:{element}: {settings}");
        }
        let opened = crate::open(blank_file(Kind::Document).unwrap()).unwrap();
        let flow = opened.presentation.flow.as_deref().expect("a flow document");
        assert!(!flow.strict_first_and_last_chars && flow.no_line_start.is_none() && flow.no_line_end.is_none(), "標準");
    }

    /// A new document opens as a Word document of one empty A4 page, and
    /// typing into it saves and reads back.
    #[test]
    fn blank_document_opens_and_saves() {
        use ibis_doc_model::{Block, Command, Document, FlowCommand, FlowPos};
        let data = blank_file(Kind::Document).unwrap();
        let opened = crate::open(data.clone()).unwrap();
        let flow = opened.presentation.flow.as_deref().expect("a flow document");
        assert_eq!(flow.page.size.width, 11906 * 635);
        assert_eq!(flow.page.size.height, 16838 * 635);
        assert_eq!(flow.body.len(), 1);
        let Block::Paragraph(p) = &flow.body[0] else { panic!("a paragraph") };
        let mut document = Document::new(opened.presentation.clone());
        document.execute(vec![Command::Flow(FlowCommand::InsertText { at: FlowPos::new(p.id, 0), text: "新しい文書".into(), format: None })]).unwrap();
        let saved = opened.source.save(document.presentation(), crate::SaveOptions::default()).unwrap();
        let reread = crate::read(&saved).unwrap();
        let Block::Paragraph(p) = &reread.flow.as_deref().unwrap().body[0] else { panic!("a paragraph") };
        assert_eq!(p.text(), "新しい文書");
        // Saved unchanged: the same file.
        assert_eq!(opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap(), data);
    }

    /// GitHub issue #290 reopen T35: a workbook with no theme part shows Microsoft 365's "Office" colours (Excel 365's `Workbook.Theme.ThemeColorScheme` of one:
    /// 0E2841 E8E8E8 156082 E97132 196B24 0F9ED5 A02B93 4EA72E 467886 96607D, as of a new workbook), not 2013's.
    #[test]
    fn issue290r_t35_no_theme_part() {
        let mut package = ibis_ooxml::Package::open(blank_file(Kind::Workbook).unwrap()).unwrap();
        for rel in package.relationships("xl/workbook.xml").unwrap() {
            if rel.kind.ends_with("/theme") {
                package.remove_relationship("xl/workbook.xml", &rel.id).unwrap();
            }
        }
        package.remove_override("xl/theme/theme1.xml").unwrap();
        package.remove("xl/theme/theme1.xml");
        let opened = crate::open(package.save(ibis_ooxml::SaveOptions::default()).unwrap()).unwrap();
        let book = opened.presentation.workbook.as_ref().expect("a workbook");
        let colour = |name: &str| book.theme_colors.iter().find(|(n, _)| n == name).map(|(_, c)| c.0);
        assert_eq!(colour("dk2"), Some(0x0E2841));
        assert_eq!(colour("accent1"), Some(0x156082));
        assert_eq!(colour("accent6"), Some(0x4EA72E));
        assert_eq!(colour("hlink"), Some(0x467886));
    }

    /// K0129 Q2: a new document of a user whose UI runs right to left has paragraphs that run right to left by default, and keeps them so when saved and read back; for everyone else as before.
    #[test]
    fn a_new_document_runs_right_to_left_in_a_right_to_left_ui() {
        let bidi = |rtl: bool| {
            let opened = crate::open(blank_file_for(Kind::Document, rtl).unwrap()).unwrap();
            let saved = opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap();
            let flow = crate::read(&saved).unwrap().flow.clone().unwrap();
            flow.styles.defaults_para.bidi.unwrap_or(false)
        };
        assert!(bidi(true));
        assert!(!bidi(false));
        assert_eq!(blank_file_for(Kind::Document, false).unwrap(), blank_file(Kind::Document).unwrap());
    }

    /// K0129 Q2: a new workbook of a right-to-left UI has a sheet that runs right to left (column A at the right: `sheetView/@rightToLeft`), kept when saved; a new deck's text styles
    /// run right to left and start at the right; for everyone else as before.
    #[test]
    fn a_new_workbook_and_deck_run_right_to_left_in_a_right_to_left_ui() {
        let sheet_rtl = |rtl: bool| {
            let opened = crate::open(blank_file_for(Kind::Workbook, rtl).unwrap()).unwrap();
            let saved = opened.source.save(&opened.presentation, crate::SaveOptions::default()).unwrap();
            let slide = &crate::read(&saved).unwrap().slides[0];
            let ibis_doc_model::ShapeKind::Sheet(sheet) = &slide.shapes[0].kind else { panic!("a sheet") };
            sheet.right_to_left
        };
        assert!(sheet_rtl(true));
        assert!(!sheet_rtl(false));
        let master = |rtl: bool| {
            let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(blank_file_for(Kind::Presentation, rtl).unwrap())).unwrap();
            let entry = archive.entries().iter().find(|e| e.name == "ppt/slideMasters/slideMaster1.xml").unwrap();
            String::from_utf8(archive.read(entry).unwrap()).unwrap()
        };
        let (rtl, ltr) = (master(true), master(false));
        assert!(rtl.contains("<p:bodyStyle><a:lvl1pPr") && rtl.contains("rtl=\"1\"") && !rtl.contains("rtl=\"0\""));
        assert!(!ltr.contains("rtl=\"1\""));
        assert_eq!(blank_file_for(Kind::Presentation, false).unwrap(), blank_file(Kind::Presentation).unwrap());
        for kind in [Kind::Workbook, Kind::Presentation] {
            assert!(crate::open(blank_file_for(kind, true).unwrap()).is_ok());
        }
    }

    /// A new workbook opens with one empty sheet.
    #[test]
    fn blank_workbook_opens() {
        let opened = crate::open(blank_file(Kind::Workbook).unwrap()).unwrap();
        assert_eq!(opened.presentation.slides.len(), 1);
    }

    /// GitHub issue #290: a new document of the three kinds carries Microsoft 365's "Office" theme (Aptos, accent1 156082), the file says Aptos, and
    /// it opens and saves unchanged.
    #[test]
    fn new_files_have_the_microsoft_365_theme() {
        for (kind, part) in [(Kind::Document, "word/theme/theme1.xml"), (Kind::Workbook, "xl/theme/theme1.xml"), (Kind::Presentation, "ppt/theme/theme1.xml")] {
            let data = blank_file(kind).unwrap();
            let archive = ibis_ooxml::zip::Archive::new(std::sync::Arc::from(data.clone())).unwrap();
            let entry = archive.entries().iter().find(|e| e.name == part).unwrap_or_else(|| panic!("{part}"));
            let theme = String::from_utf8(archive.read(entry).unwrap()).unwrap();
            assert!(theme.contains(r#"<a:latin typeface="Aptos Display""#) && theme.contains(r#"<a:latin typeface="Aptos""#), "{part}");
            assert!(theme.contains("156082") && theme.contains("0E2841") && !theme.contains("4472C4"), "{part}");
            let opened = crate::open(data).unwrap();
            assert!(!opened.presentation.slides.is_empty());
        }
    }
}
