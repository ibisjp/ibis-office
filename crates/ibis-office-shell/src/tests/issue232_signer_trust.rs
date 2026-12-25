// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #232 (design: `tasks/doc/test-design/issue-232-linux-ts.md`, S03): the trust the report shows is that of the certificate that signed. A file
//! signed with a throw-away self-signed certificate, with a certificate the test root trusts ("ibis test valid") put in front of it in `KeyInfo`
//! (which the signature does not cover), must not be reported as signed by a trusted certificate. Windows and macOS (the systems that judge).

use crate::signature_trust::{Trust, evaluate_with_roots};
use ibis_formats::ibis_ooxml::Package;
use ibis_formats::ibis_ooxml::signature::{Inspection, inspect};

fn read(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test").join(name)).unwrap()
}

#[test]
fn issue232_s03_the_trust_shown_is_the_signers_not_a_certificate_put_in_front() {
    let mut package = Package::open(read("signature/signed-docx-paste-source.docx")).unwrap();
    let text = String::from_utf8(package.read("_xmlsignatures/sig1.xml").unwrap()).unwrap();
    let front = ibis_formats::ibis_ooxml::base64::encode(&read("signature/trust/valid.der"));
    package.set_bytes("_xmlsignatures/sig1.xml", text.replacen("<X509Data><X509Certificate>", &format!("<X509Data><X509Certificate>{front}</X509Certificate><X509Certificate>"), 1).into_bytes());
    let Inspection::Signed(reports) = inspect(&package) else { panic!("signed") };
    let root = read("signature/trust/root.der");
    let trust = evaluate_with_roots(&reports[0].certificates, &[root]);
    assert_ne!(trust, Trust::Trusted, "the file was signed by a self-signed certificate the root does not vouch for");
}
