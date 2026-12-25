// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The widest digit of a font, in pixels at a device resolution.
//!
//! Excel for Windows counts a column's width in characters of its Normal font's widest digit
//! (`MDW`, ECMA-376 Part 1 18.3.1.13) and measures that digit through GDI (`GetCharWidth32` of
//! `0`..`9`) on the device it lays out for: whole pixels at 96 dpi on the screen, at the printer's
//! resolution (600 dpi for "Microsoft Print to PDF") when it prints. The font is made `round(pt × dpi /
//! 72)` pixels high, as `MulDiv(pt, dpi, 72)` does, and GDI's hinting decides the width: Calibri 11 pt
//! is 7 px on the screen though 0.5068 em × 15 px is 7.6. So it is asked of GDI, not worked out.
//!
//! Where GDI is not there (macOS, Linux), `None`: the caller falls back on half an em, a digit's width in the
//! fonts Office's defaults come in. A font this machine does not have is measured as Excel does, in whatever GDI's
//! font mapper gives for it.

use std::cell::RefCell;
use std::collections::HashMap;

/// One GDI measure at a time in the process: measuring in several threads at once gave other widths now and then (a file
/// opened in two threads read other column counts than one opened alone, only on Windows), so the measures take turns.
#[cfg(windows)]
static GDI: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// How many times `gdi_face_class` has gone to GDI (a test counts them: a caller that keeps the answer asks once for a typeface).
pub static GDI_FACE_CLASS_CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Whether Excel for Windows' measures are asked of GDI here: on Windows, unless `IBIS_WITHOUT_GDI` is set (to anything but `0`) or `set_without_gdi(true)` was called. Without
/// GDI every measure of this module is `None` and the callers take the path of macOS, Linux and the browser (the font file's values, the table of the typefaces Office ships), so
/// that path can be run and compared with Excel's PDFs on the PC that has Excel (GitHub issue #364: macOS' rows were taller than Windows' with the same workbook).
pub fn gdi_available() -> bool {
    use std::sync::atomic::Ordering;
    if !cfg!(windows) {
        return false;
    }
    match WITHOUT_GDI.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => {
            let off = std::env::var("IBIS_WITHOUT_GDI").is_ok_and(|v| !v.is_empty() && v != "0");
            WITHOUT_GDI.store(if off { 1 } else { 2 }, Ordering::Relaxed);
            !off
        }
    }
}

/// Turns GDI off (`true`) or on for the process (`gdi_available`), for a test of the path without it. The measures already cached stay.
pub fn set_without_gdi(without: bool) {
    WITHOUT_GDI.store(if without { 1 } else { 2 }, std::sync::atomic::Ordering::Relaxed);
}

/// 0 not decided yet (the environment is read once), 1 without GDI, 2 with it.
static WITHOUT_GDI: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The pixels a column has beyond its characters (the cell's margins on both sides and the grid line) where the font's widest digit is `digit`
/// pixels: `2 ceil(digit / 4) + 1`, the margin a quarter of the digit on each side (5 for digits of 7 and 8 px, Calibri 11 and ＭＳ Ｐゴシック 11; 7 for 9 px,
/// 游ゴシック 12: Microsoft Excel 365 opens a sheet of `baseColWidth="10"` in 游ゴシック 12 with columns of 104 px, 90 + 7 rounded up to 8, #365 T19).
pub fn column_padding_px(digit: f64) -> f64 {
    2.0 * (digit / 4.0).ceil() + 1.0
}

/// The widest of the digits `0`..`9` of `font` at `pt` points, in pixels of a `dpi` device: the one function every column width, printed digit and turned cell asks.
/// GDI's measure where it is there, else what GDI measures, from the table of the typefaces Office ships (`set_office_digit`): GDI's own widest digit at the ppem (its
/// GetCharWidth32W after the hinting, copied for ppem 8 to 254 on Windows), or for a face the table has no row of, the typeface's widest digit advance scaled to the em and
/// rounded (GitHub issue #364: without GDI the column of 30 characters of 游ゴシック 11 pt was counted in 7 px digits where Excel's are 8, and wrapped text one line more).
/// The advance rounded is GDI's in 45 of 48 typefaces and sizes measured; the hinting makes the others (Calibri 11 pt is 7 px, its advance 7.6), which only GDI's own
/// widths have. `None` for a typeface with neither (`digit_px` then takes half an em).
pub fn max_digit_px(font: &str, pt: f64, dpi: f64) -> Option<u32> {
    ibis_tls::thread_local! {
        static CACHE: RefCell<HashMap<(String, u64, u64), Option<u32>>> = RefCell::new(HashMap::new());
    }
    let key = (font.to_string(), pt.to_bits(), dpi.to_bits());
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&key).copied()) {
        return hit;
    }
    // GDI can fail for a moment when other threads are using it at the same time (a device context or a font that cannot be
    // made): a measure that failed is asked again, and only an answer is kept (a failure kept would make a file open with
    // other column widths on one thread than on another).
    let measured = (0..3).find_map(|_| measure(font, pt, dpi)).or_else(|| (!gdi_available()).then(|| digit_from_advance(font, pt, dpi)).flatten());
    if measured.is_some() {
        CACHE.with(|c| c.borrow_mut().insert(key, measured));
    }
    measured
}

/// `max_digit_px`, or half an em where the typeface has no values here at all (no GDI and not in the table of the typefaces Office ships: a digit is about half an em in
/// the typefaces Office's defaults come in, Calibri 0.51, Arial and 游ゴシック 0.56, ＭＳ Ｐゴシック 0.5).
pub fn digit_px(font: &str, pt: f64, dpi: f64) -> u32 {
    max_digit_px(font, pt, dpi).unwrap_or_else(|| (pt * dpi / 72.0 * 0.5).round().max(1.0) as u32)
}

/// The typeface's widest digit at the em GDI makes for `pt` at `dpi` (`round(pt × dpi / 72)` pixels): GDI's own where the table has it, else the advance in font units scaled and rounded.
fn digit_from_advance(font: &str, pt: f64, dpi: f64) -> Option<u32> {
    let ppem = (pt * dpi / 72.0).round();
    let (gdi, units_per_em, advance) = OFFICE_DIGIT.get()?(font.trim(), ppem as u32)?;
    gdi.or_else(|| (units_per_em > 0.0 && advance > 0.0).then(|| ((advance * ppem / units_per_em).round() as u32).max(1)))
}

/// A typeface's digits at a ppem, for `max_digit_px` where GDI is not there: GDI's widest digit there if known, and `(unitsPerEm, the widest advance of the digits 0 to 9)` in font
/// units (set by the render crate from the table of the typefaces Office ships).
pub type OfficeDigit = fn(&str, u32) -> Option<(Option<u32>, f64, f64)>;

static OFFICE_DIGIT: std::sync::OnceLock<OfficeDigit> = std::sync::OnceLock::new();

/// Sets `OfficeDigit` (the first call counts).
pub fn set_office_digit(f: OfficeDigit) {
    let _ = OFFICE_DIGIT.set(f);
}

/// Whether GDI files a face in the Swiss family (`tmPitchAndFamily & 0xF0 == FF_SWISS`, sans serif) from its OS/2 table: PANOSE bFamilyType 2 (Latin text), bSerifStyle 11 to 15
/// (the sans serif styles), bProportion not 9 (monospaced: FF_MODERN), and `ulCodePageRange1` without the Japanese code page (bit 17: FF_MODERN). GDI's own families of the 232
/// faces of this PC's Windows Fonts folder all agree (2026-12-09, `tasks/doc/test-design/issue-364.md` section 7: 79 Swiss; the other sans serif ones are 6 monospaced and 8
/// Japanese faces, Yu Gothic UI, Meiryo UI, MS UI Gothic and the like, which GDI files as Modern). The one rule for GDI's family both where GDI is there (the bytes from
/// the face GDI chose) and where it is not (from the typeface's file or the table of the typefaces Office ships: `set_face_class`).
pub fn gdi_family_is_swiss_by_class(panose_family: u8, serif_style: u8, proportion: u8, code_pages: u32) -> bool {
    panose_family == 2 && (11..=15).contains(&serif_style) && proportion != 9 && code_pages & (1 << 17) == 0
}

/// A typeface's `(PANOSE bFamilyType, bSerifStyle, bProportion, ulCodePageRange1)` where GDI is not there (set by the render crate: the installed typeface's file, else the
/// table of the typefaces Office ships).
pub type FaceClass = fn(&str) -> Option<(u8, u8, u8, u32)>;

static FACE_CLASS: std::sync::OnceLock<FaceClass> = std::sync::OnceLock::new();

/// Sets `FaceClass` (the first call counts).
pub fn set_face_class(f: FaceClass) {
    let _ = FACE_CLASS.set(f);
}

#[cfg(windows)]
fn measure(font: &str, pt: f64, dpi: f64) -> Option<u32> {
    if !gdi_available() {
        return None;
    }
    let _turn = GDI.lock().unwrap_or_else(|e| e.into_inner());
    use std::ffi::c_void;
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateFontW(height: i32, width: i32, escapement: i32, orientation: i32, weight: i32, italic: u32, underline: u32, strike_out: u32, charset: u32, out_precision: u32, clip_precision: u32, quality: u32, pitch_and_family: u32, face: *const u16) -> *mut c_void;
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, object: *mut c_void) -> *mut c_void;
        fn GetCharWidth32W(dc: *mut c_void, first: u32, last: u32, widths: *mut i32) -> i32;
        fn DeleteObject(object: *mut c_void) -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
    }
    if font.is_empty() || pt <= 0.0 || dpi <= 0.0 {
        return None;
    }
    let name: Vec<u16> = font.encode_utf16().chain(std::iter::once(0)).collect();
    if name.len() > 32 {
        return None;
    }
    let height = -((pt * dpi / 72.0).round() as i32);
    // SAFETY: plain GDI calls on objects made and freed here.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let object = CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, name.as_ptr());
        let mut result = None;
        if !object.is_null() {
            let old = SelectObject(dc, object);
            // (A font this machine does not have is the one GDI's font mapper gives instead, as it is for Excel:
            // the name of a generic Mincho or Gothic, a font the file's author had.)
            let mut widths = [0i32; 10];
            if GetCharWidth32W(dc, 0x30, 0x39, widths.as_mut_ptr()) != 0 {
                result = widths.iter().copied().max().filter(|w| *w > 0).map(|w| w as u32);
            }
            SelectObject(dc, old);
            DeleteObject(object);
        }
        DeleteDC(dc);
        result
    }
}

