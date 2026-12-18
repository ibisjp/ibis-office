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

// ============================================================================
// K0255 (`tasks/doc/test-design/K0255-oasys-garbled.md`, T1–T12)
// ============================================================================

/// Helper to build a valid `.oa2` container from raw `5DOSTXT` payload bytes (without trailing `0x1A`),
/// split across multiple `F0 04` chunks at `splits`.
fn oa2_with_splits(body_no_eof: &[u8], splits: &[usize]) -> Vec<u8> {
    let mut full = body_no_eof.to_vec();
    full.push(0x1a);
    let mut chunks: Vec<&[u8]> = Vec::new();
    let mut prev = 0usize;
    for &s in splits {
        let cut = s.min(full.len());
        if cut > prev {
            chunks.push(&full[prev..cut]);
            prev = cut;
        }
    }
    if prev < full.len() {
        chunks.push(&full[prev..]);
    }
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
    data.extend(section(&[0x35, 0xc4, 0xd6, 0xe2, 0xe3, 0xe7, 0xe3, 0x40, 0x40], &chunks));
    data
}

/// K0255 T1 (R1): Thin box-drawing codes `EE 81`..`EE 8B` decode to Unicode box drawing, never CP932 kanji.
#[test]
fn k0255_t01_oa2_thin_box_drawing_ee81_to_ee8b() {
    let mut body = Vec::new();
    // ┌─┬─┐
    body.extend([0xee, 0x81, 0xee, 0x85, 0xee, 0x89, 0xee, 0x85, 0xee, 0x82, b'\r', b'\n']);
    // │あ│い│  (CP932: あ=82 A0, い=82 A2)
    body.extend([0xee, 0x86, 0x82, 0xa0, 0xee, 0x86, 0x82, 0xa2, 0xee, 0x86, b'\r', b'\n']);
    // ├─┼─┤
    body.extend([0xee, 0x88, 0xee, 0x85, 0xee, 0x8b, 0xee, 0x85, 0xee, 0x8a, b'\r', b'\n']);
    // │う│え│  (CP932: う=82 A4, え=82 A6)
    body.extend([0xee, 0x86, 0x82, 0xa4, 0xee, 0x86, 0x82, 0xa6, 0xee, 0x86, b'\r', b'\n']);
    // └─┴─┘
    body.extend([0xee, 0x83, 0xee, 0x85, 0xee, 0x87, 0xee, 0x85, 0xee, 0x84, b'\r', b'\n']);

    let text = read(&oa2_with_splits(&body, &[])).expect("read");
    assert_eq!(text.unsupported, 0);
    assert_eq!(
        text.pages[0],
        vec!["┌─┬─┐", "│あ│い│", "├─┼─┤", "│う│え│", "└─┴─┘"]
    );
    let opened = open(&text).expect("open");
    let flow = opened.presentation.flow.expect("flow");
    let joined: String = flow
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p.text()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    for garbled in ['﨟', '薰', '蘒', '﨡', '蠇', '裵', '訒', '訷', '詹', '誧', '誾'] {
        assert!(!joined.contains(garbled), "garbled kanji {garbled} found in:\n{joined}");
    }
}

