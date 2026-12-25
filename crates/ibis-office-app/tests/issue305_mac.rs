// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #305, the reporter's comment of 2026-12-13 on 0.8.12 for macOS (`tasks/doc/test-design/issue-305-mac.md`), on every OS (the cases are of a PC without GDI or without
//! the typeface; on Windows they hold as well):
//! - (a) T22 to T24: the pitch of wrapped lines of typefaces this PC may not have (BIZ UD明朝 Medium, BIZ UDP明朝 Medium, UD デジタル 教科書体 N-R, Century) is Excel for Windows' (its PDF,
//!   `tasks/doc/test-design/issue-305-excel.tsv`), not the pitch of the typeface drawn in their place (macOS 0.8.12: BIZ UDP明朝 and UD デジタル 教科書体 11.04 for 12.24 and 13.68, Century 13.92 for
//!   14.28), and the other typefaces of the same book keep Excel's pitch.
//! - (b) T25 to T27: a row of wrapped kana in a Latin typeface (Calibri, Arial, Times New Roman, Century) is as high as Excel for Windows makes it: Excel counts the lines by the
//!   kana's width on its screen in the typeface it takes for them (ＭＳ ゴシック or ＭＳ 明朝, 16 pixels each at 11 pt), not by the printed lines (macOS 0.8.12: 73.92 and 88.68 for
//!   Excel's 88.71 and 103.44 at 72 and 88 kana in Calibri 11).
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn export_pdf(file: &Path, name: &str) -> PathBuf {
    let dir = root().join("target").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // The app's own settings folder for the run, not the user's (`IBIS_SETTINGS_DIR`).
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", dir.join("settings"))
        .env("IBIS_NO_SINGLE_INSTANCE", "1")
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(file)
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
    dir.join(format!("{}.pdf", file.file_stem().unwrap().to_string_lossy()))
}

/// Each page's characters, a character drawn twice where it is (a bold face made from the regular one) read once, in the page's reading order (by line, then from the left).
fn page_chars(pdf: &Path) -> Vec<Vec<ibis_office_pdf::ibis_pdf::scene::CharBox>> {
    let mut doc = ibis_office_pdf::PdfViewerState::open(std::fs::read(pdf).unwrap()).expect("our PDF opens");
    (0..doc.page_count())
        .map(|page| {
            let scene = doc.page_scene(page).expect("the page reads");
            let all = &scene.text_index.chars;
            let mut chars: Vec<_> = all
                .iter()
                .enumerate()
                .filter(|&(k, c)| k == 0 || !(all[k - 1].ch == c.ch && (all[k - 1].rect_pt.x0 - c.rect_pt.x0).abs() < 1.0 && (all[k - 1].rect_pt.y0 - c.rect_pt.y0).abs() < 1.0))
                .map(|(_, c)| c.clone())
                .collect();
            chars.sort_by(|a, b| ((a.rect_pt.y0 * 4.0).round()).total_cmp(&(b.rect_pt.y0 * 4.0).round()).then(a.rect_pt.x0.total_cmp(&b.rect_pt.x0)));
            chars
        })
        .collect()
}

fn top(c: &ibis_office_pdf::ibis_pdf::scene::CharBox) -> f32 {
    c.rect_pt.y0.min(c.rect_pt.y1)
}

/// Whether the characters are one word side by side on a line.
fn side_by_side(w: &[ibis_office_pdf::ibis_pdf::scene::CharBox]) -> bool {
    w.windows(2).all(|p| (p[1].rect_pt.y0 - p[0].rect_pt.y0).abs() < 0.5 && p[1].rect_pt.x0 > p[0].rect_pt.x0 && p[1].rect_pt.x0 - p[0].rect_pt.x1 < 2.0)
}