/// The height of a standard row (a row with no height of its own) of a font on a device where the em is `ppem` pixels, from GDI's `TEXTMETRIC` values at that size, in pixels of
/// the device: the screen (96 dpi, `printer` false) or Excel for Windows' printer (600 dpi, `printer` true). The pitch of a stacked (255 degrees) line is the same number
/// (GitHub issue #189; Excel 365's screen (`StandardHeight` of 24 Normal fonts at 13 sizes) and PDFs and EMFs of 22 typefaces,
/// `tasks/doc/requests/2026-11-28-189-stacked-pitch-xlsx-findings.md`).
///
/// - Screen: `screen_row_px`, the one rule of a row on the screen (the row a cell's line is fitted to, `ibis-office-xlsx`'s `row_fit`, is the same function).
/// - Printer: `tmAscent + tmDescent + tmExternalLeading + 8` for a font without the Japanese code page (`ulCodePageRange1` bit 17), else
///   `max(tmAscent + tmInternalLeading + 2 floor(tmExternalLeading / 2), ppem + 2) + 8`; the 8 is the grid line (8 pixels of 0.12 pt).
///   `japanese` is that bit.
pub fn standard_row_px_from_metrics(ascent: i32, descent: i32, external_leading: i32, ppem: i32, japanese: bool, printer: bool) -> i32 {
    if !printer {
        return screen_row_px(ascent, descent, external_leading, ppem);
    }
    // Never under the line's own height `tmAscent + tmDescent` (GitHub issue #305: UD デジタル 教科書体 N / NP / NK at 11 pt, ppem 92, tmAscent 81, tmDescent 25: 114 pixels in Excel 365's PDF, where the
    // first two terms give 103 and 94 + 8; HG and BIZ UD typefaces, whose line is no higher than the em, are as before).
    printed_row(ascent, descent, external_leading, ppem, japanese, GRID_LINE_PX)
}

/// The height of one line of a font in a row of Excel for Windows' screen (96 dpi), in pixels, from GDI's `tmAscent`, `tmDescent` and `tmExternalLeading` where the em is
/// `ppem` pixels: `tmAscent + tmDescent + pad + extra` with `pad = |ppem - tmAscent| + 1` and `extra = 2 max(0, floor((tmExternalLeading - t) / 2))`, `t` 0 where the ascent is
/// the em and 1 where it is not. The standard row of a Normal font and the row a cell's text is fitted to are both this number (`standard_row_px_from_metrics`, and
/// `ibis-office-xlsx`'s `row_fit` from the font file's values, which equal GDI's). Measured: Excel 365's rows of 游ゴシック, 游明朝, SimSun, Arial, Times New Roman, メイリオ and
/// ＭＳ Ｐゴシック at ppem 11 to 100 (945 of 945, `tasks/doc/m77-row-height-table.tsv`), and 23 more typefaces (the module comment of `row_fit`). Unknown: why Excel adds `pad`,
/// and why the step of the external leading comes one pixel earlier where the ascent is the em.
///
/// The line keeps 2 pixels under its baseline: where `tmDescent` is under 2 it is taken as 2 and the em grows by what it lacked (GitHub issues #305 and #364: BIZ UDゴシック,
/// BIZ UDPゴシック, BIZ UD明朝 Medium and BIZ UDP明朝 Medium at 6 to 9 pt, ppem 8 to 12, `tmDescent` 1: Excel 365's `StandardHeight` 9, 9.75, 9.75, 10.5, 11.25, 11.25 and 12 pt
/// at 6 to 9 pt, `ppem + 4` pixels, where from ppem 13, `tmDescent` 2, it is `ppem + 3`; a printed line keeps 2 screen pixels under its last baseline the same way,
/// `printed_line_parts`).
pub fn screen_row_px(ascent: i32, descent: i32, external_leading: i32, ppem: i32) -> i32 {
    let (above, below) = screen_row_parts(ascent, descent, external_leading, ppem);
    above + below
}

/// `screen_row_px` in two: the pixels over the line's baseline and the pixels under it (they add up to it). Over it are the ascent or the em, the larger, and half of
/// `extra`; under it the descent, the rest of `pad` (1, and what the ascent has over the em) and the other half of `extra`.
///
/// Excel for Windows sets the bottom-aligned lines of a row on one baseline when it fits the row (GitHub issue #189): a row whose unwritten cells (`cellXfs[0]`, the Normal
/// font) and whose written cell are both at the bottom is the tallest part over the baseline and the tallest under it, not the taller line. Microsoft Excel 365 COM (`Rows.RowHeight`
/// on opening a file without `ht`, `scripts/corpus/excel_print_364_win.ps1 -Files`): 6 Normal fonts (ＭＳ 明朝 10.5, Calibri 11, 游ゴシック 11, メイリオ 11, Arial 10, ＭＳ Ｐゴシック 11) x 61 cell
/// fonts (Arial, Calibri, メイリオ, 游ゴシック, ＭＳ 明朝, Times New Roman, Segoe UI at 6 to 20 pt), 366 of 366 rows to the pixel
/// (`test/fixtures/office-truth/2026-12-07-189-baseline-rows.tsv`); ＭＳ 明朝 10.5 (14 + 3) with Arial 8 (11 + 4) is 18 pixels where each line is 17 and 15. The same cells at the top,
/// the middle, justified or distributed, or under a Normal at the middle, are the taller line (366 of 366 each).
pub fn screen_row_parts(ascent: i32, descent: i32, external_leading: i32, ppem: i32) -> (i32, i32) {
    let (descent, ppem) = if descent < 2 { (2, ppem + 2 - descent) } else { (descent, ppem) };
    let pad = (ppem - ascent).abs() + 1;
    let step = if ascent == ppem { 0 } else { 1 };
    let extra = 2 * ((external_leading - step).max(0) / 2);
    let above = ascent.max(ppem) + extra / 2;
    (above, ascent + descent + pad + extra - above)
}

fn printed_row(ascent: i32, descent: i32, external_leading: i32, ppem: i32, japanese: bool, grid: i32) -> i32 {
    let japanese_row = (ascent + (ascent + descent - ppem) + 2 * (external_leading / 2)).max(ppem + 2).max(ascent + descent) + grid;
    if japanese {
        japanese_row
    } else {
        // The taller of the two: Excel 365's PDFs of workbooks whose Normal font is Segoe UI 9, 10, 11 and 12 pt (rows 108, 118, 131 and 141 px by the line's own height, 114, 124, 138 and
        // 148 by the other formula, which is what Excel printed) and Verdana 11 pt (121 against 122). Where the line's own height is the larger (Arial, Calibri, Times New Roman, Courier
        // New: 22 typefaces in all) it is the same number as before.
        (ascent + descent + external_leading + grid).max(japanese_row)
    }
}

/// The grid line in a printed row: 8 pixels of the printer (0.12 pt each).
pub const GRID_LINE_PX: i32 = 8;

/// A standard row of the printer split at the baseline of a stacked (255 degrees) line, in pixels: `(row, above, below)`, `above` from the top of the line to its baseline and `below` from the
/// baseline to the bottom, `above + below = row + 2` (the two pixels of the grid line's halves; GitHub issue #189, Excel 365's PDFs of 4 fonts, a stack of 1 to 6 characters, top,
/// centred and bottom aligned in a cell: the first baseline is `above` under the top, the last `below` over the bottom, a centred stack is `(n - 1) row + above + below` high). A font without the
/// Japanese code page: `tmAscent + 4` and `tmDescent + tmExternalLeading + 6`; one with it: `tmAscent + 4 + floor(tmExternalLeading / 2)` and `tmInternalLeading + 6 + floor(tmExternalLeading / 2)`,
/// or `tmAscent + 6` and `tmDescent + 6` where its row is `ppem + 10`.
///
/// Where the numbers come from, as far as it is known. The row is the line's own height (`tmAscent + tmDescent + tmExternalLeading`, the first branch) plus the grid line, 8 pixels of the printer
/// (`GRID_LINE_PX` in `standard_row_px_from_metrics`) that is drawn centred on the cell's edge: half of it, 4 pixels, is above the line and 4 below. So the baseline is `tmAscent + 4` under the
/// top edge, which is the `+ 4` of every branch. The bottom is `tmDescent + tmExternalLeading + 4` under the baseline by that reasoning, and Excel's PDFs have 2 pixels more (the `+ 6`): the
/// stack's block is 2 pixels higher than its row, and no quantity of the font or of the sheet that makes 2 pixels is known (the same 2 in 4 fonts of 2 families and sizes 8 to 20 pt, 6 characters,
/// three alignments). The `ppem + 10` branch has them 1 + 1 over the 4 + 4 of a line of the font's own height (`tmAscent + tmDescent = ppem`), the same 2 pixels as the other branches have,
/// but how they are shared between the two sides is only known from ＭＳ 明朝 10.5 pt (6 and 6; BIZ UD ゴシック not measured for it).
pub fn standard_row_parts_from_metrics(ascent: i32, descent: i32, external_leading: i32, ppem: i32, japanese: bool) -> (i32, i32, i32) {
    let row = standard_row_px_from_metrics(ascent, descent, external_leading, ppem, japanese, true);
    // A font without the Japanese code page whose row is its line's own height is split by that line; one whose row is the taller other one (Segoe UI, Verdana: `printed_row`) is split as
    // that row is, below (Excel 365's PDFs of Segoe UI stacked at 9 to 40 pt, a character drawn in ＭＳ ゴシック: its baseline `tmInternalLeading + 6` over the bottom, 6 to 25 pixels over
    // the line's own `tmDescent + 6`; `tasks/doc/requests/2026-12-05-h13-stacked-column-position.md`).
    if !japanese && row == ascent + descent + external_leading + GRID_LINE_PX {
        return (row, ascent + 4, descent + external_leading + 6);
    }
    let internal_leading = ascent + descent - ppem;
    let half = external_leading / 2;
    if ascent + internal_leading + 2 * half >= ppem + 2 {
        (row, ascent + 4 + half, internal_leading + 6 + half)
    } else {
        (row, ascent + 6, descent + 6)
    }
}

/// `standard_row_px` and the parts of the printer's row (`standard_row_parts_from_metrics`) of `font` at `pt` points (GDI's text metrics, or the typeface's tables where GDI is not there: `measure_text_metrics`); `None` where neither has the typeface.
pub fn standard_row_parts(font: &str, pt: f64) -> Option<(i32, i32, i32)> {
    (0..3).find_map(|_| measure_row_parts(font, pt))
}

