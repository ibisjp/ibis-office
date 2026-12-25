// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #400: text whose East Asian typeface this PC does not have (a Mac's "Songti SC", a name no PC has) or has without Japanese (Arial, and
//! "Helvetica", which Windows stands in for with Arial) is drawn in the typeface Office draws it in, in the document, the sheet and the slide
//! (`tasks/doc/test-design/issue-400-ea-fallback.md`). The files are `test/fixtures/issue400-ea-fallback/t/`
//! (`scripts/corpus/issue400_ea_fallback_fixtures.py`, one case a file), the right answers `office.windows.tsv` there: the East Asian families
//! of the PDFs of Microsoft 365 for Windows (Japanese) through `office_truth_win.ps1`, 2026-12-22, read by `issue400_ea_fallback_truth.py`
//! the way these tests read ibisOffice's PDF.
//!
//! The answers are Windows' (its font links and Office's stand-ins on a Japanese Windows): the tests end, saying so, on another OS or where
//! ＭＳ 明朝 is not installed. All are in `all()` (T01, T02, T04, T05, T07 and T09 were wrong before the fix, the others its guards).

use std::path::{Path, PathBuf};

const DIR: &str = "test/fixtures/issue400-ea-fallback";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue400_ea_t03_docx_missing_and_latin_east_asian_fonts_are_ms_mincho_guard", t03_docx_guards as fn()),
        ("shell::issue400_ea_t06_xlsx_arial_cell_is_ms_gothic_guard", t06_xlsx_guard),
        ("shell::issue400_ea_t08_pptx_missing_ea_and_theme_ea_guard", t08_pptx_guards),
        ("shell::issue400_ea_t01_docx_helvetica_east_asian_is_ms_mincho", t01_docx_subst_ja),
        ("shell::issue400_ea_t02_docx_helvetica_chinese_is_ms_mincho_and_its_link", t02_docx_subst_zh),
        ("shell::issue400_ea_t04_xlsx_missing_font_is_ms_gothic", t04_xlsx_missing),
        ("shell::issue400_ea_t05_xlsx_chinese_in_a_missing_font_is_microsoft_jhenghei", t05_xlsx_zh),
        ("shell::issue400_ea_t07_pptx_chinese_in_a_missing_font_is_microsoft_jhenghei", t07_pptx_zh),
        ("shell::issue400_ea_t09_pptx_theme_ea_after_a_latin_run", t09_pptx_theme_ea_after_latin),
    ]
}

/// (start of the font's name, lower case without spaces, hyphens and underscores; its family): the longer first. The same table as
/// `issue400_ea_fallback_truth.py`'s `FAMILIES`.
const FAMILIES: &[(&str, &str)] = &[
    ("microsoftjhengheiui", "Microsoft JhengHei UI"),
    ("microsoftjhenghei", "Microsoft JhengHei"),
    ("microsoftyaheiui", "Microsoft YaHei UI"),
    ("microsoftyahei", "Microsoft YaHei"),
    ("yugothicui", "Yu Gothic UI"),
    ("yugothic", "Yu Gothic"),
    ("yumincho", "Yu Mincho"),
    ("mspgothic", "MS PGothic"),
    ("mspmincho", "MS PMincho"),
    ("msuigothic", "MS UI Gothic"),
    ("msgothic", "MS Gothic"),
    ("msmincho", "MS Mincho"),
    ("nsimsun", "NSimSun"),
    ("simsun", "SimSun"),
    ("pmingliu", "PMingLiU"),
    ("mingliu", "MingLiU"),
    ("meiryoui", "Meiryo UI"),
    ("meiryo", "Meiryo"),
    ("malgungothic", "Malgun Gothic"),
    ("batang", "Batang"),
];

fn family(base: &str) -> Option<&'static str> {
    let key: String = base.rsplit('+').next().unwrap().chars().filter(|c| !matches!(c, ' ' | '-' | '_')).flat_map(char::to_lowercase).collect();
    FAMILIES.iter().find(|(start, _)| key.starts_with(start)).map(|(_, f)| *f)
}

/// The East Asian families of a PDF (its `/BaseFont` names as `FAMILIES` names them; the other fonts left out), sorted, joined by " + ".
fn east_asian(pdf: &Path) -> String {
    let bytes = std::fs::read(pdf).unwrap();
    let key = b"/BaseFont";
    let mut found = std::collections::BTreeSet::new();
    let mut i = 0;
    while let Some(p) = bytes[i..].windows(key.len()).position(|w| w == key) {
        let mut j = i + p + key.len();
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        if bytes.get(j) == Some(&b'/') {
            let start = j + 1;
            let mut end = start;
            while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || b"+_-".contains(&bytes[end])) {
                end += 1;
            }
            if let Some(f) = family(&String::from_utf8_lossy(&bytes[start..end])) {
                found.insert(f);
            }
        }
        i = j;
    }
    found.into_iter().collect::<Vec<_>>().join(" + ")
}

/// Office's answer for the test file `name` (`office.windows.tsv`).
fn office(name: &str) -> String {
    let tsv = std::fs::read_to_string(crate::shell::scenario::repo_root().join(DIR).join("office.windows.tsv")).expect("office.windows.tsv");
    tsv.lines()
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| l.split_once('\t').filter(|(f, _)| *f == name).map(|(_, v)| v.to_string()))
        .unwrap_or_else(|| panic!("{name} in office.windows.tsv"))
}

