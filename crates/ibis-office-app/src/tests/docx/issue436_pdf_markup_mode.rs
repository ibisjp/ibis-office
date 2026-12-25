// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #436: reflect DOCX screen markup display mode (`All`/`Simple`/`None`/`Original`)
//! and reviewer filter (`shown_reviewers`) in PDF export, desktop print (`pdf_job(true)`),
//! Web PDF export (`pdf_job(false)`), and CLI (`--markup-mode`, `--markup-reviewer`, `--markup-no-reviewers`).
//! Test design: `tasks/doc/test-design/issue-436-docx-pdf-no-markup.md` (T01-T11; T12 is verified via `ibis-doc-service`).
//! Also includes `#438` T08 PDF non-regression (formatting marks `¶` never appear in exported PDFs).

use ibis_office_pdf::ibis_pdf::{CharBox, DisplayCmd, PdfRect};
use ibis_office_render::markup_view::MarkupDisplayMode;
use ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub(crate) struct PdfPage {
    pub(crate) panes: Vec<PdfRect>,
    pub(crate) vbars: Vec<PdfRect>,
    pub(crate) hlines: Vec<PdfRect>,
    pub(crate) chars: Vec<CharBox>,
}

impl PdfPage {
    pub(crate) fn text(&self) -> String {
        self.chars.iter().map(|c| c.ch).collect()
    }
}

fn is_grey_pane(rgba: Option<[u8; 4]>) -> bool {
    rgba.is_some_and(|c| c[3] > 0 && (240..=244).contains(&c[0]) && (240..=244).contains(&c[1]) && (240..=244).contains(&c[2]))
}

pub(crate) fn read_pdf(pdf: &[u8]) -> Vec<PdfPage> {
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    let page_count = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("collect PDF pages").len();
    let mut pages = Vec::with_capacity(page_count);
    for page_index in 0..page_count {
        let scene = ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, page_index).expect("interpret PDF page");
        let mut panes = Vec::new();
        let mut vbars = Vec::new();
        let mut hlines = Vec::new();
        for cmd in &scene.display_list {
            let (rect, fill, stroke) = match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba } => (*rect, *fill_rgba, None),
                DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. } => (*bounds, *fill_rgba, *stroke_rgba),
                _ => continue,
            };
            let r = PdfRect {
                x0: rect.x0.min(rect.x1),
                y0: rect.y0.min(rect.y1),
                x1: rect.x0.max(rect.x1),
                y1: rect.y0.max(rect.y1),
            };
            if is_grey_pane(fill) && r.height() > 100.0 && r.width() > 30.0 {
                panes.push(r);
            } else if fill.or(stroke).is_some() {
                // Revision margin bars sit in the left margin (x0 < 65 pt; body starts at 72 pt = 1440 twips) and span a line (>= 8 pt tall).
                // Restricting x0 < 65 pt avoids counting outlined vertical glyph strokes (`i`, `l`, etc.) drawn in the body area.
                if r.x0 < 65.0 && r.height() >= 8.0 && r.width() <= 3.0 {
                    vbars.push(r);
                } else if r.width() >= 12.0 && r.height() <= 1.8 {
                    // Strikethrough / insertion underline bars span at least a word (>= 12 pt wide) and are thin strokes.
                    hlines.push(r);
                }
            }
        }
        pages.push(PdfPage { panes, vbars, hlines, chars: scene.text_index.chars });
    }
    pages
}

pub(crate) fn build_docx(body_xml: &str, comments_xml: Option<&str>, bg_hex: Option<&str>) -> Vec<u8> {
    let mut ct = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
  <Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/>"#,
    );
    if comments_xml.is_some() {
        ct.push_str(r#"<Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/>"#);
    }
    ct.push_str("</Types>");

    let root_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="{R_NS}/officeDocument" Target="word/document.xml"/>
</Relationships>"#
    );
    let mut doc_rels = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rIdStyles" Type="{R_NS}/styles" Target="styles.xml"/>
  <Relationship Id="rIdSettings" Type="{R_NS}/settings" Target="settings.xml"/>"#
    );
    if comments_xml.is_some() {
        doc_rels.push_str(&format!(r#"<Relationship Id="rIdComments" Type="{R_NS}/comments" Target="comments.xml"/>"#));
    }
    doc_rels.push_str("</Relationships>");

    let styles = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="{W_NS}">
  <w:docDefaults>
    <w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Yu Gothic" w:cs="Calibri"/><w:sz w:val="22"/><w:szCs w:val="22"/></w:rPr></w:rPrDefault>
    <w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault>
  </w:docDefaults>
  <w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
</w:styles>"#
    );
    let settings = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:settings xmlns:w="{W_NS}">
  <w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/></w:compat>
</w:settings>"#
    );
    let bg = bg_hex.map(|hex| format!(r#"<w:background w:color="{hex}"/>"#)).unwrap_or_default();
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}">
  {bg}
  <w:body>
    {body_xml}
    <w:sectPr>
      <w:pgSz w:w="11906" w:h="16838"/>
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="708" w:footer="708" w:gutter="0"/>
    </w:sectPr>
  </w:body>
</w:document>"#
    );

    let mut zip = ZipWriter::new();
    zip.add("[Content_Types].xml", EntryMeta::default(), ct.as_bytes()).unwrap();
    zip.add("_rels/.rels", EntryMeta::default(), root_rels.as_bytes()).unwrap();
    zip.add("word/_rels/document.xml.rels", EntryMeta::default(), doc_rels.as_bytes()).unwrap();
    zip.add("word/styles.xml", EntryMeta::default(), styles.as_bytes()).unwrap();
    zip.add("word/settings.xml", EntryMeta::default(), settings.as_bytes()).unwrap();
    zip.add("word/document.xml", EntryMeta::default(), document.as_bytes()).unwrap();
    if let Some(comments) = comments_xml {
        zip.add("word/comments.xml", EntryMeta::default(), comments.as_bytes()).unwrap();
    }
    zip.finish().unwrap()
}