/// The standard row of `font` at `pt` points, in pixels of a `dpi` device (96, the screen, or 600, the printer), as Excel for Windows works it out from GDI's
/// text metrics (`standard_row_px_from_metrics`; the typeface's tables where GDI is not there, `measure_text_metrics`); `None` where neither has the typeface or for another resolution.
pub fn standard_row_px(font: &str, pt: f64, dpi: f64) -> Option<u32> {
    standard_row_px_bold(font, pt, dpi, false)
}

/// `standard_row_px` of the font's bold face (`lfWeight` 700 where `bold`): GDI's metrics of the bold face differ (Arial 11 pt on the printer: 118 pixels bold, 114 regular).
pub fn standard_row_px_bold(font: &str, pt: f64, dpi: f64, bold: bool) -> Option<u32> {
    ibis_tls::thread_local! {
        static CACHE: RefCell<HashMap<(String, u64, u64, bool), Option<u32>>> = RefCell::new(HashMap::new());
    }
    let key = (font.to_string(), pt.to_bits(), dpi.to_bits(), bold);
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&key).copied()) {
        return hit;
    }
    let measured = (0..3).find_map(|_| measure_row(font, pt, dpi, bold));
    if measured.is_some() {
        CACHE.with(|c| c.borrow_mut().insert(key, measured));
    }
    measured
}

/// The printer's (600 dpi) GDI metrics of `font` at `pt` points (`lfWeight` 700 where `bold`): `(tmAscent, tmDescent, standard_row_px)` in printer pixels,
/// from GDI where available or from the typeface's tables where not (`measure_text_metrics` and `standard_row_px_from_metrics`).
/// Used by turned-line layout (GitHub issue #189): Excel's box for a turned line is `standard_row_px` thick, exceeding the line's own `tmAscent + tmDescent`
/// on the side away from the text's top.
pub fn printed_row_metrics_px(font: &str, pt: f64, bold: bool) -> Option<(i32, i32, i32)> {
    ibis_tls::thread_local! {
        static CACHE: RefCell<HashMap<(String, u64, bool), Option<(i32, i32, i32)>>> = RefCell::new(HashMap::new());
    }
    let key = (font.to_string(), pt.to_bits(), bold);
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&key).copied()) {
        return hit;
    }
    let measured = (0..3).find_map(|_| {
        let (a, d, el, ppem, jp) = measure_text_metrics(font, pt, true, bold)?;
        let row = standard_row_px_from_metrics(a, d, el, ppem, jp, true);
        (row > 0).then_some((a, d, row))
    });
    if measured.is_some() {
        CACHE.with(|c| c.borrow_mut().insert(key, measured));
    }
    measured
}

fn measure_row(font: &str, pt: f64, dpi: f64, bold: bool) -> Option<u32> {
    let printer = if dpi == 600.0 {
        true
    } else if dpi == 96.0 {
        false
    } else {
        return None;
    };
    measure_row_metrics(font, pt, printer, bold).map(|(row, _, _)| row as u32)
}

fn measure_row_parts(font: &str, pt: f64) -> Option<(i32, i32, i32)> {
    measure_row_metrics(font, pt, true, false)
}

/// The metrics of a typeface by name at an em in pixels: `(tmAscent, tmDescent, tmExternalLeading, has the Japanese code page)`, for the typefaces Office ships that a PC may not have
/// (set by the render crate from its table, `font_metrics::office_font_face`). Asked only where GDI gives another face for the name.
pub type MissingFaceMetrics = fn(&str, i32) -> Option<(i32, i32, i32, bool)>;

static MISSING_FACE: std::sync::OnceLock<MissingFaceMetrics> = std::sync::OnceLock::new();

/// Sets `MissingFaceMetrics` (the first call counts).
pub fn set_missing_face_metrics(f: MissingFaceMetrics) {
    let _ = MISSING_FACE.set(f);
}

fn measure_row_metrics(font: &str, pt: f64, printer: bool, bold: bool) -> Option<(i32, i32, i32)> {
    let (a, d, el, ppem, jp) = measure_text_metrics(font, pt, printer, bold)?;
    let row = standard_row_px_from_metrics(a, d, el, ppem, jp, printer);
    let (_, above, below) = standard_row_parts_from_metrics(a, d, el, ppem, jp);
    Some((row, above, below)).filter(|r| r.0 > 0)
}

// The GDI fonts this thread has made for their metrics (`measure_text_metrics`), for the test that holds the printed cells to one font per typeface, size and weight.
#[cfg(all(test, windows))]
ibis_tls::thread_local! {
    static GDI_FONTS_MADE: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// GDI's text metrics of `font` at `pt` points on the printer (600 dpi) or the screen (96 dpi): `(tmAscent, tmDescent, tmExternalLeading, ppem, has the Japanese code page)`. GDI's
/// own where it is there; else the same values from the typeface's tables (`FaceMetrics`: the `VDMX` rows and `usWin` values GDI reads, of the table of the typefaces Office ships or of
/// the installed typeface's file), so that the path without GDI (macOS, Linux, the browser) works out every row, line pitch and baseline by Excel for Windows' rules from the same
/// values (GitHub issue #364 T25, #407: the user decided on 2026-12-09 that the path without GDI follows Excel for Windows, not Excel for Mac; until then the pitch of wrapped lines was
/// Excel for Mac's whole points and the printed baselines stood 4.52 pt over the border under them). The table's values are GDI's at every ppem in 137 of its 145 faces, the other 8
/// (variable fonts, Noto) within a pixel at a few (`WinRowMetrics::gdi_ascent_descent`).
fn measure_text_metrics(font: &str, pt: f64, printer: bool, bold: bool) -> Option<(i32, i32, i32, i32, bool)> {
    if gdi_available() {
        return gdi_text_metrics(font, pt, printer, bold);
    }
    let font = font.trim();
    if font.is_empty() || pt <= 0.0 {
        return None;
    }
    let ppem = (pt * if printer { 600.0 } else { 96.0 } / 72.0).round() as i32;
    let (a, d, el, jp) = FACE_METRICS.get()?(font, ppem, bold)?;
    Some((a, d, el, ppem, jp))
}

/// GDI's `(tmAscent, tmDescent, tmExternalLeading, has the Japanese code page)` of a typeface's face (`bold`) at an em of `ppem` pixels from its tables, where GDI is not there (set by
/// the render crate: `font_metrics::face_gdi_metrics`).
pub type FaceMetrics = fn(&str, i32, bool) -> Option<(i32, i32, i32, bool)>;

static FACE_METRICS: std::sync::OnceLock<FaceMetrics> = std::sync::OnceLock::new();

/// Sets `FaceMetrics` (the first call counts).
pub fn set_face_metrics(f: FaceMetrics) {
    let _ = FACE_METRICS.set(f);
}

/// GDI's text metrics (`measure_text_metrics`) asked of GDI itself.
#[cfg(windows)]
fn gdi_text_metrics(font: &str, pt: f64, printer: bool, bold: bool) -> Option<(i32, i32, i32, i32, bool)> {
    if !gdi_available() {
        return None;
    }
    #[cfg(all(test, windows))]
    GDI_FONTS_MADE.with(|n| n.set(n.get() + 1));
    let dpi = if printer { 600.0 } else { 96.0 };
    let _turn = GDI.lock().unwrap_or_else(|e| e.into_inner());
    use std::ffi::c_void;
    #[repr(C)]
    struct TextMetric {
        height: i32,
        ascent: i32,
        descent: i32,
        internal_leading: i32,
        external_leading: i32,
        rest: [i32; 8],
        tail: [u8; 24],
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateFontW(height: i32, width: i32, escapement: i32, orientation: i32, weight: i32, italic: u32, underline: u32, strike_out: u32, charset: u32, out_precision: u32, clip_precision: u32, quality: u32, pitch_and_family: u32, face: *const u16) -> *mut c_void;
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, object: *mut c_void) -> *mut c_void;
        fn GetTextMetricsW(dc: *mut c_void, metrics: *mut TextMetric) -> i32;
        fn GetTextFaceW(dc: *mut c_void, count: i32, face: *mut u16) -> i32;
        fn GetFontData(dc: *mut c_void, table: u32, offset: u32, buffer: *mut u8, size: u32) -> u32;
        fn DeleteObject(object: *mut c_void) -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
    }
    if font.is_empty() || pt <= 0.0 {
        return None;
    }
    let name: Vec<u16> = font.encode_utf16().chain(std::iter::once(0)).collect();
    if name.len() > 32 {
        return None;
    }
    let ppem = (pt * dpi / 72.0).round() as i32;
    // SAFETY: plain GDI calls on objects made and freed here.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let weight = if bold { 700 } else { 400 };
        let mut object = CreateFontW(-ppem, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 0, 0, name.as_ptr());
        let mut old = std::ptr::null_mut();
        if !object.is_null() {
            old = SelectObject(dc, object);
            // GDI maps a name it does not know to another face. Office names a face of a cloud family `<family>-<R or B>` ("UD デジタル 教科書体 N-R": the file's name table has the family
            // "UD デジタル 教科書体 N" with the style Regular or Bold): the family without the suffix, the weight by the letter (GitHub issue #305).
            let mut face = [0u16; 64];
            let got = GetTextFaceW(dc, 64, face.as_mut_ptr()).max(1) as usize - 1;
            if face[..got.min(63)] != name[..name.len() - 1] {
                let text: Vec<u16> = name[..name.len() - 1].to_vec();
                if let [stem @ .., 0x2D, letter @ (0x52 | 0x42)] = text.as_slice() {
                    let family: Vec<u16> = stem.iter().copied().chain(std::iter::once(0)).collect();
                    let retry = CreateFontW(-ppem, 0, 0, 0, if *letter == 0x42 { 700 } else { weight }, 0, 0, 0, 1, 0, 0, 0, 0, family.as_ptr());
                    if !retry.is_null() {
                        SelectObject(dc, retry);
                        let got = GetTextFaceW(dc, 64, face.as_mut_ptr()).max(1) as usize - 1;
                        if face[..got.min(63)] == family[..family.len() - 1] {
                            DeleteObject(object);
                            object = retry;
                        } else {
                            SelectObject(dc, object);
                            DeleteObject(retry);
                        }
                    }
                }
            }
        }
        let mut result = None;
        if !object.is_null() {
            let mut tm: TextMetric = std::mem::zeroed();
            // GDI gave another face for a typeface this PC does not have (Aptos, a cloud font Office has in its own cache: GDI answers ＭＳ Ｐゴシック): the metrics the table of the typefaces Office
            // ships has for the name are the ones Excel prints it by (GitHub issue #364: Aptos 11 pt 127 printer pixels, 15.24 pt; ＭＳ Ｐゴシック's row is 102).
            let mut realized = [0u16; 64];
            let got = GetTextFaceW(dc, 64, realized.as_mut_ptr()).max(1) as usize - 1;
            if realized[..got.min(63)] != name[..name.len() - 1] && let Some((a, d, el, jp)) = MISSING_FACE.get().and_then(|f| f(font, ppem)) {
                SelectObject(dc, old);
                DeleteObject(object);
                DeleteDC(dc);
                return Some((a, d, el, ppem, jp));
            }
            if GetTextMetricsW(dc, &mut tm) != 0 {
                // `ulCodePageRange1` of the OS/2 table (version 1 and later, at 78): bit 17 is the Japanese code page.
                let mut code_pages = [0u8; 4];
                let got = GetFontData(dc, u32::from_le_bytes(*b"OS/2"), 78, code_pages.as_mut_ptr(), 4);
                let japanese = got == 4 && u32::from_be_bytes(code_pages) & (1 << 17) != 0;
                result = Some((tm.ascent, tm.descent, tm.external_leading, ppem, japanese));
            }
            SelectObject(dc, old);
            DeleteObject(object);
        }
        DeleteDC(dc);
        result
    }
}

