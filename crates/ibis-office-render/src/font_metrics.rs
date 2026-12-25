// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! How high the Office apps make a line of text and where they put its
//! baseline, shared by the formats.
//!
//! The Office apps take a font's height from its Windows ascent and descent
//! (`OS/2` `usWinAscent` / `usWinDescent`), or from its typographic ones
//! when the font asks for those (`fsSelection` bit 7, `USE_TYPO_METRICS`:
//! Aptos). macOS's text system reports `hhea`'s, which differ for some of
//! the fonts Office uses (Yu Gothic: 0.88 / 0.22 against 0.985 / 0.302;
//! Consolas, Candara, Corbel, Constantia, Century Gothic). Measured against
//! the PDFs PowerPoint, Excel and Word make (the text's coordinates in them).
//!
//! - [`font_file_metrics`] reads the ascent and descent from a font file;
//!   `Resources::line_metrics` uses it for the fonts drawn.
//! - [`office_metrics`] has the values of the typefaces Office uses, for
//!   when the typeface is not installed and another font stands in for it.
//! - [`powerpoint_below_baseline`] is where PowerPoint puts the baseline in
//!   a line (`rich_text` lays out the lines with it).
//!
//! For Word (docx): a line is the font's height, `(ascent + descent) ×
//! size`, and the baseline its ascent below the line's top (commit cf33cf3
//! of the docx branch). `Resources::line_metrics(font)` gives the ascent and
//! descent of the font drawn in ems, from its file (as Word takes them), and
//! [`office_metrics`] (the typeface's name) those of a typeface that is not
//! installed; together they replace `docx::flow_layout::word_metrics`.

/// The height of a single-spaced line in PowerPoint, in multiples of the
/// font's size, whatever the font (measured: Calibri, Arial, Times New
/// Roman, Cambria, Century, Aptos, 游ゴシック, 游明朝, メイリオ, ＭＳ ゴシック at
/// 8 to 54 pt all advance 1.2 × size a line).
pub const POWERPOINT_SINGLE: f32 = 1.2;

/// The ascent and descent (ems) of the font in `data` (the `index`th of a
/// collection): its Windows ones, or its typographic ones when it asks for
/// them to be used. `None` when the file cannot be read.
pub(crate) fn font_file_metrics(data: &[u8], index: u32) -> Option<(f32, f32)> {
    let u16_at = |at: usize| -> Option<u16> { Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?])) };
    let u32_at = |at: usize| -> Option<u32> { Some(u32::from_be_bytes([*data.get(at)?, *data.get(at + 1)?, *data.get(at + 2)?, *data.get(at + 3)?])) };
    let offset = if data.starts_with(b"ttcf") {
        let count = u32_at(8)?;
        if index >= count {
            return None;
        }
        u32_at(12 + 4 * index as usize)? as usize
    } else {
        0
    };
    let tables = u16_at(offset + 4)? as usize;
    let find = |tag: &[u8; 4]| -> Option<usize> {
        (0..tables).find_map(|i| {
            let record = offset + 12 + 16 * i;
            (data.get(record..record + 4)? == tag).then(|| u32_at(record + 8).map(|o| o as usize)).flatten()
        })
    };
    let head = find(b"head")?;
    let em = f32::from(u16_at(head + 18)?);
    if em <= 0.0 {
        return None;
    }
    let os2 = find(b"OS/2")?;
    let selection = u16_at(os2 + 62)?;
    let (ascent, descent) = if selection & 0x80 != 0 {
        let ascent = u16_at(os2 + 68)? as i16;
        let descent = u16_at(os2 + 70)? as i16;
        (f32::from(ascent), -f32::from(descent))
    } else {
        (f32::from(u16_at(os2 + 74)?), f32::from(u16_at(os2 + 76)?))
    };
    (ascent > 0.0 && descent >= 0.0).then(|| (ascent / em, descent / em))
}

/// What Microsoft Excel's row height follows in a font's file (`xlsx::row_fit`): `OS/2`'s `usWinAscent` and `usWinDescent`, `hhea`'s
/// ascender, descender and lineGap, `head`'s unitsPerEm, and the rows of the `VDMX` group Windows' GDI reads its ascent and descent
/// from, if the font has one for the DEFAULT charset at 1:1. `None` when the file cannot be read.
pub struct WinRowMetrics {
    pub win_ascent: f64,
    pub win_descent: f64,
    pub hhea_ascent: f64,
    pub hhea_descent: f64,
    pub hhea_line_gap: f64,
    pub units_per_em: f64,
    /// `OS/2`'s ySubscriptYSize and ySuperscriptYSize (font units): the size Windows gives a subscript and a superscript, in proportion to the em.
    pub y_subscript_size: f64,
    pub y_superscript_size: f64,
    /// `OS/2`'s ySubscriptYOffset and ySuperscriptYOffset (font units, both positive): how far Windows moves a subscript down and a superscript up.
    pub y_subscript_offset: f64,
    pub y_superscript_offset: f64,
    /// `OS/2`'s ulCodePageRange1 (0 when the table is version 0): bit 17 is code page 932, Japanese.
    pub code_page_range_1: u32,
    /// The VDMX group of the DEFAULT charset for square pixels: (ppem, yMax, yMin) of each row it has.
    pub vdmx: Option<Vec<(u16, i16, i16)>>,
    /// `head`'s yMax (font units): the top of the box of all the font's glyphs; `None` where it was not read (the table of the typefaces Office ships has not it).
    pub head_y_max: Option<f64>,
    /// `OS/2`'s sTypoAscender, sTypoDescender (negative below the baseline) and sTypoLineGap, where the face asks for them (`fsSelection` bit 7, USE_TYPO_METRICS): what Word's line
    /// is made of then (`word_line`). `None` for a face without the bit. GDI, and so Excel's rows, go by the Windows values whatever the bit says (Aptos 11 pt: 15.24 pt in Excel,
    /// `2026-12-03-364-excel-row-pitch.tsv`; 14.49 in Word at 1.08 lines).
    pub typo: Option<(f64, f64, f64)>,
    /// `OS/2`'s `xAvgCharWidth` (font units): half of it is the minimum width of a compressed half-width space in Word compatibility mode < 15
    /// when `balanceSingleByteDoubleByteWidth` is off (#400 W1-C). `None` when not read from a font file.
    pub x_avg_char_width: Option<f64>,
}

impl WinRowMetrics {
    /// Half of `OS/2`'s `xAvgCharWidth` in ems, or `None` when absent or non-positive.
    pub fn half_avg_char_width_em(&self) -> Option<f32> {
        (self.units_per_em > 0.0).then_some(())?;
        self.x_avg_char_width.filter(|&w| w > 0.0).map(|w| (w / (2.0 * self.units_per_em)) as f32)
    }
    /// Word's line of a Latin face in ems: its ascent, its descent and the gap above the ascent. The face's typographic values where it asks for them (`typo`: Aptos, Cambria Math,
    /// Sitka, Poppins, Open Sans ...), else GDI's: `usWinAscent`, `usWinDescent` and the external leading. Windows Word's PDFs of 18 such typefaces, 13 with the bit and 5 without, regular and bold,
    /// 10 to 24 pt, 1 to 2 lines: each pitch within 0.03 pt (`test/fixtures/office-truth/2026-12-17-word-line-metrics.tsv`, `scripts/corpus/word_line_metrics.py`).
    pub fn word_line(&self) -> (f32, f32, f32) {
        let em = |units: f64| (units / self.units_per_em) as f32;
        match self.typo {
            Some((ascent, descent, gap)) => (em(ascent), em(-descent), em(gap.max(0.0))),
            None => (em(self.win_ascent), em(self.win_descent), self.external_leading()),
        }
    }

    /// A Japanese code page typeface whose `OS/2` has no script offsets Word can use: ySuperscriptYOffset 0 or the ascent itself (ＭＳ, HG: the ascent; BIZ UD, 游ゴシック, UD デジタル教科書体: 0),
    /// against the real ones of メイリオ (0.45), 游明朝 (0.35) and Noto JP. Word gives such a typeface a script of 0.6 of the body that rises by the body less its size
    /// (Windows Word's XPS, 294 typefaces at 20 and 24 pt: 47 of 47 typefaces, none outside it; `tasks/doc/requests/2026-11-16-192-rise-result.md`).
    pub fn japanese_without_script_offsets(&self) -> bool {
        self.code_page_range_1 & (1 << 17) != 0 && (self.y_superscript_offset == 0.0 || self.y_superscript_offset == self.win_ascent)
    }

    /// GDI's `tmAscent` and `tmDescent` in pixels of a device where the em is `ppem` pixels (`CreateFont` with `lfHeight = -ppem`, DEFAULT charset): the `VDMX` group's `yMax` and
    /// `-yMin` where the font has one with a row for `ppem` and `ppem` is under 255 (up to 254 the glyphs are hinted and the group's rows are the hinted values; from 255 GDI scales the
    /// outline), else `usWinAscent` and `usWinDescent` scaled to the pixel and rounded. Windows GDI at 600 dpi, 82 typefaces, 145 faces, ppem 20 to 620
    /// (`tasks/doc/requests/2026-11-18-192-gdi-metrics-*.tsv`): the same in 137 faces at every ppem, the other 8 (variable fonts, Noto) within a pixel at a few. A `VDMX` group of
    /// another charset (Tahoma's is ANSI) is not read by GDI for the DEFAULT charset, and not here (`vdmx` is the DEFAULT charset's).
    pub fn gdi_ascent_descent(&self, ppem: u32) -> (i32, i32) {
        if ppem < 255 {
            if let Some(&(_, y_max, y_min)) = self.vdmx.as_ref().and_then(|rows| rows.iter().find(|r| u32::from(r.0) == ppem)) {
                return (i32::from(y_max), -i32::from(y_min));
            }
        }
        let scale = |units: f64| (units * f64::from(ppem) / self.units_per_em + 0.5).floor() as i32;
        (scale(self.win_ascent), scale(self.win_descent))
    }

    /// GDI's `tmExternalLeading` in pixels at `ppem`: `external_leading`'s formula scaled to the pixel and rounded (the same in all 145 faces at every ppem where the file is the one GDI used).
    pub fn gdi_external_leading(&self, ppem: u32) -> i32 {
        let units = (self.hhea_line_gap + self.hhea_ascent - self.hhea_descent - self.win_ascent - self.win_descent).max(0.0);
        (units * f64::from(ppem) / self.units_per_em + 0.5).floor() as i32
    }

    /// The height of a standard row of this font on Excel for Windows' printer, in pixels of the printer (600 dpi) where the em is `ppem` pixels, which is also the pitch of a
    /// stacked (255 degrees) line: `standard_row_px(.., 8)`. GitHub issue #189 (Excel 365's PDFs and EMFs, 18 typefaces, `tasks/doc/requests/2026-11-28-189-stacked-pitch-xlsx-findings.md`):
    /// `tmAscent + tmDescent + tmExternalLeading + 8` for a typeface that has no Japanese code page (`ulCodePageRange1` bit 17), and for one that has,
    /// the larger of `tmAscent + tmInternalLeading + 8 + 2 * floor(tmExternalLeading / 2)` and `ppem + 10`. The 8 is the grid line (a pixel on the screen, 8 on the printer).
    pub fn printed_standard_row_px(&self, ppem: u32) -> i32 {
        let (ascent, descent) = self.gdi_ascent_descent(ppem);
        standard_row_px(ascent, descent, self.gdi_external_leading(ppem), ppem as i32, self.code_page_range_1 & (1 << 17) != 0)
    }

    /// What Excel for Windows prints a row at over the screen's height, from the file's values where there is no GDI (macOS, Linux, the browser): the printer's standard row
    /// (`printed_standard_row_px` at the em of `size_pt` in 600 dpi pixels, 0.12 pt each) over the screen's (the same GDI rule at 96 dpi, `standard_row_px_from_metrics` with
    /// `printer` false, 0.75 pt each). It is the factor `windows_print_geometry` gets from GDI's text metrics on Windows (GitHub issue #364: a typeface of a Japanese code page, 游ゴシック 11 pt
    /// 154 printer pixels over 25 screen pixels, was printed at the 0.9067 of ＭＳ Ｐゴシック 11 pt: 16.92 pt for Excel's 18.48). `None` for a size under 1 pt.
    pub fn print_row_factor(&self, size_pt: f64) -> Option<f64> {
        let (printed_ppem, screen_ppem) = ((size_pt * 600.0 / 72.0).round(), (size_pt * 96.0 / 72.0).round());
        if screen_ppem < 1.0 {
            return None;
        }
        let printed = self.printed_standard_row_px(printed_ppem as u32);
        let (ascent, descent) = self.gdi_ascent_descent(screen_ppem as u32);
        let screen = ibis_formats::font_digit::standard_row_px_from_metrics(ascent, descent, self.gdi_external_leading(screen_ppem as u32), screen_ppem as i32, self.code_page_range_1 & (1 << 17) != 0, false);
        (printed > 0 && screen > 0).then(|| f64::from(printed) * 0.12 / (f64::from(screen) * 0.75))
    }

    /// GDI's external leading (`TEXTMETRIC.tmExternalLeading`) in ems: `hhea` ascender − descender + lineGap − `usWinAscent` − `usWinDescent`, never negative. The one formula
    /// Excel's turned text and furigana (`xlsx::sheet_view`) and Word's lines of Latin typefaces (`office_external_leading`) use.
    pub fn external_leading(&self) -> f32 {
        ((self.hhea_line_gap + self.hhea_ascent - self.hhea_descent - self.win_ascent - self.win_descent).max(0.0) / self.units_per_em) as f32
    }
}

impl WinRowMetrics {
    /// GDI's `tmAscent` at `ppem` pixels: `usWinAscent` scaled to the em and rounded to a pixel (游ゴシック 74 at 75 px, 87 at 88 px, 115 at 117 px).
    pub fn gdi_ascent_px(&self, ppem: f64) -> f64 {
        (self.win_ascent * ppem / self.units_per_em).round()
    }

    /// GDI's `tmExternalLeading` at `ppem` pixels: the font's external leading (`external_leading`, in ems) scaled and rounded to a pixel (Arial 2, 3 and 4 px at
    /// 75, 88 and 117 px; Times New Roman 3, 4, 5; 游ゴシック 24, 28, 37).
    pub fn gdi_external_leading_px(&self, ppem: f64) -> f64 {
        (f64::from(self.external_leading()) * ppem).round()
    }
}

/// `OS/2` fsSelection's bit 7.
const USE_TYPO_METRICS: u16 = 0x80;

pub(crate) fn font_file_win_row_metrics(data: &[u8], index: u32) -> Option<WinRowMetrics> {
    let u16_at = |at: usize| -> Option<u16> { Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?])) };
    let i16_at = |at: usize| -> Option<i16> { u16_at(at).map(|v| v as i16) };
    let u32_at = |at: usize| -> Option<u32> { Some(u32::from_be_bytes([*data.get(at)?, *data.get(at + 1)?, *data.get(at + 2)?, *data.get(at + 3)?])) };
    let offset = if data.starts_with(b"ttcf") {
        if index >= u32_at(8)? {
            return None;
        }
        u32_at(12 + 4 * index as usize)? as usize
    } else {
        0
    };
    let tables = u16_at(offset + 4)? as usize;
    let find = |tag: &[u8; 4]| -> Option<usize> {
        (0..tables).find_map(|i| {
            let record = offset + 12 + 16 * i;
            (data.get(record..record + 4)? == tag).then(|| u32_at(record + 8).map(|o| o as usize)).flatten()
        })
    };
    let units_per_em = f64::from(u16_at(find(b"head")? + 18)?);
    let os2 = find(b"OS/2")?;
    let x_avg_char_width = i16_at(os2 + 2).filter(|&v| v > 0).map(f64::from);
    let (win_ascent, win_descent) = (f64::from(u16_at(os2 + 74)?), f64::from(u16_at(os2 + 76)?));
    let (y_subscript_size, y_superscript_size) = (f64::from(i16_at(os2 + 12)?), f64::from(i16_at(os2 + 20)?));
    let (y_subscript_offset, y_superscript_offset) = (f64::from(i16_at(os2 + 16)?), f64::from(i16_at(os2 + 24)?));
    let os2_version = u16_at(os2)?;
    let code_page_range_1 = if os2_version >= 1 { u32_at(os2 + 78).unwrap_or(0) } else { 0 };
    // fsSelection, then sTypoAscender, sTypoDescender, sTypoLineGap. Whatever the version of the table: Cambria Math's is 3, where the bit is not
    // defined yet, and Word takes its typographic values.
    let typo = (u16_at(os2 + 62)? & USE_TYPO_METRICS != 0).then(|| Some((f64::from(i16_at(os2 + 68)?), f64::from(i16_at(os2 + 70)?), f64::from(i16_at(os2 + 72)?)))).flatten();
    let hhea = find(b"hhea")?;
    let (hhea_ascent, hhea_descent, hhea_line_gap) = (f64::from(i16_at(hhea + 4)?), f64::from(i16_at(hhea + 6)?), f64::from(i16_at(hhea + 8)?));
    let vdmx = find(b"VDMX").and_then(|v| {
        // The ratio records: bCharSet, xRatio, yStartRatio, yEndRatio; a group per record, its offset from the table's start.
        let ratios = u16_at(v + 4)? as usize;
        let at = (0..ratios).find(|&i| {
            let r = v + 6 + 4 * i;
            let byte = |k: usize| data.get(r + k).copied().unwrap_or(0);
            let (set, x, y0, y1) = (byte(0), byte(1), byte(2), byte(3));
            // Square pixels (aspect 1:1) are in the record's range of y/x (x = 0: any).
            set == 1 && (x == 0 || (y0 <= x && x <= y1.max(y0)))
        })?;
        let group = v + usize::from(u16_at(v + 6 + 4 * ratios + 2 * at)?);
        let rows = u16_at(group)? as usize;
        (0..rows).map(|i| Some((u16_at(group + 4 + 6 * i)?, i16_at(group + 6 + 6 * i)?, i16_at(group + 8 + 6 * i)?))).collect::<Option<Vec<_>>>()
    });
    let head_y_max = find(b"head").and_then(|h| i16_at(h + 42)).map(f64::from);
    (units_per_em > 0.0).then_some(WinRowMetrics { win_ascent, win_descent, hhea_ascent, hhea_descent, hhea_line_gap, units_per_em, y_subscript_size, y_superscript_size, y_subscript_offset, y_superscript_offset, code_page_range_1, vdmx, head_y_max, typo, x_avg_char_width })
}

/// The Windows metrics of the typefaces Office ships, for a PC that has not the typefaces: the table `data/office-font-metrics.bin` (format in `data/office-font-metrics.md`,
/// written by `scripts/gen-office-font-metrics.py` from the typefaces' own files on a Windows PC), read in place.
static OFFICE_FONT_METRICS: &[u8] = include_bytes!("../data/office-font-metrics.bin");

/// Lets Windows GDI's row measure (`ibis_formats::font_digit`) take the table's values for a typeface this PC does not have where GDI answers another face (GitHub issue #364: Aptos).
pub fn install_missing_face_metrics() {
    // GDI's digits and its family of a face, for the column widths and the typeface of the characters a font has not, where GDI is not there (GitHub issue #364).
    ibis_formats::font_digit::set_office_digit(office_digit);
    ibis_formats::font_digit::set_face_class(face_class);
    ibis_formats::font_digit::set_face_metrics(face_gdi_metrics);
    ibis_formats::font_digit::set_hinted_advance(face_hinted_advance);
    ibis_formats::font_digit::set_missing_face_metrics(|name, ppem| {
        let m = office_font_face(name, false, false)?;
        let ppem = u32::try_from(ppem).ok()?;
        let (ascent, descent) = m.gdi_ascent_descent(ppem);
        Some((ascent, descent, m.gdi_external_leading(ppem), m.code_page_range_1 & (1 << 17) != 0))
    });
}

/// Whether a typeface this PC lacks takes Excel for Windows' own values of it (the table's rows before a stand-in's file, the table's face of a name with its letter, its kana
/// counted in the cells of ＭＳ ゴシック drawn by the face that stands in for it: `excel_row_metrics_by`, `office_row_face`, `ibis-office-xlsx`'s `cell_font`; GitHub issue #305 T22 to
/// T27). macOS only, the one place of the choice: Windows has the typefaces, and Linux is kept as it was until it is measured there (lan-linux, `issue305_mac.rs`'s ignores).
pub fn lacking_typefaces_take_windows_values() -> bool {
    cfg!(target_os = "macos")
}