pub(crate) fn tracked_doc_single() -> Vec<u8> {
    let body = r#"
    <w:p>
      <w:r><w:t xml:space="preserve">KeepPrefix </w:t></w:r>
      <w:del w:id="1" w:author="Alice" w:date="2026-12-14T00:00:00Z"><w:r><w:delText>DeletedWord</w:delText></w:r></w:del>
      <w:r><w:t xml:space="preserve"> </w:t></w:r>
      <w:ins w:id="2" w:author="Alice" w:date="2026-12-14T00:00:00Z"><w:r><w:t>InsertedWord</w:t></w:r></w:ins>
      <w:r><w:t xml:space="preserve"> </w:t></w:r>
      <w:commentRangeStart w:id="0"/>
      <w:r><w:t>CommentedSpan</w:t></w:r>
      <w:commentRangeEnd w:id="0"/>
      <w:r><w:commentReference w:id="0"/></w:r>
    </w:p>"#;
    let comments = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:comments xmlns:w="{W_NS}">
  <w:comment w:id="0" w:author="Alice" w:initials="AL" w:date="2026-12-14T00:00:00Z">
    <w:p><w:r><w:t>AliceCommentText</w:t></w:r></w:p>
  </w:comment>
</w:comments>"#
    );
    build_docx(body, Some(&comments), None)
}

pub(crate) fn tracked_doc_two_reviewers() -> Vec<u8> {
    let body = r#"
    <w:p>
      <w:r><w:t xml:space="preserve">ParaAlice </w:t></w:r>
      <w:del w:id="1" w:author="Alice" w:date="2026-12-14T00:00:00Z"><w:r><w:delText>AliceDel</w:delText></w:r></w:del>
      <w:ins w:id="2" w:author="Alice" w:date="2026-12-14T00:00:00Z"><w:r><w:t>AliceIns</w:t></w:r></w:ins>
      <w:commentRangeStart w:id="0"/>
      <w:r><w:t>AnchorA</w:t></w:r>
      <w:commentRangeEnd w:id="0"/>
      <w:r><w:commentReference w:id="0"/></w:r>
    </w:p>
    <w:p>
      <w:r><w:t xml:space="preserve">ParaBob </w:t></w:r>
      <w:del w:id="3" w:author="Bob" w:date="2026-12-14T00:00:00Z"><w:r><w:delText>BobDel</w:delText></w:r></w:del>
      <w:ins w:id="4" w:author="Bob" w:date="2026-12-14T00:00:00Z"><w:r><w:t>BobIns</w:t></w:r></w:ins>
      <w:commentRangeStart w:id="1"/>
      <w:r><w:t>AnchorB</w:t></w:r>
      <w:commentRangeEnd w:id="1"/>
      <w:r><w:commentReference w:id="1"/></w:r>
    </w:p>"#;
    let comments = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:comments xmlns:w="{W_NS}">
  <w:comment w:id="0" w:author="Alice" w:initials="AL" w:date="2026-12-14T00:00:00Z">
    <w:p><w:r><w:t>AliceNote</w:t></w:r></w:p>
  </w:comment>
  <w:comment w:id="1" w:author="Bob" w:initials="BO" w:date="2026-12-14T00:00:00Z">
    <w:p><w:r><w:t>BobNote</w:t></w:r></w:p>
  </w:comment>
</w:comments>"#
    );
    build_docx(body, Some(&comments), None)
}

