// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #375 (`tasks/doc/test-design/issue-375-oasys.md`): the reader on bytes made here (no third party's document), and on the public originals when they
//! are in `test/github-issue/375/real/` (not in the repository).

use super::*;
use super::sample::{ascii, oa2, oa2_text, online};

/// T01 T02 T06: the lines, the page break, half-width ASCII kept half-width, a full-width space, the end of a line, and a code no table has as U+FFFD
/// counted.
#[test]
fn online_text_pages_and_unsupported_codes() {
    let data = online(20, &[
        (vec![[0x46, 0x7c], [0x4b, 0x5c], [0x2f, 0x24], [0x30, 0x21]], true),
        (vec![ascii(b'A', b'B'), ascii(b'C', b'_'), [0x29, 0x49], [0x2f, 0x22], [0x30, 0x21]], false),
    ]);
    let text = read(&data).expect("read");
    assert_eq!(text.form, OasysForm::Online);
    assert_eq!(text.pages, vec![vec!["日本\u{3000}亜".to_string()], vec!["ABC\u{fffd}".to_string()]]);
    assert_eq!(text.unsupported, 1);
    let opened = open(&text).expect("a document");
    let flow = opened.presentation.flow.expect("flow");
    assert_eq!(flow.body.len(), 2);
    assert!(matches!(&flow.body[1], Block::Paragraph(p) if p.page_break_before), "the second page starts with a break");
}

/// The JIS X 0208 table is Unicode's: its first and last codes, and a row it leaves empty.
#[test]
fn jis_codes_are_unicodes_table() {
    assert_eq!(jis0208(0x21, 0x21), Some('\u{3000}'));
    assert_eq!(jis0208(0x30, 0x21), Some('亜'));
    assert_eq!(jis0208(0x74, 0x26), Some('熙'));
    assert_eq!(jis0208(0x29, 0x21), None, "row 9 is not JIS X 0208");
}

/// T03 T04 T05 T06: CP932 with half-width kana, CRLF, the end of file, a character split between records, the frame's eight codes as real files have
/// them, and a code with no character.
#[test]
fn oa2_text_frames_and_a_split_character() {
    let t = oa2_text();
    let split = t.iter().position(|&b| b == 0x93).expect("日") + 1;
    let text = read(&oa2(&t, split)).expect("read");
    assert_eq!(text.form, OasysForm::Win);
    assert_eq!(text.pages, vec![vec!["┌─┐".to_string(), "│日本ｵｱｼｽABC│".into(), "└─┘".into(), "\u{fffd}Z".into()]]);
    assert_eq!(text.unsupported, 1);
}

/// T40 T41: damaged files end with an error, never a panic: cut short, a length past the end, no end of file, empty, the signature only; and 10,000
/// changes of one to eight bytes of both forms.
#[test]
fn damaged_files_are_refused_without_a_panic() {
    let good_oa2 = oa2(&oa2_text(), 4);
    let good_online = online(20, &[(vec![[0x46, 0x7c]], false)]);
    assert!(read(&good_oa2[..good_oa2.len() - 1]).is_err());
    let mut long = good_oa2.clone();
    long[10..12].copy_from_slice(&u16::MAX.to_be_bytes());
    assert_eq!(read(&long), Err(OasysError::Damaged));
    let no_eof = oa2(&oa2_text()[..oa2_text().len() - 1], 4);
    assert_eq!(read(&no_eof), Err(OasysError::Damaged));
    assert_eq!(read(&[]), Err(OasysError::NotOasys));
    assert_eq!(read(&[0xf0, 0xf2, 0x00, 0xd6, 0xc1]), Err(OasysError::Damaged));
    assert_eq!(read(&good_oa2[..8]), Err(OasysError::Damaged));
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for round in 0..10_000 {
        let mut data = if round % 2 == 0 { good_oa2.clone() } else { good_online.clone() };
        for _ in 0..(next() % 8 + 1) {
            let at = (next() as usize) % data.len();
            match next() % 3 {
                0 => data[at] = next() as u8,
                1 => data.truncate(at.max(1)),
                _ => data.insert(at, next() as u8),
            }
        }
        let _ = read(&data);
    }
}