/// `t/<file>` exported as the command line's `--export pdf` does it, into a folder of the test's own.
fn export(file: &str) -> PathBuf {
    let bytes = std::fs::read(crate::shell::scenario::repo_root().join(DIR).join("t").join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let parsed = crate::parse_args_from(vec!["--export".to_string(), "pdf".to_string(), file.to_string()]).expect("the arguments");
    let stem = Path::new(file).file_stem().unwrap().to_string_lossy().into_owned();
    let out = crate::test_support::private_dir(&format!("issue400_ea_{}", stem.replace('-', "_")));
    let options = crate::export_options(&parsed, crate::export::Format::Pdf, out.clone(), stem.clone(), Some(file.to_string()), &bytes).expect("export_options");
    crate::export::export(ibis_formats::read(&bytes).unwrap_or_else(|e| panic!("{file}: {e}")), &options).unwrap_or_else(|e| panic!("{file}: {e}"));
    out.join(format!("{stem}.pdf"))
}

/// The answers are a Japanese Windows' with ＭＳ 明朝, ＭＳ ゴシック, SimSun and Microsoft JhengHei.
fn windows_with_the_fonts() -> bool {
    let Some(dir) = std::env::var_os("WINDIR").map(|w| PathBuf::from(w).join("Fonts")) else {
        eprintln!("not Windows: the answers are Windows' (skipped)");
        return false;
    };
    let have = ["msmincho.ttc", "msgothic.ttc", "simsun.ttc", "msjh.ttc"].iter().all(|f| dir.join(f).exists());
    if !have {
        eprintln!("ＭＳ 明朝, ＭＳ ゴシック, SimSun or Microsoft JhengHei is not on this PC (skipped)");
    }
    have
}

/// Every file of `files` against Office; the differences, one line each.
fn against_office(files: &[&str]) -> Vec<String> {
    files
        .iter()
        .filter_map(|file| {
            let stem = Path::new(file).file_stem().unwrap().to_string_lossy().into_owned();
            let (got, want) = (east_asian(&export(file)), office(&stem));
            (got != want).then(|| format!("{file}: ibisOffice [{got}], Office [{want}]"))
        })
        .collect()
}

fn check(files: &[&str], what: &str) {
    if !windows_with_the_fonts() {
        return;
    }
    let wrong = against_office(files);
    assert!(wrong.is_empty(), "{what}: {wrong:?}");
}

/// T01 (R1, M7-cjk-line.docx C66・C67): Japanese whose East Asian font is "Helvetica" (a name Windows stands in for with Arial, which has
/// no Japanese) is ＭＳ 明朝, as Word; not Yu Gothic UI.
fn t01_docx_subst_ja() {
    check(&["w-subst-ja.docx"], "Japanese in Helvetica is drawn as Word draws it");
}

/// T02 (R1, R2): Simplified Chinese in "Helvetica": ＭＳ 明朝, and the characters ＭＳ 明朝 does not have in SimSun (ＭＳ 明朝's font link).
fn t02_docx_subst_zh() {
    check(&["w-subst-zh.docx"], "Chinese in Helvetica is drawn as Word draws it");
}

/// T03 (R1, R2 guards): a Mac's font (Japanese, Chinese), Arial, and a run naming no East Asian font after a Latin run: ＭＳ 明朝 (and SimSun).
fn t03_docx_guards() {
    check(&["w-mac-ja.docx", "w-mac-zh.docx", "w-latin-ja.docx", "w-default-after-latin.docx"], "the document's guards");
}

/// T04 (R3): a cell whose font this PC does not have (a Mac's, a made-up name) is ＭＳ ゴシック, as Excel, even when the Normal style's font
/// is ＭＳ 明朝; not Yu Gothic UI.
fn t04_xlsx_missing() {
    check(&["x-mac-ja.xlsx", "x-none-ja.xlsx"], "a cell in a missing font is drawn as Excel draws it");
}

/// T05 (R4): Simplified Chinese in a cell whose font this PC does not have is all Microsoft JhengHei, as Excel; not split between
/// Yu Gothic UI and Microsoft JhengHei UI.
fn t05_xlsx_zh() {
    check(&["x-mac-zh.xlsx"], "Chinese in a missing font is drawn as Excel draws it");
}

/// T06 (R3 guard): Japanese in an Arial cell is ＭＳ ゴシック.
fn t06_xlsx_guard() {
    check(&["x-latin-ja.xlsx"], "the sheet's guard");
}

/// T07 (R4): Simplified Chinese in a run whose East Asian font this PC does not have is all Microsoft JhengHei, as PowerPoint; not split
/// between ＭＳ ゴシック and Microsoft JhengHei UI.
fn t07_pptx_zh() {
    check(&["p-mac-zh.pptx"], "Chinese in a missing font is drawn as PowerPoint draws it");
}

/// T08 (R3, R5 guards): Japanese in a missing East Asian font is ＭＳ ゴシック (the theme's East Asian font ＭＳ 明朝 is not taken); a run
/// naming no East Asian font, alone in its paragraph, takes the theme's (ＭＳ 明朝).
fn t08_pptx_guards() {
    check(&["p-mac-ja.pptx", "p-theme-ea.pptx"], "the slide's guards");
}

/// T09 (R5): a run naming no East Asian font after a run in Arial takes the theme's East Asian font (ＭＳ 明朝), as PowerPoint; not ＭＳ ゴシック.
fn t09_pptx_theme_ea_after_latin() {
    check(&["p-theme-ea-after-latin.pptx"], "the theme's East Asian font after a Latin run");
}