fn tracked_doc_special_reviewer() -> Vec<u8> {
    let body = r#"
    <w:p>
      <w:r><w:t xml:space="preserve">SpecialStart </w:t></w:r>
      <w:del w:id="1" w:author="田中 太郎, &quot;QA&quot;" w:date="2026-12-14T00:00:00Z"><w:r><w:delText>SpecialDel</w:delText></w:r></w:del>
      <w:ins w:id="2" w:author="田中 太郎, &quot;QA&quot;" w:date="2026-12-14T00:00:00Z"><w:r><w:t>SpecialIns</w:t></w:r></w:ins>
      <w:commentRangeStart w:id="0"/>
      <w:r><w:t>SpecialSpan</w:t></w:r>
      <w:commentRangeEnd w:id="0"/>
      <w:r><w:commentReference w:id="0"/></w:r>
    </w:p>
    <w:p>
      <w:del w:id="3" w:author="OtherAuthor" w:date="2026-12-14T00:00:00Z"><w:r><w:delText>OtherDel</w:delText></w:r></w:del>
      <w:commentRangeStart w:id="1"/>
      <w:r><w:t>OtherSpan</w:t></w:r>
      <w:commentRangeEnd w:id="1"/>
      <w:r><w:commentReference w:id="1"/></w:r>
    </w:p>"#;
    let comments = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:comments xmlns:w="{W_NS}">
  <w:comment w:id="0" w:author="田中 太郎, &quot;QA&quot;" w:initials="TQ" w:date="2026-12-14T00:00:00Z">
    <w:p><w:r><w:t>SpecialComment</w:t></w:r></w:p>
  </w:comment>
  <w:comment w:id="1" w:author="OtherAuthor" w:initials="OA" w:date="2026-12-14T00:00:00Z">
    <w:p><w:r><w:t>OtherComment</w:t></w:r></w:p>
  </w:comment>
</w:comments>"#
    );
    build_docx(body, Some(&comments), None)
}

pub(crate) fn export_docx_via_cli(docx_bytes: &[u8], tag: &str, cli_args: &[String]) -> Vec<PdfPage> {
    let mut full = vec!["--export".to_string(), "pdf".to_string()];
    full.extend(cli_args.iter().cloned());
    full.push(format!("{tag}.docx"));
    let parsed = crate::parse_args_from(full).expect("CLI args must parse");
    let out_dir = crate::test_support::private_dir(&format!("issue436_{tag}"));
    let options = crate::export_options(&parsed, crate::export::Format::Pdf, out_dir.clone(), tag.to_string(), Some(format!("{tag}.docx")), docx_bytes)
        .expect("export_options");
    let presentation = ibis_formats::read(docx_bytes).expect("read docx");
    crate::export::export(presentation, &options).expect("export pdf");
    let pdf = std::fs::read(out_dir.join(format!("{tag}.pdf"))).expect("read exported pdf");
    read_pdf(&pdf)
}

/// T01: `--markup-mode none` produces clean final PDF (insertions kept, deletions/comments/bars/lines omitted).
fn run_t01_no_markup_pdf_is_clean() {
    let docx = tracked_doc_single();
    let pages = export_docx_via_cli(&docx, "t01_none", &["--markup-mode".into(), "none".into()]);
    assert_eq!(pages.len(), 1);
    let text = pages[0].text();
    assert!(text.contains("KeepPrefix"), "body text kept: {text}");
    assert!(text.contains("InsertedWord"), "inserted text kept in No Markup: {text}");
    assert!(!text.contains("DeletedWord"), "deleted text hidden in No Markup: {text}");
    assert!(!text.contains("AliceCommentText"), "comment text hidden in No Markup: {text}");
    assert!(pages[0].panes.is_empty(), "no grey markup pane in No Markup: {:?}", pages[0].panes);
    assert!(pages[0].vbars.is_empty(), "no revision bars in No Markup: {:?}", pages[0].vbars);
    assert!(pages[0].hlines.is_empty(), "no strikethrough/underline bars in No Markup: {:?}", pages[0].hlines);
}

