// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #464: lines the sheet, the document or the slide does not show must not be in its PDF
//! (`tasks/doc/test-design/issue-464.md`). The files are `test/fixtures/issue464/` (`scripts/corpus/issue464_fixtures.py`),
//! the right answers `test/fixtures/issue464/golden.windows.tsv` (Microsoft 365 for Windows, measured 2026-12-22).
//!
//! All the scenarios (T01-T17) run in `all()`: T08-T11 and T14-T17 printed as Office before the fix (guards), the rest failed before it.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;

const DIR: &str = "test/fixtures/issue464";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue464_t08_hidden_rows_columns_print_area_merged_print_as_excel", t08_hidden_kinds as fn()),
        ("shell::issue464_t09_gridlines_on_is_printed_over_the_print_area", t09_gridlines_on_control),
        ("shell::issue464_t10_xls_and_ods_written_by_excel_print_as_excel", t10_xls_ods),
        ("shell::issue464_t11_print_dialog_gridlines_on_then_off", t11_print_dialog_toggle),
        ("shell::issue464_t14_docx_borderless_tables_print_no_lines", t14_docx_cli),
        ("shell::issue464_t15_docx_window_gridlines_on_print_no_lines", t15_docx_window),
        ("shell::issue464_t16_pptx_borderless_tables_print_no_lines", t16_pptx_cli),
        ("shell::issue464_t17_pptx_window_gridlines_on_print_no_lines", t17_pptx_window),
        ("shell::issue464_t01_print_options_matrix_prints_as_excel", t01_matrix),
        ("shell::issue464_t02_grid_lines_set_zero_is_not_print_gridlines_in_the_model", t02_model),
        ("shell::issue464_t03_issue_shape_prints_no_gridlines", t03_issue_shape),
        ("shell::issue464_t04_issue_file_prints_as_excel", t04_issue_file),
        ("shell::issue464_t05_pdfa_and_pdfua_print_no_gridlines", t05_pdf_standards),
        ("shell::issue464_t06_window_export_and_print_no_gridlines", t06_window_paths),
        ("shell::issue464_t07_print_dialog_shows_gridlines_off", t07_print_dialog_state),
        ("shell::issue464_t12_saved_xlsx_xls_ods_keep_gridlines_off", t12_save_round_trip),
        ("shell::issue464_t13_corpus_c017_b2_inverted", t13_corpus_c017_inverted),
    ]
}

// ----- measuring -----

/// Rules on page 1 of a PDF, as `golden.windows.tsv` counts them (Poppler pdftoppm 150 dpi gray, pixels darker than 250: at 100 dpi and 230 Poppler draws Excel's hairline grid broken).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rules {
    pages: usize,
    /// Horizontal rules with an unbroken dark run of 200pt or more (grid lines across the sheet).
    h200: usize,
    /// Horizontal rules of 40pt or more.
    h40: usize,
    /// Vertical rules of 40pt or more.
    v40: usize,
}

fn page_count(pdf: &[u8]) -> usize {
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf.to_vec()).expect("valid PDF");
    ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("pages").len()
}

fn measure(pdf: &Path) -> Rules {
    let pages = page_count(&std::fs::read(pdf).expect("the PDF"));
    let base = pdf.with_file_name(format!("{}-p1-150", pdf.file_stem().unwrap().to_string_lossy()));
    let status = Command::new("pdftoppm").args(["-r", "150", "-f", "1", "-l", "1", "-singlefile", "-gray"]).arg(pdf).arg(&base).status().expect("pdftoppm（poppler）が要る");
    assert!(status.success(), "pdftoppm");
    let data = std::fs::read(format!("{}.pgm", base.display())).unwrap();
    let mut at = 0;
    let mut token = || {
        while data[at].is_ascii_whitespace() {
            at += 1;
        }
        let start = at;
        while !data[at].is_ascii_whitespace() {
            at += 1;
        }
        String::from_utf8_lossy(&data[start..at]).into_owned()
    };
    assert_eq!(token(), "P5");
    let (w, h): (usize, usize) = (token().parse().unwrap(), token().parse().unwrap());
    let _ = token();
    let gray = &data[at + 1..];
    let k = 150.0 / 72.0;
    let dark = |x: usize, y: usize| gray[y * w + x] < 250;
    let longest = |len: usize, at: &dyn Fn(usize) -> bool| {
        let (mut run, mut best) = (0, 0);
        for i in 0..len {
            run = if at(i) { run + 1 } else { 0 };
            best = best.max(run);
        }
        best
    };
    let groups = |hits: Vec<bool>| hits.iter().enumerate().filter(|(i, hit)| **hit && (*i == 0 || !hits[i - 1])).count();
    let rows = |min_pt: f32| groups((0..h).map(|y| longest(w, &|x| dark(x, y)) as f32 >= min_pt * k).collect());
    let v40 = groups((0..w).map(|x| longest(h, &|y| dark(x, y)) as f32 >= 40.0 * k).collect());
    Rules { pages, h200: rows(200.0), h40: rows(40.0), v40 }
}

