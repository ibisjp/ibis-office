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
        10000 => encoding_rs::MACINTOSH,
        _ => encoding_rs::WINDOWS_1252,
    }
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
    let mut pending_string: Option<(u16, u16, u16)> = None;
    for (index, r) in recs.iter().enumerate() {
        let d = r.data;
        if r.id == 0x0809 && index > 0 {
            new_bof_at.insert(offsets[index], out.bytes.len());
        }
        let in_globals = index < first_sheet;
        match r.id {
            0x0809 => {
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
            0x000A | 0x0022 | 0x0092 => out.record(r.id, d),
            0x0031 if in_globals => {
                let cch = d.get(14).copied().unwrap_or(0) as usize;
                let name = text(d.get(15..15 + cch).unwrap_or(&[]));
                let mut b = d.get(..14.min(d.len())).unwrap_or(&[]).to_vec();
                // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
                b.resize(14, 0);
                b.extend_from_slice(&unicode_text(&name, false));
                out.record(0x0031, &b);
            }
            0x041E if in_globals => {
                let cch = d.get(2).copied().unwrap_or(0) as usize;
                let code = text(d.get(3..3 + cch).unwrap_or(&[]));
                let mut b = d.get(..2).unwrap_or(&[0, 0]).to_vec();
                b.extend_from_slice(&unicode_text(&code, true));
                out.record(0x041E, &b);
            }
            0x00E0 if in_globals => {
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
                let name = text(d.get(7..7 + cch).unwrap_or(&[]));
                sheet_fields.push((out.bytes.len() + 4, u32_at(d, 0).unwrap_or(0) as usize));
                // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
                let mut b = vec![0; 4];
                b.push(d.get(4).copied().unwrap_or(0));
                b.push(d.get(5).copied().unwrap_or(0));
                b.extend_from_slice(&unicode_text(&name, false));
                out.record(0x0085, &b);
            }
            _ if in_globals => {}
            0x0204 => {
                if let (Some(n), Some(head)) = (u16_at(d, 6), d.get(..6)) {
                    let s = text(d.get(8..8 + n as usize).unwrap_or(&[]));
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
                    let s = text(d.get(2..2 + n).unwrap_or(&[]));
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
}