/// T02: `All`, `Simple`, and `Original` each produce their expected PDF output.
fn run_t02_all_simple_original_pdf_modes() {
    let docx = tracked_doc_single();

    let all = export_docx_via_cli(&docx, "t02_all", &["--print-markup".into(), "--markup-mode".into(), "all".into()]);
    let all_text = all[0].text();
    assert!(all_text.contains("InsertedWord"), "All keeps insertion: {all_text}");
    assert!(all_text.contains("DeletedWord"), "All shows deletion: {all_text}");
    assert!(all_text.contains("AliceCommentText"), "All shows comment: {all_text}");
    assert!(!all[0].panes.is_empty(), "All has markup pane");
    assert!(!all[0].vbars.is_empty(), "All has revision bar");

    let simple = export_docx_via_cli(&docx, "t02_simple", &["--print-markup".into(), "--markup-mode".into(), "simple".into()]);
    let simple_text = simple[0].text();
    assert!(simple_text.contains("InsertedWord"), "Simple keeps insertion: {simple_text}");
    assert!(!simple_text.contains("DeletedWord"), "Simple hides deletion: {simple_text}");
    assert!(!simple[0].vbars.is_empty(), "Simple keeps margin revision bar");

    let original = export_docx_via_cli(&docx, "t02_original", &["--print-markup".into(), "--markup-mode".into(), "original".into()]);
    let orig_text = original[0].text();
    assert!(orig_text.contains("DeletedWord"), "Original shows deleted text as normal text: {orig_text}");
    assert!(!orig_text.contains("InsertedWord"), "Original hides inserted text: {orig_text}");
    assert!(!orig_text.contains("AliceCommentText"), "Original hides comment: {orig_text}");
    assert!(original[0].panes.is_empty(), "Original has no markup pane");
    assert!(original[0].vbars.is_empty(), "Original has no revision bars");
    assert!(original[0].hlines.is_empty(), "Original has no revision lines");
}

/// T03: reviewer filter (`--markup-reviewer Alice`) shows only Alice's markup/comments and filters out Bob's.
fn run_t03_reviewer_filter_in_pdf() {
    let docx = tracked_doc_two_reviewers();
    let pages = export_docx_via_cli(&docx, "t03_alice_only", &["--print-markup".into(), "--markup-reviewer".into(), "Alice".into()]);
    let text = pages[0].text();
    assert!(text.contains("AliceDel"), "Alice deletion shown: {text}");
    assert!(text.contains("AliceIns"), "Alice insertion shown: {text}");
    assert!(text.contains("AliceNote"), "Alice comment shown: {text}");
    assert!(!text.contains("BobDel"), "Bob deletion hidden: {text}");
    assert!(!text.contains("BobNote"), "Bob comment hidden: {text}");
    assert!(text.contains("BobIns"), "Bob insertion remains as plain body text: {text}");
}

/// T06: `--no-print-markup` overrides screen `All` and `Simple` to produce a clean PDF.
fn run_t06_no_print_markup_overrides_all_and_simple() {
    let docx = tracked_doc_single();
    for mode in ["all", "simple"] {
        let pages = export_docx_via_cli(
            &docx,
            &format!("t06_override_{mode}"),
            &["--markup-mode".into(), mode.into(), "--no-print-markup".into()],
        );
        let text = pages[0].text();
        assert!(text.contains("InsertedWord"), "{mode}: insertion kept");
        assert!(!text.contains("DeletedWord"), "{mode}: deletion hidden by --no-print-markup");
        assert!(!text.contains("AliceCommentText"), "{mode}: comment hidden by --no-print-markup");
        assert!(pages[0].panes.is_empty(), "{mode}: pane hidden by --no-print-markup");
        assert!(pages[0].vbars.is_empty(), "{mode}: bars hidden by --no-print-markup");
    }
}

/// T07: standalone CLI without any markup option: the display mode is `All` (as the window's default), but `--export pdf` prints no markup
/// unless `--print-markup` asks for it (K0192 #400, the user's answer d-400-export-comments A; before, the CLI printed all markup).
fn run_t07_standalone_cli_default_is_all() {
    let parsed = crate::parse_args_from(["--export".into(), "pdf".into(), "doc.docx".into()]).expect("parse");
    let opts = crate::export_options(&parsed, crate::export::Format::Pdf, std::path::PathBuf::from("."), "doc".into(), None, &[])
        .expect("export_options");
    assert_eq!(opts.markup_view.mode, MarkupDisplayMode::All);
    assert!(opts.markup_view.shown_reviewers.is_none());
    assert!(!opts.print_markup, "--export pdf prints no markup by default");

    let docx = tracked_doc_single();
    let pages = export_docx_via_cli(&docx, "t07_cli_default", &[]);
    let text = pages[0].text();
    assert!(!text.contains("DeletedWord"), "CLI default leaves the deletions out: {text}");
    assert!(text.contains("InsertedWord"), "CLI default keeps the inserted text (the final document): {text}");
    assert!(!text.contains("AliceCommentText"), "CLI default leaves the comments out: {text}");
    assert!(pages[0].panes.is_empty(), "CLI default draws no markup pane");
}