/// The tops of the lines `NNN-LL` of `line-pitch-matrix.xlsx`'s cells by `NNN`, read on the page that has most of a cell's lines (as `issue305_vertical_alignment.rs` reads them).
fn matrix_line_tops(pdf: &Path) -> HashMap<u32, Vec<f32>> {
    let mut out: HashMap<u32, Vec<(usize, u32, f32)>> = HashMap::new();
    for (page, chars) in page_chars(pdf).iter().enumerate() {
        for i in 0..chars.len().saturating_sub(5) {
            let label: String = chars[i..i + 6].iter().map(|c| c.ch).collect();
            let b = label.as_bytes();
            let starts = i == 0 || !chars[i - 1].ch.is_ascii_digit() || !side_by_side(&chars[i - 1..i + 1]);
            if b.len() == 6 && b[3] == b'-' && b.iter().enumerate().all(|(k, c)| k == 3 || c.is_ascii_digit()) && starts && side_by_side(&chars[i..i + 6]) {
                out.entry(label[..3].parse().unwrap()).or_default().push((page, label[4..].parse().unwrap(), top(&chars[i])));
            }
        }
    }
    out.into_iter()
        .map(|(id, v)| {
            let page = v.iter().map(|p| p.0).max_by_key(|&pg| (v.iter().filter(|p| p.0 == pg).count(), std::cmp::Reverse(pg))).unwrap_or(0);
            let mut v: Vec<(u32, f32)> = v.into_iter().filter(|p| p.0 == page).map(|p| (p.1, p.2)).collect();
            v.sort_by_key(|p| p.0);
            (id, v.into_iter().map(|p| p.1).collect())
        })
        .collect()
}

/// `issue-305-excel.tsv`'s cells laid out by line feeds (ids 1 to 148): (id, typeface, size, Excel's PDF pitch).
fn excel_matrix() -> Vec<(u32, String, f32, f32)> {
    std::fs::read_to_string(root().join("tasks/doc/test-design/issue-305-excel.tsv"))
        .unwrap()
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.get(5) == Some(&"newline")).then(|| Some((f[0].parse().ok()?, f[1].to_string(), f[2].parse().ok()?, f[6].parse().ok()?))).flatten()
        })
        .collect()
}

/// The typefaces of the reporter's comment (a): Office's, not on a Mac (nor on Linux): the ones whose pitch was the substitute's.
const MISSING: [&str; 4] = ["BIZ UD明朝 Medium", "BIZ UDP明朝 Medium", "UD デジタル 教科書体 N-R", "Century"]; // i18n-ok（書体の名前）

/// The matrix's cells of `which` typefaces against Excel's pitch, every one compared (not stopping at the first): the failures, and the whole table for the message.
fn matrix_failures(which: impl Fn(&str) -> bool, name: &str) -> (usize, Vec<String>, Vec<String>) {
    let tops = matrix_line_tops(&export_pdf(&root().join("test/fixtures/issue305/line-pitch-matrix.xlsx"), name));
    let (mut checked, mut failed, mut table) = (0, Vec::new(), Vec::new());
    for (id, font, size, excel) in excel_matrix().into_iter().filter(|c| which(&c.1)) {
        let Some(lines) = tops.get(&id).filter(|l| l.len() == 6) else {
            failed.push(format!("{id} {font} {size}: the 6 lines are not read ({:?})", tops.get(&id).map(Vec::len)));
            continue;
        };
        let ours = (lines[5] - lines[0]) / 5.0;
        let row = format!("{id} {font} {size} pt: {ours:.2} (Excel {excel:.2}, {:+.2})", ours - excel);
        if (ours - excel).abs() > 0.25 {
            failed.push(row.clone());
        }
        table.push(row);
        checked += 1;
    }
    (checked, failed, table)
}

/// T22 (a): BIZ UD明朝 Medium, BIZ UDP明朝 Medium, UD デジタル 教科書体 N-R and Century at 9, 10.5, 11, 14, 20 and 36 pt (kana; Century's ASCII line too), 30 cells, 6 lines each:
/// the pitch is Excel for Windows' PDF's within 0.25 pt (BIZ UD 11 pt 12.24, UD デジタル 教科書体 11 pt 13.68, Century 11 pt 14.28).
#[test]
#[cfg_attr(target_os = "linux", ignore = "#305 mac (a): Linux では未測（直しは macOS だけ。lan-linux で測ってから外す）")]
fn issue305_t22_missing_typefaces_pitch_pdf() {
    let (checked, failed, table) = matrix_failures(|f| MISSING.contains(&f), "issue305-t22");
    eprintln!("{table:#?}");
    assert!(failed.is_empty(), "{} of {checked} cells are off Excel's pitch by more than 0.25 pt: {failed:#?}", failed.len());
    assert_eq!(checked, 30, "30 cells read");
}

