// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 (#400), d-400-export-comments A: `--export pdf` leaves the comments and the marks of the tracked changes out unless an option
//! asks for them (`--print-markup`); the window's print and PDF export are as they were (the window's 「変更履歴とコメントを印刷する」, on
//! by default, and its review display mode).
//! Test design: `tasks/doc/test-design/K0192-export-pdf-comments.md` (E01-E14, G01-G04).

use super::docx_issue436_pdf_markup_mode::{build_docx, export_docx_via_cli, tracked_doc_single, tracked_doc_two_reviewers, PdfPage};

const W_DATE: &str = r#"w:date="2026-12-20T00:00:00Z""#;

/// Every kind of markup Word prints: an insertion, a deletion, a move (from and to), a change of the run's and of the paragraph's
/// formatting, a deleted paragraph mark, an inserted and a deleted table row, a comment in the body and one in a table's cell (two reviewers).
pub(crate) fn every_kind_doc() -> Vec<u8> {
    let a = format!(r#"w:author="Alice" {W_DATE}"#);
    let b = format!(r#"w:author="Bob" {W_DATE}"#);
    let body = format!(
        r#"
    <w:p><w:r><w:t xml:space="preserve">KindIns </w:t></w:r><w:ins w:id="11" {a}><w:r><w:t>InsText</w:t></w:r></w:ins></w:p>
    <w:p><w:r><w:t xml:space="preserve">KindDel </w:t></w:r><w:del w:id="12" {a}><w:r><w:delText>DelText</w:delText></w:r></w:del></w:p>
    <w:p><w:moveFromRangeStart w:id="20" {a} w:name="move1"/><w:moveFrom w:id="21" {a}><w:r><w:t>MovedAway</w:t></w:r></w:moveFrom><w:moveFromRangeEnd w:id="20"/></w:p>
    <w:p><w:moveToRangeStart w:id="22" {a} w:name="move1"/><w:moveTo w:id="23" {a}><w:r><w:t>MovedHere</w:t></w:r></w:moveTo><w:moveToRangeEnd w:id="22"/></w:p>
    <w:p><w:r><w:rPr><w:b/><w:rPrChange w:id="30" {a}><w:rPr/></w:rPrChange></w:rPr><w:t>FormatChanged</w:t></w:r></w:p>
    <w:p><w:pPr><w:jc w:val="center"/><w:pPrChange w:id="31" {a}><w:pPr/></w:pPrChange></w:pPr><w:r><w:t>CenteredPara</w:t></w:r></w:p>
    <w:p><w:pPr><w:rPr><w:del w:id="40" {a}/></w:rPr></w:pPr><w:r><w:t>JoinA</w:t></w:r></w:p>
    <w:p><w:r><w:t>JoinB</w:t></w:r></w:p>
    <w:p>
      <w:commentRangeStart w:id="0"/><w:r><w:t>BodyAnchor</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r>
    </w:p>
    <w:tbl>
      <w:tblPr><w:tblW w:w="4000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid>
      <w:tr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p>
        <w:commentRangeStart w:id="1"/><w:r><w:t>CellAnchor</w:t></w:r><w:commentRangeEnd w:id="1"/><w:r><w:commentReference w:id="1"/></w:r>
      </w:p></w:tc></w:tr>
      <w:tr><w:trPr><w:ins w:id="50" {b}/></w:trPr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:ins w:id="51" {b}><w:r><w:t>RowIns</w:t></w:r></w:ins></w:p></w:tc></w:tr>
      <w:tr><w:trPr><w:del w:id="52" {b}/></w:trPr><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr><w:p><w:del w:id="53" {b}><w:r><w:delText>RowDel</w:delText></w:r></w:del></w:p></w:tc></w:tr>
    </w:tbl>
    <w:p><w:r><w:t>AfterTable</w:t></w:r></w:p>"#
    );
    let comments = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:comment w:id="0" w:author="Alice" w:initials="AL" {W_DATE}><w:p><w:r><w:t>BodyComment</w:t></w:r></w:p></w:comment>
  <w:comment w:id="1" w:author="Bob" w:initials="BO" {W_DATE}><w:p><w:r><w:t>CellComment</w:t></w:r></w:p></w:comment>
</w:comments>"#
    );
    build_docx(&body, Some(&comments), None)
}

/// A document of one comment and nothing else marked (the edge of one).
fn one_comment_doc() -> Vec<u8> {
    let body = r#"<w:p><w:commentRangeStart w:id="0"/><w:r><w:t>OnlyAnchor</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p>"#;
    let comments = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:comment w:id="0" w:author="Alice" w:initials="AL" {W_DATE}><w:p><w:r><w:t>OnlyComment</w:t></w:r></w:p></w:comment>
</w:comments>"#
    );
    build_docx(body, Some(&comments), None)
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn all_text(pages: &[PdfPage]) -> String {
    pages.iter().map(PdfPage::text).collect::<Vec<_>>().join("\n")
}

/// The page as Word's PDF without markup has it: no pane, no change bar, no strike or underline of a change, the page at its own size and
/// the body at its margin (a pane would shrink the page's content).
fn assert_no_markup(pages: &[PdfPage], what: &str) {
    for (i, page) in pages.iter().enumerate() {
        assert!(page.panes.is_empty(), "{what}: page {}: a comments pane {:?}", i + 1, page.panes);
        assert!(page.vbars.is_empty(), "{what}: page {}: change bars {:?}", i + 1, page.vbars);
        assert!(page.hlines.is_empty(), "{what}: page {}: strike or underline of a change {:?}", i + 1, page.hlines);
    }
    let first = pages[0].chars.iter().filter(|c| !c.ch.is_whitespace()).map(|c| c.rect_pt.x0).fold(f32::INFINITY, f32::min);
    assert!((first - 72.0).abs() <= 1.0, "{what}: the body starts at {first} pt, not at its margin (72 pt): the page is shrunk");
}

/// The options `--export <format>` with `extra` give for the markup: (print the markup?, the display mode).
fn markup_option(format: &str, extra: &[&str]) -> bool {
    let mut list = args(&["--export", format]);
    list.extend(args(extra));
    list.push("a.docx".into());
    let parsed = crate::parse_args_from(list).unwrap_or_else(|e| panic!("--export {format} {extra:?}: {e}"));
    crate::export_options(&parsed, crate::export::Format::Pdf, std::path::PathBuf::from("."), "a".into(), None, &[]).expect("export_options").print_markup
}

/// E01: `--export pdf` with no option: the comments and the marks of the changes are left out (inserted text plain, deleted text gone), the page at its own size.
fn run_e01_default_pdf_has_no_markup() {
    let pages = export_docx_via_cli(&tracked_doc_single(), "k0192_e01_default", &[]);
    let text = all_text(&pages);
    assert!(text.contains("KeepPrefix") && text.contains("InsertedWord"), "the body and the inserted text: {text}");
    assert!(!text.contains("DeletedWord"), "deleted text left out: {text}");
    assert!(!text.contains("AliceCommentText"), "the comment left out: {text}");
    assert_no_markup(&pages, "--export pdf");
}

/// E02: every kind of markup (the data, all of them) is left out by default, the document's final text kept.
fn run_e02_default_leaves_out_every_kind() {
    let pages = export_docx_via_cli(&every_kind_doc(), "k0192_e02_kinds", &[]);
    let text = all_text(&pages);
    for kept in ["KindIns", "InsText", "KindDel", "MovedHere", "FormatChanged", "CenteredPara", "JoinA", "JoinB", "BodyAnchor", "CellAnchor", "RowIns", "AfterTable"] {
        assert!(text.contains(kept), "{kept}: the final text is kept: {text}");
    }
    for gone in ["DelText", "MovedAway", "RowDel", "BodyComment", "CellComment", "Formatted", "Deleted", "Inserted", "Alice", "Bob"] {
        assert!(!text.contains(gone), "{gone}: a mark of the markup is left out by default: {text}");
    }
    assert_no_markup(&pages, "every kind, --export pdf");
}

/// E03: `--print-markup` prints them as before (all markup: the deleted text struck, the comments in the pane, the change bars).
fn run_e03_print_markup_prints_all_markup() {
    let pages = export_docx_via_cli(&tracked_doc_single(), "k0192_e03_markup", &args(&["--print-markup"]));
    let text = all_text(&pages);
    assert!(text.contains("DeletedWord") && text.contains("InsertedWord") && text.contains("AliceCommentText"), "all markup: {text}");
    assert!(!pages[0].panes.is_empty(), "the comments pane");
    assert!(!pages[0].vbars.is_empty(), "the change bars");
    let kinds = export_docx_via_cli(&every_kind_doc(), "k0192_e03_kinds", &args(&["--print-markup"]));
    let kinds_text = all_text(&kinds);
    for shown in ["DelText", "BodyComment", "CellComment"] {
        assert!(kinds_text.contains(shown), "{shown} printed with --print-markup: {kinds_text}");
    }
}

/// E04: `--print-markup` with `--markup-mode`: each display mode as #436 has it (simple: no deleted text, the bars; none: nothing; original: the old text).
fn run_e04_print_markup_with_each_mode() {
    let doc = tracked_doc_single();
    let all = export_docx_via_cli(&doc, "k0192_e04_all", &args(&["--print-markup", "--markup-mode", "all"]));
    assert!(all_text(&all).contains("DeletedWord") && !all[0].panes.is_empty(), "all");
    let simple = export_docx_via_cli(&doc, "k0192_e04_simple", &args(&["--print-markup", "--markup-mode", "simple"]));
    assert!(!all_text(&simple).contains("DeletedWord") && !simple[0].vbars.is_empty(), "simple: {}", all_text(&simple));
    let none = export_docx_via_cli(&doc, "k0192_e04_none", &args(&["--print-markup", "--markup-mode", "none"]));
    assert!(!all_text(&none).contains("DeletedWord") && !all_text(&none).contains("AliceCommentText"), "none");
    assert_no_markup(&none, "--print-markup --markup-mode none");
    let original = export_docx_via_cli(&doc, "k0192_e04_original", &args(&["--print-markup", "--markup-mode", "original"]));
    let t = all_text(&original);
    assert!(t.contains("DeletedWord") && !t.contains("InsertedWord") && !t.contains("AliceCommentText"), "original: {t}");
}

/// E05: `--print-markup` with the reviewers' filter: Alice's only, and none of them.
fn run_e05_print_markup_with_reviewers() {
    let doc = tracked_doc_two_reviewers();
    let alice = export_docx_via_cli(&doc, "k0192_e05_alice", &args(&["--print-markup", "--markup-reviewer", "Alice"]));
    let t = all_text(&alice);
    assert!(t.contains("AliceDel") && t.contains("AliceNote") && !t.contains("BobDel") && !t.contains("BobNote"), "Alice's only: {t}");
    let nobody = export_docx_via_cli(&doc, "k0192_e05_nobody", &args(&["--print-markup", "--markup-no-reviewers"]));
    let t = all_text(&nobody);
    assert!(!t.contains("AliceDel") && !t.contains("BobDel") && !t.contains("AliceNote") && !t.contains("BobNote"), "nobody's: {t}");
}

/// E06: `--no-print-markup`, the option of before, is still taken (scripts that pass it go on), and leaves the markup out.
fn run_e06_old_no_print_markup_still_taken() {
    let pages = export_docx_via_cli(&tracked_doc_single(), "k0192_e06_old", &args(&["--no-print-markup"]));
    let text = all_text(&pages);
    assert!(!text.contains("DeletedWord") && !text.contains("AliceCommentText"), "{text}");
    assert_no_markup(&pages, "--no-print-markup");
    assert!(!markup_option("pdf", &["--no-print-markup"]));
}

/// E07 (Q1, the proposal: Word's way): `--markup-mode` or a reviewer without `--print-markup` says how the markup looks when it is printed,
/// not that it is printed: the PDF has none.
fn run_e07_markup_mode_alone_prints_no_markup() {
    for extra in [&["--markup-mode", "all"][..], &["--markup-mode", "simple"][..], &["--markup-reviewer", "Alice"][..]] {
        let pages = export_docx_via_cli(&tracked_doc_single(), &format!("k0192_e07_{}", extra[1]), &args(extra));
        let text = all_text(&pages);
        assert!(!text.contains("DeletedWord") && !text.contains("AliceCommentText"), "{extra:?} alone: {text}");
        assert_no_markup(&pages, &format!("{extra:?} alone"));
    }
}

/// E08: the PDF's other forms are PDFs too: `pdf-ua-1`, `pdfa-2a`, `pdfa-2b`, `pdfa-3b` and the picture PDF `pdf-image` leave the markup
/// out by default and print it with `--print-markup`.
fn run_e08_every_pdf_form_follows() {
    for format in ["pdf", "pdf-ua-1", "pdfa-2a", "pdfa-2b", "pdfa-3b", "pdf-image"] {
        assert!(!markup_option(format, &[]), "--export {format}: no markup by default");
        assert!(markup_option(format, &["--print-markup"]), "--export {format} --print-markup: the markup");
    }
}

/// E09 (Q2, the answer's words: `--export pdf`): the other exports (PNG, HTML, the formats) are as they were: the markup as the CLI gave it before.
fn run_e09_other_exports_unchanged() {
    for format in ["png", "html"] {
        assert!(markup_option(format, &[]), "--export {format}: as before (the markup printed)");
    }
}

/// E10: what the change does not touch: `--print-backgrounds` and `--print-hidden-text` still work with the new default; a workbook's
/// and a presentation's PDF are made as before and print no comment.
fn run_e10_untouched_options_and_formats() {
    let body = r#"
    <w:p>
      <w:r><w:t xml:space="preserve">Visible </w:t></w:r>
      <w:r><w:rPr><w:vanish/></w:rPr><w:t>HiddenSecret</w:t></w:r>
      <w:del w:id="1" w:author="Alice" w:date="2026-12-20T00:00:00Z"><w:r><w:delText>GoneText</w:delText></w:r></w:del>
    </w:p>"#;
    let docx = build_docx(body, None, Some("D9E8FB"));
    let pages = export_docx_via_cli(&docx, "k0192_e10_options", &args(&["--print-backgrounds", "--print-hidden-text"]));
    let text = all_text(&pages);
    assert!(text.contains("Visible") && text.contains("HiddenSecret"), "hidden text still printed: {text}");
    assert!(!text.contains("GoneText"), "the deletion left out: {text}");
    let none = export_docx_via_cli(&docx, "k0192_e10_no_hidden", &[]);
    assert!(!all_text(&none).contains("HiddenSecret"), "hidden text not printed when not asked");

    for kind in [ibis_formats::Kind::Workbook, ibis_formats::Kind::Presentation] {
        let bytes = ibis_formats::blank_file(kind).expect("a blank file");
        for extra in [&[][..], &["--print-markup"][..]] {
            let mut list = args(&["--export", "pdf"]);
            list.extend(args(extra));
            list.push("blank".into());
            let parsed = crate::parse_args_from(list).expect("the arguments");
            let out_dir = crate::test_support::private_dir(&format!("k0192_e10_{kind:?}_{}", extra.len()));
            let options = crate::export_options(&parsed, crate::export::Format::Pdf, out_dir.clone(), "blank".into(), None, &bytes).expect("export_options");
            crate::export::export(ibis_formats::read(&bytes).expect("read"), &options).expect("the PDF of a blank file");
            assert!(out_dir.join("blank.pdf").exists(), "{kind:?} {extra:?}");
        }
    }
}

/// E11: the edges: an empty document and one with no markup are the same with and without `--print-markup` (no pane, no shrinking);
/// one comment alone is left out by default and printed with the option.
fn run_e11_empty_clean_and_one_comment() {
    let empty = build_docx("<w:p/>", None, None);
    let clean = build_docx("<w:p><w:r><w:t>Plain document without revisions.</w:t></w:r></w:p>", None, None);
    for (label, bytes) in [("empty", &empty), ("clean", &clean)] {
        let plain = export_docx_via_cli(bytes, &format!("k0192_e11_{label}"), &[]);
        let marked = export_docx_via_cli(bytes, &format!("k0192_e11_{label}_m"), &args(&["--print-markup"]));
        assert_eq!(plain.len(), marked.len(), "{label}: the pages");
        assert_eq!(all_text(&plain), all_text(&marked), "{label}: the text");
        assert!(marked.iter().all(|p| p.panes.is_empty()), "{label}: no pane with nothing to show");
    }
    let one = one_comment_doc();
    let plain = export_docx_via_cli(&one, "k0192_e11_one", &[]);
    assert!(all_text(&plain).contains("OnlyAnchor") && !all_text(&plain).contains("OnlyComment"), "{}", all_text(&plain));
    assert_no_markup(&plain, "one comment, --export pdf");
    let marked = export_docx_via_cli(&one, "k0192_e11_one_m", &args(&["--print-markup"]));
    assert!(all_text(&marked).contains("OnlyComment") && !marked[0].panes.is_empty(), "one comment printed with --print-markup");
}

/// E12: `--print-markup` takes no value: the file after it is the file, and the next option is an option.
fn run_e12_print_markup_takes_no_value() {
    let parsed = crate::parse_args_from(args(&["--export", "pdf", "--print-markup", "a.docx"])).expect("--print-markup a.docx");
    assert_eq!(parsed.path.as_deref(), Some(std::path::Path::new("a.docx")), "the file after the option");
    let parsed = crate::parse_args_from(args(&["--export", "pdf", "--print-markup", "--print-backgrounds", "a.docx"])).expect("two options");
    assert!(parsed.print_backgrounds, "the next option is taken");
    assert!(crate::parse_args_from(args(&["--export", "pdf", "--print-markups", "a.docx"])).is_err(), "a mistyped option is an error");
    // Both given: the last one wins (the coordinator's decision, K0192).
    assert!(!markup_option("pdf", &["--print-markup", "--no-print-markup"]), "--print-markup then --no-print-markup: off");
    assert!(markup_option("pdf", &["--no-print-markup", "--print-markup"]), "--no-print-markup then --print-markup: on");
}

/// E13: the documents say it: `cli-options.md` and `cli-options-ja.md` name `--print-markup` and that the default leaves the markup out;
/// `commandNamingRule.md` has the name (the CLI's names are written there).
fn run_e13_documents_name_the_option() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for doc in ["publish/docs/cli-options.md", "publish/docs/cli-options-ja.md", "docs/rule/commandNamingRule.md"] {
        let text = std::fs::read_to_string(root.join(doc)).unwrap_or_default();
        assert!(text.contains("--print-markup"), "{doc} does not name --print-markup");
    }
    let en = std::fs::read_to_string(root.join("publish/docs/cli-options.md")).unwrap_or_default();
    let line = en.lines().find(|l| l.contains("`--print-markup`")).unwrap_or_default().to_ascii_lowercase();
    assert!(line.contains("default"), "cli-options.md: the row of --print-markup says what the default is: {line:?}");
    let ja = std::fs::read_to_string(root.join("publish/docs/cli-options-ja.md")).unwrap_or_default();
    let line = ja.lines().find(|l| l.contains("`--print-markup`")).unwrap_or_default();
    assert!(line.contains("既定"), "cli-options-ja.md: the row of --print-markup says what the default is: {line:?}");
}

