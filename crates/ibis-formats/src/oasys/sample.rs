// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Small OASYS files made here, of no third party's bytes (#375, the design's M1): for the reader's tests and the app's scenarios, which open them as a
//! user would.

use super::{BLOCK_BYTES, BODY_OFFSET, COLUMNS_OFFSET, LINE_ATTRIBUTES};

/// An OASYS online file of `columns` columns whose records are `lines` (the two bytes of each column, and whether the line ends a page).
// limit-ok: a test builds its own small file
pub fn online(columns: usize, lines: &[(Vec<[u8; 2]>, bool)]) -> Vec<u8> {
    let mut data = vec![0u8; BODY_OFFSET];
    data[..5].copy_from_slice(&[0xf0, 0xf2, 0x00, 0xd6, 0xc1]);
    data[COLUMNS_OFFSET] = columns as u8;
    data[COLUMNS_OFFSET + 1] = columns as u8;
    let record = columns * 2 + LINE_ATTRIBUTES;
    let per_block = BLOCK_BYTES / record;
    for chunk in lines.chunks(per_block) {
        let mut block = vec![0u8; BLOCK_BYTES];
        for (i, (cells, page_break)) in chunk.iter().enumerate() {
            let at = i * record;
            for (j, cell) in cells.iter().enumerate() {
                block[at + j * 2..at + j * 2 + 2].copy_from_slice(cell);
            }
            if *page_break {
                block[at + columns * 2] = 0x81;
            }
        }
        data.extend(block);
    }
    data
}

/// Two half-width characters in one column.
pub fn ascii(a: u8, b: u8) -> [u8; 2] {
    [a, b | 0x80]
}

/// An `.oa2` of a formats section and a text section split in two records inside a CP932 character.
pub fn oa2(text: &[u8], split: usize) -> Vec<u8> {
    let mut data = vec![0xf1, 0x10, 0x80, 0x00];
    let section = |name: &[u8], payload: &[&[u8]]| {
        let mut s = vec![0xf7, 0x7e, 0x80, 0x00];
        let mut descriptor = vec![0xf4, 0x00, 0x00, name.len() as u8];
        descriptor.extend(name);
        s.extend([0xf1, 0x11]);
        s.extend((descriptor.len() as u16).to_be_bytes());
        s.extend(descriptor);
        s.extend([0xf1, 0x04, 0x80, 0x00]);
        for p in payload {
            s.extend([0xf0, 0x04]);
            s.extend((p.len() as u16).to_be_bytes());
            s.extend(*p);
        }
        s.extend([0xf0, 0x00, 0x00, 0x00]);
        s
    };
    data.extend(section(&[0x31, 0xd6, 0xc1, 0xe2, 0xf2, 0xc6, 0xd4, 0xe3, 0x40], &[&[0u8; 8]]));
    data.extend(section(&[0x35, 0xc4, 0xd6, 0xe2, 0xe3, 0xe7, 0xe3, 0x40, 0x40], &[&text[..split], &text[split..]]));
    data
}

/// A text of the frame's eight codes, CP932 with half-width kana, a code with no character, CRLF and the end of file.
pub fn oa2_text() -> Vec<u8> {
    let mut t = Vec::new();
    t.extend([0xfc, 0xa3, 0xfc, 0x9f, 0xfc, 0xa4, b'\r', b'\n']);
    t.extend([0xfc, 0xa1, 0x93, 0xfa, 0x96, 0x7b, 0xb5, 0xb1, 0xbc, 0xbd, b'A', b'B', b'C', 0xfc, 0xa2, b'\r', b'\n']);
    t.extend([0xfc, 0xa5, 0xfc, 0xa0, 0xfc, 0xa6, b'\r', b'\n']);
    t.extend([0xef, 0xa2, b'Z', b'\r', b'\n', 0x1a]);
    t
}