/// T23 (a, the control): every other cell of the matrix laid out by line feeds (游明朝, 游ゴシック, Yu Gothic UI, メイリオ, Meiryo UI, BIZ UDゴシック, BIZ UDPゴシック, the 4 ＭＳ
/// typefaces, Arial, Times New Roman, Calibri at 6 sizes, the ASCII lines, the bold ones): Excel's pitch within 0.25 pt, as the reporter found on macOS 0.8.12 (15 of 19 columns),
/// so that a change for T22 does not move them. (游ゴシック 36 pt's labels, id 12, are not read by this reader: `issue305_vertical_alignment.rs`.)
#[test]
#[cfg_attr(target_os = "linux", ignore = "#305 mac: Linux では未測（游明朝・メイリオなどの代わりの書体が Mac と違う。Linux で測ってから外す）")]
fn issue305_t23_other_typefaces_keep_pitch_pdf() {
    let (checked, failed, table) = matrix_failures(|f| !MISSING.contains(&f), "issue305-t23");
    eprintln!("{table:#?}");
    let unread: Vec<&String> = failed.iter().filter(|f| f.contains("not read")).collect();
    let off: Vec<&String> = failed.iter().filter(|f| !f.contains("not read")).collect();
    assert!(off.is_empty(), "{} of {checked} cells are off Excel's pitch by more than 0.25 pt: {off:#?}", off.len());
    assert!(unread.len() <= 1 && checked >= 117, "{checked} of 118 cells read; not read: {unread:#?}");
}

/// T24 (a, the reporter's book): `fonts-pitch.xlsx` (`test/github-issue/305/`, not in git: skipped, and said so, where the PC has not got it), its 19 columns of 10 lines `01` to `10`
/// (11 pt; sheet 和文: 11 Japanese typefaces, sheet 欧文: 4 Latin typefaces, a kana and a Latin column each): line 01 to line 10 over 9 is Excel's within 0.25 pt (the reporter's table of
/// the comment of 2026-12-13; BIZ UDP明朝 Medium 12.24, UD デジタル 教科書体 N-R 13.68 and Century 14.28 were 11.04, 11.04 and 13.92 on macOS 0.8.12, the other 15 Excel's).
#[test]
#[cfg_attr(target_os = "linux", ignore = "#305 mac (a): Linux では未測（直しは macOS だけ。lan-linux で測ってから外す）")]
fn issue305_t24_reporter_fonts_pitch_pdf() {
    let book = root().join("test/github-issue/305/fonts-pitch.xlsx");
    if !book.exists() {
        eprintln!("SKIPPED: {} is not on this PC (scripts/test-data.py pull)", book.display());
        return;
    }
    // The columns in the order of the sheets and from the left (the headings of row 1), and Excel's pitch.
    let excel: [(&str, f32); 19] = [
        ("游明朝", 18.60), ("BIZ UDゴシック", 12.24), ("BIZ UDPゴシック", 12.24), ("BIZ UD明朝 Medium", 12.24), ("BIZ UDP明朝 Medium", 12.24), ("ＭＳ Ｐ明朝", 12.24), // i18n-ok（書体の名前）
        ("Yu Gothic UI", 16.56), ("Meiryo UI", 15.72), ("UD デジタル 教科書体 N-R", 13.68), ("游ゴシック", 18.48), ("ＭＳ Ｐゴシック", 12.24), // i18n-ok（書体の名前）
        ("Arial (kana)", 13.68), ("Arial (Latin)", 13.68), ("Times New Roman (kana)", 13.92), ("Times New Roman (Latin)", 13.92), ("Century (kana)", 14.28), ("Century (Latin)", 14.28),
        ("Calibri (kana)", 14.52), ("Calibri (Latin)", 14.52),
    ];
    let pages = page_chars(&export_pdf(&book, "issue305-t24"));
    // The tops of each column's lines 01 and 10 (`01` and `10` at the start of a line), by the column's left edge.
    let mut columns: Vec<(usize, f32, Option<f32>, Option<f32>)> = Vec::new();
    for (page, chars) in pages.iter().enumerate() {
        for i in 0..chars.len().saturating_sub(2) {
            let (a, b) = (chars[i].ch, chars[i + 1].ch);
            let first = matches!((a, b), ('0', '1') | ('1', '0')) && (i == 0 || !chars[i - 1].ch.is_ascii_digit() || !side_by_side(&chars[i - 1..i + 1])) && side_by_side(&chars[i..i + 2]);
            if !first {
                continue;
            }
            let x = chars[i].rect_pt.x0.min(chars[i].rect_pt.x1);
            let at = columns.iter().position(|c| c.0 == page && (c.1 - x).abs() < 2.0).unwrap_or_else(|| {
                columns.push((page, x, None, None));
                columns.len() - 1
            });
            if a == '0' { columns[at].2.get_or_insert(top(&chars[i])) } else { columns[at].3.get_or_insert(top(&chars[i])) };
        }
    }
    columns.sort_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
    let pitches: Vec<f32> = columns.iter().filter_map(|c| Some((c.3? - c.2?) / 9.0)).collect();
    let table: Vec<String> = excel.iter().zip(&pitches).map(|((name, e), ours)| format!("{name}: {ours:.2} (Excel {e:.2}, {:+.2})", ours - e)).collect();
    eprintln!("{table:#?}");
    assert_eq!(pitches.len(), 19, "19 columns read: {pitches:?}");
    let failed: Vec<&String> = excel.iter().zip(&pitches).zip(&table).filter(|(((_, e), ours), _)| (*ours - e).abs() > 0.25).map(|(_, row)| row).collect();
    assert!(failed.is_empty(), "{} of 19 columns are off Excel's pitch by more than 0.25 pt: {failed:#?}", failed.len());
}