/// The values Excel for Windows' rows of the typeface `name` follow, where `file` reads the installed typeface's file (`Resources::win_row_metrics`, or `metafile_fonts::face_file`):
/// the file, or else the Windows values of the table of the typefaces Office ships (`office_font_face`, and `japanese_row_values` for メイリオ and ＭＳ ゴシック・ＭＳ 明朝) for one this PC
/// does not have (Aptos, a cloud font; GitHub issue #364). 游ゴシック and 游明朝 (游 UI ...) are the table's where Excel's GDI is not there: macOS' own YuGothic is not Microsoft's (other
/// metrics: its rows come out 16.5 and 24 pt where Excel's are 18.75), and the rows were 27 screen pixels a line where Excel's are 25 (GitHub issue #364, `wrap-row-height.xlsx` printed
/// 19.92 pt a line on macOS, 18.48 in Excel). The one rule of the choice: the fit of a row (`Resources::excel_row_metrics`) and GDI's text metrics where GDI is not there
/// (`face_gdi_metrics`: the pitch of wrapped lines and the printed baselines, GitHub issue #364 T25).
///
/// On macOS, where the PC lacks the typeface itself (`itself` false: only a typeface of another design stands in for it, `typeface_lookup::STAND_IN_TYPEFACES`), the table's values
/// come before the stand-in's file: they are the typeface's own Windows values, which Excel for Windows' rows follow, and the stand-in's are another typeface's (GitHub issue #305 T22:
/// Century, drawn in Times New Roman, had Times New Roman's pitch, 13.92 pt a line at 11 pt where Excel's is 14.28). Windows and Linux are unchanged.
pub fn excel_row_metrics_by<M: From<WinRowMetrics>>(name: &str, itself: impl FnOnce() -> bool, file: impl FnOnce() -> Option<M>) -> Option<M> {
    let name = name.trim();
    let table = || office_row_face(name, false).or_else(|| japanese_row_values(name)).map(M::from);
    if !ibis_formats::font_digit::gdi_available() && (name.starts_with("游") || name.starts_with("Yu ")) { // i18n-ok（書体の名前）
        return table();
    }
    if lacking_typefaces_take_windows_values()
        && !itself()
        && let Some(m) = table()
    {
        return Some(m);
    }
    file().or_else(table)
}

/// `name`'s face (`bold`) of the table of the typefaces Office ships for Excel's rows: and on macOS, for a Japanese typeface's face named with its letter ("UD デジタル 教科書体 N-R",
/// `shape_view::split_face_letter`), the face of the family the table files it by (`UD デジタル 教科書体 N`, the regular face for `-R`, the bold for `-B`; GitHub issue #305 T22: the name
/// found no row, and the pitch of N-R at 36 pt was 44.42 pt where Excel's is 42.61). Windows and Linux are unchanged.
fn office_row_face(name: &str, bold: bool) -> Option<WinRowMetrics> {
    office_font_face(name, bold, false).or_else(|| {
        let (family, bold_face) = crate::shape_view::split_face_letter(name).filter(|_| lacking_typefaces_take_windows_values())?;
        office_font_face(family, bold || bold_face, false)
    })
}

/// GDI's `(tmAscent, tmDescent, tmExternalLeading, has the Japanese code page)` of `name`'s face (`bold`) at an em of `ppem` pixels from the typeface's tables, where GDI is not there
/// (`ibis_formats::font_digit::set_face_metrics`, GitHub issue #364 T25): the values `excel_row_metrics_by` chooses for the rows (the table's bold face where the table has it: GDI's
/// metrics of the bold face differ, Arial 11 pt on the printer 118 pixels bold, 114 regular).
fn face_gdi_metrics(name: &str, ppem: i32, bold: bool) -> Option<(i32, i32, i32, bool)> {
    let ppem = u32::try_from(ppem).ok()?;
    let bold_face = bold.then(|| office_row_face(name.trim(), true)).flatten();
    let m = bold_face.or_else(|| {
        excel_row_metrics_by(name, || crate::metafile_fonts::has_typeface_itself(name), || crate::metafile_fonts::face_file(name).and_then(|(data, index)| font_file_win_row_metrics(&data, index)))
    })?;
    let (ascent, descent) = m.gdi_ascent_descent(ppem);
    Some((ascent, descent, m.gdi_external_leading(ppem), m.code_page_range_1 & (1 << 17) != 0))
}

/// TrueType-hinted advance of `c` in the font bytes `(data, index)` at `ppem` pixels, following Windows GDI `GetCharWidth32W`
/// where GDI is not available (macOS, Linux, the browser, or `IBIS_WITHOUT_GDI=1`; GitHub issue #189):
/// 1. OpenType `hdmx` (precomputed hinted widths),
/// 2. OpenType `LTSH` (linearly scaled advance at `ppem >= yPels[gid]`, e.g. Arial 117 ppem `H` (`LTSH` = 28) = 84 px),
/// 3. `skrifa` monochrome bytecode hinting (`Target::Mono`, e.g. Arial 117 ppem `x` (`LTSH` = 213) = 57 px vs unhinted 59 px).
#[cfg(any(feature = "export", target_family = "wasm"))]
pub(crate) fn font_file_hinted_advance(
    data: &[u8],
    index: u32,
    ppem: u32,
    c: char,
    variations: &[([u8; 4], f32)],
) -> Option<u32> {
    use skrifa::MetadataProvider as _;
    use skrifa::instance::{LocationRef, Size};
    use skrifa::outline::{DrawSettings, HintingInstance, HintingOptions, OutlinePen, Target};

    struct NoopPen;
    impl OutlinePen for NoopPen {
        fn move_to(&mut self, _: f32, _: f32) {}
        fn line_to(&mut self, _: f32, _: f32) {}
        fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {}
        fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {}
        fn close(&mut self) {}
    }

    let font = skrifa::FontRef::from_index(data, index).ok()?;
    let gid = font.charmap().map(c)?;
    let g = gid.to_u32() as usize;
    let size = Size::new(ppem as f32);
    let location = font.axes().location(variations.iter().map(|(tag, value)| (skrifa::Tag::new(tag), *value)));
    let loc_ref = LocationRef::from(&location);
    let non_default_instance = location.coords().iter().any(|coord| coord.to_bits() != 0);
    // 1. OpenType `hdmx` (Horizontal Device Metrics): precomputed GDI hinted widths for exact pixel sizes
    // (applies only to static fonts or the default variation instance; non-default variable instances must use HVAR/hinting).
    if !non_default_instance
        && ppem <= 255
        && let Some(hdmx) = font.table_data(skrifa::Tag::new(b"hdmx"))
    {
        let bytes = hdmx.as_bytes();
        if bytes.len() >= 8 {
            let num_records = u16::from_be_bytes([bytes[2], bytes[3]]) as usize;
            let rec_size = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
            if let Some(min_rec) = g.checked_add(3)
                && rec_size >= min_rec
            {
                for i in 0..num_records {
                    let Some(at) = i.checked_mul(rec_size).and_then(|off| 8usize.checked_add(off)) else { break };
                    let Some(end) = at.checked_add(rec_size) else { break };
                    if end > bytes.len() {
                        break;
                    }
                    if u32::from(bytes[at]) == ppem {
                        return Some(u32::from(bytes[at + 2 + g]));
                    }
                }
            }
        }
    }
    // 2. OpenType `LTSH` (Linear Threshold): at ppem >= yPels[gid], Windows GDI uses the linearly scaled outline advance rather than running bytecode hinting.
    if let Some(ltsh) = font.table_data(skrifa::Tag::new(b"LTSH")) {
        let bytes = ltsh.as_bytes();
        if bytes.len() >= 4 {
            let num_glyphs = u16::from_be_bytes([bytes[2], bytes[3]]) as usize;
            if g < num_glyphs
                && let Some(&threshold) = g.checked_add(4).and_then(|idx| bytes.get(idx))
                && ppem >= u32::from(threshold)
            {
                let adv = font.glyph_metrics(size, loc_ref).advance_width(gid)?;
                return (adv >= 0.0).then(|| adv.round() as u32);
            }
        }
    }
    // 3. Otherwise run TrueType bytecode hinting (`Target::Mono`, matching Windows GDI `GetCharWidth32W`) at the resolved variation location (K0192 R10).
    let outlines = font.outline_glyphs();
    let outline = outlines.get(gid)?;
    let hint = HintingInstance::new(&outlines, size, loc_ref, HintingOptions::from(Target::Mono)).ok()?;
    let metrics = outline.draw(DrawSettings::hinted(&hint, false), &mut NoopPen).ok()?;
    metrics.advance_width.filter(|w| *w >= 0.0).map(|w| w.round() as u32)
}

#[cfg(any(feature = "export", target_family = "wasm"))]
pub(crate) fn face_hinted_advance(name: &str, ppem: u32, c: char) -> Option<u32> {
    let (data, index, variations) = crate::metafile_fonts::face_file_with_variations(name)?;
    font_file_hinted_advance(&data, index, ppem, c, &variations)
}

#[cfg(not(any(feature = "export", target_family = "wasm")))]
pub(crate) fn face_hinted_advance(_name: &str, _ppem: u32, _c: char) -> Option<u32> {
    None
}

/// How many ppem rows (8 to 254) a face of the table has for its VDMX group.
const OFFICE_ROWS: usize = 247;
/// The bytes of a face's record: version 1 of the table 36, version 2 44 (the digits' advance at 36, GDI's digit row at 38, PANOSE at 40), version 3 52 (the
/// typographic ascent, descent and line gap at 44, USE_TYPO_METRICS of fsSelection at 50), version 4 60 (post's underlinePosition and underlineThickness at 52, `OS/2`'s
/// yStrikeoutSize and yStrikeoutPosition at 56; #400), version 5 64 (`OS/2`'s xAvgCharWidth at 60; #164).
const fn office_record(version: u32) -> usize {
    match version {
        ..=1 => 36,
        2 => 44,
        3 => 52,
        4 => 60,
        _ => 64,
    }
}

/// The underline and the strike of `name`'s face of the table of the typefaces Office ships (`bold`, `italic`), in its font units: post's underlinePosition (negative
/// below the baseline) and underlineThickness, `OS/2`'s yStrikeoutSize and yStrikeoutPosition, with the face's unitsPerEm (`(units_per_em, [position, thickness,
/// strike_size, strike_position])`). What Word draws a run's underline and strike from where the PC has not the typeface (a stand-in's file has its own: Carlito's
/// underline is 194/2048 em thick, Calibri's 134/2048; #400). `None` for a typeface the table does not have, a table of version 3 or older, or a face whose values were not
/// read (0 thickness: the LibreOffice faces kept from an older table, `data/office-font-metrics.md`).
pub fn office_decoration_units(name: &str, bold: bool, italic: bool) -> Option<(f64, [i16; 4])> {
    office_decoration_units_in(OFFICE_FONT_METRICS, name, bold, italic)
}

fn office_decoration_units_in(data: &[u8], name: &str, bold: bool, italic: bool) -> Option<(f64, [i16; 4])> {
    let i16_at = |at: usize| data.get(at..at + 2).map(|b| i16::from_le_bytes([b[0], b[1]]));
    let (version, at) = office_record_at(data, name, bold, italic)?;
    if version < 4 {
        return None;
    }
    let values = [i16_at(at + 52)?, i16_at(at + 54)?, i16_at(at + 56)?, i16_at(at + 58)?];
    let units_per_em = f64::from(data.get(at + 8..at + 10).map(|b| u16::from_le_bytes([b[0], b[1]]))?);
    (values[1] > 0).then_some((units_per_em, values))
}

/// `name`'s face of the table of the typefaces Office ships (`bold`, `italic`), as the metrics of a file. `None` for a typeface the table does not have, or a table of another version.
pub fn office_font_face(name: &str, bold: bool, italic: bool) -> Option<WinRowMetrics> {
    office_font_face_in(OFFICE_FONT_METRICS, name, bold, italic)
}

/// `name`'s face of the table of the typefaces Office ships for a run in (`bold`, `italic`), or its regular face where the typeface has no file of that weight and slant (Lucida Sans
/// Unicode has only its regular file): GDI then makes the bold or the slant from the regular file, whose `usWinAscent` and `usWinDescent` the line keeps (#400 F, the bold
/// Lucida Sans Unicode 11 pt line of Word for Mac is 16.9 pt = (2246 + 901) / 2048 x 11). `None` for a typeface the table does not have.
pub fn office_font_face_or_regular(name: &str, bold: bool, italic: bool) -> Option<WinRowMetrics> {
    office_font_face(name, bold, italic).or_else(|| if bold || italic { office_font_face(name, false, false) } else { None })
}

/// `name`'s regular face's digits from the table of the typefaces Office ships, what Excel's column widths count in (`ibis_formats::font_digit::max_digit_px` where GDI is not
/// there, GitHub issue #364): GDI's widest digit at `ppem` (8 to 254) where the table has the row of the face, and `(unitsPerEm, the widest digit advance)` in font units.
/// `None` for a typeface the table does not have, a face whose file had no digits, or a table of version 1.
pub fn office_digit(name: &str, ppem: u32) -> Option<(Option<u32>, f64, f64)> {
    office_digit_in(OFFICE_FONT_METRICS, name, ppem)
}

fn office_digit_in(data: &[u8], name: &str, ppem: u32) -> Option<(Option<u32>, f64, f64)> {
    let u16_at = |at: usize| data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let (version, at) = office_record_at(data, name, false, false)?;
    let (advance, row) = (u16_at(at + 36)?, u16_at(at + 38)?);
    if version < 2 || advance == 0 {
        return None;
    }
    let digits = data.get(32..36).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)?;
    let gdi = (row != u16::MAX && (8..8 + OFFICE_ROWS as u32).contains(&ppem))
        .then(|| data.get(digits + usize::from(row) * OFFICE_ROWS + (ppem - 8) as usize).map(|&px| u32::from(px)))
        .flatten();
    Some((gdi, f64::from(u16_at(at + 8)?), f64::from(advance)))
}

/// What GDI files `name`'s family by (`ibis_formats::font_digit::gdi_family_is_swiss_by_class`): OS/2's PANOSE bFamilyType, bSerifStyle and bProportion and `ulCodePageRange1`,
/// from the face's file where this PC has the typeface (`metafile_fonts::face_file`), else from the table of the typefaces Office ships (version 2). `None` for neither.
pub fn face_class(name: &str) -> Option<(u8, u8, u8, u32)> {
    if let Some(class) = crate::metafile_fonts::face_file(name).and_then(|(data, index)| font_file_face_class(&data, index)) {
        return Some(class);
    }
    let data = OFFICE_FONT_METRICS;
    let (version, at) = office_record_at(data, name, false, false)?;
    let code_pages = data.get(at + 28..at + 32).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))?;
    let panose = data.get(at + 40..at + 43)?;
    (version >= 2 && panose != [0, 0, 0]).then(|| (panose[0], panose[1], panose[2], code_pages))
}

/// The table `tag` of the face `index` of a font file (a collection or a single face).
fn sfnt_table<'a>(data: &'a [u8], index: u32, tag: &[u8; 4]) -> Option<&'a [u8]> {
    let u16_at = |at: usize| -> Option<u16> { Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?])) };
    let u32_at = |at: usize| -> Option<usize> { Some(u32::from_be_bytes([*data.get(at)?, *data.get(at + 1)?, *data.get(at + 2)?, *data.get(at + 3)?]) as usize) };
    let offset = if data.starts_with(b"ttcf") {
        if index as usize >= u32_at(8)? {
            return None;
        }
        u32_at(12 + 4 * index as usize)?
    } else {
        0
    };
    (0..usize::from(u16_at(offset + 4)?)).find_map(|i| {
        let record = offset + 12 + 16 * i;
        (data.get(record..record + 4)? == tag).then(|| data.get(u32_at(record + 8)?..u32_at(record + 8)? + u32_at(record + 12)?)).flatten()
    })
}

/// `face_class` from a face's file (`index` in a collection).
pub fn font_file_face_class(data: &[u8], index: u32) -> Option<(u8, u8, u8, u32)> {
    let os2 = sfnt_table(data, index, b"OS/2")?;
    let version = u16::from_be_bytes([*os2.get(0)?, *os2.get(1)?]);
    let code_pages = if version >= 1 { u32::from_be_bytes(os2.get(78..82)?.try_into().ok()?) } else { 0 };
    Some((*os2.get(32)?, *os2.get(33)?, *os2.get(35)?, code_pages))
}

/// The name the table files an Office typeface by: its family name on a Japanese Windows (the script writes the names GDI gives), so the English name of a Japanese typeface,
/// which the files and Excel for Mac write (`Yu Gothic` in a workbook, `MS Gothic` as Excel's typeface for the kana a Latin font lacks), is turned into it. Without it a 游ゴシック
/// workbook written as `Yu Gothic` had no row from the table where GDI is not there (GitHub issue #104 T43 on the Mac, after #364 T25).
fn office_table_name(name: &str) -> &str {
    match name.trim() {
        "Yu Gothic" => "游ゴシック",
        "Yu Mincho" => "游明朝",
        "Meiryo" => "メイリオ",
        "MS Gothic" => "ＭＳ ゴシック",
        "MS Mincho" => "ＭＳ 明朝",
        "MS PGothic" => "ＭＳ Ｐゴシック",
        "MS PMincho" => "ＭＳ Ｐ明朝",
        "BIZ UDGothic" => "BIZ UDゴシック",
        "BIZ UDPGothic" => "BIZ UDPゴシック",
        other => other,
    }
}

/// Whether the two names are of one typeface: a Japanese typeface has an English name too (`Yu Gothic` is 游ゴシック), and the font a character is laid out in has the one this PC's
/// Windows gives, whichever the document or a table wrote.
pub fn same_typeface(a: &str, b: &str) -> bool {
    office_table_name(a).eq_ignore_ascii_case(office_table_name(b))
}

/// The table's version and the place of `name`'s face's record (`bold`, `italic`); `None` where it has no such face or is not a table of version 1 to 5.
fn office_record_at(data: &[u8], name: &str, bold: bool, italic: bool) -> Option<(u32, usize)> {
    let u16_at = |at: usize| data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let version = u32_at(4)?;
    if data.get(..4)? != b"IBFM" || !(1..=5).contains(&version) {
        return None;
    }
    let (count, index, strings) = (u32_at(8)? as usize, u32_at(12)? as usize, u32_at(16)? as usize);
    let key = office_table_name(name).to_lowercase();
    let flags = u8::from(bold) | (u8::from(italic) << 1);
    // The records are sorted by name, then by the flags: a binary search.
    let (mut lo, mut hi) = (0usize, count);
    while lo < hi {
        let mid = (lo + hi) / 2;
        let at = index + mid * office_record(version);
        let (name_at, name_len) = (u32_at(at)? as usize, u16_at(at + 4)? as usize);
        let record_name = data.get(strings + name_at..strings + name_at + name_len)?;
        let record_flags = *data.get(at + 6)? & 3;
        match (record_name.cmp(key.as_bytes()), record_flags.cmp(&flags)) {
            (std::cmp::Ordering::Equal, std::cmp::Ordering::Equal) => return Some((version, at)),
            (std::cmp::Ordering::Less, _) | (std::cmp::Ordering::Equal, std::cmp::Ordering::Less) => lo = mid + 1,
            _ => hi = mid,
        }
    }
    None
}

fn office_font_face_in(data: &[u8], name: &str, bold: bool, italic: bool) -> Option<WinRowMetrics> {
    let u16_at = |at: usize| data.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let i16_at = |at: usize| u16_at(at).map(|v| v as i16);
    let u32_at = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let rows = u32_at(24)? as usize;
    let (version, at) = office_record_at(data, name, bold, italic)?;
    let row_at = u32_at(at + 32)?;
    let vdmx = (row_at != u32::MAX).then(|| {
        let first = rows + row_at as usize * OFFICE_ROWS * 4;
        (0..OFFICE_ROWS).filter_map(|i| {
            let (y_max, y_min) = (i16_at(first + 4 * i)?, i16_at(first + 4 * i + 2)?);
            ((y_max, y_min) != (0, 0)).then_some((8 + i as u16, y_max, y_min))
        }).collect::<Vec<_>>()
    });
    Some(WinRowMetrics {
        win_ascent: f64::from(u16_at(at + 10)?),
        win_descent: f64::from(u16_at(at + 12)?),
        hhea_ascent: f64::from(i16_at(at + 14)?),
        hhea_descent: f64::from(i16_at(at + 16)?),
        hhea_line_gap: f64::from(i16_at(at + 18)?),
        units_per_em: f64::from(u16_at(at + 8)?),
        y_subscript_size: f64::from(i16_at(at + 20)?),
        y_subscript_offset: f64::from(i16_at(at + 22)?),
        y_superscript_size: f64::from(i16_at(at + 24)?),
        y_superscript_offset: f64::from(i16_at(at + 26)?),
        code_page_range_1: u32_at(at + 28)?,
        vdmx,
        head_y_max: None,
        typo: if version >= 3 && u16_at(at + 50)? & USE_TYPO_METRICS != 0 { Some((f64::from(i16_at(at + 44)?), f64::from(i16_at(at + 46)?), f64::from(i16_at(at + 48)?))) } else { None },
        x_avg_char_width: if version >= 5 { i16_at(at + 60).filter(|&v| v > 0).map(f64::from) } else { None },
    })
}

/// The Windows values of the Japanese typefaces that `office_font_face` does not have and a Mac has only in Office's own folder: メイリオ (Meiryo) and ＭＳ ゴシック / ＭＳ 明朝, read from
/// `meiryo.ttc` and `msgothic.ttc` / `msmincho.ttc` (head, hhea and OS/2 of the first face; the Mac's copies in Excel's `DFonts` have the same values:
/// `test/fixtures/office-truth/2026-11-30-305-mac-line-pitch-result.tsv`). Only these values are set (no `VDMX` group: GDI's ascent and descent are `usWinAscent` and `usWinDescent` scaled). `None` for another name.
pub fn japanese_row_values(name: &str) -> Option<WinRowMetrics> {
    let n = name.trim();
    // (unitsPerEm, usWinAscent, usWinDescent, hhea ascender, hhea descender, hhea lineGap)
    let (em, wa, wd, ha, hd, lg) = if matches!(n, "メイリオ" | "Meiryo") { // i18n-ok（書体の名前）
        (2048.0, 2171.0, 901.0, 2171.0, -901.0, 0.0)
    } else if matches!(n, "ＭＳ ゴシック" | "ＭＳ 明朝" | "MS Gothic" | "MS Mincho") { // i18n-ok（書体の名前）
        (256.0, 220.0, 36.0, 220.0, -36.0, 0.0)
    } else {
        return None;
    };
    Some(WinRowMetrics {
        win_ascent: wa,
        win_descent: wd,
        hhea_ascent: ha,
        hhea_descent: hd,
        hhea_line_gap: lg,
        units_per_em: em,
        y_subscript_size: 0.0,
        y_superscript_size: 0.0,
        y_subscript_offset: 0.0,
        y_superscript_offset: 0.0,
        code_page_range_1: 1 << 17,
        vdmx: None,
        // メイリオ's and ＭＳ 明朝's glyphs reach their win ascent (the files' `head` yMax 2171 and 220).
        head_y_max: Some(wa),
        typo: None,
        x_avg_char_width: None,
    })
}