/// K0255 T2 (R2): Thick, mixed, and double box-drawing codes (`EE 5B..7D`, `EE 9C..9D`, `ED DF..F1`, `EE DF..F7`, `EE 90`).
#[test]
fn k0255_t02_oa2_thick_and_special_box_drawing() {
    let cases: &[(u16, char)] = &[
        (0xee5b, '┡'), (0xee5c, '┢'), (0xee5d, '┺'), (0xee5e, '╄'), (0xee5f, '╅'),
        (0xee60, '┏'), (0xee61, '┓'), (0xee62, '┗'), (0xee63, '┛'), (0xee64, '━'),
        (0xee65, '┃'), (0xee66, '┻'), (0xee68, '┳'), (0xee72, '┷'), (0xee76, '┯'),
        (0xee78, '┨'), (0xee7b, '┩'), (0xee7c, '┪'), (0xee7d, '┹'), (0xee90, '│'),
        (0xee9c, '┲'), (0xee9d, '┱'),
        (0xeddf, '═'), (0xede0, '╔'), (0xede1, '╗'), (0xede2, '╦'), (0xede3, '╣'),
        (0xede4, '╤'), (0xede8, '╦'), (0xede9, '╦'), (0xedeb, '╦'), (0xedf1, '╣'),
        (0xeedf, '║'), (0xeee1, '╝'), (0xeee2, '╩'), (0xeee4, '╧'), (0xeee8, '╩'),
        (0xeee9, '╩'), (0xeeeb, '╩'), (0xeef0, '╠'), (0xeef1, '╠'), (0xeef7, '╬'),
    ];
    let mut body = Vec::new();
    let mut expected = String::new();
    for &(code, ch) in cases {
        body.extend(code.to_be_bytes());
        expected.push(ch);
    }
    body.extend(b"\r\n");

    let text = read(&oa2_with_splits(&body, &[])).expect("read");
    assert_eq!(text.unsupported, 0);
    assert_eq!(text.pages[0], vec![expected.clone()]);
    for bad in ['禔', '福', '繒', '茁', '蕓', '鄕', '鄧', '涇', '涬', '湜', '渧', '驎', '鮏', '鵰', 'ⅱ', 'ⅲ', 'ⅸ', '譿'] {
        assert!(!expected.contains(bad), "bad char {bad} in {expected}");
    }
}

/// K0255 T3 (R3): Length-prefixed `EF CC <2-hex-len><payload>` controls are stripped cleanly without corrupting adjacent text.
#[test]
fn k0255_t03_oa2_strips_ef_cc_length_prefixed_controls() {
    let mut body = Vec::new();
    // `EF CC 08 `!0046` (total=8 bytes after EF CC)
    body.extend(b"\xef\xcc08`!0046");
    // CP932 "日本語" = 93 FA 96 7B 8C EA
    body.extend([0x93, 0xfa, 0x96, 0x7b, 0x8c, 0xea]);
    // `EF CC 04 s"` (total=4 bytes)
    body.extend(b"\xef\xcc04s\"");
    body.extend(b"ABC");
    // `EF CC 0B ﾋ00000C80` (total=11 bytes: "0B" + 9 bytes)
    body.extend(b"\xef\xcc0B\xcb00000C80");
    // `EF CC 05 f$ ` (total=5 bytes)
    body.extend(b"\xef\xcc05f$ ");
    // `EF CC 23` + 33 payload bytes (total=0x23=35 bytes)
    body.extend(b"\xef\xcc23");
    body.extend(b"s!040102030405060708090A0B0C0D0EF"); // 33 bytes
    body.extend(b"XYZ\r\n");

    let text = read(&oa2_with_splits(&body, &[])).expect("read");
    assert_eq!(text.unsupported, 0);
    assert_eq!(text.pages[0], vec!["日本語ABCXYZ"]);
}

/// K0255 T4 (R4): 3-byte `EF C0 <cmd>` controls (`36`/`3B`/`6F`/`60`/`63`/`64`/`4F`/`61`) are stripped without leaking ASCII bytes.
#[test]
fn k0255_t04_oa2_strips_ef_c0_three_byte_controls() {
    let mut body = Vec::new();
    body.extend([0xef, 0xc0, 0x36]);
    body.extend(b"Hello");
    body.extend([0xef, 0xc0, 0x3b]);
    for cmd in [0x6fu8, 0x60, 0x63, 0x64, 0x4f, 0x61] {
        body.extend([0xef, 0xc0, cmd]);
    }
    body.extend([0xee, 0x86, 0x82, 0xa0, 0xee, 0x86]); // │あ│
    body.extend(b"\r\n");

    let text = read(&oa2_with_splits(&body, &[])).expect("read");
    assert_eq!(text.unsupported, 0);
    assert_eq!(text.pages[0], vec!["Hello│あ│"]);
}