#[cfg(not(windows))]
fn gdi_text_metrics(_font: &str, _pt: f64, _printer: bool, _bold: bool) -> Option<(i32, i32, i32, i32, bool)> {
    None
}

/// Where Excel for Windows prints the lines of `font` at `pt` points in a cell, in printer pixels (600 dpi), as `(above, line, below, own_below)`: `above` from the line's top to its baseline,
/// `line` the line's height (the printer's standard row without its grid line), `below` the room the last line leaves under its baseline when the cell is aligned to the bottom, `own_below` the
/// line's own part under its baseline (`line - above`), which the last line of a spread (justified, distributed) cell leaves (GitHub issue #305, T20).
///
/// Excel 365's PDFs of 16 typefaces at 9, 11, 14 and 20 pt, aligned to the top, the middle and the bottom of rows of 60, 120 and 200 pt, 1 to 3 lines
/// (a border above and below each row, measured from the border's 8 pixels): the line is the row's height `standard_row_px_from_metrics` less `GRID_LINE_PX`; its baseline is `tmAscent` and the part of the
/// external leading above it under the line's top (all of it for a font without the Japanese code page, half of it, `floor(tmExternalLeading / 2)`, for one with it, and the 2 pixels of the
/// `ppem + 2` floor of the row where that is what makes the row). Aligned to the bottom, the last baseline is over the cell's bottom by what the same line has under its baseline on the screen
/// (96 dpi, the screen's metrics of the font) in whole screen pixels, each taken as `S` printer pixels (`print_scale`, below); spread, the last baseline is `own_below` over it. All 192 one-line cases, all 216 cases of 1 to 3 lines and 48 cases of
/// 8 typefaces at 6 to 12 pt (BIZ UD, ＭＳ, Meiryo UI, Yu Gothic UI, Segoe UI) within 0.1 pt.
///
/// `print_scale` is the workbook's Normal font's `S` (`ibis_doc_model::sheet::print_scale_s`, GitHub issue #364): a screen pixel under the last baseline is `S` printer pixels, the whole
/// room rounded (`round(S * d)`); `None` for a Normal font not measured, where each screen pixel is the `ceil(600 / 96)` = 7 printer pixels above (which is ＭＳ Ｐゴシック 11's `S`).
pub fn printed_line_parts(font: &str, pt: f64, bold: bool, print_scale: Option<f64>) -> Option<(i32, i32, i32, i32)> {
    // Asked for every printed cell: GDI's fonts made once for a typeface, size and weight (two `CreateFontW` under the one GDI lock per cell made a workbook's PDF several times slower).
    ibis_tls::thread_local! {
        static CACHE: RefCell<HashMap<(String, u64, bool, Option<u64>), Option<(i32, i32, i32, i32)>>> = RefCell::new(HashMap::new());
    }
    let key = (font.to_string(), pt.to_bits(), bold, print_scale.map(f64::to_bits));
    if let Some(hit) = CACHE.with(|c| c.borrow().get(&key).copied()) {
        return hit;
    }
    let measured = printed_line_parts_uncached(font, pt, bold, print_scale);
    CACHE.with(|c| c.borrow_mut().insert(key, measured));
    measured
}

fn printed_line_parts_uncached(font: &str, pt: f64, bold: bool, print_scale: Option<f64>) -> Option<(i32, i32, i32, i32)> {
    let parts = |printer: bool| -> Option<(i32, i32, i32)> {
        let (a, d, el, ppem, jp) = measure_text_metrics(font, pt, printer, bold)?;
        let line = standard_row_px_from_metrics(a, d, el, ppem, jp, true) - GRID_LINE_PX;
        let floor = (ppem + 2 - (a + d)).max(0);
        let above = a + if jp { el / 2 } else { el } + floor;
        // On the screen a line the `ppem + 2` floor makes has its baseline no lower than the em under its top: the floor's pixels go under it where `tmDescent` is 1 (BIZ UD and ＭＳ
        // typefaces at 6 to 9 pt: Excel leaves 2 screen pixels, 14 printer pixels, under the last baseline, where `line - above` would be 1).
        let above = if !printer && floor > 0 { above.min(ppem) } else { above };
        // On the screen a line of a font with the Japanese code page has `tmDescent` and the lower half of its external leading under its baseline, not `line - above`, which is less by
        // `ppem - tmAscent` where the ascent is under the em (GitHub issue #364: 游ゴシック 36 pt, tmAscent 47 of ppem 48, tmDescent 15, tmExternalLeading 15: Excel's room under the last baseline is
        // 22 screen pixels under all 102 Normal fonts and sizes measured, `test/fixtures/office-truth/2026-12-07-364-print-scale-s.tsv`; 游ゴシック and 游明朝 11 pt, whose ascent is the em, are as before).
        // Where the ascent is over the em (メイリオ, whose usWinAscent is 1.06 em) what it has over it is under the baseline too (GitHub issue #189: under the Normal font ＭＳ 明朝 9, Excel
        // 365 leaves 7, 8, 9, 10, 12, 14 and 16 screen pixels under メイリオ at 10 to 24 pt, ppem 13 to 32, whose tmDescent is 6, 7, 8, 9, 11, 12 and 14 and tmAscent 1 or 2 over the em,
        // tasks/doc/handoff-xlsx.md, 2026-12-08).
        let below = if !printer && jp && floor == 0 { d + el / 2 + (a - ppem).max(0) } else { line - above };
        Some((above, line, below))
    };
    let (above, line, below) = parts(true)?;
    let screen_pixel = print_scale.unwrap_or((600.0_f64 / 96.0).ceil());
    // Only the screen's room, even where the printer line's own part under its baseline is more (GitHub issue #364: under the Normal fonts ＭＳ Ｐゴシック 11, Calibri 11 and 游ゴシック 11, Excel 365
    // leaves 3, 2, 2 and 3 screen pixels' worth under Segoe UI, Verdana, Tahoma and Yu Gothic UI 9 pt (21, 14, 14, 21 printer pixels under ＭＳ Ｐゴシック 11, where their own parts are 25, 16, 15
    // and 25), and under the 102 Normal fonts and sizes of PRINT_SCALE_S Arial 11 pt 18 to 23 where its own part is 20; `test/fixtures/office-truth/2026-12-07-364-print-scale-cells.tsv`).
    let bottom = parts(false).map_or(below, |(_, _, s)| (f64::from(s) * screen_pixel + 0.5).floor() as i32);
    Some((above, line, bottom, below))
}

/// How much room Excel for Windows prints a cell's furigana in, in printer pixels (600 dpi), for the reading's `font` at `pt` points: the reading's line above the text, which an
/// alignment to the top puts under the cell's top (after the grid line's half) and an alignment to the middle centres with the text's line. `max(tmAscent + tmInternalLeading + el,
/// ppem) + GRID_LINE_PX`, `el` half the external leading (`floor(tmExternalLeading / 2)`) for a font with the Japanese code page and all of it for one without, as `printed_line_parts`
/// counts it above a line (GitHub issue #189: Excel 365's PDFs of ＭＳ 明朝, ＭＳ Ｐゴシック, メイリオ and 游ゴシック at 9, 11 and 16 pt with the reading at 5, 6 and 9 pt, aligned to
/// the top: the text 50, 58, 83 / 50, 58, 83 / 74, 86, 126 / 67, 79, 116 pixels lower than without the reading, all 12 to the pixel; to the middle half of it). Only the fonts with the
/// Japanese code page are measured.
pub fn printed_phonetic_line_px(font: &str, pt: f64) -> Option<i32> {
    let (a, d, el, ppem, jp) = measure_text_metrics(font, pt, true, false)?;
    let internal = a + d - ppem;
    Some((a + internal + if jp { el / 2 } else { el }).max(ppem) + GRID_LINE_PX)
}

/// GitHub issue #364 T30: `gdi_family_is_swiss_by_class` on the bytes of the face GDI chose is GDI's own family (`tmPitchAndFamily & 0xF0 == FF_SWISS`), for the typefaces Excel takes
/// ＭＳ ゴシック for (Swiss) and ＭＳ 明朝 for, and the sans serif ones GDI files as Modern (monospaced, Japanese).
#[cfg(all(test, windows))]
mod gdi_family_tests {
    use std::ffi::c_void;

