// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #376 follow-up T10 (`tasks/doc/test-design/issue-376-epub-corpus-fixes.md`):
//! `ibisOffice --export docx` on an EPUB whose `mimetype` exceeds 64 bytes (or exceeds XML limits)
//! exits with a non-zero code, does not panic, and writes only English (no Japanese) to stderr.

use std::path::Path;
use std::process::Command;

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Minimal stored ZIP writer (no external dependency) for synthetic EPUB CLI probes.
fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let name_b = name.as_bytes();
        let offset = out.len() as u32;
        let crc = crc32(data);
        let len = data.len() as u32;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // stored
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_b);
        out.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_b);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn contains_japanese(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c as u32,
            0x3040..=0x309F | 0x30A0..=0x30FF | 0x4E00..=0x9FFF | 0x3000..=0x303F | 0xFF00..=0xFFEF
        )
    })
}

const CONTAINER_XML: &[u8] = br#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container" version="1.0"><rootfiles><rootfile full-path="OEBPS/package.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
const PACKAGE_OPF: &[u8] = br#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata><title>Probe</title></metadata><manifest><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#;
const CHAPTER_XHTML: &[u8] = br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Hello EPUB</p></body></html>"#;

#[test]
fn issue376_t10_cli_epub_errors_are_english_only_and_crlf_mimetype_succeeds() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue376-cli");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Case 1: 65-byte mimetype (1 byte over MAX_MIMETYPE=64) must fail with English-only stderr.
    let mut mime65 = b"application/epub+zip".to_vec();
    mime65.resize(65, b' ');
    let epub65 = stored_zip(&[
        ("mimetype", &mime65),
        ("META-INF/container.xml", CONTAINER_XML),
        ("OEBPS/package.opf", PACKAGE_OPF),
        ("OEBPS/ch1.xhtml", CHAPTER_XHTML),
    ]);
    let f65 = dir.join("oversized-mimetype.epub");
    std::fs::write(&f65, &epub65).unwrap();
    let out65 = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(["--export", "docx", "--out-dir"])
        .arg(&dir)
        .arg(&f65)
        .output()
        .expect("run ibisOffice --export docx on 65B mimetype");
    let err65 = String::from_utf8_lossy(&out65.stderr);
    assert!(!out65.status.success(), "65B mimetype must fail, stderr={err65}");
    assert!(!err65.contains("panicked"), "must not panic: {err65}");
    assert!(!contains_japanese(&err65), "T10: CLI stderr must not contain Japanese: {err65}");
    assert!(
        err65.contains("too large") || err65.contains("EPUB") || err65.contains("mimetype"),
        "expected English diagnostic in stderr, got: {err65}"
    );

    // Case 2: Corrupt DEFLATE stream in an XHTML chapter must fail with English-only stderr
    // (`cannot decompress ...`, no Japanese from zip.rs).
    let mut epub_bad_deflate = stored_zip(&[
        ("mimetype", b"application/epub+zip"),
        ("META-INF/container.xml", CONTAINER_XML),
        ("OEBPS/package.opf", PACKAGE_OPF),
        ("OEBPS/ch1.xhtml", CHAPTER_XHTML),
    ]);
    // Patch ch1.xhtml's compression method to DEFLATE (8) while leaving raw ASCII XML bytes
    // (invalid DEFLATE payload) so `ibis_ooxml::zip::decode` rejects it with an English error.
    let needle = b"OEBPS/ch1.xhtml";
    let deflate = 8u16.to_le_bytes();
    let mut patched = 0usize;
    for pos in 0..epub_bad_deflate.len().saturating_sub(needle.len()) {
        if &epub_bad_deflate[pos..pos + needle.len()] == needle {
            if pos >= 30 && epub_bad_deflate[pos - 30..pos - 26] == 0x0403_4b50u32.to_le_bytes() {
                epub_bad_deflate[pos - 22..pos - 20].copy_from_slice(&deflate);
                patched += 1;
            } else if pos >= 46 && epub_bad_deflate[pos - 46..pos - 42] == 0x0201_4b50u32.to_le_bytes() {
                epub_bad_deflate[pos - 36..pos - 34].copy_from_slice(&deflate);
                patched += 1;
            }
        }
    }
    assert_eq!(patched, 2, "must patch both local and central headers");
    let fbad = dir.join("corrupt-deflate-chapter.epub");
    std::fs::write(&fbad, &epub_bad_deflate).unwrap();
    let out_bad = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(["--export", "docx", "--out-dir"])
        .arg(&dir)
        .arg(&fbad)
        .output()
        .expect("run ibisOffice --export docx on corrupt deflate chapter");
    let err_bad = String::from_utf8_lossy(&out_bad.stderr);
    assert!(!out_bad.status.success(), "corrupt deflate chapter must fail, stderr={err_bad}");
    assert!(!err_bad.contains("panicked"), "must not panic: {err_bad}");
    assert!(!contains_japanese(&err_bad), "T10: CLI stderr must not contain Japanese: {err_bad}");

    // Case 3: 22-byte CRLF mimetype must succeed via CLI `--export docx`.
    let epub22 = stored_zip(&[
        ("mimetype", b"application/epub+zip\r\n"),
        ("META-INF/container.xml", CONTAINER_XML),
        ("OEBPS/package.opf", PACKAGE_OPF),
        ("OEBPS/ch1.xhtml", CHAPTER_XHTML),
    ]);
    let f22 = dir.join("crlf-mimetype.epub");
    std::fs::write(&f22, &epub22).unwrap();
    let out22 = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(["--export", "docx", "--out-dir"])
        .arg(&dir)
        .arg(&f22)
        .output()
        .expect("run ibisOffice --export docx on 22B CRLF mimetype");
    assert!(
        out22.status.success(),
        "22B CRLF mimetype must succeed: stderr={}",
        String::from_utf8_lossy(&out22.stderr)
    );
    assert!(dir.join("crlf-mimetype.docx").exists(), "exported docx must exist");

    let _ = std::fs::remove_dir_all(&dir);
}