/// The rows of a book whose cells in column A are labels (`label(text)` gives a row's key from the text of a line), top aligned in one typeface: each row's height as the
/// difference of its label's top and the next row's, where both are on one page. (Rows of one sheet in the order of the pages.)
fn label_rows(pdf: &Path, label: impl Fn(&str) -> Option<String>) -> Vec<(String, f32)> {
    let mut tops: Vec<(String, usize, f32)> = Vec::new();
    for (page, chars) in page_chars(pdf).iter().enumerate() {
        let mut i = 0;
        while i < chars.len() {
            let mut j = i + 1;
            while j < chars.len() && side_by_side(&chars[j - 1..j + 1]) {
                j += 1;
            }
            let word: String = chars[i..j].iter().map(|c| c.ch).collect();
            if let Some(key) = label(&word) {
                tops.push((key, page, top(&chars[i])));
            }
            i = j;
        }
    }
    tops.windows(2).filter(|w| w[0].1 == w[1].1).map(|w| (w[0].0.clone(), w[1].2 - w[0].2)).collect()
}

/// `mac-kana-rows.excel.tsv`: (sheet and row as `SnRnn`, Excel for Windows' PDF's row height) for the rows measured (the empty ones are to be measured on the Windows PC:
/// `tasks/doc/requests/2026-12-20-305-mac-kana-rows-windows.md`).
fn excel_kana_rows() -> Vec<(String, String, Option<f32>)> {
    std::fs::read_to_string(root().join("test/fixtures/issue305/mac-kana-rows.excel.tsv"))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("sheet\t"))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (format!("{}R{:02}", f[0], f[3].parse::<u32>().unwrap()), format!("{} {} pt, {} kana", f[1], f[2], f[4]), f.get(5).and_then(|v| v.parse().ok()))
        })
        .collect()
}

/// The rows of `mac-kana-rows.xlsx` from its PDF, by `SnRnn`.
fn kana_rows(name: &str) -> HashMap<String, f32> {
    let pdf = export_pdf(&root().join("test/fixtures/issue305/mac-kana-rows.xlsx"), name);
    // A label runs on into its row's kana where they are close (the word reader joins them): the label is the word's first 5 characters.
    label_rows(&pdf, |w| {
        let w: String = w.chars().take(5).collect();
        (w.len() == 5 && w.starts_with('S') && w.as_bytes()[2] == b'R' && w[1..2].parse::<u8>().is_ok() && w[3..].parse::<u8>().is_ok()).then_some(w)
    })
    .into_iter()
    .collect()
}

/// T25 (b): Calibri 11 (the reporter's lengths: 10, 24, 40, 56, 72 and 88 kana, and 104) in `mac-kana-rows.xlsx`, a row of wrapped kana is Excel for Windows' height within 0.25 pt:
/// 40 kana 44.28, 72 kana 88.71, 88 kana 103.44 (the reporter's Excel and this project's Windows PC's, `scripts/corpus/drk_expect.tsv` #407; 14 kana a line on Excel's screen,
/// 16 pixels each in ＭＳ ゴシック), and the other rows where `mac-kana-rows.excel.tsv` has Excel's value.
#[test]
#[cfg_attr(target_os = "linux", ignore = "#305 mac (b): Linux では未測（直しは macOS だけ。lan-linux で測ってから外す）")]
fn issue305_t25_calibri_kana_rows_pdf() {
    kana_rows_against_excel(|key| key.starts_with("S1"), "issue305-t25", 7);
}