/// E14: the parsed options: no option is no markup, `--print-markup` is markup, for the CLI's `--export pdf`.
fn run_e14_parsed_default_is_no_markup() {
    assert!(!markup_option("pdf", &[]), "--export pdf: print_markup is off by default");
    assert!(markup_option("pdf", &["--print-markup"]), "--print-markup turns it on");
}

#[cfg(all(test, headless_export))]
mod unit_tests {
    use super::*;

    #[test]
    fn k0192_e01_default_pdf_has_no_markup() { run_e01_default_pdf_has_no_markup(); }
    #[test]
    fn k0192_e02_default_leaves_out_every_kind() { run_e02_default_leaves_out_every_kind(); }
    #[test]
    fn k0192_e03_print_markup_prints_all_markup() { run_e03_print_markup_prints_all_markup(); }
    #[test]
    fn k0192_e04_print_markup_with_each_mode() { run_e04_print_markup_with_each_mode(); }
    #[test]
    fn k0192_e05_print_markup_with_reviewers() { run_e05_print_markup_with_reviewers(); }
    #[test]
    fn k0192_e06_old_no_print_markup_still_taken() { run_e06_old_no_print_markup_still_taken(); }
    #[test]
    fn k0192_e07_markup_mode_alone_prints_no_markup() { run_e07_markup_mode_alone_prints_no_markup(); }
    #[test]
    fn k0192_e08_every_pdf_form_follows() { run_e08_every_pdf_form_follows(); }
    #[test]
    fn k0192_e09_other_exports_unchanged() { run_e09_other_exports_unchanged(); }
    #[test]
    fn k0192_e10_untouched_options_and_formats() { run_e10_untouched_options_and_formats(); }
    #[test]
    fn k0192_e11_empty_clean_and_one_comment() { run_e11_empty_clean_and_one_comment(); }
    #[test]
    fn k0192_e12_print_markup_takes_no_value() { run_e12_print_markup_takes_no_value(); }
    #[test]
    fn k0192_e13_documents_name_the_option() { run_e13_documents_name_the_option(); }
    #[test]
    fn k0192_e14_parsed_default_is_no_markup() { run_e14_parsed_default_is_no_markup(); }
}

