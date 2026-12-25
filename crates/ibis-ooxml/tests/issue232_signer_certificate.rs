// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #232 (design: `tasks/doc/test-design/issue-232-linux-ts.md`, S01-S02): the certificate a report names as the signer's is the one whose key
//! verified the signature value, whatever order `KeyInfo` lists the certificates in. `KeyInfo` is outside `SignedInfo`, so anyone can put
//! another person's certificate in front of their own without breaking the signature; the report must not then show the other certificate as
//! the signer's (`SignatureReport::certificates`: "the first is the signer's"), nor hand it on to be judged for trust.

use ibis_ooxml::Package;
use ibis_ooxml::signature::{Inspection, SignatureReport, Status, inspect};

const SIGNED: &str = "signature/signed-docx-paste-source.docx";

fn read(name: &str) -> Vec<u8> {
    let path = format!("{}/../../test/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn only_report(package: &Package) -> SignatureReport {
    match inspect(package) {
        Inspection::Signed(mut reports) => {
            assert_eq!(reports.len(), 1);
            reports.remove(0)
        }
        other => panic!("{other:?}"),
    }
}

/// The signed file with `der` put in `KeyInfo` before the signer's own certificate.
fn with_certificate_in_front(der: &[u8]) -> Package {
    let mut package = Package::open(read(SIGNED)).unwrap();
    let text = String::from_utf8(package.read("_xmlsignatures/sig1.xml").unwrap()).unwrap();
    let swapped = text.replacen("<X509Data><X509Certificate>", &format!("<X509Data><X509Certificate>{}</X509Certificate><X509Certificate>", ibis_ooxml::base64::encode(der)), 1);
    assert_ne!(swapped, text);
    package.set_bytes("_xmlsignatures/sig1.xml", swapped.into_bytes());
    package
}

/// S01: a certificate of someone else in front: the signature still verifies, and the signer's certificate (the first) is still the one that
/// signed (the file's own), not the one put in front ("ibis test valid", issued by the test root).
#[test]
fn s01_the_signers_certificate_is_the_one_that_verified_the_signature() {
    let own = only_report(&Package::open(read(SIGNED)).unwrap());
    assert_eq!(own.status, Status::Consistent);
    let signer = own.certificates[0].clone();
    let other = read("signature/trust/valid.der");
    let report = only_report(&with_certificate_in_front(&other));
    assert_eq!(report.status, Status::Consistent, "KeyInfo is not signed: the signature still verifies");
    assert_eq!(report.signer, own.signer, "the name of the one that signed");
    assert!(report.certificates[0] == signer, "the first certificate (the signer's, judged for trust) is the one that verified the signature, not the one put in front");
}

/// S02 (guard): with only someone else's certificate, the signature does not verify.
#[test]
fn s02_only_another_certificate_does_not_verify() {
    let mut package = Package::open(read(SIGNED)).unwrap();
    let text = String::from_utf8(package.read("_xmlsignatures/sig1.xml").unwrap()).unwrap();
    let start = text.find("<X509Certificate>").unwrap() + "<X509Certificate>".len();
    let end = start + text[start..].find("</X509Certificate>").unwrap();
    let other = ibis_ooxml::base64::encode(&read("signature/trust/valid.der"));
    package.set_bytes("_xmlsignatures/sig1.xml", format!("{}{}{}", &text[..start], other, &text[end..]).into_bytes());
    assert_eq!(only_report(&package).status, Status::Mismatch);
}