    #[repr(C)]
    struct TextMetric {
        height: i32,
        ascent: i32,
        descent: i32,
        internal_leading: i32,
        external_leading: i32,
        rest: [i32; 8],
        tail: [u8; 24],
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateFontW(height: i32, width: i32, escapement: i32, orientation: i32, weight: i32, italic: u32, underline: u32, strike_out: u32, charset: u32, out_precision: u32, clip_precision: u32, quality: u32, pitch_and_family: u32, face: *const u16) -> *mut c_void;
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, object: *mut c_void) -> *mut c_void;
        fn GetTextMetricsW(dc: *mut c_void, metrics: *mut TextMetric) -> i32;
        fn DeleteObject(object: *mut c_void) -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
    }

    /// GDI's `tmPitchAndFamily & 0xF0 == FF_SWISS` (0x20, wingdi.h) for `font`.
    fn gdi_swiss(font: &str) -> bool {
        let name: Vec<u16> = font.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: plain GDI calls on objects made and freed here.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let object = CreateFontW(-100, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, name.as_ptr());
            let old = SelectObject(dc, object);
            let mut tm: TextMetric = std::mem::zeroed();
            GetTextMetricsW(dc, &mut tm);
            SelectObject(dc, old);
            DeleteObject(object);
            DeleteDC(dc);
            tm.tail[3] & 0xF0 == 0x20
        }
    }

    #[test]
    fn the_family_rule_is_gdis() {
        let mut checked = 0;
        for font in [
            "Arial", "Calibri", "Candara", "Impact", "Segoe UI", "Tahoma", "Trebuchet MS", "Verdana", "Bookman Old Style", "Cambria", "Century", "Comic Sans MS", "Consolas",
            "Courier New", "Garamond", "Georgia", "Lucida Console", "Times New Roman", "Cascadia Mono", "Yu Gothic UI", "Meiryo UI", "MS UI Gothic", "Malgun Gothic",
            "Microsoft YaHei",
        ] {
            let Some((family, serif, proportion, code_pages)) = super::gdi_face_class(font) else { continue };
            assert_eq!(super::gdi_family_is_swiss_by_class(family, serif, proportion, code_pages), gdi_swiss(font), "{font}");
            checked += 1;
        }
        assert!(checked >= 20, "only {checked} of the typefaces are on this PC");
    }
}

#[cfg(all(test, windows))]
mod gdi_row_tests {
    use super::standard_row_px_bold as row;

    /// GitHub issue #305: Excel 365's PDF pitch of 11 pt wrapped lines in pixels of 600 dpi, regular and bold (Arial 114 / 118, 游ゴシック 154 / 153), and the cloud family's name
    /// "UD デジタル 教科書体 N-R" (GDI does not know it: it gives the face the family "UD デジタル 教科書体 N" has, 114).
    #[test]
    fn the_bold_face_and_a_cloud_familys_name_are_measured() {
        assert_eq!(row("Arial", 11.0, 600.0, false), Some(114));
        assert_eq!(row("Arial", 11.0, 600.0, true), Some(118));
        assert_eq!(row("游ゴシック", 11.0, 600.0, false), Some(154)); // i18n-ok (typeface name)
        assert_eq!(row("游ゴシック", 11.0, 600.0, true), Some(153)); // i18n-ok (typeface name)
        assert_eq!(row("UD デジタル 教科書体 N-R", 11.0, 600.0, false), Some(114)); // i18n-ok (typeface name)
        assert_eq!(row("UD デジタル 教科書体 N", 11.0, 600.0, false), Some(114)); // i18n-ok (typeface name)
    }
}

#[cfg(test)]
mod standard_row_tests {
    use super::standard_row_px_from_metrics as row;

    /// (font, ppem, tmAscent, tmDescent, tmExternalLeading, the standard row in pixels) as Excel for Windows 365 gives it on the screen (`StandardHeight` x 4/3) and on the printer.
    #[test]
    fn the_screen_row_follows_one_formula() {
        let screen = [
            ("Arial", 11, 11, 3, 0, 15), ("Arial", 15, 14, 3, 0, 19), ("Arial", 19, 18, 4, 1, 24), ("Arial", 32, 29, 7, 1, 40),
            ("Calibri", 11, 10, 3, 0, 15), ("Calibri", 15, 14, 4, 0, 20), ("Calibri", 27, 26, 7, 0, 35), ("Calibri", 48, 46, 13, 0, 62),
            ("Courier New", 15, 13, 4, 0, 20), ("Courier New", 24, 20, 7, 0, 32), ("Segoe UI", 13, 14, 3, 0, 19), ("Segoe UI", 19, 20, 5, 0, 27),
            ("游ゴシック", 11, 11, 3, 3, 17), ("游ゴシック", 15, 15, 5, 5, 25), ("游ゴシック", 32, 32, 10, 10, 53),
            ("メイリオ", 11, 12, 5, 0, 19), ("メイリオ", 15, 16, 7, 0, 25), ("メイリオ", 37, 39, 16, 0, 58),
            ("ＭＳ ゴシック", 11, 9, 2, 0, 14), ("ＭＳ ゴシック", 14, 12, 2, 0, 17), ("ＭＳ ゴシック", 19, 16, 3, 0, 23), ("ＭＳ ゴシック", 48, 41, 7, 0, 56),
            ("Noto Sans JP", 15, 17, 4, 0, 24), ("Noto Sans JP", 27, 31, 8, 0, 44),
            // GitHub issue #305: the ascent short of the em (游ゴシック 25.5, 26, 28, 36, 40 and 60 pt; 游明朝 78 pt), and a descent of 1 (BIZ UDゴシック 6, 8 and 9 pt).
            ("游ゴシック", 34, 33, 10, 11, 55), ("游ゴシック", 35, 34, 11, 11, 57), ("游ゴシック", 37, 36, 11, 12, 59), ("游ゴシック", 48, 47, 15, 15, 78),
            ("游ゴシック", 53, 52, 16, 17, 86), ("游ゴシック", 80, 79, 24, 25, 129), ("游明朝", 48, 48, 14, 15, 77), ("游明朝", 104, 103, 30, 33, 167),
            ("BIZ UDゴシック", 8, 7, 1, 0, 12), ("BIZ UDゴシック", 11, 10, 1, 0, 15), ("BIZ UDゴシック", 12, 11, 1, 0, 16), ("BIZ UDゴシック", 13, 11, 2, 0, 16),
        ];
        for (name, ppem, a, d, el, want) in screen {
            assert_eq!(row(a, d, el, ppem, false, false), want, "{name} {ppem}");
        }
    }

    /// Excel 365's PDFs of workbooks whose Normal font has no Japanese code page but whose line is shorter than the other formula's: Segoe UI 9, 10, 11 and 12 pt print rows of 114, 124,
    /// 138 and 148 pixels (not 108, 118, 131 and 141), Verdana 11 pt 122; Arial 10 pt stays 103.
    #[test]
    fn a_latin_font_prints_the_taller_of_the_two_rows() {
        assert_eq!(row(81, 19, 0, 75, false, true), 114);
        assert_eq!(row(89, 21, 0, 83, false, true), 124);
        assert_eq!(row(99, 24, 0, 92, false, true), 138);
        assert_eq!(row(93, 20, 0, 92, false, true), 122);
        assert_eq!(row(74, 18, 3, 83, false, true), 103);
    }

    /// The printer's standard rows of the Normal fonts of 8 workbooks (Excel 365's PDFs, 600 dpi: 98, 102, 121, 150, 103, 85, 152 and 154 pixels) and the pitches of stacked lines.
    #[test]
    fn a_stack_is_split_at_its_baseline() {
        use super::standard_row_parts_from_metrics as parts;
        // (ppem, tmAscent, tmDescent, tmExternalLeading, japanese) and Excel 365's PDFs: (the row, the first baseline under the top, the last over the bottom) in pixels of 600 dpi.
        assert_eq!(parts(88, 25, 0, 92, false), (121, 92, 31)); // Calibri 11 (tmAscent 88, tmDescent 25)
        assert_eq!(parts(98, 40, 0, 92, true), (152, 102, 52)); // メイリオ 11
        assert_eq!(parts(91, 28, 29, 92, true), (154, 109, 47)); // 游ゴシック 11
        assert_eq!(parts(76, 12, 0, 88, true), (98, 82, 18)); // ＭＳ 明朝 10.5
        // Segoe UI, whose row is the taller other one (`printed_row`): split as that row is (Excel 365's PDFs of Segoe UI stacked at 9 to 40 pt, the kanji in ＭＳ ゴシック, within 0.1 pt).
        assert_eq!(parts(81, 19, 0, 75, false), (114, 85, 31)); // Segoe UI 9
        assert_eq!(parts(359, 84, 0, 333, false), (477, 363, 116)); // Segoe UI 40
    }

    /// The typeface Excel for Windows draws a Latin typeface's kana and kanji in: ＭＳ ゴシック for one GDI files in the Swiss family, ＭＳ 明朝 for the others (Excel 365's PDFs of 18 typefaces).
    #[test]
    fn excel_draws_the_missing_glyphs_in_ms_gothic_for_a_swiss_typeface_and_ms_mincho_otherwise() {
        if super::excel_missing_glyph_typeface("Arial").is_none() {
            return; // no GDI
        }
        for face in ["Arial", "Calibri", "Segoe UI", "Tahoma", "Verdana", "Trebuchet MS"] {
            assert_eq!(super::excel_missing_glyph_typeface(face), Some("MS Gothic"), "{face}");
        }
        for face in ["Times New Roman", "Cambria", "Georgia", "Century", "Consolas", "Courier New"] {
            assert_eq!(super::excel_missing_glyph_typeface(face), Some("MS Mincho"), "{face}");
        }
        assert_eq!(super::excel_missing_glyph_typeface("Meiryo"), None, "a Japanese typeface has its own");
    }

    /// A Japanese code page typeface whose line is higher than the em but whose ascent is not (UD デジタル 教科書体 N 11 pt: 114 pixels of 600 dpi in Excel 365's PDF).
    #[test]
    fn a_japanese_row_is_not_under_the_lines_own_height() {
        assert_eq!(row(81, 25, 0, 92, true, true), 114);
        assert_eq!(row(81, 11, 0, 92, true, true), 102); // BIZ UDGothic 11 pt
    }

    #[test]
    fn the_printer_row_follows_the_two_rules() {
        let printed = [
            ("Arial", 50, 46, 11, 2, 67), ("Arial", 133, 119, 30, 4, 161), ("Calibri", 50, 48, 13, 0, 69), ("Calibri", 133, 127, 36, 0, 171),
        ];
        for (name, ppem, a, d, el, want) in printed {
            assert_eq!(row(a, d, el, ppem, false, true), want, "{name} {ppem}");
        }
        let japanese = [
            ("游ゴシック", 50, 49, 15, 16, 87), ("游ゴシック", 100, 98, 30, 31, 164), ("游ゴシック", 200, 197, 60, 63, 324), ("メイリオ", 50, 53, 22, 0, 86), ("メイリオ", 133, 141, 59, 0, 216),
            ("Noto Sans JP", 92, 107, 26, 0, 156), ("ＭＳ 明朝", 50, 43, 7, 0, 60), ("ＭＳ 明朝", 88, 76, 12, 0, 98), ("BIZ UDGothic", 167, 147, 20, 0, 177),
        ];
        for (name, ppem, a, d, el, want) in japanese {
            assert_eq!(row(a, d, el, ppem, true, true), want, "{name} {ppem}");
        }
    }
}

