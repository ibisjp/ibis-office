// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Sheet records that name the same sheet part again do not convert it again (#344): a binary workbook of a few hundred sheet records over one large sheet part opens at once.
use ibis_ooxml::zip::{EntryMeta, Writer};
use std::time::Instant;

fn utf16(text: &str) -> Vec<u8> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut out = (units.len() as u32).to_le_bytes().to_vec();
    out.extend(units.iter().flat_map(|u| u.to_le_bytes()));
    out
}

/// BrtBundleSh (record 156): the state, the tab id, the relationship id and the name.
fn sheet_record(tab: u32, rel: &str, name: &str) -> Vec<u8> {
    let mut data = 0u32.to_le_bytes().to_vec();
    data.extend(tab.to_le_bytes());
    data.extend(utf16(rel));
    data.extend(utf16(name));
    let mut record = vec![0x9C, 0x01, data.len() as u8];
    record.extend(data);
    record
}

fn workbook(records: usize, sheet_bytes: usize) -> Vec<u8> {
    let mut book = Vec::new();
    for i in 0..records {
        book.extend(sheet_record(i as u32 + 1, "rId1", &format!("S{i}")));
    }
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.bin"/></Relationships>"#;
    let mut zip = Writer::new();
    zip.add("xl/workbook.bin", EntryMeta::default(), &book).unwrap();
    zip.add("xl/_rels/workbook.bin.rels", EntryMeta::default(), rels.as_bytes()).unwrap();
    // Empty records (id 0, no data), as many as fill `sheet_bytes`.
    zip.add("xl/worksheets/sheet1.bin", EntryMeta::default(), &vec![0u8; sheet_bytes]).unwrap();
    zip.finish().unwrap()
}

#[test]
fn many_records_over_one_sheet_part_convert_it_once() {
    let data = workbook(800, 1 << 20);
    assert!(data.len() < 100_000, "the file is small: {} bytes", data.len());
    let start = Instant::now();
    let _ = ibis_formats::read(&data);
    let took = start.elapsed().as_secs_f32();
    assert!(took < 3.0, "the sheet part is converted once, not 800 times: {took} s");
}
