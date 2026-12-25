// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #232, the rest (`tasks/doc/test-design/issue-232-rest.md`, T11 to T19): the XAdES signature time-stamp (RFC 3161) of an OOXML signature is
//! read and checked: its message imprint against the canonical form of `ds:SignatureValue`, the TSA's signature over the token, its time (genTime), and the
//! TSA's certificates are handed on for the system's trust judgment.
//!
//! The files are `test/signature/timestamp/` (`scripts/gen-signature-timestamp-fixtures.py`: an Office-signed document with time-stamps of a test TSA added
//! as unsigned properties, so the signature itself is as Office made it; `fixtures.tsv` says what each is).

use ibis_ooxml::Package;
use ibis_ooxml::signature::{Check, Inspection, SignatureReport, Status, inspect};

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

fn only_report(name: &str) -> SignatureReport {
    let Inspection::Signed(mut reports) = inspect(&open(name)) else { panic!("{name}: signed") };
    assert_eq!(reports.len(), 1, "{name}");
    reports.remove(0)
}

/// T11 (R11–R14): a good time-stamp: its imprint and the TSA's signature agree, its time is read, and the signature is still consistent (a time-stamp
/// is an unsigned property: adding it does not change what is signed). Also without `ds:CanonicalizationMethod` (XAdES: then inclusive C14N 1.0).
#[test]
fn issue232_t11_a_good_time_stamp_is_consistent() {
    for name in ["ts-good.docx", "ts-no-c14n-method.docx", "ts-sha1-imprint.docx"] {
        let report = only_report(name);
        assert_eq!(report.status, Status::Consistent, "{name}: the signature as Office made it");
        assert_eq!(report.timestamps.len(), 1, "{name}: one time-stamp: {:?}", report.timestamps);
        let ts = &report.timestamps[0];
        assert_eq!(ts.status, Status::Consistent, "{name}: {ts:?}");
        assert_eq!(ts.imprint, Check::Match, "{name}: {ts:?}");
        assert_eq!(ts.tsa_signature, Check::Match, "{name}: {ts:?}");
        assert_eq!(ts.gen_time.as_deref(), Some(GEN_TIME), "{name}: {ts:?}");
    }
}

/// T12 (R12): the token time-stamps other bytes than this signature's value.
#[test]
fn issue232_t12_an_imprint_of_other_bytes_is_a_mismatch() {
    let report = only_report("ts-imprint-mismatch.docx");
    assert_eq!(report.status, Status::Consistent, "the signature's own result does not change");
    assert_eq!(report.timestamps.len(), 1);
    let ts = &report.timestamps[0];
    assert_eq!(ts.status, Status::Mismatch, "{ts:?}");
    assert_eq!(ts.imprint, Check::Mismatch, "{ts:?}");
    assert_eq!(ts.tsa_signature, Check::Match, "{ts:?}");
}

/// T13 (R13): one bit of the TSA's signature changed.
#[test]
fn issue232_t13_a_changed_tsa_signature_is_a_mismatch() {
    let report = only_report("ts-tsa-signature-broken.docx");
    assert_eq!(report.timestamps.len(), 1);
    let ts = &report.timestamps[0];
    assert_eq!(ts.status, Status::Mismatch, "{ts:?}");
    assert_eq!(ts.imprint, Check::Match, "{ts:?}");
    assert_eq!(ts.tsa_signature, Check::Mismatch, "{ts:?}");
}

/// T14 (R15): the TSA's certificates are handed on, the TSA's own first, for the system's judgment (the shell evaluates them as it does the signer's).
#[test]
fn issue232_t14_the_tsa_certificates_are_handed_on() {
    for (name, first) in [("ts-good.docx", "tsa.der"), ("ts-self-issued-tsa.docx", "tsa-self.der"), ("ts-ecdsa-tsa.docx", "tsa-ec.der")] {
        let report = only_report(name);
        assert_eq!(report.timestamps.len(), 1, "{name}");
        let ts = &report.timestamps[0];
        assert!(!ts.certificates.is_empty(), "{name}: certificates present");
        assert_eq!(ts.certificates[0], der(first), "{name}: {first} is the first certificate");
    }
    // A self-issued TSA's token is still a token: its signature agrees (trust is the system's judgment, not this).
    let report = only_report("ts-self-issued-tsa.docx");
    assert_eq!(report.timestamps[0].tsa_signature, Check::Match, "self-issued");
}