/// T08: `--markup-mode` accepts all 4 values, rejects invalid or missing values, and docs list all new CLI options.
fn run_t08_cli_markup_mode_validation() {
    for (raw, expected) in [
        ("all", MarkupDisplayMode::All),
        ("simple", MarkupDisplayMode::Simple),
        ("none", MarkupDisplayMode::None),
        ("original", MarkupDisplayMode::Original),
    ] {
        let parsed = crate::parse_args_from(["--export".into(), "pdf".into(), "--markup-mode".into(), raw.into(), "a.docx".into()])
            .unwrap_or_else(|e| panic!("--markup-mode {raw} failed: {e}"));
        let opts = crate::export_options(&parsed, crate::export::Format::Pdf, std::path::PathBuf::from("."), "a".into(), None, &[]).unwrap();
        assert_eq!(opts.markup_view.mode, expected);
    }
    let err = crate::parse_args_from(["--export".into(), "pdf".into(), "--markup-mode".into(), "bogus".into(), "a.docx".into()])
        .err()
        .expect("invalid --markup-mode must fail");
    assert!(err.contains("--markup-mode"), "error mentions --markup-mode: {err}");
    assert!(
        crate::parse_args_from(["--export".into(), "pdf".into(), "--markup-mode".into()]).is_err(),
        "missing value for --markup-mode must fail"
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for doc in ["publish/docs/cli-options.md", "publish/docs/cli-options-ja.md"] {
        let text = std::fs::read_to_string(root.join(doc)).expect("read cli-options doc");
        for opt in ["--markup-mode", "--markup-reviewer", "--markup-no-reviewers"] {
            assert!(text.contains(opt), "{doc} must document {opt}");
        }
    }
}

/// T09: untouched options (`--print-backgrounds`, `--print-hidden-text`) combine cleanly with `--markup-mode none`,
/// and XLSX/PPTX exports remain unaffected.
fn run_t09_untouched_options_and_other_formats() {
    let body = r#"
    <w:p>
      <w:r><w:t>Visible </w:t></w:r>
      <w:r><w:rPr><w:vanish/></w:rPr><w:t>HiddenSecret</w:t></w:r>
      <w:del w:id="1" w:author="Alice" w:date="2026-12-14T00:00:00Z"><w:r><w:delText>GoneText</w:delText></w:r></w:del>
    </w:p>"#;
    let docx = build_docx(body, None, Some("D9E8FB"));
    let pages = export_docx_via_cli(
        &docx,
        "t09_combo",
        &["--markup-mode".into(), "none".into(), "--print-backgrounds".into(), "--print-hidden-text".into()],
    );
    let text = pages[0].text();
    assert!(text.contains("Visible"), "visible text kept");
    assert!(text.contains("HiddenSecret"), "--print-hidden-text still works with --markup-mode none: {text}");
    assert!(!text.contains("GoneText"), "deleted text hidden by --markup-mode none: {text}");

    // XLSX and PPTX export stay unaffected when markup_view is set.
    let xlsx_bytes = ibis_formats::blank_file(ibis_formats::Kind::Workbook).expect("blank xlsx");
    let xlsx = ibis_formats::read(&xlsx_bytes).expect("read blank xlsx");
    let out_dir = crate::test_support::private_dir("issue436_t09_xlsx");
    let parsed = crate::parse_args_from(["--export".into(), "pdf".into(), "--markup-mode".into(), "none".into(), "book.xlsx".into()]).unwrap();
    let opts = crate::export_options(&parsed, crate::export::Format::Pdf, out_dir.clone(), "book".into(), Some("book.xlsx".into()), &xlsx_bytes).unwrap();
    crate::export::export(xlsx, &opts).expect("xlsx pdf export unaffected");
    assert!(out_dir.join("book.pdf").exists());

    let pptx_bytes = ibis_formats::blank_file(ibis_formats::Kind::Presentation).expect("blank pptx");
    let pptx = ibis_formats::read(&pptx_bytes).expect("read blank pptx");
    let out_dir_p = crate::test_support::private_dir("issue436_t09_pptx");
    let opts_p = crate::export_options(&parsed, crate::export::Format::Pdf, out_dir_p.clone(), "deck".into(), Some("deck.pptx".into()), &pptx_bytes).unwrap();
    crate::export::export(pptx, &opts_p).expect("pptx pdf export unaffected");
    assert!(out_dir_p.join("deck.pdf").exists());
}

/// T10: empty document and clean document (0 revisions/comments) export identically across all 4 modes.
fn run_t10_empty_and_clean_documents_all_modes() {
    let empty = build_docx("<w:p/>", None, None);
    let clean = build_docx("<w:p><w:r><w:t>Plain document without revisions.</w:t></w:r></w:p>", None, None);

    for (label, bytes) in [("empty", &empty), ("clean", &clean)] {
        let mut baseline: Option<(usize, String)> = None;
        for mode in ["all", "simple", "none", "original"] {
            let pages = export_docx_via_cli(bytes, &format!("t10_{label}_{mode}"), &["--markup-mode".into(), mode.into()]);
            assert_eq!(pages.len(), 1, "{label}/{mode}: 1 page");
            assert!(pages[0].panes.is_empty(), "{label}/{mode}: no pane");
            let sig = (pages.len(), pages[0].text());
            if let Some(ref base) = baseline {
                assert_eq!(base, &sig, "{label}/{mode}: matches baseline");
            } else {
                baseline = Some(sig);
            }
        }
    }
}

/// T11: all reviewers hidden (`--markup-no-reviewers`) and reviewer names with Japanese, spaces, commas, and quotes.
fn run_t11_all_reviewers_hidden_and_special_names() {
    let docx_two = tracked_doc_two_reviewers();
    let none_rev = export_docx_via_cli(&docx_two, "t11_no_reviewers", &["--print-markup".into(), "--markup-no-reviewers".into()]);
    let text = none_rev[0].text();
    assert!(!text.contains("AliceDel"), "Alice deletion hidden when all reviewers off: {text}");
    assert!(!text.contains("BobDel"), "Bob deletion hidden when all reviewers off: {text}");
    assert!(!text.contains("AliceNote"), "Alice comment hidden when all reviewers off: {text}");
    assert!(!text.contains("BobNote"), "Bob comment hidden when all reviewers off: {text}");
    assert!(none_rev[0].panes.is_empty(), "no markup pane when all reviewers off");

    let special_name = "田中 太郎, \"QA\"";
    let docx_special = tracked_doc_special_reviewer();
    let pages = export_docx_via_cli(
        &docx_special,
        "t11_special_reviewer",
        &["--print-markup".into(), "--markup-reviewer".into(), special_name.into()],
    );
    let stext = pages[0].text();
    assert!(stext.contains("SpecialDel"), "special reviewer deletion kept: {stext}");
    assert!(stext.contains("SpecialComment"), "special reviewer comment kept: {stext}");
    assert!(!stext.contains("OtherDel"), "other reviewer deletion filtered out: {stext}");
    assert!(!stext.contains("OtherComment"), "other reviewer comment filtered out: {stext}");
}

/// #438 T08 supplement: PDF export never draws formatting paragraph mark glyphs (`¶`).
fn run_issue438_t08_pdf_never_draws_paragraph_marks() {
    let docx = build_docx("<w:p><w:r><w:t>Hello PDF paragraph</w:t></w:r></w:p>", None, None);
    let pages = export_docx_via_cli(&docx, "issue438_t08_pdf", &[]);
    let text = pages[0].text();
    assert!(text.contains("Hello"), "body text present: {text}");
    assert!(!text.contains('¶'), "PDF must never contain formatting mark ¶: {text}");
}

#[cfg(all(test, headless_export))]
mod unit_tests {
    use super::*;

    #[test]
    fn issue436_t01_no_markup_pdf_is_clean() { run_t01_no_markup_pdf_is_clean(); }
    #[test]
    fn issue436_t02_all_simple_original_pdf_modes() { run_t02_all_simple_original_pdf_modes(); }
    #[test]
    fn issue436_t03_reviewer_filter_in_pdf() { run_t03_reviewer_filter_in_pdf(); }
    #[test]
    fn issue436_t06_no_print_markup_overrides_all_and_simple() { run_t06_no_print_markup_overrides_all_and_simple(); }
    #[test]
    fn issue436_t07_standalone_cli_default_is_all() { run_t07_standalone_cli_default_is_all(); }
    #[test]
    fn issue436_t08_cli_markup_mode_validation() { run_t08_cli_markup_mode_validation(); }
    #[test]
    fn issue436_t09_untouched_options_and_other_formats() { run_t09_untouched_options_and_other_formats(); }
    #[test]
    fn issue436_t10_empty_and_clean_documents_all_modes() { run_t10_empty_and_clean_documents_all_modes(); }
    #[test]
    fn issue436_t11_all_reviewers_hidden_and_special_names() { run_t11_all_reviewers_hidden_and_special_names(); }
    #[test]
    fn issue438_t08_pdf_never_draws_paragraph_marks() { run_issue438_t08_pdf_never_draws_paragraph_marks(); }
}

#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub(crate) mod scenarios {
    use std::collections::BTreeSet;
    use std::sync::Arc;

    use super::*;
    use crate::shell::format::FormatEditor;
    use crate::shell::scenario::Scenario;
    use ibis_office_docx::Document;

    pub(crate) fn all() -> Vec<(&'static str, fn())> {
        vec![
            ("docx::issue436_t01_no_markup_pdf_is_clean", run_t01_no_markup_pdf_is_clean),
            ("docx::issue436_t02_all_simple_original_pdf_modes", run_t02_all_simple_original_pdf_modes),
            ("docx::issue436_t03_reviewer_filter_in_pdf", run_t03_reviewer_filter_in_pdf),
            ("docx::issue436_t06_no_print_markup_overrides_all_and_simple", run_t06_no_print_markup_overrides_all_and_simple),
            ("docx::issue436_t07_standalone_cli_default_is_all", run_t07_standalone_cli_default_is_all),
            ("docx::issue436_t08_cli_markup_mode_validation", run_t08_cli_markup_mode_validation),
            ("docx::issue436_t09_untouched_options_and_other_formats", run_t09_untouched_options_and_other_formats),
            ("docx::issue436_t10_empty_and_clean_documents_all_modes", run_t10_empty_and_clean_documents_all_modes),
            ("docx::issue436_t11_all_reviewers_hidden_and_special_names", run_t11_all_reviewers_hidden_and_special_names),
            ("docx::issue436_t01_t02_gui_markup_mode_to_pdf", gui_markup_mode_to_pdf),
            ("docx::issue436_t03_t11_gui_reviewer_filter_to_pdf", gui_reviewer_filter_to_pdf),
            ("docx::issue436_t04_t05_t06_t09_desktop_print_and_web_pdf_job", desktop_print_and_web_pdf_job),
            ("docx::issue438_t08_pdf_never_draws_paragraph_marks", run_issue438_t08_pdf_never_draws_paragraph_marks),
        ]
    }

    fn open_synthetic(name: &str, bytes: &[u8]) -> Scenario {
        let dir = crate::shell::scenario::repo_root().join("target/scenario-fixtures/issue436");
        std::fs::create_dir_all(&dir).expect("fixture dir");
        let path = dir.join(format!("{name}.docx"));
        crate::shell::scenario::write_input(&path, bytes).expect("write fixture");
        Scenario::open(path.to_str().expect("utf8 path"))
    }

    /// Runs the exact argument assembly used by desktop PDF export (`file_actions::write_pdf_with`)
    /// and Web PDF export (`web_pdf::make_now`) and exports a real PDF for verification.
    fn export_from_editor(s: &mut Scenario, printing: bool, tag: &str) -> (Vec<String>, Vec<PdfPage>) {
        let (job, own_args) = s.with(|e, _| {
            let job = Document::pdf_job(e, printing).expect("pdf_job");
            let own = Document::export_args(e);
            (job, own)
        });
        let cli_args = job.cli_args(&own_args);
        let pages = export_docx_via_cli(&job.bytes, tag, &cli_args);
        (cli_args, pages)
    }

    /// T01 & T02 end-to-end: switching review display mode in the DOCX window updates `export_args`/`pdf_job` and exported PDF.
    fn gui_markup_mode_to_pdf() {
        let mut s = open_synthetic("gui_modes", &tracked_doc_single());

        // T01: No Markup via menu `docx.track.display.none`.
        s.menu("docx.track.display.none");
        let (args_none, pages_none) = export_from_editor(&mut s, false, "scen_t01_none");
        assert!(args_none.windows(2).any(|w| w == ["--markup-mode", "none"]), "export args carry --markup-mode none: {args_none:?}");
        let t_none = pages_none[0].text();
        assert!(t_none.contains("InsertedWord") && !t_none.contains("DeletedWord") && !t_none.contains("AliceCommentText"));
        assert!(pages_none[0].panes.is_empty() && pages_none[0].vbars.is_empty() && pages_none[0].hlines.is_empty());

        // T02: Simple Markup.
        s.menu("docx.track.display.simple");
        let (args_simple, pages_simple) = export_from_editor(&mut s, false, "scen_t02_simple");
        assert!(args_simple.windows(2).any(|w| w == ["--markup-mode", "simple"]));
        let t_simple = pages_simple[0].text();
        assert!(t_simple.contains("InsertedWord") && !t_simple.contains("DeletedWord"));
        assert!(!pages_simple[0].vbars.is_empty());

        // T02: Original.
        s.menu("docx.track.display.original");
        let (args_orig, pages_orig) = export_from_editor(&mut s, false, "scen_t02_original");
        assert!(args_orig.windows(2).any(|w| w == ["--markup-mode", "original"]));
        let t_orig = pages_orig[0].text();
        assert!(t_orig.contains("DeletedWord") && !t_orig.contains("InsertedWord") && !t_orig.contains("AliceCommentText"));
        assert!(pages_orig[0].panes.is_empty() && pages_orig[0].vbars.is_empty());

        // T02: All Markup.
        s.menu("docx.track.display.all");
        let (args_all, pages_all) = export_from_editor(&mut s, false, "scen_t02_all");
        assert!(!args_all.iter().any(|a| a == "--markup-mode"), "All mode omits --markup-mode: {args_all:?}");
        let t_all = pages_all[0].text();
        assert!(t_all.contains("DeletedWord") && t_all.contains("InsertedWord") && t_all.contains("AliceCommentText"));
        assert!(!pages_all[0].panes.is_empty());
    }

    /// T03 & T11 end-to-end: reviewer filter in editor propagates through `export_args`/`pdf_job` into PDF.
    fn gui_reviewer_filter_to_pdf() {
        let mut s = open_synthetic("gui_reviewers", &tracked_doc_two_reviewers());

        // Filter to Alice only.
        s.update(|e, _, cx| {
            let mut set = BTreeSet::new();
            set.insert("Alice".to_string());
            e.resources.markup_view.shown_reviewers = Some(Arc::new(set));
            cx.notify();
        });
        let (args_alice, pages_alice) = export_from_editor(&mut s, false, "scen_t03_alice");
        assert!(args_alice.windows(2).any(|w| w == ["--markup-reviewer", "Alice"]), "{args_alice:?}");
        let ta = pages_alice[0].text();
        assert!(ta.contains("AliceDel") && ta.contains("AliceNote") && !ta.contains("BobDel") && !ta.contains("BobNote"));

        // T11: All reviewers unchecked -> `--markup-no-reviewers`.
        s.update(|e, _, cx| {
            e.resources.markup_view.shown_reviewers = Some(Arc::new(BTreeSet::new()));
            cx.notify();
        });
        let (args_empty, pages_empty) = export_from_editor(&mut s, false, "scen_t11_empty");
        assert!(args_empty.iter().any(|a| a == "--markup-no-reviewers"), "{args_empty:?}");
        let te = pages_empty[0].text();
        assert!(!te.contains("AliceDel") && !te.contains("BobDel") && pages_empty[0].panes.is_empty());

        // T11: Special characters (Japanese, spaces, commas, quotes) in reviewer name.
        drop(s);
        let mut s2 = open_synthetic("gui_special_reviewer", &tracked_doc_special_reviewer());
        let special = "田中 太郎, \"QA\"";
        s2.update(|e, _, cx| {
            let mut set = BTreeSet::new();
            set.insert(special.to_string());
            e.resources.markup_view.shown_reviewers = Some(Arc::new(set));
            cx.notify();
        });
        let (args_sp, pages_sp) = export_from_editor(&mut s2, false, "scen_t11_special");
        assert!(args_sp.windows(2).any(|w| w == ["--markup-reviewer", special]), "{args_sp:?}");
        let tsp = pages_sp[0].text();
        assert!(tsp.contains("SpecialDel") && tsp.contains("SpecialComment") && !tsp.contains("OtherDel") && !tsp.contains("OtherComment"));
    }

    /// T04, T05, T06, T09: `pdf_job(editor, true)` (desktop print) and `pdf_job(editor, false)` (Web/PDF export)
    /// carry markup mode & reviewer args cleanly, respect `--no-print-markup`, and preserve tracked changes in saved `.docx`.
    fn desktop_print_and_web_pdf_job() {
        let mut s = open_synthetic("gui_print_job", &tracked_doc_single());

        for (menu_id, expected_flag) in [
            ("docx.track.display.none", Some("none")),
            ("docx.track.display.simple", Some("simple")),
            ("docx.track.display.original", Some("original")),
            ("docx.track.display.all", None),
        ] {
            s.menu(menu_id);
            for printing in [true, false] {
                let (job, own) = s.with(|e, _| (Document::pdf_job(e, printing).expect("pdf_job"), Document::export_args(e)));
                let args = job.cli_args(&own);
                let flag_count = args.iter().filter(|a| a.as_str() == "--markup-mode").count();
                match expected_flag {
                    Some(v) => {
                        assert_eq!(flag_count, 1, "printing={printing} mode={v}: no duplicate --markup-mode: {args:?}");
                        assert!(args.windows(2).any(|w| w == ["--markup-mode", v]), "printing={printing} mode={v}: {args:?}");
                    }
                    None => assert_eq!(flag_count, 0, "printing={printing} all: {args:?}"),
                }
            }
        }

        // T09: Saved `.docx` bytes still preserve tracked changes (`w:ins`, `w:del`) even while screen is in No Markup.
        s.menu("docx.track.display.none");
        let saved_bytes = s.with(|e, _| Document::pdf_job(e, false).expect("pdf_job").bytes);
        let archive = ibis_ooxml::zip::Archive::new(Arc::from(saved_bytes.as_slice())).expect("zip");
        let entry = archive.entries().iter().find(|e| e.name == "word/document.xml").expect("document.xml");
        let doc_xml = String::from_utf8(archive.read(entry).expect("read document.xml")).expect("utf8");
        assert!(doc_xml.contains("<w:ins"), "saved docx retains w:ins: {doc_xml}");
        assert!(doc_xml.contains("<w:del"), "saved docx retains w:del: {doc_xml}");

        // T09: Typing and Undo/Redo still work cleanly in No Markup mode.
        s.type_text("EditCheck");
        s.menu("edit.undo");
        s.menu("edit.redo");
    }
}