/// Whether the font in `data` (the `index`th of a collection) says it supports the Japanese code page (932, Shift_JIS):
/// bit 17 of `OS/2` `ulCodePageRange1` (a table of version 1 or later). Word makes the lines of such typefaces 1.3 times
/// their Windows ascent plus descent (docx `flow_layout::lead_em`).
pub(crate) fn font_file_has_japanese(data: &[u8], index: u32) -> bool {
    let u16_at = |at: usize| -> Option<u16> { Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?])) };
    let u32_at = |at: usize| -> Option<u32> { Some(u32::from_be_bytes([*data.get(at)?, *data.get(at + 1)?, *data.get(at + 2)?, *data.get(at + 3)?])) };
    let read = || -> Option<bool> {
        let offset = if data.starts_with(b"ttcf") {
            if index >= u32_at(8)? {
                return None;
            }
            u32_at(12 + 4 * index as usize)? as usize
        } else {
            0
        };
        let tables = u16_at(offset + 4)? as usize;
        let os2 = (0..tables).find_map(|i| {
            let record = offset + 12 + 16 * i;
            (data.get(record..record + 4)? == b"OS/2").then(|| u32_at(record + 8).map(|o| o as usize)).flatten()
        })?;
        if u16_at(os2)? < 1 {
            return None;
        }
        Some(u32_at(os2 + 78)? & (1 << 17) != 0)
    };
    read().unwrap_or(false)
}

/// The pixels to the em (`ppemY`) of the bitmap strikes of the font in `data` (the `index`th of a collection): the sizes of its `EBLC` table, at which GDI draws its glyphs
/// from bitmaps (ＭＳ ゴシック: 7 to 22; Calibri: 12 to 19, only for some glyphs); empty where it has none.
pub(crate) fn font_file_bitmap_ppems(data: &[u8], index: u32) -> Vec<u8> {
    let u16_at = |at: usize| -> Option<u16> { Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?])) };
    let u32_at = |at: usize| -> Option<u32> { Some(u32::from_be_bytes([*data.get(at)?, *data.get(at + 1)?, *data.get(at + 2)?, *data.get(at + 3)?])) };
    let find = || -> Option<Vec<u8>> {
        let offset = if data.starts_with(b"ttcf") {
            if index >= u32_at(8)? {
                return None;
            }
            u32_at(12 + 4 * index as usize)? as usize
        } else {
            0
        };
        let tables = u16_at(offset + 4)? as usize;
        let record = (0..tables).map(|i| offset + 12 + 16 * i).find(|&at| data.get(at..at + 4) == Some(&b"EBLC"[..]))?;
        let eblc = u32_at(record + 8)? as usize;
        // EBLC: version (4 bytes), numSizes (4), then the BitmapSize records of 48 bytes, `ppemY` at 45 of each.
        let sizes = u32_at(eblc + 4)? as usize;
        (0..sizes).map(|i| data.get(eblc + 8 + 48 * i + 45).copied()).collect()
    };
    find().unwrap_or_default()
}

/// What Word draws a run's underline and strike from in a font's file, in ems (GitHub issue #192, Word's XPS of ＭＳ 明朝, メイリオ, 游明朝, Arial and 250 more).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecorationMetrics {
    /// `post` underlinePosition (negative below the baseline) and underlineThickness.
    pub underline_position: f32,
    pub underline_thickness: f32,
    /// `OS/2` yStrikeoutPosition (the top of the stroke above the baseline) and yStrikeoutSize.
    pub strike_position: f32,
    pub strike_size: f32,
    /// `OS/2` usWinDescent.
    pub win_descent: f32,
    /// The font says it supports an East Asian code page (`OS/2` ulCodePageRange1 bits 17 to 20: 932, 936, 949, 950).
    pub east_asian: bool,
}

/// The values of [`DecorationMetrics`] in the font in `data` (the `index`th of a collection); `None` when the file cannot be read.
pub(crate) fn font_file_decoration_metrics(data: &[u8], index: u32) -> Option<DecorationMetrics> {
    let u16_at = |at: usize| -> Option<u16> { Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?])) };
    let i16_at = |at: usize| -> Option<i16> { u16_at(at).map(|v| v as i16) };
    let u32_at = |at: usize| -> Option<u32> { Some(u32::from_be_bytes([*data.get(at)?, *data.get(at + 1)?, *data.get(at + 2)?, *data.get(at + 3)?])) };
    let offset = if data.starts_with(b"ttcf") {
        if index >= u32_at(8)? {
            return None;
        }
        u32_at(12 + 4 * index as usize)? as usize
    } else {
        0
    };
    let tables = u16_at(offset + 4)? as usize;
    let find = |tag: &[u8; 4]| -> Option<usize> {
        (0..tables).find_map(|i| {
            let record = offset + 12 + 16 * i;
            (data.get(record..record + 4)? == tag).then(|| u32_at(record + 8).map(|o| o as usize)).flatten()
        })
    };
    let em = f32::from(u16_at(find(b"head")? + 18)?);
    if em <= 0.0 {
        return None;
    }
    let post = find(b"post")?;
    let os2 = find(b"OS/2")?;
    let east_asian = u16_at(os2)? >= 1 && u32_at(os2 + 78).is_some_and(|bits| bits & (0xF << 17) != 0);
    Some(DecorationMetrics {
        underline_position: f32::from(i16_at(post + 8)?) / em,
        underline_thickness: f32::from(i16_at(post + 10)?) / em,
        strike_position: f32::from(i16_at(os2 + 28)?) / em,
        strike_size: f32::from(i16_at(os2 + 26)?) / em,
        win_descent: f32::from(u16_at(os2 + 76)?) / em,
        east_asian,
    })
}

/// How far Word for Mac widens each character of a bold it synthesizes (a typeface with no bold face), in ems: round(2 % of unitsPerEm) of the font's
/// units, in proportion to the size, a full-width and a half-width character alike (Word 16.115.3's PDFs of `test/fixtures/k0192-mac-probe/M2-bold-widening.docx`
/// and `M3-bold-widening-monaco.docx`, `mac-result.md` section 12: ＭＳ ゴシック and ＭＳ 明朝, 256 units, 5 (10 pt 0.195, 20 pt 0.390); Hiragino Maru Gothic ProN W4,
/// 1000 units, 20 (0.200, 0.400); Monaco, 2048 units, 41, not 40 (20 pt 0.4004)). Word for Windows widens otherwise (not this rule).
pub fn word_mac_bold_widening_em(units_per_em: u32) -> f32 {
    if units_per_em == 0 {
        return 0.0;
    }
    (units_per_em as f32 * 0.02).round() / units_per_em as f32
}

/// 游ゴシック by any of its names (Windows' Japanese and English ones, macOS' "YuGothic").
pub(crate) fn is_yu_gothic(name: &str) -> bool {
    matches!(name.trim(), "游ゴシック" | "Yu Gothic" | "YuGothic") // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
}

/// [`DecorationMetrics`] of the East Asian typefaces Office ships that a PC may lack (a stand-in's file would give the stand-in's): ＭＳ ゴシック and ＭＳ 明朝 (their P and
/// UI forms, one file each), メイリオ, Meiryo UI, 游明朝 and 游ゴシック by any of their names, from the table of the typefaces Office ships (`office_face_decoration_metrics`;
/// GitHub issue #192 read the same values from the files in `C:\Windows\Fonts`, `tasks/doc/requests/2026-11-14-192-word-result.md`). `None` for the others.
pub fn office_decoration_metrics(name: &str, bold: bool) -> Option<DecorationMetrics> {
    let n = name.trim();
    let starts = |prefixes: &[&str]| prefixes.iter().any(|p| n.starts_with(p));
    let face = if starts(&["MS UI Gothic", "MS Gothic", "MS PGothic"]) || (n.starts_with("ＭＳ") && (n.contains("ゴシック"))) { // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        "ＭＳ ゴシック" // i18n-ok（フォント名）
    } else if starts(&["MS Mincho", "MS PMincho"]) || (n.starts_with("ＭＳ") && n.contains("明朝")) { // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        "ＭＳ 明朝" // i18n-ok（フォント名）
    } else if starts(&["Meiryo UI"]) {
        "Meiryo UI"
    } else if matches!(n, "メイリオ" | "Meiryo") { // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        "メイリオ" // i18n-ok（フォント名）
    } else if starts(&["游明朝", "Yu Mincho", "YuMincho"]) { // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        "游明朝" // i18n-ok（フォント名）
    } else if is_yu_gothic(n) {
        "游ゴシック" // i18n-ok（フォント名）
    } else {
        return None;
    };
    office_face_decoration_metrics(face, bold)
}

/// [`DecorationMetrics`] of any typeface of the table of the typefaces Office ships (`office_decoration_units`: post's underline, `OS/2`'s strike, with the face's
/// usWinDescent and code pages), its bold face's for `bold` where the table has one, else its regular face's (Word draws a bold the typeface has no face for, ＭＳ 明朝's,
/// with the regular's values). What Word for Mac draws the underline and strike of an Office typeface the Mac lacks from (Calibri's 134/2048 em, not its stand-in Carlito's
/// 194/2048: #400, `Resources::decoration_metrics`). `None` for a typeface the table does not have or whose values it does not have.
pub fn office_face_decoration_metrics(name: &str, bold: bool) -> Option<DecorationMetrics> {
    const EAST_ASIAN_CODE_PAGES: u32 = 0xF << 17;
    let styled = |bold: bool| Some((office_decoration_units(name, bold, false)?, office_font_face(name, bold, false)?));
    let ((em, [position, thickness, strike_size, strike_position]), face) = styled(bold).or_else(|| styled(false))?;
    let em = em as f32;
    Some(DecorationMetrics {
        underline_position: f32::from(position) / em,
        underline_thickness: f32::from(thickness) / em,
        strike_position: f32::from(strike_position) / em,
        strike_size: f32::from(strike_size) / em,
        win_descent: face.win_descent as f32 / em,
        east_asian: face.code_page_range_1 & EAST_ASIAN_CODE_PAGES != 0,
    })
}

/// The ascent and descent (ems) Office gives the typeface `name` (as a
/// document names it), from the fonts it ships (`OS/2`); `None` for other
/// typefaces.
///
/// ＭＳ ゴシック・ＭＳ 明朝 (and their P and UI forms): PowerPoint takes the
/// fonts' Windows values, 0.8594 / 0.1406 (measured on its PDF: ＭＳ ゴシック
/// single-spaced at 8 to 54 pt puts the baseline 1.2 × 0.8594 × size below
/// the line's top, rounded; at 40 pt 41 pt, where 0.87 would give 42). Word
/// puts it at 0.87 of a 1 em line (the docx owner's measurement on Word's
/// PDF), so the difference is the app's: docx keeps its own value for
/// these typefaces.
pub fn office_metrics(name: &str) -> Option<(f32, f32)> {
    let n = name.trim();
    let starts = |prefixes: &[&str]| prefixes.iter().any(|p| n.starts_with(p));
    Some(match n {
        _ if starts(&["ＭＳ", "MS Gothic", "MS PGothic", "MS UI Gothic", "MS Mincho", "MS PMincho"]) => (0.8594, 0.1406), // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        _ if starts(&["游ゴシック", "Yu Gothic UI"]) && n.contains("UI") => (1.0791, 0.251), // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        _ if starts(&["游ゴシック", "Yu Gothic", "YuGothic"]) => (0.9849, 0.3022), // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        _ if starts(&["游明朝", "Yu Mincho", "YuMincho"]) => (0.9951, 0.292), // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        // BIZ UDゴシック・BIZ UDPゴシック・BIZ UD明朝・BIZ UDP明朝 (Windows 11's files, 2048 units to the em: usWinAscent 1802, usWinDescent 246; Word's XPS, GitHub issue #179).
        // "BIZ UDMincho" is not a name any Windows PC lists (its family is "BIZ UDMincho Medium"): Word 16 for Windows finds no typeface and draws the Latin letters with Cambria and the Hangul with Batang,
        // as it does for HCR Batang (`test/fixtures/office-truth/2026-12-05-297-windows-word-hangul-fallback.tsv`: lh297w-fb-bizudmincho).
        "BIZ UDMincho" => (0.9502, 0.2222),
        _ if starts(&["BIZ UD"]) => (0.8799, 0.1201),
        // The Korean typefaces of Office whose file is Gulim's (gulim.ttc: Gulim, Dotum; batang.ttc: Batang, Gungsuh, and their fixed-width Che), 1024 units to the em: usWinAscent 879, usWinDescent 145.
        _ if starts(&["Gulim", "Dotum", "Batang", "Gungsuh", "굴림", "돋움", "바탕", "궁서"]) => (879.0 / 1024.0, 145.0 / 1024.0),
        // Malgun Gothic (malgun.ttf, malgunbd.ttf, malgunsl.ttf: the same three numbers, 2048 units to the em): usWinAscent 2229, usWinDescent 495, hhea 2229/-495/0, no line gap.
        // Word's line of 26 pt Hangul is 34.58 pt = 26 x (2229 + 495) / 2048 (Word 365's PDF, GitHub issue #297), the Windows height and nothing added.
        _ if starts(&["Malgun Gothic", "맑은 고딕"]) => (2229.0 / 2048.0, 495.0 / 2048.0),
        "メイリオ" | "Meiryo" => (1.0601, 0.4399), // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        _ if starts(&["Meiryo UI"]) => (1.0601, 0.21),
        _ if starts(&["Calibri", "Carlito", "Candara", "Corbel", "Constantia"]) => (0.9521, 0.2686),
        "Cambria" => (0.9502, 0.2222),
        // Hancom's HCR Batang and HCR Dotum are not on a PC with Office: Word 16 for Windows draws the Latin letters of HCR Batang with Cambria (the PDF's fonts; its lines are 1.172 em, Cambria's, 12.30 pt
        // at 10.5 pt, `lh297w-latin-hcrbatang`), and its Hangul with Batang. HCR Dotum is taken the same (its Latin letters were not measured).
        _ if starts(&["HCR Batang", "HCR Dotum", "HCR 바탕", "HCR 돋움"]) => (0.9502, 0.2222), // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        "Arial" => (0.9053, 0.2119),
        "Arial Unicode MS" => (1.0688, 0.2368),
        "Times New Roman" => (0.8911, 0.2163),
        "Century" | "Century Schoolbook" => (0.9858, 0.2158),
        "Century Gothic" => (0.9712, 0.2202),
        "Consolas" => (0.9199, 0.251),
        "Verdana" => (1.0054, 0.21),
        // usWinAscent and usWinDescent of the Windows 11 files (`test/fixtures/office-truth/2026-12-05-297-windows-font-metrics.tsv`, 2048 units to the em): Segoe UI and Segoe UI Symbol 2210 / 514
        // (a 10.5 pt line of Segoe UI is 13.95 pt in Word), Georgia 1878 / 449, Tahoma 2049 / 423, Courier New 1705 / 615.
        "Segoe UI" | "Segoe UI Symbol" => (2210.0 / 2048.0, 514.0 / 2048.0),
        "Georgia" => (1878.0 / 2048.0, 449.0 / 2048.0),
        "Tahoma" => (2049.0 / 2048.0, 423.0 / 2048.0),
        "Courier New" => (1705.0 / 2048.0, 615.0 / 2048.0),
        _ if starts(&["Aptos"]) => (0.939, 0.2817),
        _ if starts(&["Hiragino Sans", "Hiragino Kaku Gothic", "ヒラギノ角ゴ"]) => (1.0, 0.234), // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        _ => return None,
    })
}

/// Whether Office ships the typeface `name` (Word's PC has it, and Word for Mac in its own fonts): the table of the typefaces Office ships (`office_font_face`) or the
/// typefaces `office_metrics` knows, but Apple's (Hiragino, ヒラギノ), which `office_metrics` measures for the PowerPoint lines of a Mac's file and Office does not ship,
/// and Arial Unicode MS, which `office_metrics` keeps for a PC without it (an older Office's typeface): Microsoft 365 does not ship it, and Word for Mac 16.115 has none
/// in its own fonts (`Microsoft Word.app/Contents/Resources/DFonts`) and draws it with the Mac's `Arial Unicode.ttf`, in that file's line (its PDF of
/// `test/fixtures/issue400-w2/w2.docx`, 2026-12-20, #400 W2: 1.3 times the file's 2189 + 555 / 2048 em, not the 2189 + 485 of `office_metrics`).
pub fn office_ships(name: &str) -> bool {
    let n = name.trim();
    let begins = |prefix: &str| n.get(..prefix.len()).is_some_and(|head| head.eq_ignore_ascii_case(prefix));
    let apple = begins("hiragino") || begins("\u{30d2}\u{30e9}\u{30ae}\u{30ce}");
    let unshipped = n.eq_ignore_ascii_case("Arial Unicode MS");
    office_font_face(n, false, false).is_some() || (office_metrics(n).is_some() && !apple && !unshipped)
}

/// Whether `name` is an Office 365 cloud font (`Aptos`, `Aptos Display`, `Aptos Narrow`, `Aptos Serif`, `Aptos Mono`)
/// that Microsoft 365 Word always has via CloudFonts even though it is absent from `C:\Windows\Fonts`, so a legacy
/// `w:altName` (such as `Arial` or `Calibri`) must not replace its Aptos metrics or advance table (#400 Wave 3 W3-A).
pub fn office_cloud_font(name: &str) -> bool {
    let n = name.trim();
    n.get(..5).is_some_and(|head| head.eq_ignore_ascii_case("aptos"))
        && (n.len() == 5 || n.as_bytes()[5].is_ascii_whitespace())
}

/// GDI's external leading (`TEXTMETRIC.tmExternalLeading`) of a typeface in ems, where it has any: `max(0, hhea.lineGap - ((usWinAscent + usWinDescent) - (hhea.ascender - hhea.descender)))`
/// of its file. Word's line is the Windows ascent and descent plus it: 2355/2048 em for Arial (Windows Word's XPS of `blank-paras-after-wrapsquare.docx`: 12.07 pt for 10.5 pt),
/// 2355/2048 for Times New Roman (Word's 13.8 pt for 12 pt), the Windows ascent and descent alone for Calibri, Verdana, Tahoma, Cambria, Courier New and Georgia (their leading is 0:
/// 1.2207, 1.2153, 1.2070, 1.1724, 1.1328, 1.1362 em). The files' values (Office's own copies of the typefaces, Windows' equal; units per em 2048): (usWinAscent, usWinDescent,
/// hhea.ascender, hhea.descender, hhea.lineGap) of Arial 1854, 434, 1854, -434, 67; Times New Roman 1825, 443, 1825, -443, 87; Century 2019, 442, 2019, -443, 0; Century Gothic 1989,
/// 451, 2060, -451, 0. `None` for a typeface not listed (its leading is not known, not 0). A typeface installed here is not read: a stand-in under its name would give its own.
pub fn office_external_leading(name: &str) -> Option<f32> {
    let n = name.trim();
    let (win_a, win_d, hhea_a, hhea_d, gap) = match n {
        "Arial" => (1854.0, 434.0, 1854.0, -434.0, 67.0),
        "Times New Roman" => (1825.0, 443.0, 1825.0, -443.0, 87.0),
        "Century" | "Century Schoolbook" => (2019.0, 442.0, 2019.0, -443.0, 0.0),
        "Century Gothic" => (1989.0, 451.0, 2060.0, -451.0, 0.0),
        "Calibri" | "Verdana" | "Tahoma" | "Cambria" | "Courier New" | "Georgia" => return Some(0.0),
        _ => return None,
    };
    Some(WinRowMetrics { win_ascent: win_a, win_descent: win_d, hhea_ascent: hhea_a, hhea_descent: hhea_d, hhea_line_gap: gap, units_per_em: 2048.0, y_subscript_size: 0.0, y_superscript_size: 0.0, y_subscript_offset: 0.0, y_superscript_offset: 0.0, code_page_range_1: 0, vdmx: None, head_y_max: None, typo: None, x_avg_char_width: None }.external_leading())
}

/// The `OS/2` `sTypoAscender` (in ems) of the typefaces Office ships that Word's `rightVertical` ruby (the ruby's characters stacked at the base's right) places its box by:
/// ＭＳ 明朝 / ＭＳ ゴシック 220/256 (the same as their `usWinAscent`), BIZ UD and 游明朝 / 游ゴシック 1802/2048, メイリオ 1798/2048 (Windows 11's files, read by the Windows team,
/// `tasks/doc/requests/2026-11-14-many-patterns-3-result.md`). `None` for a typeface this table does not have (the caller takes its Windows ascent).
pub fn office_typo_ascender(name: &str) -> Option<f32> {
    let n = name.trim();
    let starts = |prefixes: &[&str]| prefixes.iter().any(|p| n.starts_with(p));
    Some(match n {
        _ if starts(&["ＭＳ", "MS Gothic", "MS PGothic", "MS UI Gothic", "MS Mincho", "MS PMincho"]) => 220.0 / 256.0, // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        _ if starts(&["游ゴシック", "Yu Gothic", "YuGothic", "游明朝", "Yu Mincho", "YuMincho", "BIZ UD"]) => 1802.0 / 2048.0, // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        "メイリオ" | "Meiryo" => 1798.0 / 2048.0, // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
        _ => return None,
    })
}