/// T15 (R16): MD5 is not accepted for the imprint (it is broken); an ECDSA TSA is checked, or said to be not handled — never a mismatch.
#[test]
fn issue232_t15_algorithms_not_handled_are_said() {
    let md5_report = only_report("ts-md5-imprint.docx");
    let ts_md5 = &md5_report.timestamps[0];
    assert_eq!(ts_md5.status, Status::Unsupported, "md5: {ts_md5:?}");
    assert!(matches!(ts_md5.imprint, Check::Unsupported(_)), "md5 imprint unsupported: {ts_md5:?}");

    let ec_report = only_report("ts-ecdsa-tsa.docx");
    let ts_ec = &ec_report.timestamps[0];
    assert!(matches!(ts_ec.tsa_signature, Check::Match | Check::Unsupported(_)), "ECDSA: checked or not handled, never a mismatch: {ts_ec:?}");
    assert_eq!(ts_ec.imprint, Check::Match, "ECDSA imprint: {ts_ec:?}");
}

/// T16 (R17): what cannot be read as a token is malformed, and the signature's own result is as before.
#[test]
fn issue232_t16_a_token_that_cannot_be_read_is_malformed() {
    for name in ["ts-not-base64.docx", "ts-not-a-token.docx"] {
        let report = only_report(name);
        assert_eq!(report.status, Status::Consistent, "{name}: the signature's own result does not change");
        assert_eq!(report.timestamps.len(), 1, "{name}");
        let ts = &report.timestamps[0];
        assert_eq!(ts.status, Status::Malformed, "{name}: {ts:?}");
        assert_eq!(ts.gen_time, None, "{name}: {ts:?}");
    }
}

/// T17 (R11): two time-stamps are both reported, in the file's order.
#[test]
fn issue232_t17_every_time_stamp_is_reported_in_order() {
    let report = only_report("ts-two.docx");
    assert_eq!(report.timestamps.len(), 2, "{:?}", report.timestamps);
    assert_eq!(report.timestamps[0].status, Status::Consistent, "first");
    assert_eq!(report.timestamps[1].status, Status::Mismatch, "second");
}

/// T18 (R11): a signature without a time-stamp has none (the files Office signed without a TSA).
#[test]
fn issue232_t18_no_time_stamp_is_none() {
    for name in ["office-signed-docx-report.docx", "office-signed-xlsx-sales.xlsx", "office-signed-text-outline-glow.pptx"] {
        let Inspection::Signed(reports) = inspect(&Package::open(std::fs::read(format!("{}/../../test/signature/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()).unwrap()) else {
            panic!("{name}")
        };
        for report in reports {
            assert!(report.timestamps.is_empty(), "{name}: no time-stamps: {:?}", report.timestamps);
        }
    }
}

/// T19 (R18): a token far bigger than any TSA makes, or nested deeper than any, is malformed at once (bounded work, no stack overflow).
#[test]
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
        let encoded = ibis_ooxml::base64::encode(&token);
        let mut changed = package.clone();
        changed.set_bytes("_xmlsignatures/sig1.xml", format!("{}{encoded}{}", &xml[..start], &xml[end..]).into_bytes());
        let started = std::time::Instant::now(); // a native test (clock_rule leaves tests/ out)
        let Inspection::Signed(reports) = inspect(&changed) else { panic!("{what}: still signed") };
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "{what}: bounded ({:?})", started.elapsed());
        assert_eq!(reports[0].timestamps.len(), 1, "{what}");
        assert_eq!(reports[0].timestamps[0].status, Status::Malformed, "{what}: malformed: {:?}", reports[0].timestamps[0]);
    }
}