/// The width of `text` in `font` at `pt` points, in points, as GDI sets it at the printer's resolution; `None`
/// when it cannot be measured. (`bold` is the font's weight 700.)
pub fn text_width_pt(font: &str, pt: f64, bold: bool, text: &str) -> Option<f64> {
    text_width_at(font, pt, bold, text, 600.0).map(|px| f64::from(px) * 72.0 / 600.0)
}

/// The typeface Excel for Windows draws (and measures) the characters a cell's `font` has no glyph for (kana and kanji in a Latin typeface): ＭＳ ゴシック where GDI files the font in the
/// Swiss family (`tmPitchAndFamily & 0xF0 == FF_SWISS`: sans serif), else ＭＳ 明朝 (Excel 365's PDFs of 18 Latin typefaces, horizontal and stacked: Arial, Calibri, Candara, Impact,
/// Segoe UI, Tahoma, Trebuchet MS and Verdana in ＭＳ ゴシック; Bookman Old Style, Cambria, Century, Comic Sans MS, Consolas, Courier New, Garamond, Georgia, Lucida Console and Times
/// New Roman, of the Roman, Modern and Script families, in ＭＳ 明朝; not the font linking of the system, which gives Segoe UI's kanji Meiryo UI; `tasks/doc/requests/2026-12-05-h13-stacked-column-position.md`).
/// `None` where GDI is not there, does not have the typeface, or the typeface has the Japanese code page.
pub fn excel_missing_glyph_typeface(font: &str) -> Option<&'static str> {
    Some(if excel_font_is_sans_serif(font)? { "MS Gothic" } else { "MS Mincho" })
}

/// Whether GDI files `font` in the Swiss family (sans serif), which decides `excel_missing_glyph_typeface` (remembered for each typeface). `None` where GDI is not there, does
/// not have the typeface, or the typeface has the Japanese code page.
pub fn excel_font_is_sans_serif(font: &str) -> Option<bool> {
    ibis_tls::thread_local! {
        static SEEN: std::cell::RefCell<std::collections::HashMap<String, Option<bool>>> = std::cell::RefCell::new(std::collections::HashMap::new());
    }
    SEEN.with(|seen| {
        if let Some(v) = seen.borrow().get(font) {
            return *v;
        }
        let v = gdi_family_is_swiss(font);
        seen.borrow_mut().insert(font.to_string(), v);
        v
    })
}

/// The advance of `c` in `font` (regular, upright) at `ppem` pixels of the device, as GDI gives it after the hinting (`GetCharWidth32`): Excel for Windows lays a printed cell's
/// text out by these (K0177: Excel 365's PDF of `test/fixtures/xlsx-k-305side/vc.xlsx`, Times New Roman 14 pt at 117 printer pixels: a digit 59 px, `-` 39 px, where the outline's
/// advances rounded are 58.5 and 39.0; GitHub issue #189: Arial 14 pt at 117 printer pixels, `x` 57 px where the outline's rounded is 59). Where GDI is not available (macOS, Linux,
/// the browser, or `IBIS_WITHOUT_GDI=1`), runs the font file's own TrueType hinting via `set_hinted_advance`. `None` where neither can measure, where the face GDI chooses for the
/// name is not the typeface itself (`GetTextFace`), or where the typeface has no glyph for `c` (GDI would take another face for it).
pub fn gdi_hinted_advance(font: &str, ppem: u32, c: char) -> Option<u32> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    // limit-ok: one entry per (typeface, ppem, char, gdi_available) of printed cells laid out
    static MEASURED: Mutex<Option<HashMap<(String, u32, char, bool), Option<u32>>>> = Mutex::new(None);
    if ppem == 0 || ppem > 2000 || (c as u32) > 0xFFFF || c.is_control() {
        return None;
    }
    let gdi = gdi_available();
    let key = (font.trim().to_string(), ppem, c, gdi);
    if key.0.is_empty() {
        return None;
    }
    if let Some(known) = MEASURED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&key).copied()) {
        return known;
    }
    let width = if gdi {
        measure_hinted_advance(&key.0, ppem, c)
    } else {
        HINTED_ADVANCE.get().and_then(|f| f(&key.0, ppem, c))
    };
    MEASURED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(key, width);
    width
}

/// TrueType-hinted advance of `c` in `font` (regular, upright) at `ppem` pixels from the typeface's file, used by `gdi_hinted_advance` where GDI is not available
/// (set by the render crate: `font_metrics::face_hinted_advance`).
pub type HintedAdvance = fn(&str, u32, char) -> Option<u32>;

static HINTED_ADVANCE: std::sync::OnceLock<HintedAdvance> = std::sync::OnceLock::new();

/// Sets `HintedAdvance` (the first call counts).
pub fn set_hinted_advance(f: HintedAdvance) {
    let _ = HINTED_ADVANCE.set(f);
}

#[cfg(windows)]
fn measure_hinted_advance(font: &str, ppem: u32, c: char) -> Option<u32> {
    use std::ffi::c_void;
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateFontW(height: i32, width: i32, escapement: i32, orientation: i32, weight: i32, italic: u32, underline: u32, strike_out: u32, charset: u32, out_precision: u32, clip_precision: u32, quality: u32, pitch_and_family: u32, face: *const u16) -> *mut c_void;
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, object: *mut c_void) -> *mut c_void;
        fn GetTextFaceW(dc: *mut c_void, count: i32, face: *mut u16) -> i32;
        fn GetGlyphIndicesW(dc: *mut c_void, text: *const u16, count: i32, glyphs: *mut u16, flags: u32) -> u32;
        fn GetCharWidth32W(dc: *mut c_void, first: u32, last: u32, widths: *mut i32) -> i32;
        fn DeleteObject(object: *mut c_void) -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
    }
    let name: Vec<u16> = font.encode_utf16().chain(std::iter::once(0)).collect();
    if name.len() < 2 || name.len() > 32 {
        return None;
    }
    let _turn = GDI.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: plain GDI calls on objects made and freed here.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let object = CreateFontW(-(ppem as i32), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, name.as_ptr());
        let mut result = None;
        if !object.is_null() {
            let old = SelectObject(dc, object);
            let mut face = [0u16; 64];
            let got = GetTextFaceW(dc, 64, face.as_mut_ptr()).max(1) as usize - 1;
            let unit = [c as u32 as u16];
            let mut glyph = [0u16; 1];
            // (GGI_MARK_NONEXISTING_GLYPHS: a glyph the face has not is 0xFFFF.)
            if face[..got.min(63)] == name[..name.len() - 1] && GetGlyphIndicesW(dc, unit.as_ptr(), 1, glyph.as_mut_ptr(), 1) == 1 && glyph[0] != 0xFFFF {
                let mut width = [0i32; 1];
                if GetCharWidth32W(dc, c as u32, c as u32, width.as_mut_ptr()) != 0 && width[0] >= 0 {
                    result = Some(width[0] as u32);
                }
            }
            SelectObject(dc, old);
            DeleteObject(object);
        }
        DeleteDC(dc);
        result
    }
}

#[cfg(not(windows))]
fn measure_hinted_advance(_font: &str, _ppem: u32, _c: char) -> Option<u32> {
    None
}

/// The half-width advance, in the device's pixels at `ppem`, that GDI lays a fixed-pitch Japanese typeface out in (PANOSE bProportion 9, monospaced, with the Japanese code page 932:
/// ＭＳ ゴシック, ＭＳ 明朝): GDI gives each glyph of such a typeface one or two of these (tmAveCharWidth, the digit's width), not its own advance rounded, so a kana of ＭＳ ゴシック at 15
/// pixels is 16 pixels wide (8 twice), not 15 (`GetTextExtentPoint32` on this PC: ppem 10 to 25 give a kana 10, 12, 12, 14, 14, 16, 16, 18, …; the half-width `A` the half of it).
/// Excel measures and draws a cell's text so (Excel 365's PDF of a sweep of column widths: 15 kana of ＭＳ ゴシック 11, and of Calibri 11 drawn in ＭＳ ゴシック, wrap below a room of 240
/// pixels and fit in one of 240; GitHub issue #407 T14: a Calibri cell of 72 kana is 6 lines in a column of 30, not 5). `None` for any other typeface, or one neither GDI nor the tables know.
pub fn fixed_pitch_half_px(font: &str, ppem: u32) -> Option<u32> {
    if ppem == 0 {
        return None;
    }
    // The half-width advance is OS/2's xAvgCharWidth, half the em (128 of 256 in ＭＳ ゴシック and ＭＳ 明朝), in whole pixels rounded half up (GDI's tmAveCharWidth: 8 at 15).
    is_fixed_pitch_japanese(font).then_some(ppem.div_ceil(2))
}

/// Whether `font` is a fixed-pitch Japanese typeface (PANOSE bProportion 9 with the code page 932), the part of `fixed_pitch_half_px` that does not depend on the size: it asks GDI (a device
/// context, a font, two reads of its OS/2 table, the GDI lock) or the tables, so a caller that asks for each line keeps the answer (`GDI_FACE_CLASS_CALLS` counts the asks of GDI).
pub fn is_fixed_pitch_japanese(font: &str) -> bool {
    let font = font.trim();
    if font.is_empty() {
        return false;
    }
    // (GDI names the face it chose in the system's language: ＭＳ ゴシック for `MS Gothic`, which `gdi_face_class` does not take for the name; the file and the table know both.)
    let Some((_, _, proportion, code_pages)) = gdi_face_class(font).or_else(|| FACE_CLASS.get()?(font)) else { return false };
    proportion == 9 && code_pages & (1 << 17) != 0
}

/// Whether GDI files `font` in the Swiss family (`gdi_family_is_swiss_by_class`): from the face GDI chose where GDI is there, else from the typeface's file or the table of the
/// typefaces Office ships (`set_face_class`; GitHub issue #364: without GDI a Calibri cell's kana were drawn in another typeface than Excel's ＭＳ ゴシック). `None` where neither
/// has the typeface, or it has the Japanese code page (its own kana and kanji: no other typeface is taken for them).
fn gdi_family_is_swiss(font: &str) -> Option<bool> {
    let (family, serif, proportion, code_pages) = if gdi_available() { gdi_face_class(font)? } else { FACE_CLASS.get()?(font.trim())? };
    (code_pages & (1 << 17) == 0).then(|| gdi_family_is_swiss_by_class(family, serif, proportion, code_pages))
}