/// The characters the font files of the typefaces Office uses have (their cmap, Windows 11's files, tasks/doc/m85-font-coverage.tsv), by block: `font`,
/// `block` (first-last: the characters the row says something about) and the ranges the font has in it. For the typefaces a PC may lack (a stand-in draws
/// them there, whose cmap is not theirs). The data file `office_glyph_ranges.tsv` is made by `scripts/gen-word-fallback-typefaces.py`.
const OFFICE_GLYPH_RANGES_TSV: &str = include_str!("office_glyph_ranges.tsv");

/// The advance of ＭＳ 明朝 and ＭＳ ゴシック for each character (their font files' hmtx, the two agree): ranges of the characters of 0.5 em and of 1 em. Made by
/// `scripts/gen-ms-fixed-advance.py` (GitHub issue #167).
const MS_FIXED_ADVANCE_TSV: &str = include_str!("ms_fixed_advance.tsv");

/// The advance (in em, 0.5 or 1.0) that ＭＳ 明朝 and ＭＳ ゴシック give `c` in their font files, which Word sets it in whatever the OS draws it with (Word's PDF of
/// `ms-fixed-width.docx`: Greek, Cyrillic and Ǎ 1 em, the dashes, •, arrows, ∅ and € 0.5 em, to the character); `None` for a character the fonts lack.
pub fn ms_fixed_advance_em(c: char) -> Option<f32> {
    use std::sync::OnceLock;
    type Table = Vec<(u32, u32, f32)>;
    static TABLE: OnceLock<Table> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t: Table = Vec::new();
        for line in MS_FIXED_ADVANCE_TSV.lines().filter(|l| !l.starts_with('#')) {
            let Some((kind, ranges)) = line.split_once('\t') else { continue };
            let em = if kind == "half" { 0.5 } else { 1.0 };
            for r in ranges.split(',').filter(|r| !r.is_empty()) {
                let (a, b) = r.split_once('-').unwrap_or((r, r));
                if let (Ok(a), Ok(b)) = (u32::from_str_radix(a, 16), u32::from_str_radix(b, 16)) {
                    t.push((a, b, em));
                }
            }
        }
        t.sort_unstable_by_key(|r| r.0);
        t
    });
    let u = c as u32;
    let i = table.partition_point(|r| r.0 <= u);
    i.checked_sub(1).map(|i| table[i]).filter(|r| u <= r.1).map(|r| r.2)
}

/// The advance of ＭＳ Ｐ明朝 and ＭＳ Ｐゴシック for each character (their font files' hmtx, BMP, units per em 256): sections `@font <PMincho|PGothic> <upem>`, then the runs of code
/// points with the same advance, `first[-last][<TAB>advance]` (no advance is the em). Read from the files of Windows 11 with `struct` (Windows Word's XPS of 240 strings agree with it within 0.21 unit, no kern
/// or GPOS pair adjustment applies: `tasks/doc/requests/2026-11-16-54-acc-result.md`, #54). Data, not edited by hand.
const MS_P_ADVANCE_TSV: &str = include_str!("ms_p_advance.tsv");

/// The advance (in em) that ＭＳ Ｐ明朝 (`gothic` false) or ＭＳ Ｐゴシック gives `c` in its font file, for the PC that lacks the typeface; `None` for a character it lacks.
pub fn ms_p_advance_em(gothic: bool, c: char) -> Option<f32> {
    use std::sync::OnceLock;
    static TABLES: OnceLock<[(MsPTable, f32); 2]> = OnceLock::new();
    ms_p_lookup(TABLES.get_or_init(|| parse_ms_p(MS_P_ADVANCE_TSV)), gothic, c)
}

/// The vertical advance (em) of a character that stands upright in vertical text in ＭＳ Ｐ明朝 (`gothic` false) or ＭＳ Ｐゴシック: `vmtx`'s advanceHeight of its glyph (`vert` applied),
/// where it is not an em (`ms_p_vadvance.tsv`, made by `scripts/gen-ms-p-vadvance.py`); `None` for a character that takes an em or that the face lacks. Word 365 sets them so (#188, Windows,
/// 317 characters of both faces at 20 pt, within 0.012 em: ぁ..ん 0.74 to 0.98 em, ‘ ’ “ ” 「 」 （ ） 0.5, 、 。 0.664). Data, not edited by hand.
pub fn ms_p_vertical_advance_em(gothic: bool, c: char) -> Option<f32> {
    use std::sync::OnceLock;
    static TABLES: OnceLock<[(MsPTable, f32); 2]> = OnceLock::new();
    ms_p_lookup(TABLES.get_or_init(|| parse_ms_p(include_str!("ms_p_vadvance.tsv"))), gothic, c)
}

type MsPTable = Vec<(u32, u32, u16)>;

/// The runs of `ms_p_advance.tsv` (and of `ms_p_vadvance.tsv`: the same shape) of the two faces, PMincho first, with each one's units per em.
fn parse_ms_p(tsv: &str) -> [(MsPTable, f32); 2] {
    let mut out: [(MsPTable, f32); 2] = [(Vec::new(), 256.0), (Vec::new(), 256.0)];
    let mut at = None;
    for line in tsv.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let mut f = line.split('\t');
        let head = f.next().unwrap_or("");
        if head == "@font" {
            let name = f.next().unwrap_or("");
            at = Some(usize::from(name == "PGothic"));
            if let (Some(i), Some(u)) = (at, f.next().and_then(|u| u.parse::<f32>().ok())) {
                out[i].1 = u;
            }
            continue;
        }
        // A line with no advance is the em (the `@font` line's units per em), as most characters have.
        let Some(i) = at else { continue };
        let adv = match f.next() {
            None => out[i].1 as u16,
            Some(a) => match a.parse::<u16>() {
                Ok(a) => a,
                Err(_) => continue,
            },
        };
        let (a, b) = head.split_once('-').unwrap_or((head, head));
        if let (Ok(a), Ok(b)) = (u32::from_str_radix(a, 16), u32::from_str_radix(b, 16)) {
            out[i].0.push((a, b, adv));
        }
    }
    for t in &mut out {
        t.0.sort_unstable_by_key(|r| r.0);
    }
    out
}

fn ms_p_lookup(tables: &[(MsPTable, f32); 2], gothic: bool, c: char) -> Option<f32> {
    let (table, upem) = &tables[usize::from(gothic)];
    let u = c as u32;
    let i = table.partition_point(|r| r.0 <= u);
    i.checked_sub(1).map(|i| table[i]).filter(|r| u <= r.1).map(|r| f32::from(r.2) / upem)
}

/// The advance of Meiryo and Meiryo UI (and their bold faces) for each character (their font files' hmtx, BMP, units per em 2048): the same shape as `MS_P_ADVANCE_TSV`
/// (sections `@font <Meiryo|MeiryoUI|MeiryoBold|MeiryoUIBold> <upem>`). Read from the files of Windows 11 with `struct`; Windows Word's XPS of 40 strings in each of the two
/// faces agree with it (the quarter em between Japanese and Latin is added to it; `w:kern` 2 adds the Latin kern pairs only, and `characterSpacingControl` changes no
/// advance): `tasks/doc/requests/2026-11-16-54-corpus-result.md`, #54. Data, not edited by hand.
const MEIRYO_ADVANCE_TSV: &str = include_str!("meiryo_advance.tsv");

/// The advance of Century (`CENTURY.TTF`, the one face: bold and italic are synthesised and keep its advance) for each character, the font file's hmtx (BMP, units per em 2048): the
/// same shape as `MS_P_ADVANCE_TSV` (one section, `@font Century <upem>`). Read from the file of Windows 11 with `struct`. Windows Word's PDF of the 95 ASCII characters at 10, 10.5, 11
/// and 12 pt has every line within 0.1% of the sum of hmtx x size / 2048 ("TOE" at 10 pt 21.70 pt); its `kern` table does not act in Word's PDF; `w:hint="eastAsia"` keeps
/// the ASCII letters and digits in Century: `tasks/doc/requests/2026-11-18-century-advance-result.md`, #54. Data, not edited by hand.
const CENTURY_ADVANCE_TSV: &str = include_str!("century_advance.tsv");

/// The advance (in em) that Century gives `c` in its font file, for the PC that lacks the typeface; `None` for a character it lacks.
pub fn century_advance_em(c: char) -> Option<f32> {
    use std::sync::OnceLock;
    static TABLE: OnceLock<(Vec<(u32, u32, u16)>, f32)> = OnceLock::new();
    let (table, upem) = TABLE.get_or_init(|| {
        let (mut out, mut upem) = (Vec::new(), 2048.0f32);
        for line in CENTURY_ADVANCE_TSV.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let mut f = line.split('\t');
            let head = f.next().unwrap_or("");
            if head == "@font" {
                f.next();
                if let Some(u) = f.next().and_then(|u| u.parse::<f32>().ok()) {
                    upem = u;
                }
                continue;
            }
            let adv = match f.next() {
                None => upem as u16,
                Some(a) => match a.parse::<u16>() {
                    Ok(a) => a,
                    Err(_) => continue,
                },
            };
            let (a, b) = head.split_once('-').unwrap_or((head, head));
            if let (Ok(a), Ok(b)) = (u32::from_str_radix(a, 16), u32::from_str_radix(b, 16)) {
                out.push((a, b, adv));
            }
        }
        out.sort_unstable_by_key(|r| r.0);
        (out, upem)
    });
    let u = c as u32;
    let i = table.partition_point(|r| r.0 <= u);
    i.checked_sub(1).map(|i| table[i]).filter(|r| u <= r.1).map(|r| f32::from(r.2) / upem)
}

/// The advance of 游明朝 (Yu Mincho of Windows: `yumin.ttf` Regular, `yuminl.ttf` Light, `yumindb.ttf` Demibold) for each ASCII character U+0020..U+007E: the font files' hmtx, units per em
/// 2048. A copy of `tasks/doc/fonts/yumin-ascii-advances.tsv` (columns `file`, `unitsPerEm`, `code`, `char`, `advance`), read from the files of Windows with fontTools by the Windows side.
/// Data, not edited by hand. For the PC that has no Windows 游明朝 (a Mac has its own YuMincho, whose Latin letters are about 2.7 % narrower and whose space is wider): Windows Word's
/// PDF of GitHub issue #328 (`test/editing/en-yumincho-left.docx`: the first two lines end at 502.6 and 485.1 pt) is the sum of these advances x size / 2048.
const YUMIN_ADVANCE_TSV: &str = include_str!("yumin_advance.tsv");

/// The three faces of 游明朝 in `yumin_advance_em`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum YuminFace {
    Regular,
    Light,
    Demibold,
}

/// Which face of 游明朝 the typeface `name` is (Regular, or Demibold when `bold`; the Light one by its name); `None` for another typeface.
pub fn yumin_face(name: &str, bold: bool) -> Option<YuminFace> {
    match name.trim() {
        "游明朝" | "Yu Mincho" => Some(if bold { YuminFace::Demibold } else { YuminFace::Regular }), // i18n-ok（フォント名の判定。訳さない）
        "游明朝 Light" | "Yu Mincho Light" => Some(YuminFace::Light), // i18n-ok（フォント名の判定。訳さない）
        _ => None,
    }
}

/// Whether the font that is drawn for the typeface `name` (its family `drawn`) is not Windows' 游明朝: the system gave the typeface another font under another name (a Mac's YuMincho), so
/// the advances of Windows' font file are the ones to lay out with (`yumin_advance_em`). Where the font is installed under the typeface's own name (Windows' `yumin.ttf`), its file is
/// the source and this table is not used.
pub fn yumin_is_stood_in(name: &str, drawn: &str) -> bool {
    yumin_face(name, false).is_some() && !matches!(drawn.trim(), "游明朝" | "Yu Mincho" | "游明朝 Light" | "Yu Mincho Light") // i18n-ok（フォント名の判定。訳さない）
}

/// The advance (in em) that 游明朝's `face` gives the ASCII character `c` in Windows' font file; `None` for a character the table does not have.
pub fn yumin_advance_em(face: YuminFace, c: char) -> Option<f32> {
    use std::sync::OnceLock;
    type Table = Vec<(u32, u16)>;
    static TABLES: OnceLock<([Table; 3], f32)> = OnceLock::new();
    let (tables, upem) = TABLES.get_or_init(|| {
        let mut out: [Table; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut upem = 2048.0f32;
        for line in YUMIN_ADVANCE_TSV.lines().skip(1).filter(|l| !l.trim().is_empty()) {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 5 {
                continue;
            }
            let slot = match f[0] {
                "yumin.ttf" => 0,
                "yuminl.ttf" => 1,
                "yumindb.ttf" => 2,
                _ => continue,
            };
            if let (Some(code), Ok(adv), Ok(u)) = (f[2].strip_prefix("U+").and_then(|h| u32::from_str_radix(h, 16).ok()), f[f.len() - 1].trim().parse::<u16>(), f[1].parse::<f32>()) {
                upem = u;
                out[slot].push((code, adv));
            }
        }
        for t in &mut out {
            t.sort_unstable_by_key(|r| r.0);
        }
        (out, upem)
    });
    let slot = match face {
        YuminFace::Regular => 0,
        YuminFace::Light => 1,
        YuminFace::Demibold => 2,
    };
    let table = &tables[slot];
    let u = c as u32;
    table.binary_search_by_key(&u, |r| r.0).ok().map(|i| f32::from(table[i].1) / upem)
}

#[cfg(test)]
mod yumin_tests {
    use super::*;

    /// #328: the table is Windows' yumin.ttf (the values of the TSV the Windows side read: ' ' 532, 'a' 981 of 2048), 95 characters in each of the three faces.
    #[test]
    fn the_yumin_table_has_the_ascii_advances_of_the_three_faces() {
        for face in [YuminFace::Regular, YuminFace::Light, YuminFace::Demibold] {
            assert!((0x20u8..=0x7e).all(|b| yumin_advance_em(face, char::from(b)).is_some()), "{face:?}");
        }
        assert_eq!(yumin_advance_em(YuminFace::Regular, ' '), Some(532.0 / 2048.0));
        assert_eq!(yumin_advance_em(YuminFace::Regular, 'a'), Some(981.0 / 2048.0));
        assert_eq!(yumin_advance_em(YuminFace::Regular, 'あ'), None);
    }

    /// #328: the table is used where the system drew another font for 游明朝 (a Mac's YuMincho), not where Windows' own font is installed under the typeface's name.
    #[test]
    fn the_table_stands_in_only_where_the_font_is_not_windows() {
        assert!(yumin_is_stood_in("游明朝", "YuMincho"));
        assert!(yumin_is_stood_in("Yu Mincho", "Hiragino Mincho ProN"));
        assert!(!yumin_is_stood_in("游明朝", "游明朝"));
        assert!(!yumin_is_stood_in("游明朝", "Yu Mincho"));
        assert!(!yumin_is_stood_in("Yu Mincho", "Yu Mincho"));
        assert!(!yumin_is_stood_in("Times New Roman", "Times New Roman"));
        assert!(!yumin_is_stood_in("Times New Roman", "YuMincho"));
    }
}

/// Which of the four Meiryo faces `name` is (`ui`: Meiryo UI), with the bold one when `bold`; `None` when it is neither Meiryo nor Meiryo UI.
pub fn meiryo_face(name: &str) -> Option<bool> {
    match name.trim() {
        "メイリオ" | "Meiryo" => Some(false), // i18n-ok（フォント名の判定。訳さない）
        "Meiryo UI" | "メイリオ UI" => Some(true), // i18n-ok（フォント名の判定。訳さない）
        _ => None,
    }
}

/// The advance (in em) of `c` in a Korean typeface of Office (Malgun Gothic, Gulim, Dotum, Batang, Gungsuh, HCR Dotum, HCR Batang, by `name`, the typeface the document names, in English or Korean, with or
/// without a weight word), for `c` a Hangul syllable or jamo: 1 em in every one of them (Word's PDFs of the 12 probe files of #297: `종이상자` 80.16 pt at 20 pt, whichever typeface Word drew with; `malgun.ttf`'s
/// `hmtx` has 2048 of 2048 for the syllables, the jamo and the circled ones), `None` for anything else (Latin letters, digits and spaces are the typeface's own: the stand-in's advance is used). The one rule of the
/// layout of the three formats for the Hangul of these typefaces, whether the PC has the typeface or draws another one for it.
pub fn korean_office_advance_em(name: &str, c: char) -> Option<f32> {
    crate::fallback_widths::korean_office_table(name)?.advance(c)
}

/// The advance (in em) that Meiryo (`ui` false) or Meiryo UI gives `c` in its font file (the bold face when `bold`), for the PC that lacks the typeface; `None` for a character it lacks.
pub fn meiryo_advance_em(ui: bool, bold: bool, c: char) -> Option<f32> {
    use std::sync::OnceLock;
    type Table = Vec<(u32, u32, u16)>;
    static TABLES: OnceLock<[(Table, f32); 4]> = OnceLock::new();
    let tables = TABLES.get_or_init(|| {
        let mut out: [(Table, f32); 4] = [(Vec::new(), 2048.0), (Vec::new(), 2048.0), (Vec::new(), 2048.0), (Vec::new(), 2048.0)];
        let mut at = None;
        for line in MEIRYO_ADVANCE_TSV.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let mut f = line.split('\t');
            let head = f.next().unwrap_or("");
            if head == "@font" {
                at = match f.next().unwrap_or("") {
                    "Meiryo" => Some(0),
                    "MeiryoUI" => Some(1),
                    "MeiryoBold" => Some(2),
                    "MeiryoUIBold" => Some(3),
                    _ => None,
                };
                if let (Some(i), Some(u)) = (at, f.next().and_then(|u| u.parse::<f32>().ok())) {
                    out[i].1 = u;
                }
                continue;
            }
            let Some(i) = at else { continue };
            let adv = match f.next() {
                None => out[i].1 as u16,
                Some(a) => match a.parse::<u16>() {
                    Ok(a) => a,
                    Err(_) => continue,
                },
            };
            let (a, b) = head.split_once('-').unwrap_or((head, head));
            if let (Ok(a), Ok(b)) = (u32::from_str_radix(a, 16), u32::from_str_radix(b, 16)) {
                out[i].0.push((a, b, adv));
            }
        }
        for t in &mut out {
            t.0.sort_unstable_by_key(|r| r.0);
        }
        out
    });
    let (table, upem) = &tables[usize::from(ui) + 2 * usize::from(bold)];
    let u = c as u32;
    let i = table.partition_point(|r| r.0 <= u);
    i.checked_sub(1).map(|i| table[i]).filter(|r| u <= r.1).map(|r| f32::from(r.2) / upem)
}

/// The advance of Malgun Gothic and Malgun Gothic Bold for each character, the font files' hmtx (BMP, units per em 2048): the same shape as `MEIRYO_ADVANCE_TSV`
/// (sections `@font <Malgun Gothic|Malgun Gothic Bold> <upem>`). Made from Windows 11's `malgun.ttf` and `malgunbd.ttf` (Version 6.69) by
/// `scripts/gen-malgun-advance.py`: every Hangul syllable and jamo is 1 em, as Word sets the Hangul of Office's Korean typefaces (#297,
/// `tasks/doc/test-design/297.md` 2). For the PC that lacks the typeface. Data, not edited by hand.
const MALGUN_ADVANCE_TSV: &str = include_str!("malgun_advance.tsv");

/// The advance (in em) that Malgun Gothic (the bold face when `bold`) gives `c` in its font file, for the PC that lacks the typeface; `None` for a character it lacks.
pub fn malgun_gothic_advance_em(bold: bool, c: char) -> Option<f32> {
    use std::sync::OnceLock;
    type Table = Vec<(u32, u32, u16)>;
    static TABLES: OnceLock<[(Table, f32); 2]> = OnceLock::new();
    let tables = TABLES.get_or_init(|| {
        let mut out: [(Table, f32); 2] = [(Vec::new(), 2048.0), (Vec::new(), 2048.0)];
        let mut at = None;
        for line in MALGUN_ADVANCE_TSV.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let mut f = line.split('\t');
            let head = f.next().unwrap_or("");
            if head == "@font" {
                at = match f.next().unwrap_or("") {
                    "Malgun Gothic" => Some(0),
                    "Malgun Gothic Bold" => Some(1),
                    _ => None,
                };
                if let (Some(i), Some(u)) = (at, f.next().and_then(|u| u.parse::<f32>().ok())) {
                    out[i].1 = u;
                }
                continue;
            }
            let Some(i) = at else { continue };
            let adv = match f.next() {
                None => out[i].1 as u16,
                Some(a) => match a.parse::<u16>() {
                    Ok(a) => a,
                    Err(_) => continue,
                },
            };
            let (a, b) = head.split_once('-').unwrap_or((head, head));
            if let (Ok(a), Ok(b)) = (u32::from_str_radix(a, 16), u32::from_str_radix(b, 16)) {
                out[i].0.push((a, b, adv));
            }
        }
        for t in &mut out {
            t.0.sort_unstable_by_key(|r| r.0);
        }
        out
    });
    let (table, upem) = &tables[usize::from(bold)];
    let u = c as u32;
    let i = table.partition_point(|r| r.0 <= u);
    i.checked_sub(1).map(|i| table[i]).filter(|r| u <= r.1).map(|r| f32::from(r.2) / upem)
}

