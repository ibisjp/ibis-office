// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! An Excel 5.0/95 workbook (BIFF5: the stream `Book`, byte strings in the file's code page, no shared string table) read as the BIFF8 workbook the rest of
//! this module reads (GitHub issue #321): the records are rewritten one by one (fonts, formats, cell styles, sheet names and text cells as Unicode; a formula
//! cell as its saved result), and the sheets' offsets worked out again. What BIFF5 stores differently and the reader does not yet take (header and footer,
//! cell styles, notes, pictures, charts, formulas) is left out.

use super::{Record, u16_at, u32_at};
use crate::Error;

/// Whether the workbook stream's first record is a BIFF5 `BOF` (version 0x0500).
pub(super) fn is_biff5(recs: &[Record<'_>]) -> bool {
    recs.first().is_some_and(|r| r.id == 0x0809 && u16_at(r.data, 0) == Some(0x0500))
}

fn encoding_of(code_page: u16) -> &'static encoding_rs::Encoding {
    match code_page {
        866 => encoding_rs::IBM866,
        874 => encoding_rs::WINDOWS_874,
        932 => encoding_rs::SHIFT_JIS,
        936 => encoding_rs::GBK,
        949 => encoding_rs::EUC_KR,
        950 => encoding_rs::BIG5,
        1250 => encoding_rs::WINDOWS_1250,
        1251 => encoding_rs::WINDOWS_1251,
        1253 => encoding_rs::WINDOWS_1253,
        1254 => encoding_rs::WINDOWS_1254,
        1255 => encoding_rs::WINDOWS_1255,
        1256 => encoding_rs::WINDOWS_1256,
        1257 => encoding_rs::WINDOWS_1257,
        1258 => encoding_rs::WINDOWS_1258,
        10000 | 32768 => encoding_rs::MACINTOSH,
        _ => encoding_rs::WINDOWS_1252,
    }
}

/// Encoding for a Windows GDI `bCharSet` stored at byte 12 of a BIFF5 `FONT` (`0x0031`) record (#423).
/// `0` (`ANSI_CHARSET`), `1` (`DEFAULT_CHARSET`), and unmapped values return `None` so callers fall back to the workbook `CODEPAGE`.
fn encoding_of_charset(charset: u8) -> Option<&'static encoding_rs::Encoding> {
    let cp = match charset {
        77 => 10000,
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        _ => return None,
    };
    Some(encoding_of(cp))
}

fn slice_bytes(data: &[u8], start: usize, len: usize) -> &[u8] {
    data.get(start..).map_or(&[], |rest| &rest[..rest.len().min(len)])
}