/// T26 (b): the same in Calibri 20, Arial 11 (ＭＳ ゴシック), Times New Roman 11 and Century 11 (ＭＳ 明朝; Century is not on a Mac), where `mac-kana-rows.excel.tsv` has Excel's
/// value: all 27 rows measured on Windows Excel 365 (`tasks/doc/requests/2026-12-20-305-mac-kana-rows-windows.md`).
#[test]
#[cfg_attr(not(windows), ignore = "#305 mac (b): Windows の Excel 値は 2026-12-20 計測済み。Mac は mac-305-fix 後に T26 確認待ち、Linux は未測")]
fn issue305_t26_other_latin_kana_rows_pdf() {
    kana_rows_against_excel(|key| !key.starts_with("S1"), "issue305-t26", 27);
}

fn kana_rows_against_excel(which: impl Fn(&str) -> bool, name: &str, at_least: usize) {
    let ours = kana_rows(name);
    let (mut checked, mut failed, mut table, mut unmeasured) = (0, Vec::new(), Vec::new(), 0);
    for (key, what, excel) in excel_kana_rows().into_iter().filter(|c| which(&c.0)) {
        let Some(&h) = ours.get(&key) else {
            failed.push(format!("{key} ({what}): the row is not read"));
            continue;
        };
        let Some(e) = excel else {
            unmeasured += 1;
            table.push(format!("{key} ({what}): {h:.2} (Excel not measured yet)"));
            continue;
        };
        let row = format!("{key} ({what}): {h:.2} (Excel {e:.2}, {:+.2})", h - e);
        if (h - e).abs() > 0.25 {
            failed.push(row.clone());
        }
        table.push(row);
        checked += 1;
    }
    eprintln!("{table:#?}");
    eprintln!("{checked} rows compared, {unmeasured} without Excel's value yet");
    assert!(failed.is_empty(), "{} of {checked} rows are off Excel's height by more than 0.25 pt: {failed:#?}", failed.len());
    assert!(checked >= at_least, "{checked} rows compared, at least {at_least} expected");
}

/// T27 (b, the reporter's book): `wrap-row-height-fonts.xlsx` (`test/github-issue/407/`, not in git: skipped, and said so, where the PC has not got it), its third sheet (Calibri 11):
/// the rows labelled 3行 and 5行 are Excel's 44.28 and 88.71 within 0.25 pt (the row of 6行 has no label under it to measure by; T25 has its text with one).
#[test]
#[cfg_attr(target_os = "linux", ignore = "#305 mac (b): Linux では未測（直しは macOS だけ。lan-linux で測ってから外す）")]
fn issue305_t27_reporter_calibri_rows_pdf() {
    let book = root().join("test/github-issue/407/wrap-row-height-fonts.xlsx");
    if !book.exists() {
        eprintln!("SKIPPED: {} is not on this PC (scripts/test-data.py pull)", book.display());
        return;
    }
    let pdf = export_pdf(&book, "issue305-t27");
    // The rows labelled 1行 to 5行 of each of the three sheets (6行 has no label under it); the third sheet's are the last five read.
    let rows = label_rows(&pdf, |w| (w.chars().count() == 2 && w.ends_with('行') && w.chars().next().is_some_and(|c| c.is_ascii_digit())).then(|| w.to_string())); // i18n-ok（起票者の本の字）
    let calibri: Vec<&(String, f32)> = rows.iter().rev().take(5).collect::<Vec<_>>().into_iter().rev().collect();
    let mut failed = Vec::new();
    for (label, excel) in [("3行", 44.28f32), ("5行", 88.71)] { // i18n-ok（起票者の本の字）
        match calibri.iter().find(|r| r.0 == label) {
            Some((_, h)) if (h - excel).abs() <= 0.25 => {}
            Some((_, h)) => failed.push(format!("{label}: {h:.2} (Excel {excel:.2})")),
            None => failed.push(format!("{label}: not read")),
        }
    }
    assert!(failed.is_empty(), "{failed:#?}; the third sheet's rows: {calibri:?}");
}