/// The font file's name for an Office typeface's name (the Japanese and the English one of ＭＳ 明朝, 游ゴシック and the others the tables have).
fn office_font_file_name(name: &str) -> &str {
    match name.trim() {
        "ＭＳ 明朝" | "MS Mincho" => "MS Mincho",
        "ＭＳ ゴシック" | "MS Gothic" => "MS Gothic",
        "游明朝" | "Yu Mincho" => "Yu Mincho",
        "游ゴシック" | "Yu Gothic" => "Yu Gothic",
        other => other,
    }
}

/// Whether the Office typeface `name` has a glyph for `c`, as its font file's table here says; `None` when the table has nothing for the typeface or for the
/// character's block.
pub fn office_has_glyph(name: &str, c: char) -> Option<bool> {
    let font = office_font_file_name(name);
    let u = c as u32;
    for line in OFFICE_GLYPH_RANGES_TSV.lines().filter(|l| !l.starts_with('#')) {
        let mut f = line.split('\t');
        let (Some(row_font), Some(block), ranges) = (f.next(), f.next(), f.next().unwrap_or("")) else { continue };
        if !row_font.eq_ignore_ascii_case(font) {
            continue;
        }
        let (first, last) = block.split_once('-')?;
        if !(u32::from_str_radix(first, 16).ok()?..=u32::from_str_radix(last, 16).ok()?).contains(&u) {
            continue;
        }
        return Some(ranges.split(',').filter(|r| !r.is_empty()).any(|r| {
            let (a, b) = r.split_once('-').unwrap_or((r, r));
            matches!((u32::from_str_radix(a, 16), u32::from_str_radix(b, 16)), (Ok(a), Ok(b)) if (a..=b).contains(&u))
        }));
    }
    None
}

/// How far below its baseline PowerPoint ends a line `height` high whose
/// single spacing would be `single` high (1.2 × its largest size), for a
/// font whose ascent and descent divide single spacing so that `natural`
/// of it is below the baseline (`single × descent / (ascent + descent)`).
/// The baseline is this far above the line's bottom.
///
/// A single-spaced line is divided as the font's ascent and descent
/// divide its height. A line with other spacing (a multiple or an exact
/// height) has a quarter of its height below the baseline, and more by as
/// much as the font's own part below the baseline exceeds a quarter of
/// single spacing (メイリオ); a line smaller than single spacing keeps no more
/// below the baseline than single spacing does. (Measured on PowerPoint's
/// PDF: Calibri, 游ゴシック, メイリオ, ＭＳ ゴシック, Arial and Aptos at 60 to 250 %
/// and exactly 6 to 50 pt, 20 pt text.)
pub(crate) fn powerpoint_below_baseline(height: f32, single: f32, natural: f32) -> f32 {
    if (height - single).abs() < single * 1e-4 {
        return natural;
    }
    let quarter = 0.25 * height + (natural - 0.25 * single).max(0.0);
    if height < single { quarter.min(natural) } else { quarter }
}

/// Where PowerPoint puts the baseline in a line `height` high, from its
/// top, for a font with ascent `ascent` and descent `descent` (any unit)
/// whose single spacing is `single` high (see
/// [`powerpoint_below_baseline`]).
pub fn powerpoint_baseline(height: f32, single: f32, ascent: f32, descent: f32) -> f32 {
    height - powerpoint_below_baseline(height, single, natural_below(single, ascent, descent))
}

/// How much of single spacing `single` is below the baseline for a font
/// with ascent `ascent` and descent `descent`.
pub(crate) fn natural_below(single: f32, ascent: f32, descent: f32) -> f32 {
    if ascent + descent > 0.0 { single * descent / (ascent + descent) } else { single * 0.2 }
}

/// The advance widths of U+3040..=U+30FF (Hiragana and Katakana) in `Meiryo UI`
/// (`meiryo.ttc` font index 2, `unitsPerEm = 2048`, `hmtx` table), in units of
/// `1/256 em` (`advanceWidth / 8`, exact in `meiryo.ttc`).
///
/// While `Meiryo` (`meiryo.ttc` index 0) and `Hiragino Sans` have full-width or
/// near-full-width (`palt` ~0.91 em) kana, `Meiryo UI` has condensed proportional
/// kana (`hmtx` averaging ~0.785 em) while keeping full-width (`1.0 em`) kanji.
pub(crate) const MEIRYO_UI_KANA_WIDTHS: [u16; 192] = [
    256, 163, 209, 169, 209, 121, 164, 161, 201, 169, 209, 209, 209, 193, 205, 129,
    161, 209, 209, 177, 197, 177, 197, 185, 185, 217, 217, 217, 217, 191, 204, 201,
    201, 195, 201, 161, 201, 209, 201, 209, 161, 161, 219, 201, 217, 227, 209, 219,
    219, 219, 209, 213, 213, 209, 209, 209, 209, 209, 209, 219, 219, 219, 193, 227,
    209, 209, 195, 177, 217, 169, 219, 153, 193, 177, 161, 195, 227, 195, 177, 217,
    219, 219, 193, 209, 196, 172, 173, 256, 256, 256, 256, 128, 128, 188, 188, 256,
    256, 150, 193, 145, 185, 150, 190, 153, 193, 169, 196, 183, 205, 209, 213, 177,
    197, 201, 209, 177, 197, 209, 213, 209, 213, 196, 209, 209, 213, 193, 205, 177,
    185, 201, 201, 148, 188, 205, 196, 209, 181, 181, 205, 191, 185, 209, 169, 207,
    217, 217, 167, 181, 189, 173, 193, 193, 209, 209, 209, 209, 209, 209, 193, 153,
    209, 177, 193, 169, 209, 169, 209, 129, 161, 177, 150, 209, 193, 185, 149, 193,
    209, 209, 181, 191, 201, 148, 169, 193, 226, 247, 181, 128, 209, 191, 191, 256,
];

/// The ink of the glyphs of U+3040..=U+30FF in `Meiryo UI` (`meiryo.ttc` font index 2, `unitsPerEm = 2048`): the left and right edge of
/// each glyph's outline (`glyf`'s `xMin` and `xMax`) from the left edge of its cell, in units of `1/2048` em; `(0, 0)` where the
/// typeface has no glyph. Where the cell is narrowed to `MEIRYO_UI_KANA_WIDTHS`, a stand-in's glyph (cut for the full-width cell) is
/// drawn as wide as this ink and centred on it, so that it does not run into its neighbours as it would at the width it was cut for.
pub(crate) const MEIRYO_UI_KANA_INK: [(u16, u16); 192] = [
    (0, 0), (41, 1243), (56, 1610), (104, 1298), (142, 1617), (43, 906), (80, 1219), (50, 1229),
    (62, 1546), (84, 1299), (72, 1612), (54, 1619), (54, 1726), (104, 1461), (104, 1750), (102, 937),
    (102, 1278), (139, 1611), (139, 1859), (98, 1348), (98, 1729), (98, 1327), (98, 1670), (136, 1405),
    (136, 1405), (66, 1705), (66, 1789), (55, 1682), (55, 1869), (56, 1443), (56, 1739), (73, 1545),
    (73, 1659), (110, 1428), (110, 1659), (59, 1193), (73, 1468), (73, 1729), (101, 1498), (101, 1530),
    (80, 1185), (80, 1369), (75, 1675), (130, 1502), (64, 1705), (27, 1812), (87, 1585), (138, 1709),
    (138, 1889), (138, 1837), (58, 1655), (58, 1719), (58, 1722), (25, 1633), (25, 1719), (25, 1687),
    (35, 1657), (35, 1657), (35, 1657), (138, 1689), (138, 1789), (138, 1796), (146, 1433), (91, 1779),
    (84, 1632), (68, 1610), (74, 1446), (108, 1345), (45, 1661), (116, 1305), (110, 1687), (106, 1173),
    (88, 1449), (80, 1317), (120, 1186), (66, 1447), (37, 1752), (63, 1450), (32, 1330), (27, 1652),
    (97, 1646), (52, 1696), (47, 1455), (81, 1611), (80, 1632), (54, 1400), (117, 1359), (0, 0),
    (0, 0), (234, 741), (228, 672), (234, 741), (228, 672), (289, 1190), (289, 1411), (248, 1835),
    (614, 1440), (45, 1132), (122, 1509), (61, 1047), (71, 1372), (113, 1086), (144, 1383), (67, 1157),
    (54, 1490), (62, 1287), (52, 1506), (72, 1326), (72, 1599), (66, 1605), (66, 1623), (60, 1319),
    (60, 1535), (19, 1585), (19, 1653), (68, 1257), (68, 1654), (57, 1613), (57, 1855), (117, 1618),
    (117, 1618), (17, 1527), (17, 1724), (54, 1594), (54, 1663), (115, 1456), (115, 1583), (53, 1348),
    (53, 1526), (74, 1545), (74, 1657), (10, 1120), (99, 1416), (99, 1544), (48, 1520), (48, 1676),
    (379, 1424), (379, 1424), (74, 1570), (63, 1465), (88, 1427), (5, 1647), (85, 1255), (15, 1638),
    (15, 1722), (15, 1706), (157, 1276), (157, 1378), (157, 1443), (92, 1293), (92, 1576), (92, 1629),
    (10, 1660), (10, 1660), (10, 1660), (20, 1651), (20, 1651), (20, 1651), (93, 1501), (52, 1194),
    (54, 1607), (85, 1303), (70, 1474), (43, 1276), (78, 1617), (57, 1295), (37, 1637), (61, 906),
    (116, 1129), (145, 1309), (134, 1071), (32, 1642), (199, 1485), (159, 1321), (110, 1081), (171, 1407),
    (68, 1608), (57, 1613), (194, 1311), (119, 1476), (144, 1583), (37, 1055), (24, 1312), (171, 1606),
    (68, 1843), (57, 1984), (194, 1568), (328, 696), (168, 1504), (289, 1188), (289, 1327), (451, 1610),
];

/// The ink of `c`'s glyph in `Meiryo UI` as the left and right edge from the left of its cell, in ems (`MEIRYO_UI_KANA_INK`).
pub(crate) fn meiryo_ui_kana_ink(c: char) -> Option<(f32, f32)> {
    let u = c as usize;
    if !(0x3040..=0x30ff).contains(&u) {
        return None;
    }
    let (left, right) = MEIRYO_UI_KANA_INK[u - 0x3040];
    (right > left).then(|| (f32::from(left) / 2048.0, f32::from(right) / 2048.0))
}

/// Fallback kana advance widths (U+3040..=U+30FF, in `1/256 em`) for an
/// uninstalled typeface whose kana metrics differ from the substitute font's.
pub(crate) fn fallback_kana_widths(name: &str) -> Option<&'static [u16; 192]> {
    if name.trim().starts_with("Meiryo UI") {
        Some(&MEIRYO_UI_KANA_WIDTHS)
    } else {
        None
    }
}

/// Whether `name` is an uninstalled proportional Japanese typeface (`ＭＳ Ｐ`, `MS P`, `HGP`, `Meiryo UI`).
pub(crate) fn is_proportional_japanese_typeface(name: &str) -> bool {
    let n = name.trim();
    n.starts_with("ＭＳ Ｐ") || n.starts_with("MS P") || n.starts_with("HGP") || n.starts_with("Meiryo UI") // i18n-ok（フォント名の判定）
}

/// Fallback advance width (in `1/256 em`, from `msgothic.ttc` `MS PGothic` / `meiryo.ttc` `Meiryo UI` `hmtx`)
/// for a full-width alphanumeric or sign (`U+FF01..=U+FF5E`, `U+30FB`) in a proportional Japanese typeface
/// when substituted by `Hiragino Sans` (`pwid` in `Hiragino Sans` narrows `U+FF10..=U+FF3A` to ~0.71–0.85 em
/// instead of `MS PGothic` / `Meiryo UI`'s proportional widths, where full-width digits and Latin letters
/// match their half-width counterparts).
pub(crate) fn fallback_fullwidth_alnum_width(c: char) -> Option<u16> {
    const DIGITS: [u16; 10] = [128, 128, 128, 128, 128, 128, 128, 128, 128, 128];
    const UPPER: [u16; 26] = [
        140, 141, 145, 145, 133, 124, 147, 145, 65, 120, 139, 124, 167,
        145, 153, 138, 153, 142, 138, 135, 145, 140, 181, 138, 138, 133,
    ];
    const LOWER: [u16; 26] = [
        128, 134, 126, 134, 130, 81, 126, 131, 60, 60, 124, 60, 194,
        131, 134, 134, 134, 90, 120, 87, 131, 120, 170, 120, 120, 118,
    ];
    match c as u32 {
        0x3000 | 0x25b6 | 0x25b7 | 0x25c0 | 0x25c1 => Some(256),
        0xff08 | 0xff09 | 0xff1a | 0xff1b | 0x30fb => Some(76),
        0xff10..=0xff19 => Some(DIGITS[(c as usize) - 0xff10]),
        0xff21..=0xff3a => Some(UPPER[(c as usize) - 0xff21]),
        0xff41..=0xff5a => Some(LOWER[(c as usize) - 0xff41]),
        _ => None,
    }
}

/// What a line of an East Asian typeface has more than the typeface's Windows height `S = usWinAscent + usWinDescent` (font units): the 0.3 of its 1.3 is split in two halves of
/// `0.15 S`, each rounded to the nearest whole font unit, one above the ascent and one below the descent (`H = S + 2 round(0.15 S)`). Word's lines (Windows Word, 2026-11-16, 27
/// typefaces of 12 different (unitsPerEm, ascent, descent) sets) and Excel's lines of the text of a shape on a sheet (Windows Excel 365's PDFs, 2026-11-28, GitHub issue #189: ＭＳ 明朝
/// 10.5 and 14 pt, ＭＳ Ｐゴシック, 游ゴシック, 游明朝 and メイリオ 11 pt, the pitch the floor of `H` x ppem pixels of 600 dpi) are as high. For the ＭＳ typefaces (256, 220 + 36) it
/// is 256 + 76 = 332, 332/256 em.
pub fn cjk_extra_units(s: f32) -> f32 {
    2.0 * (0.15 * s).round()
}

/// The standard row of a font on the printer from GDI's `TEXTMETRIC` values (see `WinRowMetrics::printed_standard_row_px`); `japanese` is whether the font has the Japanese code page.
pub fn standard_row_px(ascent: i32, descent: i32, external_leading: i32, ppem: i32, japanese: bool) -> i32 {
    ibis_formats::font_digit::standard_row_px_from_metrics(ascent, descent, external_leading, ppem, japanese, true)
}

#[cfg(test)]
mod standard_row_tests {
    use super::standard_row_px;