/// K0255 T5 (R5): 5-byte `EF AF ...` (`ｱ7E`/`ｱ7F`) and 2-byte `EF A0/A1/A2/A3/A9/BF` controls are stripped without shifting following bytes.
#[test]
fn k0255_t05_oa2_strips_ef_af_and_two_byte_ef_controls() {
    let mut body = Vec::new();
    body.extend([0xef, 0xa0, 0xfc, 0xa1]); // EF A0 + │ (FC A1)
    body.extend([0xef, 0xaf, 0xb1, 0x37, 0x45]); // ｱ7E
    body.extend([0x81, 0x40, 0x82, 0xa0]); // full-width space + あ
    body.extend([0xef, 0xaf, 0xb1, 0x37, 0x46]); // ｱ7F
    for b2 in [0xa1u8, 0xa2, 0xa3, 0xa9, 0xbf] {
        body.extend([0xef, b2]);
    }
    body.extend([0xfc, 0xa2, b'\r', b'\n']); // │ (FC A2)

    let text = read(&oa2_with_splits(&body, &[])).expect("read");
    assert_eq!(text.unsupported, 0);
    assert_eq!(text.pages[0], vec!["│\u{3000}あ│"]);
}

/// K0255 T6 (R1–R5): Real-world combined sequence of controls and multiple box-drawing families on one line.
#[test]
fn k0255_t06_oa2_combined_controls_and_box_drawing() {
    let mut body = Vec::new();
    body.extend([0xef, 0xa0, 0xfc, 0xa1]); // │
    body.extend(b"\xef\xcc08`!0046");
    body.extend([0xee, 0x81, 0xee, 0x85, 0xee, 0x82]); // ┌─┐
    body.extend([0xef, 0xc0, 0x36]);
    body.extend([0x90, 0x65, 0x8e, 0x77]); // 親指 (CP932: 親=90 65, 指=8E 77)
    body.extend([0xef, 0xc0, 0x3b]);
    body.extend([0xef, 0xaf, 0xb1, 0x37, 0x45]);
    body.extend([0xee, 0x86, 0xfc, 0xa2, b'\r', b'\n']); // ││

    let text = read(&oa2_with_splits(&body, &[])).expect("read");
    assert_eq!(text.unsupported, 0);
    assert_eq!(text.pages[0], vec!["│┌─┐親指││"]);
}

/// K0255 T7 (R6): Splitting `EE 85`, `EF CC 08...`, and `EF AF B1 37 45` across `F0 04` record boundaries yields identical text.
#[test]
fn k0255_t07_oa2_split_across_f004_record_boundaries() {
    let mut body = Vec::new();
    // offset 0..2: EE 81, 2..4: EE 85 (split at 3)
    body.extend([0xee, 0x81, 0xee, 0x85]);
    // offset 4..14: EF CC 08 `!0046 (split at 7)
    body.extend(b"\xef\xcc08`!0046");
    // offset 14..18: 93 FA 96 7B ("日本")
    body.extend([0x93, 0xfa, 0x96, 0x7b]);
    // offset 18..23: EF AF B1 37 45 (split at 21)
    body.extend([0xef, 0xaf, 0xb1, 0x37, 0x45]);
    // offset 23..25: EE 82
    body.extend([0xee, 0x82, b'\r', b'\n']);

    let whole = read(&oa2_with_splits(&body, &[])).expect("whole");
    let split = read(&oa2_with_splits(&body, &[3, 7, 21])).expect("split");
    assert_eq!(whole, split);
    assert_eq!(split.unsupported, 0);
    assert_eq!(split.pages[0], vec!["┌─日本┐"]);
}