/// T42: a file past the limit is refused as too large.
#[test]
fn past_the_limit_is_too_large() {
    let mut data = vec![0u8; MAX_FILE + 1];
    data[..5].copy_from_slice(&[0xf0, 0xf2, 0x00, 0xd6, 0xc1]);
    assert_eq!(read(&data), Err(OasysError::TooLarge));
}

/// T35 T36: other files are not OASYS whatever their name: a ZIP (a .docx), text, random bytes; OASYS's bytes are, whatever their name.
#[test]
fn only_the_bytes_say_oasys() {
    assert!(!is_oasys(b"PK\x03\x04rest of a docx"));
    assert_eq!(read(b"PK\x03\x04rest of a docx"), Err(OasysError::NotOasys));
    assert_eq!(read(b"plain text\r\n"), Err(OasysError::NotOasys));
    assert!(is_oasys(&oa2(&oa2_text(), 4)));
    assert!(is_oasys(&online(20, &[(vec![[0x46, 0x7c]], false)])));
    assert!(is_extension("OA2") && is_extension("oas") && !is_extension("bin"));
}

/// T08: the public originals (TONAMI Software Group's prty001.oa2 and prty002.oa2, not redistributed), when they are in `test/github-issue/375/real/`:
/// the number of lines before the end of file the prototype records, and the frame closed on every line it spans (the count of U+FFFD is printed).
#[test]
fn the_public_originals_when_they_are_here() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/github-issue/375/real");
    for (name, lines) in [("prty001.oa2", 25), ("prty002.oa2", 46)] {
        let Ok(data) = std::fs::read(dir.join(name)) else {
            eprintln!("#375 T08: {name} is not here (no material)");
            continue;
        };
        let text = read(&data).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let page = &text.pages[0];
        assert_eq!(page.len(), lines, "{name}");
        let framed: Vec<&String> = page.iter().filter(|l| l.contains('│') || l.contains('┌') || l.contains('└')).collect();
        // The top line of prty002.oa2 has `EF AF B1 37 45` after the corner (an `EF` sequence of a length not known): shown as U+FFFD and the bytes after.
        assert!(framed.first().is_some_and(|l| l.starts_with('┌') && l.contains('┐')), "{name}: {:?}", framed.first());
        assert!(framed.last().is_some_and(|l| l.starts_with('└') && l.ends_with('┘')), "{name}: {:?}", framed.last());
        assert!(framed[1..framed.len() - 1].iter().all(|l| l.starts_with('│') && l.ends_with('│')), "{name}");
        eprintln!("#375 T08: {name}: {} lines, {} unsupported", page.len(), text.unsupported);
    }
}

/// T90 (part): every list of the extensions the app opens has `oas` and `oa2` (`Kind`, the file dialog, the OS's document types, Linux's MIME), and
/// none names `.bin`, which opens only by its bytes (D3 A). The plists and the Linux files are checked against these lists by `document_types`' tests.
#[test]
fn every_list_has_the_extensions() {
    for ext in ["oas", "oa2"] {
        assert!(is_extension(ext), "{ext}");
        assert!(crate::Kind::OPENABLE_EXTENSIONS.contains(&ext), "{ext}");
        assert!(matches!(crate::Kind::from_extension(ext), Some(crate::Kind::Document)), "{ext}");
        assert!(crate::document_types::group_of(ext).is_some(), "{ext}");
        assert!(!crate::document_types::linux_mimes(ext).is_empty(), "{ext}");
    }
    assert!(!is_extension("bin"));
    assert!(crate::document_types::group_of("bin").is_none());
    assert!(!crate::Kind::OPENABLE_EXTENSIONS.contains(&"bin"));
}