/// OS/2's `(PANOSE bFamilyType, bSerifStyle, bProportion, ulCodePageRange1)` of the face GDI gives for `font`, if it is that typeface (not another face for the name).
#[cfg(windows)]
fn gdi_face_class(font: &str) -> Option<(u8, u8, u8, u32)> {
    if !gdi_available() {
        return None;
    }
    use std::ffi::c_void;
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateFontW(height: i32, width: i32, escapement: i32, orientation: i32, weight: i32, italic: u32, underline: u32, strike_out: u32, charset: u32, out_precision: u32, clip_precision: u32, quality: u32, pitch_and_family: u32, face: *const u16) -> *mut c_void;
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, object: *mut c_void) -> *mut c_void;
        fn GetTextFaceW(dc: *mut c_void, count: i32, face: *mut u16) -> i32;
        fn GetFontData(dc: *mut c_void, table: u32, offset: u32, buffer: *mut u8, size: u32) -> u32;
        fn DeleteObject(object: *mut c_void) -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
    }
    let name: Vec<u16> = font.trim().encode_utf16().chain(std::iter::once(0)).collect();
    if name.len() < 2 || name.len() > 32 {
        return None;
    }
    GDI_FACE_CLASS_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let _turn = GDI.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: plain GDI calls on objects made and freed here.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let object = CreateFontW(-100, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, name.as_ptr());
        let mut result = None;
        if !object.is_null() {
            let old = SelectObject(dc, object);
            let mut face = [0u16; 64];
            let got = GetTextFaceW(dc, 64, face.as_mut_ptr()).max(1) as usize - 1;
            // OS/2's PANOSE (at 32: bFamilyType, bSerifStyle, bWeight, bProportion) and ulCodePageRange1 (at 78) of the face GDI chose.
            let (mut panose, mut code_pages) = ([0u8; 4], [0u8; 4]);
            let os2 = u32::from_le_bytes(*b"OS/2");
            if face[..got.min(63)] == name[..name.len() - 1] && GetFontData(dc, os2, 32, panose.as_mut_ptr(), 4) == 4 {
                // (An OS/2 table of version 0 has no code page range: none.)
                let code_pages = if GetFontData(dc, os2, 78, code_pages.as_mut_ptr(), 4) == 4 { u32::from_be_bytes(code_pages) } else { 0 };
                result = Some((panose[0], panose[1], panose[3], code_pages));
            }
            SelectObject(dc, old);
            DeleteObject(object);
        }
        DeleteDC(dc);
        result
    }
}

#[cfg(not(windows))]
fn gdi_face_class(_font: &str) -> Option<(u8, u8, u8, u32)> {
    None
}

/// The width of `text` in `font` at `pt` points in whole pixels of a `dpi` device, as GDI's `GetTextExtentPoint32` gives it (the
/// screen, 96 dpi, is what Excel for Windows measures a turned cell's text with); `None` when it cannot be measured.
pub fn text_width_at(font: &str, pt: f64, bold: bool, text: &str, dpi: f64) -> Option<i32> {
    // (A measure that failed is asked again: GDI can fail for a moment when threads use it together.)
    (0..3).find_map(|_| measure_text(font, pt, bold, text, dpi))
}

/// `text_width_at`, where the characters `font` has no glyph for are measured in `fallback` instead (each run of them on its own), not in
/// the typeface GDI's font linking gives: Excel for Windows measures the kana of a Latin typeface's cell so (K0145: Calibri and Arial with kana,
/// turned, `tasks/doc/vertical-row-height.tsv`: with ＭＳ ゴシック 454 of the 519 rows are Excel's to the pixel, with GDI's linked typeface 48).
pub fn text_width_with_fallback_at(font: &str, fallback: &str, pt: f64, bold: bool, text: &str, dpi: f64) -> Option<i32> {
    let Some(missing) = (0..3).find_map(|_| missing_glyphs(font, pt, text)) else {
        return text_width_at(font, pt, bold, text, dpi);
    };
    if !text.chars().zip(&missing).any(|(c, m)| *m && !c.is_control()) {
        return text_width_at(font, pt, bold, text, dpi);
    }
    let chars: Vec<char> = text.chars().collect();
    // A control character (a line feed) stays with the typeface, whose GDI width it has: Calibri's line feed is its default character, 6 px at 9 pt, and
    // Excel's row of あ, a line feed and ああ in Calibri is that much longer; in 游ゴシック, Meiryo and the ＭＳ typefaces it is no width (K0145, 64 of 64 rows).
    let missing: Vec<bool> = chars.iter().zip(missing).map(|(c, m)| m && !c.is_control()).collect();
    let mut total = 0;
    let mut start = 0;
    while start < chars.len() {
        let lacks = missing[start];
        let end = (start..chars.len()).find(|i| missing[*i] != lacks).unwrap_or(chars.len());
        let run: String = chars[start..end].iter().collect();
        total += text_width_at(if lacks { fallback } else { font }, pt, bold, &run, dpi)?;
        start = end;
    }
    Some(total)
}

/// For each character of `text`, whether `font` has no glyph for it (GDI's `GetGlyphIndices`, marking the missing ones).
#[cfg(windows)]
fn missing_glyphs(font: &str, pt: f64, text: &str) -> Option<Vec<bool>> {
    if !gdi_available() {
        return None;
    }
    let _turn = GDI.lock().unwrap_or_else(|e| e.into_inner());
    use std::ffi::c_void;
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateFontW(height: i32, width: i32, escapement: i32, orientation: i32, weight: i32, italic: u32, underline: u32, strike_out: u32, charset: u32, out_precision: u32, clip_precision: u32, quality: u32, pitch_and_family: u32, face: *const u16) -> *mut c_void;
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, object: *mut c_void) -> *mut c_void;
        fn GetGlyphIndicesW(dc: *mut c_void, text: *const u16, count: i32, glyphs: *mut u16, flags: u32) -> u32;
        fn DeleteObject(object: *mut c_void) -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
    }
    const GGI_MARK_NONEXISTING_GLYPHS: u32 = 1;
    let name: Vec<u16> = font.encode_utf16().chain(std::iter::once(0)).collect();
    if font.is_empty() || pt <= 0.0 || name.len() > 32 {
        return None;
    }
    let mut out = Vec::new();
    // SAFETY: plain GDI calls on objects made and freed here.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let object = CreateFontW(-((pt * 96.0 / 72.0).round() as i32), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, name.as_ptr());
        let mut ok = !object.is_null();
        if ok {
            let old = SelectObject(dc, object);
            for c in text.chars() {
                let mut unit = [0u16; 2];
                let wide = c.encode_utf16(&mut unit);
                let mut glyphs = [0u16; 2];
                if GetGlyphIndicesW(dc, wide.as_ptr(), wide.len() as i32, glyphs.as_mut_ptr(), GGI_MARK_NONEXISTING_GLYPHS) == u32::MAX {
                    ok = false;
                    break;
                }
                out.push(glyphs[0] == 0xFFFF);
            }
            SelectObject(dc, old);
            DeleteObject(object);
        }
        DeleteDC(dc);
        ok.then_some(out)
    }
}

#[cfg(not(windows))]
fn missing_glyphs(_font: &str, _pt: f64, _text: &str) -> Option<Vec<bool>> {
    None
}

#[cfg(windows)]
fn measure_text(font: &str, pt: f64, bold: bool, text: &str, dpi: f64) -> Option<i32> {
    if !gdi_available() {
        return None;
    }
    let _turn = GDI.lock().unwrap_or_else(|e| e.into_inner());
    use std::ffi::c_void;
    #[repr(C)]
    struct Size {
        cx: i32,
        cy: i32,
    }
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateFontW(height: i32, width: i32, escapement: i32, orientation: i32, weight: i32, italic: u32, underline: u32, strike_out: u32, charset: u32, out_precision: u32, clip_precision: u32, quality: u32, pitch_and_family: u32, face: *const u16) -> *mut c_void;
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, object: *mut c_void) -> *mut c_void;
        fn GetTextExtentPoint32W(dc: *mut c_void, text: *const u16, count: i32, size: *mut Size) -> i32;
        fn DeleteObject(object: *mut c_void) -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
    }
    let name: Vec<u16> = font.encode_utf16().chain(std::iter::once(0)).collect();
    if font.is_empty() || pt <= 0.0 || dpi <= 0.0 || name.len() > 32 {
        return None;
    }
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return Some(0);
    }
    let height = -((pt * dpi / 72.0).round() as i32);
    // SAFETY: plain GDI calls on objects made and freed here.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let object = CreateFontW(height, 0, 0, 0, if bold { 700 } else { 400 }, 0, 0, 0, 1, 0, 0, 0, 0, name.as_ptr());
        let mut result = None;
        if !object.is_null() {
            let old = SelectObject(dc, object);
            let mut size = Size { cx: 0, cy: 0 };
            if GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut size) != 0 {
                result = Some(size.cx);
            }
            SelectObject(dc, old);
            DeleteObject(object);
        }
        DeleteDC(dc);
        result
    }
}

/// A character's advance in `font` at `pt` points, in points, as Word lays text out: whole pixels of the
/// printer's resolution (600 dpi), the advance GDI gives a font made `round(pt × 600 / 72)` pixels high
/// (`GetCharWidth32`: hinted, not the outline's). Measured on Word's PDFs: a letter's advance is a whole number
/// of 600 dpi pixels (the mean distance from one, over 286 letters of a Times New Roman text, 0.04 pixel against
/// 0.25 for a resolution it is not). `None` where GDI is not there, or for a character it cannot measure.
pub fn char_advance_pt(font: &str, pt: f64, bold: bool, italic: bool, c: char) -> Option<f64> {
    ibis_tls::thread_local! {
        static CACHE: RefCell<HashMap<(String, u64, bool, bool, char), Option<f64>>> = RefCell::new(HashMap::new());
    }
    let key = (font.to_string(), pt.to_bits(), bold, italic, c);
    if let Some(hit) = CACHE.with(|cache| cache.borrow().get(&key).copied()) {
        return hit;
    }
    // A measure that failed is asked once more and not remembered (GDI can fail for a moment); only an answer is kept.
    let measured = measure_char(font, pt, bold, italic, c).or_else(|| measure_char(font, pt, bold, italic, c));
    if measured.is_some() {
        CACHE.with(|cache| cache.borrow_mut().insert(key, measured));
    }
    measured
}