/// K0255 T8 (R7): Non-regression for existing FC 9F..A6 frames, styled/star wrappers, CP932 kanji/half-width kana, and `.oas`.
#[test]
fn k0255_t08_preserves_existing_oa2_cp932_and_oas() {
    let mut body = Vec::new();
    // Existing STYLED_START..STYLED_END wrapper + SYMBOL_START ☆/★ SYMBOL_END + half-width ｱ (0xB1)
    body.extend(b"\xef\xc0\xa2\xef\xcc05\x27\x22 \xef\xcc05b\x22 \xef\xcc05b\x24 ");
    body.extend([0x93, 0xfa, 0x96, 0x7b]); // 日本
    body.extend(b"\xef\xc0\xc1");
    body.extend(b"\xef\xc02\x81\x99\xef\xc03"); // ☆
    body.extend(b"\xef\xc02\x81\x9a\xef\xc03"); // ★
    body.extend([0xb1, 0xb2, 0xb3]); // ｱｲｳ
    body.extend([0xfc, 0xa3, 0xfc, 0x9f, 0xfc, 0xa4, b'\r', b'\n']); // ┌─┐

    let text = read(&oa2_with_splits(&body, &[])).expect("read");
    assert_eq!(text.unsupported, 0);
    assert_eq!(text.pages[0], vec!["日本☆★ｱｲｳ┌─┐"]);

    // Existing online `.oas` non-regression
    let oas = online(12, &[(vec![[0x28, 0x2c], [0x28, 0x21], [0x28, 0x2d]], false)]);
    let oas_text = read(&oas).expect("oas read");
    assert_eq!(oas_text.form, OasysForm::Online);
    assert_eq!(oas_text.unsupported, 0);
    assert_eq!(oas_text.pages[0], vec!["━─┃"]);
}

/// K0255 T9 (R8): Edge cases — truncated `EF`/`EF C0`/`EF CC 30`/`EF AF B1`, malformed `EF CC` (`00`/`01`/`ZZ`/overflow),
/// unknown `EF 99`, blank line, control-only line never panic and never corrupt subsequent lines.
#[test]
fn k0255_t09_edge_truncated_and_malformed_ef_controls() {
    let mut body = Vec::new();
    body.extend(b"OK1\r\n");
    body.extend(b"\xef\r\n"); // truncated EF
    body.extend(b"\xef\xc0\r\n"); // truncated EF C0
    body.extend(b"\xef\xcc30\r\n"); // truncated EF CC (0x30=48 bytes > remaining)
    body.extend(b"\xef\xaf\xb1\r\n"); // truncated EF AF
    body.extend(b"\xef\xcc00A\r\n"); // length 00 (< 2)
    body.extend(b"\xef\xcc01B\r\n"); // length 01 (< 2)
    body.extend(b"\xef\xccZZC\r\n"); // non-hex length
    body.extend(b"\xef\xccFFshort\r\n"); // length exceeds line
    body.extend(b"\xef\x99D\r\n"); // unknown EF 99
    body.extend(b"\r\n"); // empty line
    body.extend(b"\xef\xa0\xef\xc0\x36\xef\xcc04xx\xef\xaf\xb17E   \r\n"); // control-only line + trailing spaces
    body.extend(b"OK2\r\n");

    let text = read(&oa2_with_splits(&body, &[])).expect("read");
    assert_eq!(text.pages[0].first().map(String::as_str), Some("OK1"));
    assert_eq!(text.pages[0].last().map(String::as_str), Some("OK2"));
    // Empty line and control-only line both become empty strings
    let len = text.pages[0].len();
    assert_eq!(text.pages[0][len - 3], "");
    assert_eq!(text.pages[0][len - 2], "");
    assert!(text.unsupported > 0, "malformed/unknown EF sequences must be counted as U+FFFD");
}

/// K0255 T10 (R8): Damaged `.oa2` containers (missing `0x1A`, invalid header, truncated payload) return errors cleanly.
#[test]
fn k0255_t10_edge_damaged_oa2_containers() {
    let valid = oa2_with_splits(b"hello\r\n", &[]);
    // Missing trailing 0x1A
    let mut no_eof = valid.clone();
    if let Some(pos) = no_eof.iter().rposition(|&b| b == 0x1a) {
        no_eof[pos] = b' ';
    }
    assert_eq!(read(&no_eof), Err(OasysError::Damaged));
    // Bad header
    let mut bad_hdr = valid.clone();
    bad_hdr[0] = 0x00;
    assert_eq!(read(&bad_hdr), Err(OasysError::NotOasys));
    // Truncated header / section
    assert_eq!(read(&valid[..8]), Err(OasysError::Damaged));
}