/// Encoding for a cell with style `xf`: uses the referenced FONT's `bCharSet` when mapped, falling back to `book_enc`.
fn cell_encoding(xf: u16, xf_fonts: &[Option<u16>], font_charsets: &[Option<u8>], book_enc: &'static encoding_rs::Encoding) -> &'static encoding_rs::Encoding {
    xf_fonts
        .get(xf as usize)
        .copied()
        .flatten()
        .and_then(|fi| font_charsets.get(fi as usize).copied().flatten())
        .and_then(encoding_of_charset)
        .unwrap_or(book_enc)
}

/// A text as the `unicode string` of BIFF8 holds it: the character count (16 bits when `wide_count`, else 8), then 1 for 16-bit characters.
fn unicode_text(text: &str, wide_count: bool) -> Vec<u8> {
    let limit = if wide_count { usize::MAX } else { 255 };
    let units: Vec<u16> = text.encode_utf16().take(limit).collect();
    let mut out = Vec::with_capacity(3 + units.len() * 2);
    if wide_count {
        out.extend_from_slice(&(units.len() as u16).to_le_bytes());
    } else {
        out.push(units.len() as u8);
    }
    out.push(1);
    for u in &units {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out
}

struct Out {
    bytes: Vec<u8>,
}

impl Out {
    fn record(&mut self, id: u16, data: &[u8]) {
        let data = &data[..data.len().min(8224)];
        self.bytes.extend_from_slice(&id.to_le_bytes());
        self.bytes.extend_from_slice(&(data.len() as u16).to_le_bytes());
        self.bytes.extend_from_slice(data);
    }
}

/// The BIFF8 stream of a BIFF5 workbook stream.
pub(super) fn upgrade(stream: &[u8], recs: &[Record<'_>]) -> Result<Vec<u8>, Error> {
    // The code page of the byte strings (CODEPAGE; the Windows ANSI one when the file has none).
    let code_page = recs.iter().find(|r| r.id == 0x0042).and_then(|r| u16_at(r.data, 0)).unwrap_or(1252);
    let enc = encoding_of(code_page);
    let text = |bytes: &[u8]| enc.decode_without_bom_handling(bytes).0.into_owned();
    // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
    let mut offsets = Vec::with_capacity(recs.len());
    let mut at = 0usize;
    for r in recs {
        offsets.push(at);
        at += 4 + r.data.len();
    }
    // The BOF of each substream: the first is the workbook's globals, the ones after it each sheet's.
    let bofs: Vec<usize> = recs.iter().enumerate().filter(|(_, r)| r.id == 0x0809).map(|(i, _)| i).collect();
    let first_sheet = bofs.get(1).copied().unwrap_or(recs.len());
    // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
    let mut out = Out { bytes: Vec::with_capacity(stream.len() * 2) };
    // Where each BOUNDSHEET's offset field is in `out`, and the BIFF5 offset it named.
    let mut sheet_fields: Vec<(usize, usize)> = Vec::new();
    let mut new_bof_at: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    // Per-FONT `bCharSet` indexed by BIFF font number (index 4 is a reserved gap in BIFF) and per-XF font index (#423).
    let mut font_charsets: Vec<Option<u8>> = Vec::new();
    let mut xf_fonts: Vec<Option<u16>> = Vec::new();
    let mut pending_string: Option<(u16, u16, u16)> = None;
    for (index, r) in recs.iter().enumerate() {
        let d = r.data;
        if r.id == 0x0809 && index > 0 {
            new_bof_at.insert(offsets[index], out.bytes.len());
        }
        let in_globals = index < first_sheet;
        match r.id {
            0x0809 => {
                pending_string = None;
                let kind = u16_at(d, 2).unwrap_or(0x0010);
                // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
                let mut b = Vec::with_capacity(16);
                b.extend_from_slice(&0x0600u16.to_le_bytes());
                b.extend_from_slice(&kind.to_le_bytes());
                b.extend_from_slice(&u16_at(d, 4).unwrap_or(0).to_le_bytes());
                b.extend_from_slice(&u16_at(d, 6).unwrap_or(0).to_le_bytes());
                b.extend_from_slice(&[0; 4]);
                b.extend_from_slice(&6u32.to_le_bytes());
                out.record(0x0809, &b);
            }
            0x000A => {
                pending_string = None;
                out.record(r.id, d);
            }
            0x0022 | 0x0092 => out.record(r.id, d),
            0x0031 if in_globals => {
                // BIFF specification skips FONT index 4: the 5th FONT record has index 5.
                if font_charsets.len() == 4 {
                    font_charsets.push(None);
                }
                font_charsets.push(d.get(12).copied());
                let cch = d.get(14).copied().unwrap_or(0) as usize;
                let name = text(slice_bytes(d, 15, cch));
                let mut b = d.get(..14.min(d.len())).unwrap_or(&[]).to_vec();
                // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
                b.resize(14, 0);
                b.extend_from_slice(&unicode_text(&name, false));
                out.record(0x0031, &b);
            }
            0x041E if in_globals => {
                let cch = d.get(2).copied().unwrap_or(0) as usize;
                let code = text(slice_bytes(d, 3, cch));
                let mut b = d.get(..2).unwrap_or(&[0, 0]).to_vec();
                b.extend_from_slice(&unicode_text(&code, true));
                out.record(0x041E, &b);
            }
            0x00E0 if in_globals => {
                xf_fonts.push(u16_at(d, 0));
                // BIFF5's XF (16 bytes): 6 alignment (horizontal 0-2, wrap 3, vertical 4-6, orientation 8-9), 8 the cell's area (fore 0-6, back 7-13, pattern 16-21, bottom
                // line 22-24, its colour 25-31), 12 the lines (top 0-2, left 3-5, right 6-8, colours 9-15, 16-22, 23-29).
                let align = u16_at(d, 6).unwrap_or(0);
                let area = u32_at(d, 8).unwrap_or(0);
                let lines = u32_at(d, 12).unwrap_or(0);
                let rotation: u8 = match (align >> 8) & 3 {
                    1 => 255,
                    2 => 90,
                    3 => 180,
                    _ => 0,
                };
                let (top, left, right, bottom) = (lines & 7, (lines >> 3) & 7, (lines >> 6) & 7, (area >> 22) & 7);
                let (top_c, left_c, right_c, bottom_c) = ((lines >> 9) & 0x7F, (lines >> 16) & 0x7F, (lines >> 23) & 0x7F, (area >> 25) & 0x7F);
                // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
                let mut b = Vec::with_capacity(20);
                b.extend_from_slice(&u16_at(d, 0).unwrap_or(0).to_le_bytes());
                b.extend_from_slice(&u16_at(d, 2).unwrap_or(0).to_le_bytes());
                b.extend_from_slice(&u16_at(d, 4).unwrap_or(0).to_le_bytes());
                b.push((align & 0x7F) as u8);
                b.push(rotation);
                b.push(0);
                b.push(0);
                let borders = (left | (right << 4) | (top << 8) | (bottom << 12)) as u16;
                b.extend_from_slice(&borders.to_le_bytes());
                b.extend_from_slice(&((left_c | (right_c << 7)) as u16).to_le_bytes());
                let top_word = top_c | (bottom_c << 7) | (((area >> 16) & 0x3F) << 26);
                b.extend_from_slice(&top_word.to_le_bytes());
                b.extend_from_slice(&((area & 0x7F) as u16 | ((((area >> 7) & 0x7F) as u16) << 7)).to_le_bytes());
                out.record(0x00E0, &b);
            }
            0x0085 if in_globals => {
                let cch = d.get(6).copied().unwrap_or(0) as usize;
                let name = text(slice_bytes(d, 7, cch));
                sheet_fields.push((out.bytes.len() + 4, u32_at(d, 0).unwrap_or(0) as usize));
                // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
                let mut b = vec![0; 4];
                b.push(d.get(4).copied().unwrap_or(0));
                b.push(d.get(5).copied().unwrap_or(0));
                b.extend_from_slice(&unicode_text(&name, false));
                out.record(0x0085, &b);
            }
            _ if in_globals => {}
            // LABEL (0x0204) and RSTRING (0x00D6, rich text cell whose header row/col/xf/cch/rgch matches LABEL):
            // decode with the cell's FONT charset when set, falling back to the workbook CODEPAGE (#423).
            0x0204 | 0x00D6 => {
                if let (Some(xf), Some(n), Some(head)) = (u16_at(d, 4), u16_at(d, 6), d.get(..6)) {
                    let s = cell_encoding(xf, &xf_fonts, &font_charsets, enc).decode_without_bom_handling(slice_bytes(d, 8, n as usize)).0;
                    let mut b = head.to_vec();
                    b.extend_from_slice(&unicode_text(&s, true));
                    out.record(0x0204, &b);
                }
            }
            0x0006 => {
                // A formula cell is its saved result.
                if let (Some(row), Some(col), Some(xf), Some(head)) = (u16_at(d, 0), u16_at(d, 2), u16_at(d, 4), d.get(..6)) {
                    if u16_at(d, 12) == Some(0xFFFF) {
                        match d.get(6) {
                            Some(0) => pending_string = Some((row, col, xf)),
                            Some(1) | Some(2) => {
                                let mut b = head.to_vec();
                                b.push(d.get(8).copied().unwrap_or(0));
                                b.push(u8::from(d.get(6) == Some(&2)));
                                out.record(0x0205, &b);
                            }
                            _ => out.record(0x0201, head),
                        }
                    } else if let Some(v) = d.get(6..14) {
                        let mut b = head.to_vec();
                        b.extend_from_slice(v);
                        out.record(0x0203, &b);
                    }
                }
            }
            0x0207 => {
                if let Some((row, col, xf)) = pending_string.take() {
                    let n = u16_at(d, 0).unwrap_or(0) as usize;
                    let s = cell_encoding(xf, &xf_fonts, &font_charsets, enc).decode_without_bom_handling(slice_bytes(d, 2, n)).0;
                    let mut b = Vec::new();
                    b.extend_from_slice(&row.to_le_bytes());
                    b.extend_from_slice(&col.to_le_bytes());
                    b.extend_from_slice(&xf.to_le_bytes());
                    b.extend_from_slice(&unicode_text(&s, true));
                    out.record(0x0204, &b);
                }
            }
            // The cells and the sheet's layout that BIFF5 writes as BIFF8 does.
            0x0203 | 0x027E | 0x00BD | 0x0201 | 0x00BE | 0x0205 | 0x0208 | 0x007D | 0x0055 | 0x0225 | 0x023E | 0x0041 | 0x0026 | 0x0027 | 0x0028 | 0x0029 | 0x00A0 => out.record(r.id, d),
            _ => {}
        }
    }
    // Each sheet's BOUNDSHEET now names where its BOF went.
    for (field, old) in sheet_fields {
        let new = *new_bof_at.get(&old).ok_or_else(|| super::bad("シートの位置"))?;
        out.bytes[field..field + 4].copy_from_slice(&(new as u32).to_le_bytes());
    }
    Ok(out.bytes)
}

#[cfg(test)]
mod tests {
    /// #321 T7, T8: the Excel 5.0/95 workbook Excel itself saved (`SaveAs` xlExcel5) reads: the Japanese sheet names and texts, the numbers, a formula cell as its saved result, the
    /// bold and the fill of the header, the width of a column, a number format; the values are what Excel reads from the same file (`xls-biff5-sales.truth.json`).
    #[test]
    fn xls_biff5_t7_values_and_japanese_text() {
        if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/xls-biff5-sales.xls");
        let data = std::fs::read(path).expect("the BIFF5 test file");
        assert!(crate::cfb::stream(&data, "Book").is_ok() && crate::cfb::stream(&data, "Workbook").is_err(), "a BIFF5 file has the stream Book");
        let xlsx = crate::xls::to_xlsx(&data).expect("a BIFF5 workbook reads");
        let zip = crate::zip::Archive::new(&xlsx).expect("the converted workbook is a package");
        let workbook = String::from_utf8(zip.read("xl/workbook.xml").unwrap().unwrap()).unwrap();
        assert!(workbook.contains("売上") && workbook.contains("Sheet２"), "{workbook}");
        let sheet = String::from_utf8(zip.read("xl/worksheets/sheet1.xml").unwrap().unwrap()).unwrap();
        let shared = zip.read("xl/sharedStrings.xml").unwrap().map(|b| String::from_utf8(b).unwrap()).unwrap_or_default();
        let all = format!("{sheet}{shared}");
        for text in ["品名", "りんご", "みかん", "合計", "りんごとみかん", "右寄せ", "折り返して表示する長い文字列"] {
            assert!(all.contains(text), "{text} is not in the sheet");
        }
        // The formula cells keep what Excel saved: 3 x 120.5, 10 x 45, their sum.
        for number in ["361.5", "450", "811.5"] {
            assert!(sheet.contains(&format!("<v>{number}</v>")), "{number} is not a cell's value: {sheet}");
        }
        let styles = String::from_utf8(zip.read("xl/styles.xml").unwrap().unwrap()).unwrap();
        assert!(styles.contains("#,##0.00") && styles.contains("yyyy/mm/dd"), "the number formats: {styles}");
        assert!(styles.contains("<b/>"), "the header is bold");
        assert!(styles.contains("FFFFFFCC"), "the header's fill (Excel: 0xCCFFFF as BGR): {styles}");
        assert!(styles.contains("horizontal=\"right\"") && styles.contains("wrapText=\"1\""), "the right alignment and the wrap: {styles}");
        assert!(styles.contains("style=\"thin\"") && styles.contains("FFFF0000"), "the thin border and the red font: {styles}");
        assert!(sheet.contains("<col ") && sheet.contains("width=\"18"), "the width of column A (18 characters): {sheet}");
    }

    // --- #423 BIFF5 RSTRING & font charset decoding test helpers (T1–T11) ---

    fn push_rec(buf: &mut Vec<u8>, id: u16, data: &[u8]) {
        buf.extend_from_slice(&id.to_le_bytes());
        buf.extend_from_slice(&(data.len() as u16).to_le_bytes());
        buf.extend_from_slice(data);
    }

    fn biff5_bof(kind: u16) -> Vec<u8> {
        let mut d = Vec::with_capacity(8);
        d.extend_from_slice(&0x0500u16.to_le_bytes());
        d.extend_from_slice(&kind.to_le_bytes());
        d.extend_from_slice(&0u16.to_le_bytes());
        d.extend_from_slice(&1994u16.to_le_bytes());
        d
    }

    fn biff5_font(charset: u8, name_bytes: &[u8]) -> Vec<u8> {
        let mut d = vec![0u8; 14];
        d[0..2].copy_from_slice(&200u16.to_le_bytes()); // height = 10 pt
        d[4..6].copy_from_slice(&0x7FFFu16.to_le_bytes()); // auto color
        d[6..8].copy_from_slice(&400u16.to_le_bytes()); // normal weight
        d[12] = charset;
        d.push(name_bytes.len() as u8);
        d.extend_from_slice(name_bytes);
        d
    }

    fn biff5_xf(font_idx: u16) -> Vec<u8> {
        let mut d = vec![0u8; 16];
        d[0..2].copy_from_slice(&font_idx.to_le_bytes());
        d
    }

    fn biff5_format(id: u16, code_bytes: &[u8]) -> Vec<u8> {
        let mut d = Vec::with_capacity(3 + code_bytes.len());
        d.extend_from_slice(&id.to_le_bytes());
        d.push(code_bytes.len() as u8);
        d.extend_from_slice(code_bytes);
        d
    }

    fn biff5_label(row: u16, col: u16, xf: u16, bytes: &[u8]) -> (u16, Vec<u8>) {
        let mut d = Vec::with_capacity(8 + bytes.len());
        d.extend_from_slice(&row.to_le_bytes());
        d.extend_from_slice(&col.to_le_bytes());
        d.extend_from_slice(&xf.to_le_bytes());
        d.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        d.extend_from_slice(bytes);
        (0x0204, d)
    }

    fn biff5_rstring(row: u16, col: u16, xf: u16, bytes: &[u8], runs: &[(u8, u8)]) -> (u16, Vec<u8>) {
        let mut d = Vec::with_capacity(9 + bytes.len() + runs.len() * 2);
        d.extend_from_slice(&row.to_le_bytes());
        d.extend_from_slice(&col.to_le_bytes());
        d.extend_from_slice(&xf.to_le_bytes());
        d.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        d.extend_from_slice(bytes);
        d.push(runs.len() as u8);
        for &(ich, ifnt) in runs {
            d.push(ich);
            d.push(ifnt);
        }
        (0x00D6, d)
    }

    fn biff5_formula_string(row: u16, col: u16, xf: u16, bytes: &[u8]) -> Vec<(u16, Vec<u8>)> {
        let mut f = vec![0u8; 22];
        f[0..2].copy_from_slice(&row.to_le_bytes());
        f[2..4].copy_from_slice(&col.to_le_bytes());
        f[4..6].copy_from_slice(&xf.to_le_bytes());
        f[6] = 0; // string result marker
        f[12..14].copy_from_slice(&0xFFFFu16.to_le_bytes());
        let mut s = Vec::with_capacity(2 + bytes.len());
        s.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        s.extend_from_slice(bytes);
        vec![(0x0006, f), (0x0207, s)]
    }

    fn biff5_number(row: u16, col: u16, xf: u16, v: f64) -> (u16, Vec<u8>) {
        let mut d = Vec::with_capacity(14);
        d.extend_from_slice(&row.to_le_bytes());
        d.extend_from_slice(&col.to_le_bytes());
        d.extend_from_slice(&xf.to_le_bytes());
        d.extend_from_slice(&v.to_le_bytes());
        (0x0203, d)
    }

    /// Build a minimal BIFF5 compound file (`Book` stream) with custom global records and one or more sheets.
    fn build_biff5_cfb(code_page: u16, extra_globals: &[(u16, Vec<u8>)], sheets: &[(&[u8], Vec<(u16, Vec<u8>)>)]) -> Vec<u8> {
        let mut stream = Vec::new();
        push_rec(&mut stream, 0x0809, &biff5_bof(0x0005));
        push_rec(&mut stream, 0x0042, &code_page.to_le_bytes());
        for (id, data) in extra_globals {
            push_rec(&mut stream, *id, data);
        }
        let mut bs_offsets = Vec::with_capacity(sheets.len());
        for (name_bytes, _) in sheets {
            bs_offsets.push(stream.len() + 4);
            let mut d = vec![0u8; 6];
            d.push(name_bytes.len() as u8);
            d.extend_from_slice(name_bytes);
            push_rec(&mut stream, 0x0085, &d);
        }
        push_rec(&mut stream, 0x000A, &[]);
        for (i, (_, records)) in sheets.iter().enumerate() {
            let bof_off = stream.len() as u32;
            stream[bs_offsets[i]..bs_offsets[i] + 4].copy_from_slice(&bof_off.to_le_bytes());
            push_rec(&mut stream, 0x0809, &biff5_bof(0x0010));
            for (id, data) in records {
                push_rec(&mut stream, *id, data);
            }
            push_rec(&mut stream, 0x000A, &[]);
        }
        ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("Book", stream)])
    }

    fn sheet_of(pres: &ibis_doc_model::Presentation, sheet_idx: usize) -> &ibis_doc_model::Sheet {
        pres.slides[sheet_idx]
            .shapes
            .iter()
            .find_map(|s| match &s.kind {
                ibis_doc_model::ShapeKind::Sheet(sheet) => Some(sheet.as_ref()),
                _ => None,
            })
            .expect("sheet shape")
    }

    fn cell_text_of(xls: &[u8], sheet_idx: usize, row: u32, col: u32) -> Option<String> {
        let pres = crate::read(xls).expect("read BIFF5");
        sheet_of(&pres, sheet_idx).cell(row, col).map(|c| c.text.clone())
    }

    #[test]
    fn issue423_t01_biff5_rstring_cell_is_preserved() {
        let sjis_aiu = encoding_rs::SHIFT_JIS.encode("あいう").0;
        let sjis_next = encoding_rs::SHIFT_JIS.encode("次のセル").0;
        let globals = vec![(0x0031, biff5_font(128, b"Arial")), (0x00E0, biff5_xf(0))];
        let cells = vec![
            biff5_rstring(0, 2, 0, &sjis_aiu, &[(0, 0), (2, 0)]), // C1
            biff5_label(1, 2, 0, &sjis_next),                     // C2
        ];
        let xls = build_biff5_cfb(932, &globals, &[(b"Sheet1", cells)]);
        assert_eq!(cell_text_of(&xls, 0, 0, 2).as_deref(), Some("あいう"), "C1 RSTRING preserved");
        assert_eq!(cell_text_of(&xls, 0, 1, 2).as_deref(), Some("次のセル"), "following cell preserved");
    }

    #[test]
    fn issue423_t02_label_uses_cell_font_charset_cyrillic() {
        let globals = vec![
            (0x0031, biff5_font(0, b"Arial")),
            (0x0031, biff5_font(204, b"Arial Cyr")),
            (0x00E0, biff5_xf(0)),
            (0x00E0, biff5_xf(1)),
        ];
        let xls = build_biff5_cfb(932, &globals, &[(b"Sheet1", vec![biff5_label(0, 2, 1, &[0xDF, 0xF4])])]);
        assert_eq!(cell_text_of(&xls, 0, 0, 2).as_deref(), Some("Яф"));
    }

    #[test]
    fn issue423_t03_rstring_uses_cell_font_charset_cyrillic() {
        let globals = vec![
            (0x0031, biff5_font(0, b"Arial")),
            (0x0031, biff5_font(204, b"Arial Cyr")),
            (0x00E0, biff5_xf(0)),
            (0x00E0, biff5_xf(1)),
        ];
        let xls = build_biff5_cfb(932, &globals, &[(b"Sheet1", vec![biff5_rstring(0, 2, 1, &[0xDF, 0xF4], &[(0, 1)])])]);
        assert_eq!(cell_text_of(&xls, 0, 0, 2).as_deref(), Some("Яф"));
    }

    #[test]
    fn issue423_t04_formula_string_uses_cell_font_charset() {
        let globals = vec![
            (0x0031, biff5_font(0, b"Arial")),
            (0x0031, biff5_font(204, b"Arial Cyr")),
            (0x00E0, biff5_xf(0)),
            (0x00E0, biff5_xf(1)),
        ];
        let xls = build_biff5_cfb(932, &globals, &[(b"Sheet1", biff5_formula_string(0, 2, 1, &[0xDF, 0xF4]))]);
        assert_eq!(cell_text_of(&xls, 0, 0, 2).as_deref(), Some("Яф"));
    }

    #[test]
    fn issue423_t05_font_index_4_gap_is_honored() {
        // 6 FONT records: BIFF indices 0, 1, 2, 3, [4 skipped], 5 (charset 204), 6 (charset 128).
        let sjis_jp = encoding_rs::SHIFT_JIS.encode("日本語").0;
        let globals = vec![
            (0x0031, biff5_font(0, b"F0")),
            (0x0031, biff5_font(0, b"F1")),
            (0x0031, biff5_font(0, b"F2")),
            (0x0031, biff5_font(0, b"F3")),
            (0x0031, biff5_font(204, b"F5")),
            (0x0031, biff5_font(128, b"F6")),
            (0x00E0, biff5_xf(5)), // XF 0 -> font 5 (Cyrillic)
            (0x00E0, biff5_xf(6)), // XF 1 -> font 6 (Shift_JIS)
        ];
        let cells = vec![
            biff5_label(0, 0, 0, &[0xDF, 0xF4]),
            biff5_label(0, 1, 1, &sjis_jp),
        ];
        let xls = build_biff5_cfb(1252, &globals, &[(b"Sheet1", cells)]);
        assert_eq!(cell_text_of(&xls, 0, 0, 0).as_deref(), Some("Яф"), "font 5 (Cyrillic)");
        assert_eq!(cell_text_of(&xls, 0, 0, 1).as_deref(), Some("日本語"), "font 6 (Shift_JIS)");
    }

    #[test]
    fn issue423_t06_charset_zero_and_default_fall_back_to_book_codepage() {
        let sjis_jp = encoding_rs::SHIFT_JIS.encode("日本語").0;
        let globals = vec![
            (0x0031, biff5_font(0, b"F0")), // ANSI_CHARSET
            (0x0031, biff5_font(1, b"F1")), // DEFAULT_CHARSET
            (0x00E0, biff5_xf(0)),
            (0x00E0, biff5_xf(1)),
        ];
        let cells = vec![biff5_label(0, 0, 0, &sjis_jp), biff5_label(0, 1, 1, &sjis_jp)];
        let xls = build_biff5_cfb(932, &globals, &[(b"Sheet1", cells)]);
        assert_eq!(cell_text_of(&xls, 0, 0, 0).as_deref(), Some("日本語"));
        assert_eq!(cell_text_of(&xls, 0, 0, 1).as_deref(), Some("日本語"));
    }

    #[test]
    fn issue423_t07_charset_and_codepage_table_coverage() {
        let cases: &[(u8, &[u8], &str)] = &[
            (77, &[0x80, 0x8E], "Äé"),                  // Mac Roman
            (128, &[0x82, 0xA0], "あ"),                 // Shift_JIS (932)
            (129, &[0xB0, 0xA1], "가"),                 // EUC-KR (949)
            (134, &[0xD6, 0xD0], "中"),                 // GBK (936)
            (136, &[0xA4, 0xA4], "中"),                 // Big5 (950)
            (161, &[0xC1, 0xE1], "Αα"),                 // Greek (1253)
            (162, &[0xD0, 0xFD], "Ğı"),                 // Turkish (1254)
            (163, &[0xC3, 0xE3], "Ăă"),                 // Vietnamese (1258)
            (177, &[0xE0, 0xE1], "אב"),                 // Hebrew (1255)
            (178, &[0xC7, 0xC8], "اب"),                 // Arabic (1256)
            (186, &[0xC0, 0xE0], "Ąą"),                 // Baltic (1257)
            (204, &[0xDF, 0xF4], "Яф"),                 // Cyrillic (1251)
            (222, &[0xA1, 0xA2], "กข"),                 // Thai (874)
            (238, &[0xC8, 0xE8], "Čč"),                 // Central European (1250)
        ];
        for &(charset, bytes, expected) in cases {
            let globals = vec![(0x0031, biff5_font(charset, b"Font")), (0x00E0, biff5_xf(0))];
            let xls = build_biff5_cfb(1252, &globals, &[(b"S", vec![biff5_label(0, 0, 0, bytes)])]);
            assert_eq!(cell_text_of(&xls, 0, 0, 0).as_deref(), Some(expected), "charset={charset}");
        }
        // CODEPAGE 866 (IBM866), 874 (Windows-874), 32768 (Macintosh)
        for &(cp, bytes, expected) in &[
            (866u16, &[0x80u8, 0xA0][..], "Аа"),
            (874u16, &[0xA1u8, 0xA2][..], "กข"),
            (32768u16, &[0x80u8, 0x8E][..], "Äé"),
        ] {
            let globals = vec![(0x0031, biff5_font(0, b"Font")), (0x00E0, biff5_xf(0))];
            let xls = build_biff5_cfb(cp, &globals, &[(b"S", vec![biff5_label(0, 0, 0, bytes)])]);
            assert_eq!(cell_text_of(&xls, 0, 0, 0).as_deref(), Some(expected), "codepage={cp}");
        }
    }

    #[test]
    fn issue423_t08_untouched_cells_sheets_and_biff8_regression() {
        let sjis_jp = encoding_rs::SHIFT_JIS.encode("日本語").0;
        let sjis_rstr = encoding_rs::SHIFT_JIS.encode("書式付き").0;
        let sjis_sheet = encoding_rs::SHIFT_JIS.encode("売上シート").0;
        let sjis_fmt = encoding_rs::SHIFT_JIS.encode("#,##0\"円\"").0;
        let mut xf_fmt = biff5_xf(0);
        xf_fmt[2..4].copy_from_slice(&164u16.to_le_bytes());
        let globals = vec![
            (0x0031, biff5_font(0, b"Arial")),
            (0x0031, biff5_font(204, b"Arial Cyr")),
            (0x041E, biff5_format(164, &sjis_fmt)),
            (0x00E0, biff5_xf(0)),
            (0x00E0, biff5_xf(1)),
            (0x00E0, xf_fmt),
        ];
        let cells = vec![
            biff5_label(0, 0, 0, &sjis_jp),
            biff5_label(0, 1, 1, &[0xDF, 0xF4]),
            biff5_number(0, 2, 2, 42.0),
            biff5_rstring(0, 3, 0, &sjis_rstr, &[(0, 0)]),
        ];
        let xls = build_biff5_cfb(932, &globals, &[(&sjis_sheet, cells)]);
        let xlsx = crate::xls::to_xlsx(&xls).expect("to_xlsx");
        let zip = crate::zip::Archive::new(&xlsx).expect("zip");
        let wb = String::from_utf8(zip.read("xl/workbook.xml").unwrap().unwrap()).unwrap();
        let styles = String::from_utf8(zip.read("xl/styles.xml").unwrap().unwrap()).unwrap();
        assert!(wb.contains("売上シート"), "sheet name kept: {wb}");
        assert!(styles.contains("円"), "format kept: {styles}");
        let pres = crate::read(&xls).expect("read");
        let s = sheet_of(&pres, 0);
        assert_eq!(s.cell(0, 0).map(|c| c.text.as_str()), Some("日本語"));
        assert_eq!(s.cell(0, 1).map(|c| c.text.as_str()), Some("Яф"));
        assert_eq!(s.cell(0, 2).map(|c| c.text.as_str()), Some("42円"));
        assert_eq!(s.cell(0, 3).map(|c| c.text.as_str()), Some("書式付き"));
    }

    #[test]
    fn issue423_t09_edge_empty_truncated_and_out_of_range_indices() {
        let sjis_jp = encoding_rs::SHIFT_JIS.encode("日本語").0;
        // (e) Short FONT (< 14 bytes) and short XF (< 2 bytes), plus FONT 0..3 and XF pointing to gap font 4 & out-of-range font 99.
        let globals = vec![
            (0x0031, vec![0u8; 6]),          // short FONT 0
            (0x0031, biff5_font(0, b"F1")),
            (0x0031, biff5_font(0, b"F2")),
            (0x0031, biff5_font(0, b"F3")),
            (0x00E0, vec![0u8; 1]),          // XF 0: short (< 2 bytes)
            (0x00E0, biff5_xf(4)),           // XF 1: gap font index 4
            (0x00E0, biff5_xf(99)),          // XF 2: out-of-range font index 99
        ];
        // (a) empty RSTRING (cch=0, crun=0), (b) truncated RSTRING (cch=50 > data), (c) XF 999 out-of-range, (d) XF 1 (font 4) & XF 2 (font 99)
        let mut trunc_rstring = Vec::new();
        trunc_rstring.extend_from_slice(&1u16.to_le_bytes()); // row 1
        trunc_rstring.extend_from_slice(&0u16.to_le_bytes()); // col 0
        trunc_rstring.extend_from_slice(&0u16.to_le_bytes()); // xf 0
        trunc_rstring.extend_from_slice(&50u16.to_le_bytes()); // declared cch=50, only 4 bytes follow
        trunc_rstring.extend_from_slice(&sjis_jp[..4]);
        let cells = vec![
            biff5_rstring(0, 0, 0, &[], &[]),            // (a) empty RSTRING
            (0x00D6, trunc_rstring),                     // (b) truncated RSTRING
            biff5_label(2, 0, 999, &sjis_jp),            // (c) out-of-range XF
            biff5_label(3, 0, 1, &sjis_jp),              // (d) gap font 4
            biff5_label(4, 0, 2, &sjis_jp),              // (d) out-of-range font 99
        ];
        let xls = build_biff5_cfb(932, &globals, &[(b"Edge", cells)]);
        let pres = crate::read(&xls).expect("edge BIFF5 reads without panic");
        let s = sheet_of(&pres, 0);
        assert_eq!(s.cell(0, 0).map(|c| c.text.as_str()).unwrap_or(""), "");
        assert_eq!(s.cell(1, 0).map(|c| c.text.as_str()), Some("日本"), "truncated RSTRING decodes available bytes safely");
        assert_eq!(s.cell(2, 0).map(|c| c.text.as_str()), Some("日本語"));
        assert_eq!(s.cell(3, 0).map(|c| c.text.as_str()), Some("日本語"));
        assert_eq!(s.cell(4, 0).map(|c| c.text.as_str()), Some("日本語"));
    }

    #[test]
    fn issue423_t10_multi_sheet_biff5_rstring_and_bof_offsets() {
        let sjis_s1 = encoding_rs::SHIFT_JIS.encode("シート1書式").0;
        let sjis_s2 = encoding_rs::SHIFT_JIS.encode("シート2書式").0;
        let globals = vec![
            (0x0031, biff5_font(0, b"Arial")),
            (0x0031, biff5_font(204, b"Arial Cyr")),
            (0x00E0, biff5_xf(0)),
            (0x00E0, biff5_xf(1)),
        ];
        let s1 = vec![biff5_rstring(0, 0, 0, &sjis_s1, &[(0, 0)]), biff5_label(1, 0, 1, &[0xDF, 0xF4])];
        let s2 = vec![biff5_rstring(0, 0, 0, &sjis_s2, &[(0, 0)]), biff5_label(1, 0, 1, &[0xDF, 0xF4])];
        let xls = build_biff5_cfb(932, &globals, &[(b"One", s1), (b"Two", s2)]);
        assert_eq!(cell_text_of(&xls, 0, 0, 0).as_deref(), Some("シート1書式"));
        assert_eq!(cell_text_of(&xls, 0, 1, 0).as_deref(), Some("Яф"));
        assert_eq!(cell_text_of(&xls, 1, 0, 0).as_deref(), Some("シート2書式"));
        assert_eq!(cell_text_of(&xls, 1, 1, 0).as_deref(), Some("Яф"));
    }

    #[test]
    fn issue423_t11_open_and_save_as_xlsx_roundtrip() {
        let sjis_aiu = encoding_rs::SHIFT_JIS.encode("あいう").0;
        let globals = vec![
            (0x0031, biff5_font(0, b"Arial")),
            (0x0031, biff5_font(204, b"Arial Cyr")),
            (0x00E0, biff5_xf(0)),
            (0x00E0, biff5_xf(1)),
        ];
        let cells = vec![
            biff5_rstring(0, 2, 0, &sjis_aiu, &[(0, 0), (2, 0)]),
            biff5_rstring(1, 2, 1, &[0xDF, 0xF4], &[(0, 1)]),
        ];
        let xls = build_biff5_cfb(932, &globals, &[(b"Sheet1", cells)]);
        let opened = crate::save::open(xls).expect("save::open BIFF5");
        let s0 = sheet_of(&opened.presentation, 0);
        assert_eq!(s0.cell(0, 2).map(|c| c.text.as_str()), Some("あいう"));
        assert_eq!(s0.cell(1, 2).map(|c| c.text.as_str()), Some("Яф"));
        let saved = opened.source.save(&opened.presentation, crate::save::SaveOptions::default()).expect("save as xlsx");
        let reopened = crate::read(&saved).expect("reopen saved xlsx");
        let s1 = sheet_of(&reopened, 0);
        assert_eq!(s1.cell(0, 2).map(|c| c.text.as_str()), Some("あいう"));
        assert_eq!(s1.cell(1, 2).map(|c| c.text.as_str()), Some("Яф"));
    }
}