#[cfg(windows)]
fn measure_char(font: &str, pt: f64, bold: bool, italic: bool, c: char) -> Option<f64> {
    if !gdi_available() {
        return None;
    }
    let _turn = GDI.lock().unwrap_or_else(|e| e.into_inner());
    use std::ffi::c_void;
    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateFontW(height: i32, width: i32, escapement: i32, orientation: i32, weight: i32, italic: u32, underline: u32, strike_out: u32, charset: u32, out_precision: u32, clip_precision: u32, quality: u32, pitch_and_family: u32, face: *const u16) -> *mut c_void;
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, object: *mut c_void) -> *mut c_void;
        fn GetCharWidth32W(dc: *mut c_void, first: u32, last: u32, widths: *mut i32) -> i32;
        fn DeleteObject(object: *mut c_void) -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
    }
    const DPI: f64 = 600.0;
    let name: Vec<u16> = font.encode_utf16().chain(std::iter::once(0)).collect();
    if font.is_empty() || pt <= 0.0 || name.len() > 32 || (c as u32) > 0xFFFF {
        return None;
    }
    let height = -((pt * DPI / 72.0).round() as i32);
    // SAFETY: plain GDI calls on objects made and freed here.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        let object = CreateFontW(height, 0, 0, 0, if bold { 700 } else { 400 }, italic as u32, 0, 0, 1, 0, 0, 0, 0, name.as_ptr());
        let mut result = None;
        if !object.is_null() {
            let old = SelectObject(dc, object);
            let mut width = 0i32;
            if GetCharWidth32W(dc, c as u32, c as u32, &mut width) != 0 {
                result = Some(width as f64 * 72.0 / DPI);
            }
            SelectObject(dc, old);
            DeleteObject(object);
        }
        DeleteDC(dc);
        result
    }
}

#[cfg(not(windows))]
fn measure_char(_font: &str, _pt: f64, _bold: bool, _italic: bool, _c: char) -> Option<f64> {
    None
}

#[cfg(not(windows))]
fn measure_text(_font: &str, _pt: f64, _bold: bool, _text: &str, _dpi: f64) -> Option<i32> {
    None
}

#[cfg(not(windows))]
fn measure(_font: &str, _pt: f64, _dpi: f64) -> Option<u32> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    use super::{char_advance_pt, max_digit_px};

    /// Whole pixels of 600 dpi, for the faces, sizes, weights and slants Word's documents come in.
    #[test]
    fn char_advances_are_whole_600_dpi_pixels() {
        let mut measured = 0;
        for font in ["Times New Roman", "Century", "Arial", "Calibri", "Courier New", "Verdana", "ＭＳ 明朝", "ＭＳ ゴシック"] {
            for pt in [8.0, 9.0, 10.0, 10.5, 10.56, 11.0, 12.0, 14.0, 28.0] {
                for (bold, italic) in [(false, false), (true, false), (false, true), (true, true)] {
                    for c in "AWaiMmw .,:;0123456789()-/".chars() {
                        let Some(w) = char_advance_pt(font, pt, bold, italic, c) else { continue };
                        let px = w * 600.0 / 72.0;
                        assert!((px - px.round()).abs() < 1e-6, "{font} {pt} bold {bold} italic {italic} {c:?}: {px}");
                        assert!(px >= 0.0);
                        measured += 1;
                    }
                }
            }
        }
        assert!(measured > 3000, "{measured}");
    }

    /// A bigger size is not narrower for the same letter (the font is made `round(pt × 600 / 72)` pixels high).
    #[test]
    fn char_advance_grows_with_the_size() {
        for font in ["Times New Roman", "Arial", "Century"] {
            for c in "AWaim0 ".chars() {
                let widths: Vec<f64> = [8.0, 10.0, 12.0, 16.0, 24.0].iter().filter_map(|pt| char_advance_pt(font, *pt, false, false, c)).collect();
                assert!(widths.windows(2).all(|w| w[0] <= w[1]), "{font} {c:?}: {widths:?}");
            }
        }
    }

    /// The fixed-width faces set a half-width letter half an em (to the pixel), as ＭＳ 明朝 does on Word's page.
    #[test]
    fn fixed_width_faces_are_half_an_em() {
        for font in ["ＭＳ 明朝", "ＭＳ ゴシック"] {
            let Some(a) = char_advance_pt(font, 10.5, false, false, 'a') else { continue };
            let Some(w) = char_advance_pt(font, 10.5, false, false, 'W') else { continue };
            assert_eq!(a, w, "{font}: one width for all letters");
            let em_px = 10.5f64 * 600.0 / 72.0;
            assert!((a * 600.0 / 72.0 - em_px / 2.0).abs() <= 8.0, "{font}: {a} pt against half of {em_px} px");
        }
    }

    /// A monospaced face (Courier New) has one width for every letter, 0.6 em to the pixel.
    #[test]
    fn monospaced_faces_have_one_width() {
        let Some(a) = char_advance_pt("Courier New", 10.0, false, false, 'a') else { return };
        for c in "AWi 0.-".chars() {
            assert_eq!(char_advance_pt("Courier New", 10.0, false, false, c), Some(a), "{c:?}");
        }
        assert!((a * 600.0 / 72.0 - 10.0 * 600.0 / 72.0 * 0.6).abs() <= 1.0, "{a}");
    }

    /// What it does not measure: no name, a name GDI cannot take (longer than 31), a character outside the BMP, a size that is not
    /// positive. A name that is no face on this machine is the font mapper's, as it is for Word.
    #[test]
    fn char_advance_falls_back_where_it_cannot_measure() {
        assert_eq!(char_advance_pt("", 10.5, false, false, 'a'), None);
        assert_eq!(char_advance_pt(&"x".repeat(40), 10.5, false, false, 'a'), None);
        assert_eq!(char_advance_pt("Times New Roman", 10.5, false, false, '\u{1F600}'), None);
        assert_eq!(char_advance_pt("Times New Roman", 0.0, false, false, 'a'), None);
        assert_eq!(char_advance_pt("Times New Roman", -3.0, false, false, 'a'), None);
        let unknown = char_advance_pt("No Such Face Anywhere", 10.5, false, false, 'a');
        assert!(unknown.is_some_and(|w| w > 0.0), "{unknown:?}");
    }

    /// The same question twice (the cache) is the same answer.
    #[test]
    fn char_advance_is_cached_and_stable() {
        let a = char_advance_pt("Arial", 11.0, false, false, 'g');
        assert!(a.is_some());
        assert_eq!(a, char_advance_pt("Arial", 11.0, false, false, 'g'));
    }

    /// Excel 365's `Columns(1).Width` for a column stored 10 characters wide (80 px = 60 pt, or 70 px =
    /// 52.5 pt) and its PDF's column widths (the printer's digit × 10 in 1/600 inch), for eleven fonts.
    #[test]
    fn the_digits_of_the_fonts_excel_was_measured_with() {
        let cases = [
            ("ＭＳ Ｐゴシック", 11.0, 8, 46),
            ("ＭＳ ゴシック", 11.0, 8, 46),
            ("ＭＳ 明朝", 11.0, 8, 46),
            ("游ゴシック", 11.0, 8, 51),
            ("Meiryo UI", 9.0, 7, 47),
            ("Calibri", 11.0, 7, 47),
            ("Arial", 10.0, 7, 46),
            ("Courier New", 8.0, 7, 40),
            ("Tahoma", 10.0, 7, 45),
            ("Times New Roman", 12.0, 8, 50),
            ("Verdana", 9.0, 8, 48),
        ];
        for (font, pt, screen, printer) in cases {
            let Some(s) = max_digit_px(font, pt, 96.0) else { continue };
            assert_eq!((s, max_digit_px(font, pt, 600.0)), (screen, Some(printer)), "{font} {pt} pt");
        }
    }
}

#[cfg(all(test, not(windows)))]
mod tests_without_gdi {
    use super::char_advance_pt;

    /// Where GDI is not there (macOS, Linux) nothing is measured: the callers keep the text system's advance.
    #[test]
    fn char_advance_is_none_without_gdi() {
        for font in ["Times New Roman", "Century", "Arial"] {
            assert_eq!(char_advance_pt(font, 10.5, false, false, 'a'), None);
            assert_eq!(char_advance_pt(font, 10.5, true, true, 'W'), None);
        }
    }
}

#[cfg(all(test, windows))]
mod printed_line_tests {
    /// GitHub issue #305 (T20): Excel 365's PDFs of 11 pt cells in rows of 120 pt with a border above and below, in printer pixels from the top of a border's 8 pixels: the first baseline of a
    /// top-aligned cell (`above` + 8, the half pixel being the PDF's), the room under the last one of a bottom-aligned cell, and under the last one of a justified cell of 3 lines.
    #[test]
    fn the_parts_of_a_printed_line_are_excels() {
        for (font, top, bottom, spread) in [("游明朝", 113.5, 42, 41), ("Calibri", 95.5, 28, 25), ("游ゴシック", 112.5, 49, 41), ("Arial", 93.5, 21, 20), ("ＭＳ Ｐゴシック", 88.5, 14, 13)] { // i18n-ok (typeface names)
            let (above, _, below, own) = super::printed_line_parts(font, 11.0, false, None).unwrap();
            assert!((f64::from(above + 8) - top).abs() <= 0.5, "{font}: above {above}");
            assert_eq!((below, own), (bottom, spread), "{font}");
        }
        // 6 to 9 pt, whose screen line has 1 pixel under its baseline: Excel leaves 2 screen pixels (14 printer pixels).
        for (font, pt) in [("BIZ UDゴシック", 9.0), ("BIZ UDゴシック", 6.0), ("ＭＳ ゴシック", 7.0), ("ＭＳ Ｐゴシック", 9.0)] { // i18n-ok (typeface names)
            assert_eq!(super::printed_line_parts(font, pt, false, None).map(|p| p.2), Some(14), "{font} {pt}");
        }
    }

    /// `printed_line_parts` is asked for every printed cell: GDI's fonts are made once for a typeface, size and weight (the printer's and the screen's), not once per cell
    /// (2026-12-05: two `CreateFontW` under the one GDI lock per cell made a 589-page workbook's PDF 5 times slower, 21 s to 110 s).
    #[test]
    fn a_printed_cell_makes_no_gdi_font_once_its_font_is_known() {
        std::thread::spawn(|| {
            let made = || super::GDI_FONTS_MADE.with(|n| n.get());
            let first = super::printed_line_parts("Calibri", 10.5, true, None);
            let after_first = made();
            assert!((1..=2).contains(&after_first), "the first cell of a font: {after_first} GDI fonts (the printer's and the screen's)");
            for _ in 0..10_000 {
                assert_eq!(super::printed_line_parts("Calibri", 10.5, true, None), first);
            }
            assert_eq!(made(), after_first, "10 000 cells of a known font made GDI fonts again");
        })
        .join()
        .unwrap();
    }
}