/// G01-G04: the window's print and PDF export are as they were: what they print follows the window's 「変更履歴とコメントを印刷する」
/// (on by default) and its display mode, whatever the CLI's default is. The arguments are put together as `file_actions::write_pdf_with`
/// (the desktop's PDF export and print), `web_pdf::make_now` (the browser's) and `file_actions::write_png` do it.
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), feature = "scenarios"))]
pub(crate) mod scenarios {
    use super::*;
    use crate::shell::format::FormatEditor;
    use crate::shell::scenario::Scenario;
    use ibis_office_docx::Document;

    pub(crate) fn all() -> Vec<(&'static str, fn())> {
        vec![
            ("docx::k0192_g01_window_pdf_export_prints_markup_as_the_window_says", g01_window_pdf_export_prints_markup_as_the_window_says),
            ("docx::k0192_g02_window_print_prints_markup_as_the_window_says", g02_window_print_prints_markup_as_the_window_says),
            ("docx::k0192_g03_window_display_modes_still_printed", g03_window_display_modes_still_printed),
            ("docx::k0192_g04_window_png_export_as_before", g04_window_png_export_as_before),
        ]
    }

    fn open_synthetic(name: &str, bytes: &[u8]) -> Scenario {
        let dir = crate::shell::scenario::repo_root().join("target/scenario-fixtures/k0192-export-markup");
        std::fs::create_dir_all(&dir).expect("fixture dir");
        let path = dir.join(format!("{name}.docx"));
        crate::shell::scenario::write_input(&path, bytes).expect("write fixture");
        Scenario::open(path.to_str().expect("utf8 path"))
    }