/// Office's answer for `file` (the path under `test/fixtures/issue464/`).
fn golden(file: &str) -> Rules {
    let tsv = std::fs::read_to_string(crate::shell::scenario::repo_root().join(DIR).join("golden.windows.tsv")).expect("golden.windows.tsv");
    let line = tsv.lines().find(|l| l.split('\t').next() == Some(file)).unwrap_or_else(|| panic!("{file} in golden.windows.tsv"));
    let n: Vec<usize> = line.split('\t').skip(1).take(4).map(|v| v.parse().unwrap()).collect();
    Rules { pages: n[0], h200: n[1], h40: n[2], v40: n[3] }
}

fn golden_files(prefix: &str) -> Vec<String> {
    let tsv = std::fs::read_to_string(crate::shell::scenario::repo_root().join(DIR).join("golden.windows.tsv")).expect("golden.windows.tsv");
    tsv.lines().filter(|l| !l.starts_with('#') && !l.starts_with("file\t")).filter_map(|l| l.split('\t').next()).filter(|f| f.starts_with(prefix)).map(str::to_string).collect()
}

/// A file of any of the formats the app opens: OpenDocument by `ibis_odf` (as the app's open does), the others by `ibis_formats`.
fn read_any(bytes: &[u8], name: &str) -> ibis_doc_model::Presentation {
    let odf = name.ends_with(".ods") || name.ends_with(".odt") || name.ends_with(".odp");
    let read = if odf { ibis_odf::read(bytes).map_err(|e| e.to_string()) } else { ibis_formats::read(bytes).map_err(|e| e.to_string()) };
    read.unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// `bytes` exported as `--export <format> [extra] <name>` builds its options (the command line, the MCP server's
/// `app_export_document` and the window's child process all run it), into a folder of the test's own.
fn export_bytes(bytes: &[u8], name: &str, format: &str, extra: &[String]) -> PathBuf {
    let mut args = vec!["--export".to_string(), format.to_string()];
    args.extend(extra.iter().cloned());
    args.push(name.to_string());
    let parsed = crate::parse_args_from(args).expect("the arguments");
    let stem = Path::new(name).file_stem().unwrap().to_string_lossy().into_owned();
    let out = crate::test_support::private_dir(&format!("issue464_{}_{}", stem, format.replace('-', "_")));
    let options = crate::export_options(&parsed, crate::export::Format::Pdf, out.clone(), stem.clone(), Some(name.to_string()), bytes).expect("export_options");
    let presentation = read_any(bytes, name);
    crate::export::export(presentation, &options).unwrap_or_else(|e| panic!("{name}: {e}"));
    out.join(format!("{stem}.pdf"))
}

fn fixture(file: &str) -> Vec<u8> {
    std::fs::read(crate::shell::scenario::repo_root().join(DIR).join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

fn export_fixture(file: &str) -> Rules {
    let name = Path::new(file).file_name().unwrap().to_string_lossy().into_owned();
    measure(&export_bytes(&fixture(file), &name, "pdf", &[]))
}

/// Every file of `files` against Office's answer; the differences, one line each.
fn against_golden(files: &[String]) -> Vec<String> {
    files.iter().filter_map(|f| {
        let (got, want) = (export_fixture(f), golden(f));
        (got != want).then(|| format!("{f}: ibisOffice {got:?}, Office {want:?}"))
    }).collect()
}

fn open(file: &str) -> Scenario {
    Scenario::open(&crate::shell::scenario::repo_root().join(DIR).join(file).to_string_lossy())
}

/// The window's ファイル > 書き出し > PDF (`printing` false) and 印刷 (`printing` true): the bytes and the arguments
/// `file_actions::write_pdf_with` hands to the child `--export`, exported here.
fn window_pdf(s: &mut Scenario, printing: bool, tag: &str) -> Rules {
    let (job, own) = s.with(|e, _| (crate::shell::format::with_format!(e, pdf_job(e, printing)).expect("pdf_job"), crate::shell::format::with_format!(e, export_args(e))));
    let args = job.cli_args(&own);
    measure(&export_bytes(&job.bytes, tag, "pdf", &args))
}

// ----- T01〜T07, T12, T13: 実装待ち -----

/// T01 (R1・R2): the 20 files of `<printOptions>` gridLines × gridLinesSet × showGridLines (and none) print as Excel:
/// grid lines only when gridLines="1"; the box's borders (C3:D4) always.
fn t01_matrix() {
    let wrong = against_golden(&golden_files("xlsx/m_"));
    assert!(wrong.is_empty(), "Excel と違う：{wrong:#?}");
}

/// T02 (R1): the model: `print.grid_lines` is what Excel prints, for the 20 files, read by `ibis_formats::read`.
fn t02_model() {
    let mut wrong = Vec::new();
    for f in golden_files("xlsx/m_") {
        let p = ibis_formats::read(&fixture(&f)).expect("read");
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(&p.slides[0]).expect("a sheet");
        let excel = golden(&f).h200 > 0;
        if sheet.print.grid_lines != excel {
            wrong.push(format!("{f}: print.grid_lines {} (Excel prints grid lines: {excel})", sheet.print.grid_lines));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T03 (R1・R3): the issue's sheet, made up (row styles, column styles to XFD, thickBot, medium borders, print area C1:O14, 65 %).
fn t03_issue_shape() {
    let wrong = against_golden(&["xlsx/h06_issue_shape.xlsx".to_string()]);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T04 (R1): the issue's own file (`test/github-issue/464/test.xlsx`, not in git: `scripts/test-data.py pull`).
/// Excel: 1 page, 3 rules of 200pt or more (row 1's and row 11's medium bottoms and row 14's thin bottom), no grid.
fn t04_issue_file() {
    let path = crate::shell::scenario::repo_root().join("test/github-issue/464/test.xlsx");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("issue464 T04: {} が無い（scripts/test-data.py pull）。飛ばす", path.display());
        return;
    };
    let got = measure(&export_bytes(&bytes, "test.xlsx", "pdf", &[]));
    let want = Rules { pages: 1, h200: 3, h40: 4, v40: 6 };
    assert_eq!(got, want, "Excel（Microsoft 365、2026-12-22）と違う");
}

/// T05 (R4): the other PDF kinds (`--export pdfa-2b`, `pdf-ua-1`) print no grid lines either.
fn t05_pdf_standards() {
    let file = "xlsx/m_gln_gs0_svn.xlsx";
    let mut wrong = Vec::new();
    for format in ["pdfa-2b", "pdf-ua-1"] {
        let got = measure(&export_bytes(&fixture(file), "m_gln_gs0_svn.xlsx", format, &[]));
        if got != golden(file) {
            wrong.push(format!("{format}: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "Office {:?}：{wrong:#?}", golden(file));
}

/// T06 (R4): the window's ファイル > 書き出し > PDF and 印刷 (both through `pdf_job`) print no grid lines, and the
/// document is not made dirty by them.
fn t06_window_paths() {
    for file in ["xlsx/m_gln_gs0_svn.xlsx", "xlsx/h06_issue_shape.xlsx"] {
        let mut s = open(file);
        for printing in [false, true] {
            let got = window_pdf(&mut s, printing, &format!("w{}_{}.xlsx", u8::from(printing), Path::new(file).file_stem().unwrap().to_string_lossy()));
            assert_eq!(got, golden(file), "{file}（printing {printing}）");
        }
        assert!(!s.with(|e, _| e.is_dirty()), "{file}: 書き出しで変更ありにならない");
    }
}

/// T07 (R5): the print dialog's 枠線 (`xlsx.print.gridlines`) is off for a file Excel prints without grid lines, on for gridLines="1".
fn t07_print_dialog_state() {
    for (file, on) in [("xlsx/m_gln_gs0_svn.xlsx", false), ("xlsx/h06_issue_shape.xlsx", false), ("xlsx/m_gl1_gs0_svn.xlsx", true)] {
        let mut s = open(file);
        s.update(|e, _, cx| e.open_xlsx_print_panel(cx));
        let shown = s.with(|e, _| e.current_sheet().unwrap().1.print.grid_lines);
        assert_eq!(shown, on, "{file}: 印刷の「枠線」");
    }
}

/// T12 (R6): saved by ibisOffice as .xlsx, .xls and .ods and read again, a sheet Excel prints without grid lines still
/// prints none (the saved xlsx has no gridLines="1"); and the others of its print settings are kept.
fn t12_save_round_trip() {
    let file = "xlsx/m_gln_gs0_svn.xlsx";
    let p = ibis_formats::read(&fixture(file)).expect("read");
    let before = ibis_doc_model::sheet_calc::sheet_of_slide(&p.slides[0]).unwrap().print.clone();
    let mut s = open(file);
    let xlsx = s.with(|e, _| e.current_bytes()).expect("xlsx bytes");
    let sheet_xml = {
        let zip = ibis_ooxml::zip::Archive::new(xlsx.clone().into()).expect("zip");
        let entry = zip.entries().iter().find(|e| e.name == "xl/worksheets/sheet1.xml").expect("sheet1");
        String::from_utf8(zip.read(entry).expect("sheet1")).unwrap()
    };
    assert!(!sheet_xml.contains("gridLines=\"1\""), "保存した xlsx に gridLines=\"1\" が入った（Excel が枠線を印刷する）");
    let written = [("xlsx", xlsx), ("xls", ibis_formats::write_xls(&p).expect("xls")), ("ods", ibis_odf::write_ods(&p).expect("ods"))];
    for (kind, bytes) in written {
        let back = read_any(&bytes, &format!("rt.{kind}"));
        let print = &ibis_doc_model::sheet_calc::sheet_of_slide(&back.slides[0]).unwrap().print;
        assert!(!print.grid_lines, "{kind}: 読み直すと print.grid_lines が真");
        assert_eq!((print.paper, print.scale, print.centered, print.headings), (before.paper, before.scale, before.centered, before.headings), "{kind}: ほかの印刷の設定");
        let got = measure(&export_bytes(&bytes, &format!("rt.{kind}"), "pdf", &[]));
        assert_eq!(got.h200, 0, "{kind}: 読み直した PDF に枠線");
    }
}

/// T13 (R1): `test/corpus-report/xlsx/grid-lines-set-zero.xlsx` (`<printOptions gridLinesSet="0"/>`, showGridLines by default)
/// prints no grid lines: Excel (Microsoft 365 for Windows, 2026-12-22) prints only the text. The corpus report's
/// `xlsx::corpus_report_xlsx_grid_lines_set_zero_prints_gridlines` expected the opposite (Excel for the web's PDF, 2026-10-21) and was, now `..._prints_no_gridlines`,
/// turned round with the fix (the design's D1).
fn t13_corpus_c017_inverted() {
    let bytes = std::fs::read(crate::shell::scenario::repo_root().join("test/corpus-report/xlsx/grid-lines-set-zero.xlsx")).expect("the file");
    let got = measure(&export_bytes(&bytes, "grid-lines-set-zero.xlsx", "pdf", &[]));
    assert_eq!(got.h200, 0, "Excel は枠線を印刷しない：{got:?}");
}

// ----- guards -----

/// T08 (R7): borders of a hidden row and a hidden column, borders outside the print area and the inner sides of a merged
/// range print as Excel (today they do).
fn t08_hidden_kinds() {
    let files: Vec<String> = ["h01_hidden_row_borders", "h02_hidden_column_borders", "h03_borders_outside_print_area", "h04_merged_inner_borders"]
        .iter().map(|f| format!("xlsx/{f}.xlsx")).collect();
    let wrong = against_golden(&files);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T09 (R2, the control): gridLines="1" with a print area prints the grid over the print area only.
fn t09_gridlines_on_control() {
    let wrong = against_golden(&["xlsx/h05_gridlines_on_print_area.xlsx".to_string(), "xlsx/m_gl1_gsn_svn.xlsx".to_string()]);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T10 (R4): .xls and .ods Excel wrote from the xlsx (grid lines on, off, and the view's grid lines off) print as Excel prints them.
fn t10_xls_ods() {
    let wrong = against_golden(&golden_files("conv/"));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T11 (R5): the print dialog's 枠線 on prints the grid (the window's PDF), off again prints none; on and off are each one undo.
fn t11_print_dialog_toggle() {
    let file = "xlsx/m_nopo_svn.xlsx";
    let mut s = open(file);
    assert_eq!(window_pdf(&mut s, false, "t11_off0.xlsx"), golden(file));
    s.update(|e, _, cx| e.set_print(|p| p.grid_lines = true, None, cx));
    let on = window_pdf(&mut s, false, "t11_on.xlsx");
    assert_eq!(on, golden("xlsx/m_gl1_gsn_svn.xlsx"), "枠線をオン");
    s.update(|e, _, cx| e.set_print(|p| p.grid_lines = false, None, cx));
    assert_eq!(window_pdf(&mut s, false, "t11_off1.xlsx"), golden(file), "枠線をオフに戻す");
}

/// T14 (R8): the document screen: tables with borders none, no borders, Table Grid with nil cell sides, a none paragraph
/// border and a document grid print no lines; Table Grid (the control) prints its lines. `--export pdf`.
fn t14_docx_cli() {
    let wrong = against_golden(&golden_files("docx/"));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T15 (R8・R9): with the screen's 表のグリッド線の表示 and グリッド線 on, the window's PDF and print have no lines.
fn t15_docx_window() {
    for file in ["docx/d02_table_no_borders_normal.docx", "docx/d05_none_paragraph_and_grid.docx"] {
        let mut s = open(file);
        s.update(|e, _, cx| {
            e.resources.table_gridlines = true;
            e.gridlines_open = true;
            cx.notify();
        });
        for printing in [false, true] {
            assert_eq!(window_pdf(&mut s, printing, &format!("t15_{}_{}.docx", u8::from(printing), Path::new(file).file_stem().unwrap().to_string_lossy())), golden(file), "{file}（printing {printing}）");
        }
    }
}

/// T16 (R8): the presentation screen: tables of No Style, No Grid, lines of noFill, and the view's grid and guides
/// print no lines; solid lines (the control) print. `--export pdf`.
fn t16_pptx_cli() {
    let wrong = against_golden(&golden_files("pptx/"));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T17 (R8・R9): with the screen's グリッド線 (⇧F9) on, the window's PDF and print have no lines.
fn t17_pptx_window() {
    for file in ["pptx/p01_table_no_style_no_grid.pptx", "pptx/p04_view_grid_and_guides.pptx"] {
        let mut s = open(file);
        if !s.with(|e, _| e.is_pptx_gridlines_enabled()) {
            s.update(|e, _, cx| e.toggle_pptx_gridlines(cx));
        }
        assert!(s.with(|e, _| e.is_pptx_gridlines_enabled()), "グリッド線がオン");
        for printing in [false, true] {
            assert_eq!(window_pdf(&mut s, printing, &format!("t17_{}_{}.pptx", u8::from(printing), Path::new(file).file_stem().unwrap().to_string_lossy())), golden(file), "{file}（printing {printing}）");
        }
    }
}
