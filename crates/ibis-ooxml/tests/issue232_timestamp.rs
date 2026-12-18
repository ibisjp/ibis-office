// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #232, the rest (`tasks/doc/test-design/issue-232-rest.md`, T11 to T22): the XAdES signature time-stamp (RFC 3161) of an OOXML signature is
//! read and checked: its message imprint against the canonical form of `ds:SignatureValue`, the TSA's signature over the token, its time (genTime), and the
//! TSA's certificates are handed on for the system's trust judgment.
//!
//! The files are `test/signature/timestamp/` (`scripts/gen-signature-timestamp-fixtures.py`: an Office-signed document with time-stamps of a test TSA added
//! as unsigned properties, so the signature itself is as Office made it; `fixtures.tsv` says what each is). The time-stamp's report does not exist before
//! the change, so these read the report's `Debug` form for the names the design gives (`timestamps`, `TimestampReport`, `status`, `imprint`, `tsa_signature`,
//! `gen_time`, `certificates`): the implementer turns them into typed assertions of the same cases, without dropping any.

use ibis_ooxml::Package;
use ibis_ooxml::signature::{Inspection, Status, inspect};

const DIR: &str = "test/signature/timestamp";
/// The genTime of the tokens (`fixtures.tsv`), as the report gives it (RFC 3339, UTC).
const GEN_TIME: &str = "2026-12-18T09:37:13Z";

fn path(name: &str) -> String {
    format!("{}/../../{DIR}/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn open(name: &str) -> Package {
    Package::open(std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))).unwrap()
}

fn der(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap()
}

/// The one signature's report, and the `Debug` text of its time-stamps (the list after `timestamps: `, its brackets included).
fn report(name: &str) -> (ibis_ooxml::signature::SignatureReport, String) {
    let Inspection::Signed(mut reports) = inspect(&open(name)) else { panic!("{name}: signed") };
    assert_eq!(reports.len(), 1, "{name}");
    let report = reports.remove(0);
    let text = format!("{report:?}");
    let Some(at) = text.find("timestamps: [") else { panic!("{name}: the report has the signature's time-stamps (`timestamps`)\n{text}") };
    let list = &text[at + "timestamps: ".len()..];
    let mut depth = 0;
    let end = list
        .char_indices()
        .find(|&(_, c)| {
            match c {
                '[' | '{' | '(' => depth += 1,
                ']' | '}' | ')' => depth -= 1,
                _ => {}
            }
            depth == 0
        })
        .map(|(i, _)| i + 1)
        .unwrap();
    (report, list[..end].to_string())
}

/// The `Debug` text of each time-stamp of the list.
fn stamps(list: &str) -> Vec<String> {
    list.split("TimestampReport {").skip(1).map(str::to_string).collect()
}

fn has(stamp: &str, what: &str, name: &str) {
    assert!(stamp.contains(what), "{name}: the time-stamp has `{what}`:\n{stamp}");
}

/// T11 (R11–R14): a good time-stamp: its imprint and the TSA's signature agree, its time is read, and the signature is still consistent (a time-stamp
/// is an unsigned property: adding it does not change what is signed). Also without `ds:CanonicalizationMethod` (XAdES: then inclusive C14N 1.0).
#[test]
#[ignore = "#232: time-stamps are not read yet (実装待ち)"]
fn issue232_t11_a_good_time_stamp_is_consistent() {
    for name in ["ts-good.docx", "ts-no-c14n-method.docx", "ts-sha1-imprint.docx"] {
        let (report, list) = report(name);
        assert_eq!(report.status, Status::Consistent, "{name}: the signature as Office made it");
        let stamps = stamps(&list);
        assert_eq!(stamps.len(), 1, "{name}: one time-stamp\n{list}");
        for what in ["status: Consistent", "imprint: Match", "tsa_signature: Match", &format!("gen_time: Some({GEN_TIME:?})")] {
            has(&stamps[0], what, name);
        }
    }
}

/// T12 (R12): the token time-stamps other bytes than this signature's value.
#[test]
#[ignore = "#232: time-stamps are not read yet (実装待ち)"]
fn issue232_t12_an_imprint_of_other_bytes_is_a_mismatch() {
    let (report, list) = report("ts-imprint-mismatch.docx");
    assert_eq!(report.status, Status::Consistent, "the signature's own result does not change");
    let stamps = stamps(&list);
    assert_eq!(stamps.len(), 1);
    for what in ["status: Mismatch", "imprint: Mismatch", "tsa_signature: Match"] {
        has(&stamps[0], what, "imprint");
    }
}

/// T13 (R13): one bit of the TSA's signature changed.
#[test]
#[ignore = "#232: time-stamps are not read yet (実装待ち)"]
fn issue232_t13_a_changed_tsa_signature_is_a_mismatch() {
    let (_, list) = report("ts-tsa-signature-broken.docx");
    let stamps = stamps(&list);
    assert_eq!(stamps.len(), 1);
    for what in ["status: Mismatch", "imprint: Match", "tsa_signature: Mismatch"] {
        has(&stamps[0], what, "TSA signature");
    }
}

