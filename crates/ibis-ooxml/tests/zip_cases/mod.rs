// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The broken zips of GitHub issue #374 (`tasks/doc/test-design/issue-374.md`, V01 to V16), shared by the tests of `ibis_ooxml::zip` (`zip_bounds.rs`) and of the readers in
//! ibis-formats (`ibis-formats/tests/zip_bounds_formats.rs`).
#![allow(dead_code)]

use ibis_ooxml::zip::{EntryMeta, Writer};

const CENTRAL: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const END: [u8; 4] = [0x50, 0x4b, 0x05, 0x06];

/// The package of the issue: `[Content_Types].xml` and `_rels/.rels`.
pub fn two_entries() -> Vec<u8> {
    let mut w = Writer::new();
    w.add("[Content_Types].xml", EntryMeta::new(), br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#).unwrap();
    w.add("_rels/.rels", EntryMeta::new(), br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"/>"#).unwrap();
    w.finish().unwrap()
}

pub fn end_of(zip: &[u8]) -> usize {
    zip.windows(4).rposition(|w| w == END).unwrap()
}

pub fn centrals(zip: &[u8]) -> Vec<usize> {
    let end = end_of(zip);
    let at = u32::from_le_bytes(zip[end + 16..end + 20].try_into().unwrap()) as usize;
    let mut out = Vec::new();
    let mut p = at;
    while p + 46 <= end && zip[p..p + 4] == CENTRAL {
        out.push(p);
        let len = |o: usize| u16::from_le_bytes(zip[p + o..p + o + 2].try_into().unwrap()) as usize;
        p += 46 + len(28) + len(30) + len(32);
    }
    out
}

pub fn put16(zip: &mut [u8], at: usize, v: u16) {
    zip[at..at + 2].copy_from_slice(&v.to_le_bytes());
}

pub fn put32(zip: &mut [u8], at: usize, v: u32) {
    zip[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

/// The broken zips V01 to V16 of `good` (name, bytes).
pub fn broken(good: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut case = |name: &str, f: &dyn Fn(&mut Vec<u8>)| {
        let mut z = good.to_vec();
        f(&mut z);
        out.push((name.to_string(), z));
    };
    let cs = centrals(good);
    let (first, last) = (cs[0], *cs.last().unwrap());
    let end = end_of(good);
    let len = good.len() as u32;
    for (v, at) in [("V01 extra", 30), ("V02 comment", 32), ("V03 name", 28)] {
        for val in [0xfff0u16, 0xffff] {
            case(&format!("{v} of the last record = {val:#x}"), &|z| put16(z, last + at, val));
            case(&format!("V04 {v} of the first record = {val:#x}"), &|z| put16(z, first + at, val));
        }
    }
    for val in [len, len + 100, end as u32 + 1, 0xffff_fffe] {
        case(&format!("V05 central at {val:#x}"), &|z| put32(z, end + 16, val));
    }
    for val in [0u32, len * 2, len - end as u32 + 40] {
        case(&format!("V06 central size {val:#x}"), &|z| put32(z, end + 12, val));
    }
    for val in [0u16, 1, 3, 0xfffe] {
        case(&format!("V07 count {val}"), &|z| {
            put16(z, end + 8, val);
            put16(z, end + 10, val);
        });
    }
    case("V08 comment length past the end", &|z| put16(z, end + 20, 40));
    case("V08 end record cut", &|z| z.truncate(end + 15));
    for val in [len, len - 10, end as u32, first as u32, 0xffff_ffff] {
        case(&format!("V09 local header at {val:#x}"), &|z| put32(z, last + 42, val));
    }
    for (what, at) in [("name", 26usize), ("extra", 28)] {
        case(&format!("V10 local {what} length 0xffff"), &|z| {
            let local = u32::from_le_bytes(z[last + 42..last + 46].try_into().unwrap()) as usize;
            put16(z, local + at, 0xffff);
        });
    }
    for val in [len, 0xffff_ffff] {
        case(&format!("V11 compressed size {val:#x}"), &|z| put32(z, last + 20, val));
    }
    case("V11 size 0xffffffff", &|z| put32(z, last + 24, 0xffff_ffff));
    case("V12 descriptor flag, the data ends at the end", &|z| {
        let flags = u16::from_le_bytes(z[last + 8..last + 10].try_into().unwrap()) | 8;
        put16(z, last + 8, flags);
    });
    case("V13 two records name one local header", &|z| {
        let local = u32::from_le_bytes(z[first + 42..first + 46].try_into().unwrap());
        put32(z, last + 42, local);
    });
    case("V13 the data runs into the central directory", &|z| {
        let local = u32::from_le_bytes(z[last + 42..last + 46].try_into().unwrap()) as usize;
        let reach = (first - local) as u32 + 10;
        put32(z, last + 20, reach);
    });
    case("V14 the same name twice", &|z| {
        let n = u16::from_le_bytes(z[first + 28..first + 30].try_into().unwrap()) as usize;
        let name = z[first + 46..first + 46 + n].to_vec();
        let m = u16::from_le_bytes(z[last + 28..last + 30].try_into().unwrap()) as usize;
        let k = n.min(m);
        z[last + 46..last + 46 + k].copy_from_slice(&name[..k]);
    });
    case("V15 unknown method", &|z| put16(z, last + 10, 99));
    case("V15 CRC wrong", &|z| put32(z, last + 16, 0xdead_beef));
    // V16: data before the zip, then V01, V05, V09.
    let mut prefixed = b"MZ self-extracting program ".repeat(8);
    prefixed.extend_from_slice(good);
    let shift = prefixed.len() - good.len();
    for (name, at, val) in [("V16 + V01", last + 30, None), ("V16 + V05", end + 16, Some(0xffff_fff0u32)), ("V16 + V09", last + 42, Some(0xffff_fff0u32))] {
        let mut z = prefixed.clone();
        match val {
            None => put16(&mut z, shift + at, 0xfff0),
            Some(v) => put32(&mut z, shift + at, v),
        }
        out.push((name.to_string(), z));
    }
    out
}


/// V19 (R6): the end record says the central directory is at 0xffffffc0 and is 0xffff long, so that the place plus the length passes 32 bits (where `usize` is 32 bits, the web version).
pub fn v19(good: &[u8]) -> Vec<u8> {
    let mut z = good.to_vec();
    let end = end_of(&z);
    put32(&mut z, end + 16, 0xffff_ffc0);
    put32(&mut z, end + 12, 0xffff);
    z
}