/// K0255 T11 (R9): `data/oasys/observed.tsv` integrity — unique 4-hex-digit codes, single char, non-empty `seen` column.
#[test]
fn k0255_t11_observed_tsv_integrity() {
    use std::collections::HashSet;
    let raw = include_str!("../../data/oasys/observed.tsv");
    let mut seen_keys: HashSet<(&str, u16)> = HashSet::new();
    let mut count = 0usize;
    for (idx, line) in raw.lines().enumerate().skip(1) {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        assert_eq!(cols.len(), 4, "line {}: expected 4 TSV columns: {line}", idx + 1);
        let (form, code_hex, ch_str, provenance) = (cols[0], cols[1], cols[2], cols[3]);
        assert!(matches!(form, "oa2" | "oas"), "line {}: invalid form {form}", idx + 1);
        assert_eq!(code_hex.len(), 4, "line {}: code must be 4 hex digits: {code_hex}", idx + 1);
        let code = u16::from_str_radix(code_hex, 16)
            .unwrap_or_else(|_| panic!("line {}: invalid hex {code_hex}", idx + 1));
        assert_eq!(ch_str.chars().count(), 1, "line {}: char column must be 1 Unicode scalar", idx + 1);
        assert!(!provenance.trim().is_empty(), "line {}: seen provenance must not be empty", idx + 1);
        assert!(seen_keys.insert((form, code)), "line {}: duplicate entry ({form}, {code_hex})", idx + 1);
        assert_eq!(observed(form, code), ch_str.chars().next());
        count += 1;
    }
    assert!(count >= 61, "expected at least 8 original + 53 K0255 codes, got {count}");
}

/// K0255 T12 (R10): Local private corpus (17 files in `test/corpus/oasys/`, skipped when absent):
/// every file opens cleanly with zero garbled box kanji and zero control-code leakage.
#[test]
fn k0255_t12_local_corpus_17_files_no_garble() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/corpus/oasys");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!("K0255 T12: test/corpus/oasys/ is not present (skipped)");
        return;
    };
    let mut files: Vec<std::path::PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(is_extension)
        })
        .collect();
    files.sort();
    if files.is_empty() {
        return;
    }
    let forbidden_chars = [
        '﨟', '薰', '蘒', '﨡', '蠇', '裵', '訒', '訷', '詹', '誧', '誾',
        '禔', '福', '涇', '驎', '譿',
    ];
    let forbidden_substrings = ["ｱ7E", "ｱ7F", "08`!0046", "0Bﾋ00000C80", "23s!04"];
    for path in &files {
        let name = path.file_name().unwrap().to_string_lossy();
        let data = std::fs::read(path).unwrap();
        let text = read(&data).unwrap_or_else(|e| panic!("{name}: read failed: {e:?}"));
        let joined: String = text
            .pages
            .iter()
            .flat_map(|p| p.iter())
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        if name.to_ascii_lowercase().ends_with(".oa2") {
            for &ch in &forbidden_chars {
                assert!(!joined.contains(ch), "{name}: garbled box char {ch} leaked");
            }
            for &sub in &forbidden_substrings {
                assert!(!joined.contains(sub), "{name}: control string {sub:?} leaked");
            }
        } else {
            // Online `.oas` (`lode_special_chars.oas`): verify JIS X 0208 box chars stay intact.
            assert!(joined.contains('┏') && joined.contains('╋'), "{name}: .oas box chars lost");
        }
        let _opened = open(&text).unwrap_or_else(|e| panic!("{name}: open failed: {e}"));
        eprintln!(
            "K0255 T12: {name}: {} lines, {} unsupported",
            text.pages.iter().map(Vec::len).sum::<usize>(),
            text.unsupported
        );
    }
}