    /// The PDF the window makes (`printing`: the print, else the PDF export), with the arguments it gives the exporting run.
    fn window_pdf(s: &mut Scenario, printing: bool, tag: &str) -> (Vec<String>, Vec<PdfPage>) {
        let (job, own) = s.with(|e, _| (Document::pdf_job(e, printing).expect("pdf_job"), Document::export_args(e)));
        let cli_args = job.cli_args(&own);
        // The print's picture PDF (`pdf-image`) is made by the same run with the same options: its vector PDF is read here.
        let pages = export_docx_via_cli(&job.bytes, tag, &cli_args);
        (cli_args, pages)
    }

    /// Whether the window's 「変更履歴とコメントを印刷する」 is checked (its menu item, ファイル > オプション > 印刷).
    fn print_markup_on(s: &mut Scenario) -> bool {
        s.menu_state("docx.options.print.markup").expect("the menu item").1
    }

    fn has_markup(pages: &[PdfPage]) -> bool {
        let text = all_text(pages);
        text.contains("DeletedWord") && text.contains("AliceCommentText") && !pages[0].panes.is_empty()
    }

    /// G01: ファイル > PDF の書き出し (desktop and browser): the window's print markup on (its default) prints all markup; off, none.
    fn g01_window_pdf_export_prints_markup_as_the_window_says() {
        let mut s = open_synthetic("g01", &tracked_doc_single());
        assert!(print_markup_on(&mut s), "the window prints the markup by default");
        let (args_on, on) = window_pdf(&mut s, false, "k0192_g01_on");
        assert!(has_markup(&on), "PDF export with the window's print markup on: all markup ({args_on:?}): {}", all_text(&on));
        s.menu("docx.options.print.markup");
        let (args_off, off) = window_pdf(&mut s, false, "k0192_g01_off");
        assert!(!all_text(&off).contains("DeletedWord") && !all_text(&off).contains("AliceCommentText") && off[0].panes.is_empty(), "off: none ({args_off:?})");
        s.menu("docx.options.print.markup");
        assert!(print_markup_on(&mut s), "back on");
    }