    /// Excel 365's EMFs and PDFs (ppem, tmAscent, tmDescent, tmExternalLeading, the pitch in pixels of 600 dpi): the Latin typefaces, and the Japanese ones whose pitch is
    /// the first term (游ゴシック, メイリオ, Noto Sans JP) or `ppem + 10` (ＭＳ 明朝, BIZ UDGothic).
    #[test]
    fn standard_row_follows_the_two_rules() {
        let latin = [("Arial", 50, 46, 11, 2, 67), ("Arial", 88, 79, 20, 3, 110), ("Arial", 133, 119, 30, 4, 161), ("Calibri", 50, 48, 13, 0, 69), ("Calibri", 88, 84, 24, 0, 116), ("Calibri", 133, 127, 36, 0, 171)];
        for (name, ppem, a, d, el, want) in latin {
            assert_eq!(standard_row_px(a, d, el, ppem, false), want, "{name} {ppem}");
        }
        let japanese = [
            ("游ゴシック", 50, 49, 15, 16, 87), ("游ゴシック", 88, 87, 27, 28, 149), ("游ゴシック", 133, 131, 40, 42, 219), ("游ゴシック", 100, 98, 30, 31, 164), ("游ゴシック", 200, 197, 60, 63, 324),
            ("メイリオ", 50, 53, 22, 0, 86), ("メイリオ", 88, 93, 39, 0, 145), ("メイリオ", 133, 141, 59, 0, 216),
            ("Noto Sans JP", 50, 58, 14, 0, 88), ("Noto Sans JP", 92, 107, 26, 0, 156),
            ("ＭＳ 明朝", 50, 43, 7, 0, 60), ("ＭＳ 明朝", 88, 76, 12, 0, 98), ("ＭＳ 明朝", 133, 114, 19, 0, 143),
            ("BIZ UDGothic", 50, 44, 6, 0, 60), ("BIZ UDGothic", 167, 147, 20, 0, 177),
        ];
        for (name, ppem, a, d, el, want) in japanese {
            assert_eq!(standard_row_px(a, d, el, ppem, true), want, "{name} {ppem}");
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn century_advances_are_the_font_file() {
        // Word's PDF, 10 pt: TOE 21.70 pt (hmtx 4438 units), SFR 20.14 pt (4135 units).
        let toe: f32 = "TOE".chars().map(|c| century_advance_em(c).unwrap() * 2048.0).sum();
        assert_eq!(toe, 4438.0);
        let sfr: f32 = "SFR".chars().map(|c| century_advance_em(c).unwrap() * 2048.0).sum();
        assert_eq!(sfr, 4135.0);
        assert_eq!(century_advance_em(' ').map(|e| e * 2048.0), Some(569.0));
        assert_eq!(century_advance_em('あ'), None);
    }

    #[test]
    fn ms_p_advances_are_the_font_files() {
        // Windows Word's XPS of ＭＳ Ｐ明朝 (089's line `□有り（` + 27 full-width spaces + `）`): 256, 256, 164, 128, 27 x 170, 128 of 256 = 5522 units.
        let units: f32 = ['□', '有', 'り', '（'].iter().map(|c| ms_p_advance_em(false, *c).unwrap() * 256.0).sum::<f32>() + 27.0 * ms_p_advance_em(false, '\u{3000}').unwrap() * 256.0 + ms_p_advance_em(false, '）').unwrap() * 256.0;
        assert!((units - 5522.0).abs() < 0.01, "{units}");
        assert_eq!(ms_p_advance_em(false, ' ').map(|e| e * 256.0), Some(78.0));
        assert_eq!(ms_p_advance_em(false, 'り').map(|e| e * 256.0), Some(164.0));
    }

    use super::*;

    /// 20 pt text: (line height, font's part below the baseline) → the
    /// baseline from the line's top PowerPoint drew (rounded to points).
    #[test]
    fn baselines_as_powerpoint_draws_them() {
        let single = 24.0;
        let natural = |a: f32, d: f32| single * d / (a + d);
        let calibri = natural(0.9521, 0.2686);
        let meiryo = natural(1.0601, 0.4399);
        let ms_gothic = natural(0.8594, 0.1406);
        let base = |h: f32, n: f32| (h - powerpoint_below_baseline(h, single, n)).round();
        // Single spacing: the font's division.
        assert_eq!(base(24.0, calibri), 19.0);
        assert_eq!(base(24.0, meiryo), 17.0);
        assert_eq!(base(24.0, ms_gothic), 21.0);
        // Multiples.
        assert_eq!(base(36.0, calibri), 27.0);
        assert_eq!(base(60.0, calibri), 45.0);
        assert_eq!(base(60.0, meiryo), 44.0);
        assert_eq!(base(25.2, ms_gothic), 19.0);
        assert_eq!(base(22.8, ms_gothic), 19.0);
        assert_eq!(base(16.8, calibri), 13.0);
        assert_eq!(base(22.8, meiryo), 16.0);
        // Exact heights.
        assert_eq!(base(10.0, calibri), 8.0);
        assert_eq!(base(40.0, calibri), 30.0);
        assert_eq!(base(20.0, meiryo), 14.0);
    }

    #[test]
    fn reads_windows_metrics_from_a_font_file() {
        let data = include_bytes!("../fonts/carlito/Carlito-Regular.ttf");
        let (a, d) = font_file_metrics(data, 0).unwrap();
        assert!((a - 0.9521).abs() < 1e-3 && (d - 0.2686).abs() < 1e-3, "{a} {d}");
    }

    #[test]
    fn japanese_without_script_offsets_is_cp932_with_offset_zero_or_ascent() {
        let m = |cp: u32, offset: f64| WinRowMetrics { win_ascent: 220.0, win_descent: 36.0, hhea_ascent: 220.0, hhea_descent: -36.0, hhea_line_gap: 0.0, units_per_em: 256.0, y_subscript_size: 128.0, y_superscript_size: 128.0, y_subscript_offset: 92.0, y_superscript_offset: offset, code_page_range_1: cp, vdmx: None, head_y_max: None, typo: None, x_avg_char_width: None };
        assert!(m(1 << 17, 220.0).japanese_without_script_offsets()); // ＭＳ 明朝: the ascent
        assert!(m(1 << 17, 0.0).japanese_without_script_offsets()); // BIZ UD, 游ゴシック: 0
        assert!(!m(1 << 17, 116.0).japanese_without_script_offsets()); // メイリオ, 游明朝: a real offset
        assert!(!m(1, 220.0).japanese_without_script_offsets()); // not code page 932
    }

    /// #400 F: a weight or slant the table has no face of takes the regular face (Lucida Sans Unicode has only its regular file: (2246 + 901) / 2048 x 11 pt = 16.90 pt, Word for
    /// Mac's 16.9 pt line of its bold 11 pt), a face the table has stays its own (Tahoma's bold), and a typeface the table does not have is none.
    #[test]
    fn a_face_without_a_file_takes_the_regular_one() {
        let key = |m: WinRowMetrics| (m.units_per_em, m.win_ascent, m.win_descent);
        let regular = office_font_face("Lucida Sans Unicode", false, false).map(key);
        assert_eq!(regular, Some((2048.0, 2246.0, 901.0)));
        assert!(office_font_face("Lucida Sans Unicode", true, false).is_none());
        for (bold, italic) in [(true, false), (false, true), (true, true)] {
            assert_eq!(office_font_face_or_regular("Lucida Sans Unicode", bold, italic).map(key), regular, "{bold} {italic}");
        }
        let line = office_font_face_or_regular("Lucida Sans Unicode", true, false).map(|m| (m.win_ascent + m.win_descent) / m.units_per_em * 11.0).unwrap();
        assert!((line - 16.9).abs() < 0.01, "{line}");
        assert_eq!(office_font_face_or_regular("Tahoma", true, false).map(key), office_font_face("Tahoma", true, false).map(key));
        assert!(office_font_face_or_regular("No Such Typeface", true, true).is_none());
    }

    /// The table of the typefaces Office ships (`data/office-font-metrics.bin`): Segoe UI's face has the metrics and the VDMX rows GDI's ascent and descent at 600 dpi come from
    /// (`tasks/doc/requests/2026-11-18-192-gdi-metrics-latin.tsv`: ppem 100 is 107 and 26, ppem 257 is 277 and 65), a regular and a bold face are two, a typeface not in it is none.
    #[test]
    fn the_table_of_office_typefaces_gives_gdi_ascents() {
        let segoe = office_font_face("Segoe UI", false, false).expect("Segoe UI");
        assert_eq!((segoe.units_per_em, segoe.win_ascent, segoe.win_descent), (2048.0, 2210.0, 514.0));
        assert_eq!(segoe.gdi_ascent_descent(100), (107, 26));
        assert_eq!(segoe.gdi_ascent_descent(257), (277, 65));
        assert!(office_font_face("segoe ui", true, false).is_some() && office_font_face("Segoe UI", true, false).unwrap().win_ascent > 0.0);
        let ms = office_font_face("ＭＳ 明朝", false, false).expect("ＭＳ 明朝");
        assert_eq!((ms.units_per_em, ms.win_ascent, ms.win_descent), (256.0, 220.0, 36.0));
        assert!(ms.japanese_without_script_offsets());
        assert!(office_font_face("No Such Typeface", false, false).is_none());
        // Version 2's digits (GitHub issue #364): 游ゴシック's widest digit advance is 1139 of 2048 and GDI's 8 px at 15 ppem (11 pt at 96 dpi); Calibri's 1038 of 2048 is 7.6 px
        // there, which GDI's hinting makes 7, the table's row.
        assert_eq!(office_digit("游ゴシック", 15), Some((Some(8), 2048.0, 1139.0))); // i18n-ok（書体の名前）
        assert_eq!(office_digit("Calibri", 15), Some((Some(7), 2048.0, 1038.0)));
        assert_eq!(office_digit("Calibri", 300), Some((None, 2048.0, 1038.0)), "no row over ppem 254");
        assert!(office_digit("No Such Typeface", 15).is_none());
        // What GDI files a face's family by: Calibri PANOSE 2, 15, proportion 2 (Swiss), Times New Roman 2, 2 (Roman), Consolas proportion 9 (Modern).
        let class = |name: &str| office_record_at(OFFICE_FONT_METRICS, name, false, false).and_then(|(_, at)| OFFICE_FONT_METRICS.get(at + 40..at + 43).map(<[u8]>::to_vec));
        assert_eq!(class("Calibri"), Some(vec![2, 15, 2]));
        assert_eq!(class("Times New Roman"), Some(vec![2, 2, 3]));
        assert_eq!(class("Consolas").map(|c| c[2]), Some(9));
        assert!(office_font_face_in(b"IBFM\x06\0\0\0", "Segoe UI", false, false).is_none(), "another version of the table is not read");
    }

    /// #400 (Mac lane): the 32 faces added on 2026-12-20 (`data/office-font-metrics.md`, read by `gen-office-font-metrics.py` from a Windows PC's fonts) have their files'
    /// unitsPerEm, usWinAscent, usWinDescent and hhea ascender, descender and lineGap; a Chinese name gives the same face as its English one.
    #[test]
    fn the_faces_added_for_the_mac_lane_have_their_files_values() {
        // (name, bold, italic, unitsPerEm, usWinAscent, usWinDescent, hhea ascender, hhea descender, hhea lineGap)
        let faces: [(&str, bool, bool, f64, f64, f64, f64, f64, f64); 32] = [
            ("Baskerville Old Face", false, false, 2048.0, 1805.0, 531.0, 1536.0, -512.0, 0.0),
            ("Book Antiqua", false, false, 2048.0, 1967.0, 578.0, 1891.0, -578.0, 0.0),
            ("Book Antiqua", true, false, 2048.0, 1891.0, 543.0, 1891.0, -578.0, 0.0),
            ("Book Antiqua", false, true, 2048.0, 1889.0, 573.0, 1891.0, -578.0, 0.0),
            ("Book Antiqua", true, true, 2048.0, 1888.0, 575.0, 1891.0, -578.0, 0.0),
            ("Bookman Old Style", false, false, 2048.0, 1831.0, 473.0, 1929.0, -475.0, 0.0),
            ("Bookman Old Style", true, false, 2048.0, 1927.0, 473.0, 1929.0, -475.0, 0.0),
            ("Bookman Old Style", false, true, 2048.0, 1791.0, 475.0, 1929.0, -475.0, 0.0),
            ("Bookman Old Style", true, true, 2048.0, 1929.0, 473.0, 1929.0, -475.0, 0.0),
            ("Lucida Bright", false, false, 2048.0, 1900.0, 432.0, 1980.0, -432.0, 0.0),
            ("Lucida Bright", false, true, 2048.0, 1900.0, 432.0, 1980.0, -432.0, 0.0),
            ("Lucida Console", false, false, 2048.0, 1616.0, 432.0, 1616.0, -432.0, 0.0),
            ("Lucida Sans Unicode", false, false, 2048.0, 2246.0, 901.0, 2246.0, -901.0, 0.0),
            ("Microsoft JhengHei", false, false, 2048.0, 2203.0, 521.0, 2203.0, -521.0, 0.0),
            ("Microsoft JhengHei", true, false, 2048.0, 2203.0, 521.0, 2203.0, -521.0, 0.0),
            ("Microsoft PhagsPa", false, false, 2048.0, 2138.0, 482.0, 2138.0, -482.0, 0.0),
            ("Microsoft PhagsPa", true, false, 2048.0, 2138.0, 482.0, 1900.0, -500.0, 200.0),
            ("Microsoft YaHei", false, false, 2048.0, 2167.0, 536.0, 2167.0, -536.0, 0.0),
            ("Microsoft YaHei", true, false, 2048.0, 2167.0, 536.0, 2167.0, -536.0, 0.0),
            ("NSimSun", false, false, 256.0, 220.0, 36.0, 220.0, -36.0, 36.0),
            ("Palatino Linotype", false, false, 2048.0, 2150.0, 613.0, 1499.0, -582.0, 682.0),
            ("Palatino Linotype", true, false, 2048.0, 2150.0, 613.0, 1499.0, -582.0, 682.0),
            ("Palatino Linotype", false, true, 2048.0, 2150.0, 613.0, 1499.0, -582.0, 682.0),
            ("Palatino Linotype", true, true, 2048.0, 2150.0, 613.0, 1499.0, -582.0, 682.0),
            ("Segoe UI Symbol", false, false, 2048.0, 2210.0, 514.0, 2210.0, -514.0, 0.0),
            ("SimSun", false, false, 256.0, 220.0, 36.0, 220.0, -36.0, 36.0),
            ("宋体", false, false, 256.0, 220.0, 36.0, 220.0, -36.0, 36.0), // i18n-ok（書体の名前）
            ("新宋体", false, false, 256.0, 220.0, 36.0, 220.0, -36.0, 36.0), // i18n-ok（書体の名前）
            ("微軟正黑體", false, false, 2048.0, 2203.0, 521.0, 2203.0, -521.0, 0.0), // i18n-ok（書体の名前）
            ("微軟正黑體", true, false, 2048.0, 2203.0, 521.0, 2203.0, -521.0, 0.0), // i18n-ok（書体の名前）
            ("微软雅黑", false, false, 2048.0, 2167.0, 536.0, 2167.0, -536.0, 0.0), // i18n-ok（書体の名前）
            ("微软雅黑", true, false, 2048.0, 2167.0, 536.0, 2167.0, -536.0, 0.0), // i18n-ok（書体の名前）
        ];
        for (name, bold, italic, em, wa, wd, ha, hd, lg) in faces {
            let m = office_font_face(name, bold, italic).unwrap_or_else(|| panic!("{name} {bold} {italic}"));
            assert_eq!(
                (m.units_per_em, m.win_ascent, m.win_descent, m.hhea_ascent, m.hhea_descent, m.hhea_line_gap),
                (em, wa, wd, ha, hd, lg),
                "{name} bold {bold} italic {italic}"
            );
        }
        // The regular faces by their English names have GDI's widest digit; SimSun's is a half em (128 of 256).
        assert_eq!(office_digit("SimSun", 300), Some((None, 256.0, 128.0)));
        assert!(office_digit("Lucida Sans Unicode", 15).is_some_and(|(row, _, _)| row.is_some()));
    }

    /// GitHub issue #364 T29: the table's GDI digit rows are what this PC's GDI measures, at every ppem 8 to 254 (Windows only; typefaces this PC has).
    #[cfg(windows)]
    #[test]
    fn office_digit_rows_are_gdis() {
        let mut wrong = Vec::new();
        for name in ["Calibri", "Arial", "游ゴシック", "ＭＳ Ｐゴシック", "Segoe UI", "Times New Roman", "Tahoma", "Verdana"] { // i18n-ok（書体の名前）
            for ppem in 8..=254u32 {
                let gdi = ibis_formats::font_digit::max_digit_px(name, f64::from(ppem) * 0.75, 96.0);
                let table = office_digit(name, ppem).and_then(|(row, _, _)| row);
                if gdi.is_some() && gdi != table {
                    wrong.push(format!("{name} {ppem}: GDI {gdi:?}, the table {table:?}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("
"));
    }

    /// GitHub issue #365 T27 / #364: without GDI (macOS, Linux, Web) `max_digit_px` reads the table's GDI digit widths (`office_digit`) rather than a hardcoded fallback.
    /// 游ゴシック 12 pt at 600 dpi (100 ppem) is 56 px (the hardcoded 1132/2048 gave 55, shrinking printed sheets by 1.8 % and breaking T22 on macOS/Linux).
    #[test]
    fn max_digit_px_uses_the_office_table_without_gdi() {
        super::install_missing_face_metrics();
        assert_eq!(ibis_formats::font_digit::max_digit_px("游ゴシック", 12.0, 96.0), Some(9)); // i18n-ok（書体の名前）
        assert_eq!(ibis_formats::font_digit::max_digit_px("游ゴシック", 12.0, 600.0), Some(56)); // i18n-ok（書体の名前）
        assert_eq!(ibis_formats::font_digit::max_digit_px("Calibri", 11.0, 96.0), Some(7));
        assert_eq!(ibis_formats::font_digit::max_digit_px("Calibri", 11.0, 600.0), Some(47));
        #[cfg(not(windows))]
        assert_eq!(ibis_formats::font_digit::max_digit_px("No Such Typeface", 12.0, 600.0), None);
    }

    /// #400: a table of version 3 (records of 52 bytes, no underline or strike) is still read, with the same values as today's; it has no underline or strike and no average width.
    #[test]
    fn office_table_of_version_3_is_read() {
        let data = OFFICE_FONT_METRICS;
        let u32_at = |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
        let (count, index, strings, rows, digits) = (u32_at(8), u32_at(12), u32_at(16), u32_at(24), u32_at(32));
        // Version 3: the same header (40 bytes), each record's last 12 bytes left out, the areas after the index moved up by those bytes.
        let shift = count * (office_record(5) - 52);
        let mut v3 = data[..40].to_vec();
        v3[4..8].copy_from_slice(&3u32.to_le_bytes());
        for (at, area) in [(16, strings), (24, rows), (32, digits)] {
            v3[at..at + 4].copy_from_slice(&((area - shift) as u32).to_le_bytes());
        }
        for i in 0..count {
            v3.extend_from_slice(&data[index + office_record(5) * i..index + office_record(5) * i + 52]);
        }
        v3.extend_from_slice(&data[strings..]);
        for (name, bold, italic) in [("Calibri", false, false), ("Calibri", true, false), ("Aptos", false, false), ("ＭＳ 明朝", false, false), ("SimSun", false, false)] { // i18n-ok（書体の名前）
            let (old, new) = (office_font_face_in(&v3, name, bold, italic).expect(name), office_font_face(name, bold, italic).expect(name));
            let values = |m: &WinRowMetrics| (m.win_ascent, m.win_descent, m.hhea_ascent, m.hhea_descent, m.hhea_line_gap, m.units_per_em, m.code_page_range_1, m.vdmx.clone(), m.typo);
            assert_eq!(values(&old), values(&new), "{name}");
            assert_eq!(office_digit_in(&v3, name, 15), office_digit(name, 15), "{name}");
            assert!(office_decoration_units_in(&v3, name, bold, italic).is_none(), "version 3 has no underline: {name}");
            assert!(office_decoration_units(name, bold, italic).is_some(), "today's has: {name}");
            assert_eq!((old.x_avg_char_width, new.x_avg_char_width.is_some()), (None, true), "{name}");
        }
    }

    /// #400: version 4's underline and strike are those of the faces' files in Windows (post underlinePosition, underlineThickness; OS/2 yStrikeoutSize, yStrikeoutPosition):
    /// Calibri's -232 and 134 (Carlito, its stand-in on a Mac, has -103 and 194), its bold's strike 186; and the values `office_decoration_metrics` has in Rust for
    /// ＭＳ 明朝, ＭＳ ゴシック, メイリオ, 游明朝 and 游ゴシック (read from the same files for #192) are the table's. The LibreOffice faces kept from an older table have none.
    #[test]
    fn office_table_has_the_underline_and_strike_of_the_files() {
        assert_eq!(office_decoration_units("Calibri", false, false), Some((2048.0, [-232, 134, 134, 512])));
        assert_eq!(office_decoration_units("Calibri", true, false), Some((2048.0, [-232, 134, 186, 512])));
        assert_eq!(office_decoration_units("Calibri", false, true), Some((2048.0, [-232, 134, 134, 512])));
        assert_eq!(office_decoration_units("Cambria", false, false), Some((2048.0, [-125, 116, 102, 510])));
        assert_eq!(office_decoration_units("SimSun", false, false), Some((256.0, [-22, 12, 12, 65])));
        // (unitsPerEm, underlinePosition, underlineThickness, yStrikeoutSize, yStrikeoutPosition) that #192 read from msmincho.ttc, msgothic.ttc, meiryo.ttc, meiryob.ttc,
        // yumin.ttf, YuGothR.ttc and YuGothB.ttc of Windows (`tasks/doc/requests/2026-11-14-192-word-result.md`), Rust constants until #400 read them from the table.
        for (name, bold, file) in [
            ("ＭＳ 明朝", false, (256.0, -24, 12, 13, 66)), // i18n-ok（書体の名前）
            ("ＭＳ ゴシック", false, (256.0, -17, 19, 13, 66)), // i18n-ok（書体の名前）
            ("メイリオ", false, (2048.0, -205, 102, 108, 760)), // i18n-ok（書体の名前）
            ("メイリオ", true, (2048.0, -205, 102, 184, 722)), // i18n-ok（書体の名前）
            ("Meiryo UI", false, (2048.0, -205, 102, 108, 760)),
            ("Meiryo UI", true, (2048.0, -205, 102, 184, 722)),
            ("游明朝", false, (2048.0, -205, 104, 94, 858)), // i18n-ok（書体の名前）
            ("游ゴシック", false, (2048.0, -205, 104, 94, 858)), // i18n-ok（書体の名前）
            ("游ゴシック", true, (2048.0, -205, 104, 94, 858)), // i18n-ok（書体の名前）
        ] {
            let (em, [position, thickness, size, strike]) = office_decoration_units(name, bold, false).unwrap_or_else(|| panic!("{name} {bold}"));
            assert_eq!((em, position, thickness, size, strike), file, "{name} {bold}");
        }
        // The East Asian names `office_decoration_metrics` knows go to their face of the table; a bold the table has no face for is the regular's; any face of the table
        // is in `office_face_decoration_metrics`.
        let units = |m: DecorationMetrics, em: f32| ((m.underline_position * em).round(), (m.underline_thickness * em).round(), (m.strike_size * em).round(), (m.strike_position * em).round(), (m.win_descent * em).round(), m.east_asian);
        assert_eq!(office_decoration_metrics("MS PMincho", true).map(|m| units(m, 256.0)), Some((-24.0, 12.0, 13.0, 66.0, 36.0, true)));
        assert_eq!(office_decoration_metrics("YuGothic", true).map(|m| units(m, 2048.0)), Some((-205.0, 104.0, 94.0, 858.0, 612.0, true)));
        assert_eq!(office_decoration_metrics("Calibri", false), None);
        assert_eq!(office_face_decoration_metrics("Calibri", false).map(|m| units(m, 2048.0)), Some((-232.0, 134.0, 134.0, 512.0, 550.0, false)));
        assert_eq!(office_face_decoration_metrics("Calibri", true).map(|m| units(m, 2048.0)), Some((-232.0, 134.0, 186.0, 512.0, 550.0, false)));
        assert_eq!(office_face_decoration_metrics("Liberation Mono", false), None);
        assert!(office_decoration_units("Liberation Mono", false, false).is_none(), "kept from an older table without them");
        assert!(office_decoration_units("No Such Typeface", false, false).is_none());
    }

    /// GitHub issue #164: version 5's xAvgCharWidth is that of the faces' files (half of it is Word's space between a Latin letter and a Japanese character); the LibreOffice
    /// faces kept from an older table have none.
    #[test]
    fn office_table_has_the_average_width_of_the_files() {
        let half = |name: &str, bold: bool| office_font_face(name, bold, false).and_then(|m| m.half_avg_char_width_em());
        // Word's space in ems (`scripts/corpus/issue164_lines/gen_gap.py`): within the 0.0015 em of the design's table 3.3.
        for (name, word) in [("Times New Roman", 0.200), ("Georgia", 0.221), ("Arial", 0.222), ("Century", 0.233), ("Verdana", 0.255), ("Calibri", 0.261), ("Segoe UI", 0.270), ("Courier New", 0.300), ("Cambria", 0.309)] {
            let ours = half(name, false).unwrap_or_else(|| panic!("{name}"));
            assert!((ours - word).abs() < 0.002, "{name}: Word {word}, the table {ours}");
        }
        assert_eq!(half("Liberation Mono", false), None);
        // A table of version 4 (records of 60 bytes) is still read; it has no average width.
        let data = OFFICE_FONT_METRICS;
        let u32_at = |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
        let (count, index, strings) = (u32_at(8), u32_at(12), u32_at(16));
        let mut v4 = data[..index].to_vec();
        v4[4..8].copy_from_slice(&4u32.to_le_bytes());
        for at in [16, 24, 32] {
            v4[at..at + 4].copy_from_slice(&((u32_at(at) - 4 * count) as u32).to_le_bytes());
        }
        for i in 0..count {
            v4.extend_from_slice(&data[index + 64 * i..index + 64 * i + 60]);
        }
        v4.extend_from_slice(&data[strings..]);
        let old = office_font_face_in(&v4, "Calibri", false, false).expect("Calibri");
        assert_eq!((old.x_avg_char_width, old.win_ascent), (None, office_font_face("Calibri", false, false).unwrap().win_ascent));
        assert_eq!(office_decoration_units_in(&v4, "Calibri", false, false), office_decoration_units("Calibri", false, false));
    }

    /// GitHub issue #364 T27: a table of version 1 (records of 36 bytes, no digits' advance) is still read, with the same values; version 2's advance is not made up for it.
    #[test]
    fn office_table_of_version_1_is_read() {
        let data = OFFICE_FONT_METRICS;
        let u32_at = |at: usize| u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
        assert_eq!(u32_at(4), 5);
        let (count, index, strings, strings_len, rows, rows_len) = (u32_at(8), u32_at(12), u32_at(16), u32_at(20), u32_at(24), u32_at(28));
        // Version 1: the same table with a header of 32 bytes, each record's last 28 bytes left out, the areas after the index moved up and no digit rows.
        let shift = (index - 32) + count * (office_record(5) - 36);
        let mut v1 = data[..32].to_vec();
        v1[4..8].copy_from_slice(&1u32.to_le_bytes());
        v1[12..16].copy_from_slice(&32u32.to_le_bytes());
        v1[16..20].copy_from_slice(&((strings - shift) as u32).to_le_bytes());
        v1[24..28].copy_from_slice(&((rows - shift) as u32).to_le_bytes());
        for i in 0..count {
            v1.extend_from_slice(&data[index + office_record(5) * i..index + office_record(5) * i + 36]);
        }
        v1.extend_from_slice(&data[strings..strings + strings_len]);
        v1.resize(rows - shift, 0);
        v1.extend_from_slice(&data[rows..rows + rows_len]);
        for (name, bold, italic) in [("游ゴシック", false, false), ("Calibri", true, false), ("Arial", false, true), ("ＭＳ Ｐゴシック", false, false)] { // i18n-ok（書体の名前）
            let (old, new) = (office_font_face_in(&v1, name, bold, italic).expect(name), office_font_face(name, bold, italic).expect(name));
            let values = |m: &WinRowMetrics| (m.win_ascent, m.win_descent, m.hhea_ascent, m.hhea_descent, m.hhea_line_gap, m.units_per_em, m.y_subscript_size, m.y_superscript_offset, m.code_page_range_1, m.vdmx.clone());
            assert_eq!(values(&old), values(&new), "{name}");
        }
        assert_eq!(office_record_at(&v1, "Calibri", false, false).map(|(version, _)| version), Some(1));
        assert!(office_digit_in(&v1, "Calibri", 15).is_none(), "version 1 has no digits");
    }

    /// Word's line is of the typographic metrics where the face asks for them (USE_TYPO_METRICS) and of the Windows ones where it does not: the pitches and the first baselines of Word's PDFs
    /// (`2026-12-17-word-line-metrics.tsv`, the pages without a line grid), by the table of the typefaces Office ships. Excel's rows are of the Windows ones for both.
    #[test]
    fn word_line_is_of_the_metrics_the_face_asks_for() {
        let tsv = include_str!("../../../test/fixtures/office-truth/2026-12-17-word-line-metrics.tsv");
        let (mut tried, mut with_bit, mut wrong) = (0, 0, Vec::new());
        for row in tsv.lines().skip(1).map(|l| l.split('\t').collect::<Vec<_>>()).filter(|r| r[0] == "0") {
            let Some(m) = office_font_face(row[1], row[2] == "1", false) else { continue };
            // The East Asian typefaces have a line of their own (docx `lead_em`, `ms_room_em`).
            if m.code_page_range_1 & (0b1_1111 << 17) != 0 {
                continue;
            }
            let number = |i: usize| row[i].parse::<f64>().unwrap();
            let (size, lines, pitch, first) = (number(3), number(4) / 240.0, number(7), number(8));
            assert_eq!(m.typo.is_some(), row[6] == "1", "{}", row[1]);
            let (a, d, gap) = m.word_line();
            let ours = f64::from(a + d + gap) * size * lines;
            let baseline = 72.0 + f64::from(a + gap) * size;
            tried += 1;
            with_bit += usize::from(m.typo.is_some());
            if (ours - pitch).abs() > 0.03 || (baseline - first).abs() > 0.2 {
                wrong.push(format!("{row:?}: {ours:.2}, {baseline:.2}"));
            }
        }
        assert!(tried >= 160 && with_bit >= 64, "{tried} pages, {with_bit} of them of a face with the bit");
        assert!(wrong.is_empty(), "{} of {tried}:\n{}", wrong.len(), wrong.join("\n"));
        // GDI's values, which Excel's rows follow, are not touched: Aptos 11 pt is 15.24 pt a row there.
        let aptos = office_font_face("Aptos", false, false).unwrap();
        assert_eq!((aptos.win_ascent, aptos.win_descent, aptos.external_leading(), aptos.typo), (2068.0, 563.0, 0.0, Some((1923.0, -577.0, 0.0))));
    }

    #[test]
    fn win_row_metrics_read_os2_hhea_and_vdmx() {
        // Carlito has Calibri's metrics (usWinAscent 1950, usWinDescent 550 of 2048, hhea 1950, -550, 0) and no VDMX table.
        let data = include_bytes!("../fonts/carlito/Carlito-Regular.ttf");
        let m = font_file_win_row_metrics(data, 0).unwrap();
        assert_eq!((m.win_ascent, m.win_descent, m.units_per_em), (1950.0, 550.0, 2048.0));
        assert_eq!((m.hhea_ascent, m.hhea_descent, m.hhea_line_gap), (1950.0, -550.0, 0.0));
        assert!(m.vdmx.is_none());
        assert!(m.x_avg_char_width.is_some_and(|w| w > 0.0), "Carlito OS/2 xAvgCharWidth: {:?}", m.x_avg_char_width);
        let carlito_half = m.half_avg_char_width_em().unwrap();
        assert!((carlito_half - (m.x_avg_char_width.unwrap() / (2.0 * 2048.0)) as f32).abs() < 1e-6);
        // A made-up font of four tables: head, OS/2, hhea and a VDMX with one ratio record (charset given, 1:1) and a group of
        // two rows (ppem 11: yMax 9, yMin -3; ppem 12: yMax 10, yMin -3).
        let tables: [(&[u8; 4], Vec<u8>); 4] = [
            (b"head", { let mut t = vec![0u8; 54]; t[18..20].copy_from_slice(&1000u16.to_be_bytes()); t }),
            (b"OS/2", { let mut t = vec![0u8; 78]; t[2..4].copy_from_slice(&520i16.to_be_bytes()); t[74..76].copy_from_slice(&900u16.to_be_bytes()); t[76..78].copy_from_slice(&200u16.to_be_bytes()); t }),
            (b"hhea", { let mut t = vec![0u8; 36]; t[4..6].copy_from_slice(&800i16.to_be_bytes()); t[6..8].copy_from_slice(&(-150i16).to_be_bytes()); t[8..10].copy_from_slice(&90i16.to_be_bytes()); t }),
            (b"VDMX", {
                // version, numRecs, numRatios, one ratio (set, x 1, y 1..1), its group's offset (12), then the group.
                let mut t = vec![0u8, 1, 0, 1, 0, 1, 1, 1, 1, 1, 0, 12];
                t.extend_from_slice(&[0, 2, 11, 12]);
                for (ppem, hi, lo) in [(11u16, 9i16, -3i16), (12, 10, -3)] {
                    t.extend_from_slice(&ppem.to_be_bytes());
                    t.extend_from_slice(&hi.to_be_bytes());
                    t.extend_from_slice(&lo.to_be_bytes());
                }
                t
            }),
        ];
        let build = |charset: u8| {
            let mut out = vec![0u8; 12 + 16 * 4];
            out[4..6].copy_from_slice(&4u16.to_be_bytes());
            for (i, (tag, body)) in tables.iter().enumerate() {
                let at = out.len();
                let mut body = body.clone();
                if *tag == b"VDMX" {
                    body[6] = charset;
                }
                out.extend_from_slice(&body);
                let rec = 12 + 16 * i;
                out[rec..rec + 4].copy_from_slice(*tag);
                out[rec + 8..rec + 12].copy_from_slice(&(at as u32).to_be_bytes());
            }
            out
        };
        let m = font_file_win_row_metrics(&build(1), 0).unwrap();
        assert_eq!((m.win_ascent, m.win_descent, m.units_per_em), (900.0, 200.0, 1000.0));
        assert_eq!((m.hhea_ascent, m.hhea_descent, m.hhea_line_gap), (800.0, -150.0, 90.0));
        assert_eq!(m.vdmx, Some(vec![(11, 9, -3), (12, 10, -3)]));
        assert_eq!(m.x_avg_char_width, Some(520.0));
        assert!((m.half_avg_char_width_em().unwrap() - 0.26).abs() < 1e-6);
        let mut edge = font_file_win_row_metrics(&build(1), 0).unwrap();
        edge.x_avg_char_width = Some(0.0);
        assert!(edge.half_avg_char_width_em().is_none());
        edge.x_avg_char_width = Some(520.0);
        edge.units_per_em = 0.0;
        assert!(edge.half_avg_char_width_em().is_none());
        assert!(font_file_win_row_metrics(&build(0), 0).unwrap().vdmx.is_none(), "a VDMX group of another charset does not count");
        // The typographic values are read where the face asks for them only (fsSelection bit 7), in any version of the table (here 0).
        assert!(m.typo.is_none());
        assert_eq!(m.word_line(), (0.9, 0.2, 0.0));
        let mut asking = build(1);
        let os2 = u32::from_be_bytes(asking[12 + 16 + 8..12 + 16 + 12].try_into().unwrap()) as usize;
        for (at, value) in [(62, 0x80i16), (68, 750), (70, -250), (72, 100)] {
            asking[os2 + at..os2 + at + 2].copy_from_slice(&value.to_be_bytes());
        }
        let m = font_file_win_row_metrics(&asking, 0).unwrap();
        assert_eq!(m.typo, Some((750.0, -250.0, 100.0)));
        assert_eq!(m.word_line(), (0.75, 0.25, 0.1));
        assert_eq!((m.win_ascent, m.win_descent, m.external_leading()), (900.0, 200.0, 0.0), "GDI's values stay");
    }

    /// GDI's `tmAscent`/`tmDescent` at 600 dpi (#192): the VDMX row below ppem 255 (Segoe UI at ppem 100: 107 and 26 where 2210 and 514 of 2048 scale to 108 and 25), the scaled and
    /// rounded Windows ascent and descent without a row and from ppem 255 (Segoe UI at 257: 277 and 65, the table's), the external leading rounded at the pixel.
    #[test]
    fn gdi_ascent_and_descent_follow_the_vdmx_rows_under_ppem_255() {
        let mut m = WinRowMetrics { win_ascent: 2210.0, win_descent: 514.0, hhea_ascent: 2210.0, hhea_descent: -514.0, hhea_line_gap: 67.0, units_per_em: 2048.0, y_subscript_size: 0.0, y_superscript_size: 0.0, y_subscript_offset: 0.0, y_superscript_offset: 0.0, code_page_range_1: 0, vdmx: Some(vec![(100, 107, -26), (254, 274, -64), (255, 273, -65)]), head_y_max: None, typo: None, x_avg_char_width: None };
        assert_eq!(m.gdi_ascent_descent(100), (107, 26));
        assert_eq!(m.gdi_ascent_descent(254), (274, 64));
        assert_eq!(m.gdi_ascent_descent(255), (275, 64), "from 255 the outline is scaled, the VDMX row is not read");
        assert_eq!(m.gdi_ascent_descent(257), (277, 65));
        assert_eq!(m.gdi_ascent_descent(101), (109, 25), "no row for the ppem: scaled");
        m.vdmx = None;
        assert_eq!(m.gdi_ascent_descent(100), (108, 25));
        assert_eq!((m.gdi_external_leading(100), m.gdi_external_leading(600)), (3, 20));
    }
}

#[cfg(test)]
mod glyph_range_tests {
    use super::office_has_glyph;

    #[test]
    fn the_font_files_tables() {
        // Courier New has ■ (25A0) and not ① (2460); Segoe UI Symbol has ☆ and not Ⅰ; Cambria Math has ① – ⑳; ＭＳ 明朝 is MS Mincho's.
        assert_eq!(office_has_glyph("Courier New", '■'), Some(true));
        assert_eq!(office_has_glyph("Courier New", '①'), Some(false));
        assert_eq!(office_has_glyph("Segoe UI Symbol", '☆'), Some(true));
        assert_eq!(office_has_glyph("Segoe UI Symbol", 'Ⅰ'), Some(false));
        assert_eq!(office_has_glyph("Cambria Math", '①'), Some(true));
        assert_eq!(office_has_glyph("ＭＳ 明朝", '※'), office_has_glyph("MS Mincho", '※'));
        // Not in a block of the tables, or a typeface without one: unknown.
        assert_eq!(office_has_glyph("Courier New", 'é'), None);
        assert_eq!(office_has_glyph("No Such Typeface", '■'), None);
    }
}

#[cfg(test)]
mod row_pitch_tests {
    use super::{japanese_row_values, office_font_face};

    /// GitHub issue #305 T22 (macOS): Excel's rows of a typeface the PC lacks are the table's, not a stand-in's file (Century, not Times New Roman), and a Japanese face named with its
    /// letter (`N-R`, `N-B`) is the table's face of its family; where the PC has the typeface itself, its file. Windows and Linux keep the file first and the name as it is.
    #[test]
    fn the_rows_of_a_typeface_the_mac_lacks_are_the_tables() {
        use super::WinRowMetrics;
        let key = |m: WinRowMetrics| (m.win_ascent, m.win_descent, m.units_per_em);
        // A file of another design: values no typeface of the table has.
        let stand_in = || WinRowMetrics { win_ascent: 1.0, win_descent: 1.0, units_per_em: 2.0, ..japanese_row_values("Meiryo").unwrap() };
        let century = super::excel_row_metrics_by::<WinRowMetrics>("Century", || false, || Some(stand_in())).map(key);
        let itself = super::excel_row_metrics_by::<WinRowMetrics>("Century", || true, || Some(stand_in())).map(key);
        assert_eq!(itself, Some(key(stand_in())), "the typeface itself: its file");
        let regular = office_font_face("UD デジタル 教科書体 N", false, false).map(key); // i18n-ok（書体の名前）
        let bold = office_font_face("UD デジタル 教科書体 N", true, false).map(key); // i18n-ok（書体の名前）
        assert!(regular.is_some() && bold.is_some());
        let row = |name: &str| super::excel_row_metrics_by::<WinRowMetrics>(name, || false, || None).map(key);
        if cfg!(target_os = "macos") {
            assert_eq!(century, office_font_face("Century", false, false).map(key));
            assert_eq!(row("UD デジタル 教科書体 N-R"), regular); // i18n-ok（書体の名前）
            assert_eq!(super::office_row_face("UD デジタル 教科書体 N-B", false).map(key), bold); // i18n-ok（書体の名前）
        } else {
            assert_eq!(century, Some(key(stand_in())));
            assert_eq!(row("UD デジタル 教科書体 N-R"), None); // i18n-ok（書体の名前）
        }
    }

    /// The table answers a Japanese typeface's English name as its Japanese one (`office_table_name`): `Yu Gothic` had no row without GDI (GitHub issue #104 T43 on the Mac).
    #[test]
    fn the_table_knows_the_japanese_typefaces_by_their_english_names() {
        for (english, japanese) in [("Yu Gothic", "游ゴシック"), ("Yu Mincho", "游明朝"), ("Meiryo", "メイリオ"), ("MS Gothic", "ＭＳ ゴシック"), ("MS Mincho", "ＭＳ 明朝"), ("MS PGothic", "ＭＳ Ｐゴシック"), ("MS PMincho", "ＭＳ Ｐ明朝"), ("BIZ UDGothic", "BIZ UDゴシック"), ("BIZ UDPGothic", "BIZ UDPゴシック")] {
            let (a, b) = (office_font_face(english, false, false), office_font_face(japanese, false, false));
            assert!(b.is_some(), "{japanese} is in the table");
            assert_eq!(a.map(|m| (m.win_ascent, m.win_descent, m.vdmx)), b.map(|m| (m.win_ascent, m.win_descent, m.vdmx)), "{english}");
        }
        // The rule the rows take where GDI is not there finds it by either name.
        let row = |name: &str| super::excel_row_metrics_by::<super::WinRowMetrics>(name, || false, || None).map(|m| (m.win_ascent, m.win_descent));
        assert!(row("Yu Gothic").is_some());
        assert_eq!(row("Yu Gothic"), row("游ゴシック"));
    }

    /// GitHub issue #407 T14: GDI lays ＭＳ ゴシック and ＭＳ 明朝 out in half-width cells (`ibis_formats::font_digit::fixed_pitch_half_px`), told by their class (PANOSE bProportion 9 and the code
    /// page 932) under either name; the proportional ＭＳ Ｐゴシック and a Latin typeface are not.
    #[test]
    fn the_fixed_pitch_japanese_typefaces_are_told_by_their_class() {
        let fixed = |name: &str| super::face_class(name).map(|(_, _, proportion, code_pages)| proportion == 9 && code_pages & (1 << 17) != 0);
        for name in ["MS Gothic", "ＭＳ ゴシック", "MS Mincho", "ＭＳ 明朝"] {
            assert_eq!(fixed(name), Some(true), "{name}");
        }
        for name in ["ＭＳ Ｐゴシック", "Calibri", "游ゴシック"] {
            assert_eq!(fixed(name), Some(false), "{name}");
        }
    }

    /// GitHub issue #364: Excel 365's PDF row pitch of 17 Normal fonts at 7 sizes (`2026-12-03-364-excel-row-pitch.tsv`) is the printer's standard row of the typeface's Windows values
    /// (the table of the typefaces Office ships) in pixels of 600 dpi: 游ゴシック 11 pt 154 pixels, 18.48 pt, where the 0.9067 of ＭＳ Ｐゴシック 11 pt gave 16.92 (the screen's row 25 pixels). A typeface the table does not
    /// have is left out (and counted: Aptos is not a file of the PC).
    #[test]
    fn the_printed_row_of_a_typeface_of_the_table_is_what_excel_prints() {
        let tsv = include_str!("../../../test/fixtures/office-truth/2026-12-03-364-excel-row-pitch.tsv");
        let (mut checked, mut left_out, mut wrong) = (0, 0, Vec::new());
        for line in tsv.lines().skip(1) {
            let c: Vec<&str> = line.split('\t').collect();
            let (name, size, want): (&str, f64, f64) = (c[0], c[1].parse().unwrap(), c[2].parse().unwrap());
            let Some(m) = office_font_face(name, false, false).or_else(|| japanese_row_values(name)) else {
                left_out += 1;
                continue;
            };
            let got = f64::from(m.printed_standard_row_px((size * 600.0 / 72.0).round() as u32)) * 0.12;
            checked += 1;
            if (got - want).abs() > 0.125 {
                wrong.push(format!("{name} {size}: {got:.2} for Excel's {want:.2}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
        assert!(checked >= 7 * 10, "only {checked} of the fonts are in the table ({left_out} left out)");
    }

    /// GitHub issue #364: the factor `windows_print_geometry` takes from the typeface's values where there is no GDI is not one number: 游ゴシック 11 pt 154 printer pixels over
    /// 25 screen ones (0.9856), ＭＳ Ｐゴシック 11 pt the 0.9067 it was measured at; and where the PC has GDI the two agree (every typeface of the fixture at its sizes).
    #[test]
    fn the_print_row_factor_is_the_typefaces_own() {
        let factor = |name: &str, pt: f64| office_font_face(name, false, false).or_else(|| japanese_row_values(name)).and_then(|m| m.print_row_factor(pt));
        let yu = factor("游ゴシック", 11.0).expect("游ゴシック"); // i18n-ok（書体の名前）
        let ms = factor("ＭＳ Ｐゴシック", 11.0).expect("ＭＳ Ｐゴシック"); // i18n-ok（書体の名前）
        assert!((yu - 154.0 * 0.12 / (25.0 * 0.75)).abs() < 1e-9, "{yu}");
        assert!((ms - 0.9067).abs() < 0.001, "{ms}");
        #[cfg(windows)]
        {
            // Aptos is not a face of this PC: GDI answers ＭＳ Ｐゴシック for it, and the table's values stand in, as in the app.
            super::install_missing_face_metrics();
            let tsv = include_str!("../../../test/fixtures/office-truth/2026-12-03-364-excel-row-pitch.tsv");
            let (mut same, mut differ) = (0, Vec::new());
            for line in tsv.lines().skip(1) {
                let c: Vec<&str> = line.split('\t').collect();
                let (name, size): (&str, f64) = (c[0], c[1].parse().unwrap());
                let (Some(file), Some(p), Some(sc)) = (factor(name, size), ibis_formats::font_digit::standard_row_px(name, size, 600.0), ibis_formats::font_digit::standard_row_px(name, size, 96.0)) else { continue };
                let gdi = f64::from(p) * 0.12 / (f64::from(sc) * 0.75);
                if (gdi - file).abs() < 1e-9 { same += 1 } else { differ.push(format!("{name} {size}: GDI {gdi:.4}, table {file:.4}")) }
            }
            assert!(differ.is_empty() && same >= 7 * 10, "{same} agree; {differ:?}");
        }
    }

    /// GitHub issue #364 T25 (the path without GDI follows Excel for Windows, the user's decision of 2026-12-09): the text metrics that stand for GDI's where it is not there
    /// (`face_gdi_metrics`) give Excel for Windows' printed row pitch of every typeface of `2026-12-03-364-excel-row-pitch.tsv` the table has (Calibri 11 pt 14.52, メイリオ 11 pt 18.24).
    /// Until then the pitch without GDI was Excel for Mac's whole points (Calibri 11 pt 14, メイリオ 11 pt 19).
    #[test]
    fn the_metrics_without_gdi_give_excel_for_windows_line_pitch() {
        let tsv = include_str!("../../../test/fixtures/office-truth/2026-12-03-364-excel-row-pitch.tsv");
        let (mut checked, mut wrong) = (0, Vec::new());
        for line in tsv.lines().skip(1) {
            let c: Vec<&str> = line.split('\t').collect();
            let (name, size, want): (&str, f64, f64) = (c[0], c[1].parse().unwrap(), c[2].parse().unwrap());
            let ppem = (size * 600.0 / 72.0).round() as i32;
            let Some((ascent, descent, leading, japanese)) = super::face_gdi_metrics(name, ppem, false) else { continue };
            let got = f64::from(ibis_formats::font_digit::standard_row_px_from_metrics(ascent, descent, leading, ppem, japanese, true)) * 0.12;
            checked += 1;
            if (got - want).abs() > 0.125 {
                wrong.push(format!("{name} {size}: {got:.2} for Excel's {want:.2}"));
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
        assert!(checked >= 7 * 10, "only {checked} of the fonts are in the table");
        for (name, size, want) in [("Calibri", 11.0, 14.52), ("メイリオ", 11.0, 18.24)] {
            assert!(tsv.lines().any(|l| l.starts_with(&format!("{name}\t{size}\t{want:.2}"))), "{name} {size}");
        }
    }
}

/// The pair kerning of 游ゴシック (Yu Gothic of Windows: `YuGothR.ttc` Regular, `YuGothB.ttc` Bold), a stand-in for a PC that does not have the font: a copy of `data/yugothic_kern.tsv` (columns `face` r or b,
/// `left`, then `right:advance` pairs, code points in hex, the advance in font units of 2048 per em, added to the left character's advance), read from the fonts' GPOS `kern` lookup by
/// `scripts/corpus/gen_yugothic_kern.py`. Data, not edited by hand. Where the font is installed (the Fonts folder of Windows), `yugothic_kern_em` reads the font file's GPOS itself and the table is not used.
/// Excel for Windows lays a printed cell's text out with it where no printed cell that is not wrapped holds a character past Latin-1 (GitHub issue #305: a new workbook's A9 breaks at ten
/// characters, `し` 246 units and `す` 82 units short: 905 pixels of 600 dpi where the characters alone are 920).
const YUGOTHIC_KERN_TSV: &str = include_str!("../data/yugothic_kern.tsv");

/// Windows' 游ゴシック (`bold`: its Bold face) as a font file (`YuGothR.ttc`, `YuGothB.ttc` of the Fonts folder of the system), parsed once; `None` where the PC does not have it. The file is kept for
/// the life of the process (a font is the process's, and the parsed face borrows it).
fn installed_yugothic(face: YuFace) -> Option<&'static ttf_parser::Face<'static>> {
    use std::sync::OnceLock;
    static FACES: OnceLock<[Option<ttf_parser::Face<'static>>; 9]> = OnceLock::new();
    FACES
        .get_or_init(|| {
            // `index` in the collection: 0 is Yu Gothic itself; Yu Gothic UI is in the same files: Regular YuGothM.ttc 1, Semilight YuGothR.ttc 1, Light YuGothL.ttc 1, Bold YuGothB.ttc 1, Semibold YuGothB.ttc 2 (names read with fontTools).
            let load = |file: &str, index: u32| -> Option<ttf_parser::Face<'static>> {
                let dir = std::path::PathBuf::from(std::env::var_os("SystemRoot")?).join("Fonts");
                let data: &'static [u8] = Box::leak(std::fs::read(dir.join(file)).ok()?.into_boxed_slice());
                ttf_parser::Face::parse(data, index).ok()
            };
            [load("YuGothR.ttc", 0), load("YuGothB.ttc", 0), load("YuGothM.ttc", 0), load("YuGothL.ttc", 0), load("YuGothM.ttc", 1), load("YuGothB.ttc", 1), load("YuGothR.ttc", 1), load("YuGothL.ttc", 1), load("YuGothB.ttc", 2)]
        })[face as usize]
        .as_ref()
}

/// A face of Windows' 游ゴシック family, each its own font file (issue #305: Excel kerns every one of them from its own GPOS `kern`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YuFace {
    Regular = 0,
    Bold = 1,
    /// 游ゴシック Medium (`YuGothM.ttc`).
    Medium = 2,
    /// 游ゴシック Light (`YuGothL.ttc`).
    Light = 3,
    /// Yu Gothic UI (Regular: the second face of `YuGothM.ttc`).
    Ui = 4,
    /// Yu Gothic UI Bold (the second face of `YuGothB.ttc`).
    UiBold = 5,
    /// Yu Gothic UI Semilight (the second face of `YuGothR.ttc`).
    UiSemilight = 6,
    /// Yu Gothic UI Light (the second face of `YuGothL.ttc`).
    UiLight = 7,
    /// Yu Gothic UI Semibold (the third face of `YuGothB.ttc`).
    UiSemibold = 8,
}

impl YuFace {
    /// The face a font family name and weight name, `None` for a font that is not of the family.
    pub fn of(family: &str, bold: bool) -> Option<Self> {
        match family {
            "游ゴシック" | "Yu Gothic" => Some(if bold { Self::Bold } else { Self::Regular }), // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
            "游ゴシック Medium" | "Yu Gothic Medium" => Some(Self::Medium), // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
            "游ゴシック Light" | "Yu Gothic Light" => Some(Self::Light), // i18n-ok（フォント名の照合に使う語（フォント名そのもの）。訳さない）
            "Yu Gothic UI" => Some(if bold { Self::UiBold } else { Self::Ui }),
            "Yu Gothic UI Semilight" => Some(Self::UiSemilight),
            "Yu Gothic UI Light" => Some(Self::UiLight),
            "Yu Gothic UI Semibold" => Some(Self::UiSemibold),
            _ => None,
        }
    }

    /// Whether the face is a bold one (the stand-in table has a Regular and a Bold only).
    pub fn is_bold(self) -> bool {
        matches!(self, Self::Bold | Self::UiBold | Self::UiSemibold)
    }
}

/// The pair adjustment of the advance (font units) that `face`'s GPOS `kern` feature gives `left` followed by `right`: the first subtable of its lookups that has the pair, as OpenType says.
fn gpos_kern_units(face: &ttf_parser::Face<'_>, left: char, right: char) -> Option<i16> {
    use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
    let (a, b) = (face.glyph_index(left)?, face.glyph_index(right)?);
    let gpos = face.tables().gpos?;
    let feature = gpos.features.find(ttf_parser::Tag::from_bytes(b"kern"))?;
    for index in feature.lookup_indices {
        let lookup = gpos.lookups.get(index)?;
        for at in 0..lookup.subtables.len() {
            let Some(PositioningSubtable::Pair(pair)) = lookup.subtables.get::<PositioningSubtable>(at) else { continue };
            match pair {
                PairAdjustment::Format1 { coverage, sets } => {
                    if let Some(set) = coverage.get(a).and_then(|i| sets.get(i))
                        && let Some((first, _)) = set.get(b)
                    {
                        return Some(first.x_advance);
                    }
                }
                PairAdjustment::Format2 { coverage, classes, matrix } => {
                    if coverage.get(a).is_some() {
                        let (first, _) = matrix.get((classes.0.get(a), classes.1.get(b)))?;
                        return Some(first.x_advance);
                    }
                }
            }
        }
    }
    Some(0)
}

/// The kerning (in em, negative: the pair is drawn closer) that Windows' 游ゴシック (`bold`: its Bold face) gives the character `left` followed by `right`; 0 for a pair it does not move. Read from the
/// font file's GPOS where the font is installed (`installed_yugothic`), else from the copy of its pairs (`YUGOTHIC_KERN_TSV`).
pub fn yugothic_kern_em(bold: bool, left: char, right: char) -> f32 {
    yugothic_face_kern_em(if bold { YuFace::Bold } else { YuFace::Regular }, left, right)
}

/// `yugothic_kern_em` of any face of the family. Where the PC has no font file the stand-in table of Regular or Bold is used (it has no Medium, Light or UI).
pub fn yugothic_face_kern_em(face: YuFace, left: char, right: char) -> f32 {
    if let Some(font) = installed_yugothic(face) {
        return gpos_kern_units(font, left, right).map_or(0.0, |units| f32::from(units) / f32::from(font.units_per_em()));
    }
    yugothic_kern_table_em(face.is_bold(), left, right)
}

/// `yugothic_kern_em` from the copy of the font's pairs (a PC without the font).
pub fn yugothic_kern_table_em(bold: bool, left: char, right: char) -> f32 {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    type Table = HashMap<(u32, u32), i16>;
    static TABLES: OnceLock<[Table; 2]> = OnceLock::new();
    let tables = TABLES.get_or_init(|| {
        let mut out: [Table; 2] = [HashMap::new(), HashMap::new()];
        for line in YUGOTHIC_KERN_TSV.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let mut fields = line.split('\t');
            let (Some(face), Some(left), Some(rights)) = (fields.next(), fields.next(), fields.next()) else { continue };
            let Ok(left) = u32::from_str_radix(left, 16) else { continue };
            let slot = usize::from(face == "b");
            for pair in rights.split(' ') {
                if let Some((right, advance)) = pair.split_once(':')
                    && let (Ok(right), Ok(advance)) = (u32::from_str_radix(right, 16), advance.parse::<i16>())
                {
                    out[slot].insert((left, right), advance);
                }
            }
        }
        out
    });
    tables[usize::from(bold)].get(&(left as u32, right as u32)).map_or(0.0, |&v| f32::from(v) / 2048.0)
}

#[cfg(test)]
mod yugothic_kern_tests {
    use super::*;

    /// #305: the pairs Excel for Windows drew closer in a new workbook's A9 (`折り返して表示する長い文字列`: し 92 → 81 pixels at 11 pt and 600 dpi, す 92 → 88) are the font's kern pairs.
    #[test]
    fn the_a9_pairs_are_kerned_as_excel_draws_them() {
        let em_px = 11.0 * 600.0 / 72.0;
        assert_eq!((yugothic_kern_em(false, 'し', 'て') * em_px).round(), -11.0);
        assert_eq!((yugothic_kern_em(false, 'す', 'る') * em_px).round(), -4.0);
        assert_eq!(yugothic_kern_em(false, '折', 'り'), 0.0);
        assert_eq!(yugothic_kern_em(false, '長', 'い'), 0.0);
        assert!(yugothic_kern_em(true, 'し', 'て') < 0.0);
        assert!(yugothic_kern_table_em(true, 'し', 'て') < 0.0);
    }

    /// #305: Excel for Windows draws 游ゴシック Medium and Light with the same pairs closer as Regular (measured 2026-12-01 in a PDF of 28 pt `してするしてする`: し to て is 24.6 pt in all three, 28 less 246/2048 em), each
    /// read from its own font file (where it is installed).
    #[test]
    fn medium_and_light_are_kerned_from_their_own_files() {
        for face in [YuFace::Medium, YuFace::Light] {
            if installed_yugothic(face).is_none() {
                continue;
            }
            assert_eq!((yugothic_face_kern_em(face, 'し', 'て') * 28.0 * 100.0).round(), (-246.0_f32 / 2048.0 * 28.0 * 100.0).round(), "{face:?}");
            assert!(yugothic_face_kern_em(face, 'す', 'る') < 0.0, "{face:?}");
            assert_eq!(yugothic_face_kern_em(face, '折', 'り'), 0.0, "{face:?}");
        }
        assert_eq!(YuFace::of("Yu Gothic Medium", false), Some(YuFace::Medium));
        assert_eq!(YuFace::of("Calibri", false), None);
    }

    /// #305: Yu Gothic UI is kerned from its own file's GPOS, which has no kana pairs: in Excel's PDF of 28 pt `してするしてする` the characters are one advance apart (し 19.52 pt: the UI face's 19.55, 20.95, 22.79, 21.34
    /// less a rounding of 0.03), while 游ゴシック's し to て is 3.4 pt closer. Latin pairs (A and V) it does have.
    #[test]
    fn yu_gothic_ui_has_no_kana_pairs_and_latin_ones() {
        let Some(_) = installed_yugothic(YuFace::Ui) else { return };
        assert_eq!(yugothic_face_kern_em(YuFace::Ui, 'し', 'て'), 0.0);
        assert_eq!(yugothic_face_kern_em(YuFace::Ui, 'す', 'る'), 0.0);
        assert!(yugothic_face_kern_em(YuFace::Ui, 'A', 'V') < 0.0);
        assert_eq!(YuFace::of("Yu Gothic UI", true), Some(YuFace::UiBold));
        assert_eq!(YuFace::of("Yu Gothic UI Semibold", false), Some(YuFace::UiSemibold));
    }

    /// #305: the copy of the pairs is what the font file says (where the font is installed: Windows): every pair of the table, and the pairs it leaves out, in both faces.
    #[test]
    fn the_copy_of_the_pairs_is_the_fonts() {
        for bold in [false, true] {
            let Some(face) = installed_yugothic(if bold { YuFace::Bold } else { YuFace::Regular }) else { continue };
            let mut checked = 0;
            for line in YUGOTHIC_KERN_TSV.lines().filter(|l| !l.starts_with('#') && l.starts_with(if bold { "b" } else { "r" })) {
                let mut fields = line.split('\t').skip(1);
                let left = char::from_u32(u32::from_str_radix(fields.next().unwrap(), 16).unwrap()).unwrap();
                for pair in fields.next().unwrap().split(' ') {
                    let (right, units) = pair.split_once(':').unwrap();
                    let right = char::from_u32(u32::from_str_radix(right, 16).unwrap()).unwrap();
                    assert_eq!(gpos_kern_units(face, left, right), Some(units.parse().unwrap()), "{left:?} {right:?} bold={bold}");
                    checked += 1;
                }
            }
            assert!(checked > 3000, "{checked}");
            // Pairs the table does not have are not kerned in the font either.
            for (l, r) in [('折', 'り'), ('長', 'い'), ('あ', 'い'), ('日', '本')] {
                assert_eq!(yugothic_kern_table_em(bold, l, r), 0.0);
                assert_eq!(gpos_kern_units(face, l, r).unwrap_or(0), 0, "{l} {r}");
            }
        }
    }

    /// GitHub issue #305 (the submitter's `pitch-sizes.xlsx` of 12-02, 19 columns of 6 typefaces at 9 to 20 pt): the pitch of wrapped lines Excel 365 for Windows prints is the printer's
    /// standard row (`printed_standard_row_px` at the em of 600 dpi, 0.12 pt a pixel) from the font file's values alone, so the rule needs no GDI and no factor per typeface: the pitch over
    /// the size changes with the size because the row is whole pixels of `tmAscent`, `tmDescent` and the external leading at that em (游明朝 9 pt 129 pixels, 1.720 of the size; 20 pt 274,
    /// 1.644). Excel's PDF of this PC (`test/fixtures/office-truth/2026-12-07-305-pitch-sizes.tsv`, the same as the submitter's to 0.01 pt). Windows only (the files of C:/Windows/Fonts).
    #[cfg(windows)]
    #[test]
    fn printed_row_of_the_font_file_is_excels_pitch_at_every_size() {
        let fonts = std::path::Path::new("C:/Windows/Fonts");
        let truth = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/fixtures/office-truth/2026-12-07-305-pitch-sizes.tsv")).unwrap();
        let mut seen = 0;
        for line in truth.lines().filter(|l| !l.starts_with('#') && !l.starts_with("font\t")) {
            let f: Vec<&str> = line.split('\t').collect();
            let (name, file, index, pt, excel): (&str, &str, u32, f64, f64) = (f[0], f[1], f[2].parse().unwrap(), f[3].parse().unwrap(), f[4].parse().unwrap());
            let data = std::fs::read(fonts.join(file)).unwrap();
            let m = font_file_win_row_metrics(&data, index).unwrap();
            let row = m.printed_standard_row_px((pt * 600.0 / 72.0).round() as u32);
            let pitch = f64::from(row) * 0.12;
            assert!((pitch - excel).abs() < 0.25, "{name} {pt} pt: {pitch:.2} pt from the file, Excel {excel}");
            assert_eq!(ibis_formats::font_digit::standard_row_px(name, pt, 600.0), Some(row as u32), "{name} {pt} pt: GDI's row is the file's");
            seen += 1;
        }
        assert_eq!(seen, 19, "the 19 columns");
    }

    /// GitHub issue #189: TrueType hinting in `font_file_hinted_advance` (`skrifa` strong monochrome hinting, used where GDI is not available)
    /// matches Windows GDI `GetCharWidth32W` (`gdi_hinted_advance`), including Arial 14 pt (117 ppem) `x` = 57 px (unhinted outline = 59 px).
    #[cfg(all(windows, feature = "export"))]
    #[test]
    fn face_hinted_advance_matches_gdi_on_windows() {
        let fonts = std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")).unwrap_or_else(|| std::path::PathBuf::from("C:/Windows/Fonts"));
        for (face, file, ppem, chars) in [
            ("Arial", "arial.ttf", 92, "Hxg0123456789"),
            ("Arial", "arial.ttf", 117, "HxgkAbcd0123456789"),
            ("Arial", "arial.ttf", 167, "Hxg0123456789"),
            ("Times New Roman", "times.ttf", 117, "Hxg-0123456789"),
            ("Calibri", "calibri.ttf", 117, "Hxg0123456789"),
        ] {
            let data = std::fs::read(fonts.join(file)).unwrap();
            for ch in chars.chars() {
                let gdi = ibis_formats::font_digit::gdi_hinted_advance(face, ppem, ch);
                let sk = super::font_file_hinted_advance(&data, 0, ppem, ch, &[]);
                assert_eq!(sk, gdi, "{face} ppem={ppem} ch={ch:?}: skrifa={sk:?} vs gdi={gdi:?}");
            }
        }
        let arial = std::fs::read(fonts.join("arial.ttf")).unwrap();
        assert_eq!(super::font_file_hinted_advance(&arial, 0, 117, 'x', &[]), Some(57));
    }

    /// K0192 Phase H Wave 1 H0-b T25 (R10): `font_file_hinted_advance` applies variable font axis
    /// coordinates (`wdth` / `wght`) rather than staying pinned to `LocationRef::default()`, and
    /// clamps out-of-range coordinates safely without panicking.
    #[cfg(all(windows, feature = "export"))]
    #[test]
    fn k0192_t25_hinted_advance_follows_variable_font_axes() {
        use skrifa::MetadataProvider as _;
        use skrifa::instance::Size;

        let fonts = std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")).unwrap_or_else(|| std::path::PathBuf::from("C:/Windows/Fonts"));
        let bahn = std::fs::read(fonts.join("bahnschrift.ttf")).expect("Bahnschrift installed on Windows");
        let font = skrifa::FontRef::from_index(&bahn, 0).expect("parse Bahnschrift");

        let ppem = 120u32;
        for ch in ['M', 'W', 'H', 'A', '0'] {
            let gid = font.charmap().map(ch).expect("glyph in Bahnschrift");
            let adv_default = super::font_file_hinted_advance(&bahn, 0, ppem, ch, &[]).expect("default adv");
            let adv_normal = super::font_file_hinted_advance(&bahn, 0, ppem, ch, &[(*b"wdth", 100.0)]).expect("wdth=100 adv");
            let adv_condensed = super::font_file_hinted_advance(&bahn, 0, ppem, ch, &[(*b"wdth", 75.0)]).expect("wdth=75 adv");
            assert_eq!(adv_default, adv_normal, "Bahnschrift default wdth should equal wdth=100 for {ch}");
            assert!(
                adv_condensed < adv_normal,
                "T25: Bahnschrift wdth=75 ({adv_condensed}px) must be narrower than wdth=100 ({adv_normal}px) for {ch}"
            );
            // Must agree closely (within 1 px rounding) with skrifa's true variable instance advance.
            let loc75 = font.axes().location([(skrifa::Tag::new(b"wdth"), 75.0)]);
            let expected75 = font.glyph_metrics(Size::new(ppem as f32), &loc75).advance_width(gid).unwrap().round() as u32;
            assert!(
                adv_condensed.abs_diff(expected75) <= 1,
                "T25: Bahnschrift wdth=75 hinted advance {adv_condensed}px should match instance advance {expected75}px for {ch}"
            );
        }

        // Out-of-range axis values must clamp safely to the fvar bounds (R14).
        let adv_min_clamp = super::font_file_hinted_advance(&bahn, 0, ppem, 'M', &[(*b"wdth", 10.0), (*b"wght", 50.0)]).expect("clamped min");
        let adv_min_exact = super::font_file_hinted_advance(&bahn, 0, ppem, 'M', &[(*b"wdth", 75.0), (*b"wght", 300.0)]).expect("exact min");
        assert_eq!(adv_min_clamp, adv_min_exact, "out-of-range low axis values must clamp to fvar min");

        let adv_max_clamp = super::font_file_hinted_advance(&bahn, 0, ppem, 'M', &[(*b"wdth", 500.0), (*b"wght", 1200.0)]).expect("clamped max");
        let adv_max_exact = super::font_file_hinted_advance(&bahn, 0, ppem, 'M', &[(*b"wdth", 100.0), (*b"wght", 700.0)]).expect("exact max");
        assert_eq!(adv_max_clamp, adv_max_exact, "out-of-range high axis values must clamp to fvar max");

        // Static font regression check (Calibri): passing variations is a harmless no-op.
        let calibri = std::fs::read(fonts.join("calibri.ttf")).expect("Calibri installed on Windows");
        assert_eq!(
            super::font_file_hinted_advance(&calibri, 0, 117, 'H', &[(*b"wght", 700.0)]),
            super::font_file_hinted_advance(&calibri, 0, 117, 'H', &[]),
            "static Calibri advance must be unchanged when variations are passed"
        );
    }
}

#[cfg(test)]
mod word_mac_bold_widening_tests {
    use super::*;

    /// round(2 % of unitsPerEm) units: 5 of 256 (ＭＳ ゴシック, ＭＳ 明朝), 20 of 1000 (Hiragino Maru), 41 of 2048 (Monaco, not 40), as Word for Mac's PDFs (`mac-result.md` section 12).
    #[test]
    fn word_for_mac_widens_a_synthesized_bold_by_two_percent_of_an_em_in_whole_units() {
        for (units_per_em, units, at_10, at_20) in [(256, 5.0, 0.195, 0.390), (1000, 20.0, 0.200, 0.400), (2048, 41.0, 0.2002, 0.4004)] {
            let em = word_mac_bold_widening_em(units_per_em);
            assert!((em * units_per_em as f32 - units).abs() < 1e-3, "{units_per_em}");
            assert!((em * 10.0 - at_10).abs() < 0.001 && (em * 20.0 - at_20).abs() < 0.001, "{units_per_em}: {}", em * 10.0);
        }
        assert_eq!(word_mac_bold_widening_em(0), 0.0);
    }
}