/// T14 (R15): the TSA's certificates are handed on, the TSA's own first, for the system's judgment (the shell evaluates them as it does the signer's).
#[test]
#[ignore = "#232: time-stamps are not read yet (実装待ち)"]
fn issue232_t14_the_tsa_certificates_are_handed_on() {
    for (name, first) in [("ts-good.docx", "tsa.der"), ("ts-self-issued-tsa.docx", "tsa-self.der"), ("ts-ecdsa-tsa.docx", "tsa-ec.der")] {
        let (_, list) = report(name);
        let stamps = stamps(&list);
        assert_eq!(stamps.len(), 1, "{name}");
        let at = stamps[0].find("certificates: [").unwrap_or_else(|| panic!("{name}: the time-stamp has `certificates`\n{}", stamps[0]));
        let certificates = &stamps[0][at..];
        let first_der = format!("{:?}", der(first));
        assert!(certificates.starts_with(&format!("certificates: [{first_der}")), "{name}: {first} is the first certificate");
    }
    // A self-issued TSA's token is still a token: its signature agrees (trust is the system's judgment, not this).
    let (_, list) = report("ts-self-issued-tsa.docx");
    has(&stamps(&list)[0], "tsa_signature: Match", "self-issued");
}

/// T15 (R16): MD5 is not accepted for the imprint (it is broken); an ECDSA TSA is checked, or said to be not handled — never a mismatch.
#[test]
#[ignore = "#232: time-stamps are not read yet (実装待ち)"]
fn issue232_t15_algorithms_not_handled_are_said() {
    let (_, list) = report("ts-md5-imprint.docx");
    let stamps_md5 = stamps(&list);
    has(&stamps_md5[0], "status: Unsupported", "md5");
    has(&stamps_md5[0], "imprint: Unsupported(", "md5");
    let (_, list) = report("ts-ecdsa-tsa.docx");
    let ec = &stamps(&list)[0];
    assert!(ec.contains("tsa_signature: Match") || ec.contains("tsa_signature: Unsupported("), "ECDSA: checked or not handled, never a mismatch:\n{ec}");
    has(ec, "imprint: Match", "ECDSA");
}

/// T16 (R17): what cannot be read as a token is malformed, and the signature's own result is as before.
#[test]
#[ignore = "#232: time-stamps are not read yet (実装待ち)"]
fn issue232_t16_a_token_that_cannot_be_read_is_malformed() {
    for name in ["ts-not-base64.docx", "ts-not-a-token.docx"] {
        let (report, list) = report(name);
        assert_eq!(report.status, Status::Consistent, "{name}: the signature's own result does not change");
        let stamps = stamps(&list);
        assert_eq!(stamps.len(), 1, "{name}");
        has(&stamps[0], "status: Malformed", name);
        has(&stamps[0], "gen_time: None", name);
    }
}

/// T17 (R11): two time-stamps are both reported, in the file's order.
#[test]
#[ignore = "#232: time-stamps are not read yet (実装待ち)"]
fn issue232_t17_every_time_stamp_is_reported_in_order() {
    let (_, list) = report("ts-two.docx");
    let stamps = stamps(&list);
    assert_eq!(stamps.len(), 2, "{list}");
    has(&stamps[0], "status: Consistent", "first");
    has(&stamps[1], "status: Mismatch", "second");
}

/// T18 (R11): a signature without a time-stamp has none (the files Office signed without a TSA).
#[test]
#[ignore = "#232: time-stamps are not read yet (実装待ち)"]
fn issue232_t18_no_time_stamp_is_none() {
    for name in ["office-signed-docx-report.docx", "office-signed-xlsx-sales.xlsx", "office-signed-text-outline-glow.pptx"] {
        let Inspection::Signed(reports) = inspect(&Package::open(std::fs::read(format!("{}/../../test/signature/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap()) else {
            panic!("{name}")
        };
        for report in reports {
            let text = format!("{report:?}");
            assert!(text.contains("timestamps: []"), "{name}: no time-stamps\n{text}");
        }
    }
}

/// T19 (R18): a token far bigger than any TSA makes, or nested deeper than any, is malformed at once (bounded work, no stack overflow).
#[test]
#[ignore = "#232: time-stamps are not read yet (実装待ち)"]
fn issue232_t19_a_huge_or_deep_token_is_malformed_in_bounded_time() {
    let package = open("ts-good.docx");
    let xml = String::from_utf8(package.read("_xmlsignatures/sig1.xml").unwrap()).unwrap();
    let start = xml.find("<xd:EncapsulatedTimeStamp>").unwrap() + "<xd:EncapsulatedTimeStamp>".len();
    let end = xml[start..].find('<').unwrap() + start;
    // 1. 8 MiB of a definite-length SEQUENCE; 2. 100,000 nested SEQUENCEs with indefinite lengths.
    let mut huge = vec![0x30, 0x84, 0x00, 0x80, 0x00, 0x00];
    huge.resize(6 + 0x0080_0000, 0);
    let mut deep = Vec::new();
    for _ in 0..100_000 {
        deep.extend_from_slice(&[0x30, 0x80]);
    }
    for (what, token) in [("huge", huge), ("deep", deep)] {
        let encoded = base64(&token);
        let mut changed = package.clone();
        changed.set_bytes("_xmlsignatures/sig1.xml", format!("{}{encoded}{}", &xml[..start], &xml[end..]).into_bytes());
        let started = std::time::Instant::now(); // a native test (clock_rule leaves tests/ out)
        let Inspection::Signed(reports) = inspect(&changed) else { panic!("{what}: still signed") };
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "{what}: bounded ({:?})", started.elapsed());
        let text = format!("{:?}", reports[0]);
        assert!(text.contains("status: Malformed"), "{what}: malformed\n{}", &text[..text.len().min(2000)]);
    }
}

/// Standard base64 with padding (the crate has no base64 dependency).
fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            out.push(if i <= chunk.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}