    /// G02: ファイル > 印刷: the same, through the print's job (`pdf_job(true)`, the print panel's arguments).
    fn g02_window_print_prints_markup_as_the_window_says() {
        let mut s = open_synthetic("g02", &tracked_doc_single());
        let (args_on, on) = window_pdf(&mut s, true, "k0192_g02_on");
        assert!(has_markup(&on), "print with the window's print markup on: all markup ({args_on:?}): {}", all_text(&on));
        s.menu("docx.options.print.markup");
        let (args_off, off) = window_pdf(&mut s, true, "k0192_g02_off");
        assert!(!all_text(&off).contains("DeletedWord") && off[0].panes.is_empty(), "off: none ({args_off:?})");
        s.menu("docx.options.print.markup");
    }

    /// G03: the window's display modes (校閲 > 表示) still go to its PDF export and print, the print markup on: simple has no deleted text and keeps the bar; original the old text; none nothing.
    fn g03_window_display_modes_still_printed() {
        let mut s = open_synthetic("g03", &tracked_doc_single());
        for printing in [false, true] {
            s.menu("docx.track.display.simple");
            let (_, simple) = window_pdf(&mut s, printing, &format!("k0192_g03_simple_{printing}"));
            assert!(all_text(&simple).contains("InsertedWord") && !all_text(&simple).contains("DeletedWord") && !simple[0].vbars.is_empty(), "simple (printing {printing})");
            s.menu("docx.track.display.original");
            let (_, original) = window_pdf(&mut s, printing, &format!("k0192_g03_original_{printing}"));
            assert!(all_text(&original).contains("DeletedWord") && !all_text(&original).contains("InsertedWord"), "original (printing {printing})");
            s.menu("docx.track.display.none");
            let (_, none) = window_pdf(&mut s, printing, &format!("k0192_g03_none_{printing}"));
            assert!(!all_text(&none).contains("DeletedWord") && none[0].panes.is_empty(), "none (printing {printing})");
            s.menu("docx.track.display.all");
            let (_, all) = window_pdf(&mut s, printing, &format!("k0192_g03_all_{printing}"));
            assert!(has_markup(&all), "all (printing {printing})");
        }
    }

    /// G04: ファイル > 書き出し > PNG (`write_png`, `--export png` with the window's arguments) is as before: the markup as the window says.
    fn g04_window_png_export_as_before() {
        let mut s = open_synthetic("g04", &tracked_doc_single());
        for on in [true, false] {
            if print_markup_on(&mut s) != on {
                s.menu("docx.options.print.markup");
            }
            let own = s.with(|e, _| Document::export_args(e));
            let mut list = vec!["--export".to_string(), "png".to_string()];
            list.extend(own.clone());
            list.push("a.docx".into());
            let parsed = crate::parse_args_from(list).expect("the window's PNG arguments");
            let options = crate::export_options(&parsed, crate::export::Format::Png, std::path::PathBuf::from("."), "a".into(), None, &[]).expect("export_options");
            assert_eq!(options.print_markup, on, "PNG export with the window's print markup {on}: {own:?}");
        }
        if !print_markup_on(&mut s) {
            s.menu("docx.options.print.markup");
        }
    }
}
