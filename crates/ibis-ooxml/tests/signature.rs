// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Inspecting the digital signatures of a package (issue #232). The signed files in `test/signature/` are made by
//! `scripts/gen-signed-fixtures.py` (a throw-away self-signed RSA certificate, the hashed and signed bytes written by hand
//! from the Canonical XML rules); the changed files here are those with one part changed.

use ibis_ooxml::signature::{Check, Inspection, Malformed, Reason, Status, has_signature, inspect};
use ibis_ooxml::Package;

fn open(name: &str) -> Package {
    let path = format!("{}/../../test/{name}", env!("CARGO_MANIFEST_DIR"));
    Package::open(std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
}

const SIGNED: [(&str, &str); 3] = [
    ("signature/signed-docx-paste-source.docx", "word/document.xml"),
    ("signature/signed-xlsx-sales.xlsx", "xl/workbook.xml"),
    ("signature/signed-text-outline-glow.pptx", "ppt/presentation.xml"),
];

fn only_report(package: &Package) -> ibis_ooxml::signature::SignatureReport {
    match inspect(package) {
        Inspection::Signed(mut reports) => {
            assert_eq!(reports.len(), 1);
            reports.remove(0)
        }
        other => panic!("{other:?}"),
    }
}

fn edit_signature(package: &mut Package, from: &str, to: &str) {
    let text = String::from_utf8(package.read("_xmlsignatures/sig1.xml").unwrap()).unwrap();
    assert!(text.contains(from), "{from} is not in the signature");
    package.set_bytes("_xmlsignatures/sig1.xml", text.replacen(from, to, 1).into_bytes());
}

#[test]
fn unsigned_files_are_unsigned() {
    for name in ["editing/docx-paste-source.docx", "editing/xlsx-databar-2010.xlsx", "web-check/text-outline-glow.pptx"] {
        let package = open(name);
        assert!(!has_signature(&package), "{name}");
        assert_eq!(inspect(&package), Inspection::Unsigned, "{name}");
    }
}

#[test]
fn signed_files_are_consistent_in_all_three_formats() {
    for (name, _) in SIGNED {
        let package = open(name);
        assert!(has_signature(&package), "{name}");
        let report = only_report(&package);
        assert_eq!(report.part, "_xmlsignatures/sig1.xml", "{name}");
        assert_eq!(report.status, Status::Consistent, "{name}: {report:?}");
        assert_eq!(report.signature_value, Some(Check::Match), "{name}");
        assert_eq!(report.signer.as_deref(), Some("ibisOffice Test Signer"), "{name}");
        // The Object in SignedInfo, and every part in the Manifest (rels with the relationship transform, our own XML part with c14n).
        assert!(report.references.iter().any(|r| !r.in_manifest), "{name}");
        assert!(report.references.iter().filter(|r| r.in_manifest).count() >= 3, "{name}");
        assert!(report.references.iter().all(|r| r.check == Check::Match), "{name}: {:?}", report.references);
        assert!(report.references.iter().any(|r| r.uri.starts_with("/customXml/signed-data.xml?ContentType=")), "{name}");
    }
}

#[test]
fn a_changed_part_is_a_mismatch_of_that_part_only() {
    for (name, part) in SIGNED {
        let mut package = open(name);
        let mut bytes = package.read(part).unwrap();
        bytes.extend_from_slice(b"\n");
        package.set_bytes(part, bytes);
        let report = only_report(&package);
        assert_eq!(report.status, Status::Mismatch, "{name}");
        assert_eq!(report.signature_value, Some(Check::Match), "{name}");
        let bad: Vec<&str> = report.references.iter().filter(|r| r.check == Check::Mismatch).map(|r| r.uri.as_str()).collect();
        assert_eq!(bad.len(), 1, "{name}: {bad:?}");
        assert!(bad[0].starts_with(&format!("/{part}?")), "{name}: {bad:?}");
    }
}

#[test]
fn a_removed_part_is_missing() {
    let mut package = open(SIGNED[0].0);
    package.remove("word/styles.xml");
    let report = only_report(&package);
    assert_eq!(report.status, Status::Mismatch);
    assert_eq!(report.references.iter().filter(|r| r.check == Check::PartMissing).count(), 1);
}

#[test]
fn a_changed_signature_value_is_a_mismatch() {
    let mut package = open(SIGNED[0].0);
    let text = String::from_utf8(package.read("_xmlsignatures/sig1.xml").unwrap()).unwrap();
    let start = text.find("<SignatureValue>").unwrap() + "<SignatureValue>".len();
    let flipped = if &text[start..start + 1] == "A" { "B" } else { "A" };
    package.set_bytes("_xmlsignatures/sig1.xml", format!("{}{}{}", &text[..start], flipped, &text[start + 1..]).into_bytes());
    let report = only_report(&package);
    assert_eq!(report.status, Status::Mismatch);
    assert_eq!(report.signature_value, Some(Check::Mismatch));
    assert!(report.references.iter().all(|r| r.check == Check::Match));
}

#[test]
fn a_changed_signed_info_breaks_the_signature_value() {
    let mut package = open(SIGNED[1].0);
    // Another hash for the Object: SignedInfo changed, so its signature no longer holds (and the digest is not the Object's).
    edit_signature(&mut package, "<DigestValue>", "<DigestValue>AAAA");
    let report = only_report(&package);
    assert_eq!(report.status, Status::Mismatch);
    assert_eq!(report.signature_value, Some(Check::Mismatch));
    assert_eq!(report.references.iter().filter(|r| r.check == Check::Mismatch).count(), 1);
}

#[test]
fn an_algorithm_that_is_not_handled_is_unsupported_not_a_mismatch() {
    let mut package = open(SIGNED[0].0);
    edit_signature(&mut package, "xmldsig-more#rsa-sha256", "xmldsig-more#ecdsa-sha256");
    let report = only_report(&package);
    assert_eq!(report.status, Status::Unsupported);
    assert_eq!(report.signature_value, Some(Check::Unsupported("http://www.w3.org/2001/04/xmldsig-more#ecdsa-sha256".to_string())));

    let mut package = open(SIGNED[0].0);
    // A digest method and a transform of the manifest that are not handled (the Object's digest then no longer agrees too).
    edit_signature(&mut package, "xmlenc#sha256\"></DigestMethod><DigestValue>", "xmldsig-more#md5\"></DigestMethod><DigestValue>");
    let report = only_report(&package);
    assert!(report.references.iter().any(|r| matches!(r.check, Check::Unsupported(_))), "{report:?}");

    let mut package = open(SIGNED[0].0);
    edit_signature(&mut package, "2001/REC-xml-c14n-20010315\"></Transform>", "2002/xslt-unknown\"></Transform>");
    let report = only_report(&package);
    assert!(report.references.iter().any(|r| matches!(&r.check, Check::Unsupported(a) if a.contains("xslt-unknown"))), "{report:?}");
}

#[test]
fn no_key_or_an_external_reference_cannot_be_inspected_and_nothing_is_fetched() {
    let mut package = open(SIGNED[0].0);
    let text = String::from_utf8(package.read("_xmlsignatures/sig1.xml").unwrap()).unwrap();
    let a = text.find("<KeyInfo>").unwrap();
    let b = text.find("</KeyInfo>").unwrap() + "</KeyInfo>".len();
    package.set_bytes("_xmlsignatures/sig1.xml", format!("{}{}", &text[..a], &text[b..]).into_bytes());
    let report = only_report(&package);
    assert_eq!(report.signature_value, Some(Check::Uninspectable(Reason::NoKey)));
    assert_eq!(report.status, Status::Uninspectable);

    let mut package = open(SIGNED[0].0);
    edit_signature(&mut package, "/word/styles.xml?", "http://example.invalid/styles.xml?");
    let report = only_report(&package);
    let external: Vec<_> = report.references.iter().filter(|r| r.check == Check::Uninspectable(Reason::External)).collect();
    assert_eq!(external.len(), 1, "{report:?}");
}

#[test]
fn broken_structures_are_told_apart() {
    // Not XML.
    let mut package = open(SIGNED[0].0);
    package.set_bytes("_xmlsignatures/sig1.xml", b"not xml <".to_vec());
    assert_eq!(only_report(&package).malformed, Some(Malformed::Xml));
    // XML but not a signature.
    let mut package = open(SIGNED[0].0);
    package.set_bytes("_xmlsignatures/sig1.xml", b"<a/>".to_vec());
    let report = only_report(&package);
    assert_eq!((report.status, report.malformed), (Status::Malformed, Some(Malformed::NotSignature)));
    // A signature without its value, and without references.
    let mut package = open(SIGNED[0].0);
    package.set_bytes("_xmlsignatures/sig1.xml", b"<Signature xmlns=\"http://www.w3.org/2000/09/xmldsig#\"><SignedInfo/></Signature>".to_vec());
    assert_eq!(only_report(&package).malformed, Some(Malformed::NoSignatureValue));
    let mut package = open(SIGNED[0].0);
    package.set_bytes("_xmlsignatures/sig1.xml", b"<Signature xmlns=\"http://www.w3.org/2000/09/xmldsig#\"><SignedInfo/><SignatureValue>AAAA</SignatureValue></Signature>".to_vec());
    assert_eq!(only_report(&package).malformed, Some(Malformed::NoReference));
    // The signature part the relationship names is gone.
    let mut package = open(SIGNED[0].0);
    package.remove("_xmlsignatures/sig1.xml");
    assert_eq!(inspect(&package), Inspection::Malformed(Malformed::SignaturePartMissing));
    assert!(has_signature(&package));
    // Signature parts nothing points to.
    let mut package = open(SIGNED[0].0);
    let rels = package.relationships("").unwrap();
    let origin = rels.iter().find(|r| r.kind.ends_with("digital-signature/origin")).unwrap();
    package.remove_relationship("", &origin.id).unwrap();
    assert_eq!(inspect(&package), Inspection::Malformed(Malformed::OriginMissing));
}

#[test]
fn the_signature_does_not_change_when_the_file_is_saved_untouched() {
    let package = open(SIGNED[0].0);
    let saved = package.save(Default::default()).unwrap();
    let again = Package::open(saved).unwrap();
    assert_eq!(only_report(&again).status, Status::Consistent);
}

#[test]
fn stripping_takes_the_signatures_out_and_nothing_else() {
    for (name, main) in SIGNED {
        let original = open(name);
        let bytes = {
            let path = format!("{}/../../test/{name}", env!("CARGO_MANIFEST_DIR"));
            std::fs::read(path).unwrap()
        };
        let stripped = ibis_ooxml::signature::strip_bytes(&bytes).unwrap().unwrap_or_else(|| panic!("{name}: has signatures"));
        let package = Package::open(stripped.clone()).unwrap();
        assert_eq!(inspect(&package), Inspection::Unsigned, "{name}");
        assert!(!has_signature(&package), "{name}");
        assert!(!package.names().any(|n| n.starts_with("_xmlsignatures/")), "{name}");
        let types = String::from_utf8(package.read("[Content_Types].xml").unwrap()).unwrap();
        assert!(!types.contains("xmlsignature") && !types.contains("sigs"), "{name}: {types}");
        let rels = String::from_utf8(package.read("_rels/.rels").unwrap()).unwrap();
        assert!(!rels.contains("digital-signature") && rels.contains("officeDocument"), "{name}: {rels}");
        // Every other part is the same bytes as before, and none is lost.
        for part in original.names().filter(|n| !n.starts_with("_xmlsignatures/") && *n != "[Content_Types].xml" && *n != "_rels/.rels") {
            assert_eq!(package.read(part).unwrap(), original.read(part).unwrap(), "{name}: {part}");
        }
        assert!(package.contains(main), "{name}");
        // Unsigned: nothing to take out the second time.
        assert!(ibis_ooxml::signature::strip_bytes(&stripped).unwrap().is_none(), "{name}");
    }
}

/// A signature written by Microsoft's own code (`System.IO.Packaging`'s `PackageDigitalSignatureManager`, `scripts/corpus/make_signed_opc_samples.ps1`: the signature in
/// `package/services/digital-signature/`, the key written bare before the certificate, the root relationships signed whole) is read as consistent and names its signer; the copy with
/// the bytes of the main part changed does not agree. The signer was missing: the name was taken from the first key, the bare one, which has none.
#[test]
fn a_signature_of_microsofts_package_code_is_consistent_and_names_its_signer() {
    let report = only_report(&open("editing/opc-signed-ms.docx"));
    assert_eq!(report.status, Status::Consistent, "{report:?}");
    assert_eq!(report.signature_value, Some(Check::Match));
    assert!(report.signer.as_deref().is_some_and(|s| s.contains("ibisOffice research signer")), "the signer: {:?}", report.signer);
    let changed = only_report(&open("editing/opc-signed-ms-text.docx"));
    assert_eq!(changed.status, Status::Mismatch, "{changed:?}");
    assert!(changed.references.iter().any(|r| r.uri.starts_with("/word/document.xml") && r.check == Check::Mismatch), "{:?}", changed.references);
    assert!(changed.signer.as_deref().is_some_and(|s| s.contains("ibisOffice research signer")), "the signer of the changed file: {:?}", changed.signer);
}

/// Signatures written by Office itself (Word, Excel and PowerPoint, Windows, `scripts/corpus/sign_with_office_win.ps1`: `_xmlsignatures/sig1.xml` with the Office object and the XAdES properties,
/// SHA-256, the relationships signed by `SourceId`): read as consistent with their signer, and what they cover is every part but the document properties, the content types and the
/// signature's own parts (measured: GitHub issue #232 T-O1).
#[test]
fn signatures_written_by_office_are_consistent_and_cover_the_parts_but_the_properties() {
    for name in ["signature/office-signed-docx-report.docx", "signature/office-signed-xlsx-sales.xlsx", "signature/office-signed-text-outline-glow.pptx"] {
        let package = open(name);
        let report = only_report(&package);
        assert_eq!(report.status, Status::Consistent, "{name}: {report:?}");
        assert_eq!(report.signature_value, Some(Check::Match), "{name}");
        assert!(report.signer.as_deref().is_some_and(|s| s.contains("ibisOffice research signer")), "{name}: {:?}", report.signer);
        let covered: Vec<String> = report.references.iter().filter(|r| r.in_manifest).map(|r| r.uri.split('?').next().unwrap_or("").trim_start_matches('/').to_string()).collect();
        assert!(covered.len() >= 5, "{name}: {covered:?}");
        assert!(covered.iter().all(|c| !c.starts_with("docProps/") && !c.starts_with("_xmlsignatures/") && c != "[Content_Types].xml"), "{name}: {covered:?}");
        // Every other part of the package is covered.
        let others: Vec<String> = package.names().filter(|n| !n.ends_with('/') && !n.starts_with("docProps/") && !n.starts_with("_xmlsignatures/") && !n.starts_with("[trash]/") && *n != "[Content_Types].xml").map(str::to_string).collect();
        for part in &others {
            assert!(covered.iter().any(|c| c == part), "{name}: {part} is not covered ({covered:?})");
        }
    }
}

const SIGNED_BY_OFFICE: [&str; 3] = ["signature/office-signed-docx-report.docx", "signature/office-signed-xlsx-sales.xlsx", "signature/office-signed-text-outline-glow.pptx"];

fn scope_of(package: &Package) -> ibis_ooxml::signature::Scope {
    only_report(package).scope.expect("a signature that is not malformed has its scope")
}

/// A package with `bytes` as part `name` (registered in `[Content_Types].xml` as `content_type`), saved and opened again: the part is added after the signing.
fn with_part(package: &mut Package, name: &str, content_type: &str, bytes: &[u8]) -> Package {
    package.set_bytes(name, bytes.to_vec());
    package.set_override(name, content_type).unwrap();
    Package::open(package.save(Default::default()).unwrap()).unwrap()
}

/// T1, T-O1 (R1, R2, R16): the signatures of Office (the three formats) and of Microsoft's package code cover every part there is to cover (the document properties, which Office leaves out, and
/// the signature's own parts, the content types and Word's `[trash]/` entries are not asked about); no content type has changed.
#[test]
fn a_signature_that_lists_every_part_has_nothing_uncovered() {
    for name in SIGNED_BY_OFFICE.into_iter().chain(["editing/opc-signed-ms.docx"]) {
        let scope = scope_of(&open(name));
        assert_eq!(scope, ibis_ooxml::signature::Scope::default(), "{name}: {scope:?}");
    }
}

/// T2, T3 (R2): a part added after the signing is the one part not covered, in the three formats of Office's and in the file Microsoft's code signed (the part is in `[Content_Types].xml`).
#[test]
fn a_part_added_after_the_signing_is_reported_as_not_covered() {
    for (name, added) in [("signature/office-signed-docx-report.docx", "word/media/extra.png"), ("signature/office-signed-xlsx-sales.xlsx", "xl/media/extra.png"), ("signature/office-signed-text-outline-glow.pptx", "ppt/media/extra.png")] {
        let mut package = open(name);
        let changed = with_part(&mut package, added, "image/png", b"not a picture");
        let scope = scope_of(&changed);
        assert_eq!(scope.uncovered_parts, vec![added.to_string()], "{name}");
        assert!(scope.content_type_changes.is_empty(), "{name}");
        // The status is the one of the digests: the part is not one the signature lists (what Office says of it is not measured yet).
        assert_eq!(only_report(&changed).status, Status::Consistent, "{name}");
    }
    let scope = scope_of(&open("editing/opc-signed-ms-added-part.docx"));
    assert_eq!(scope.uncovered_parts, vec!["word/ibis-added-part.xml".to_string()]);
    // Two parts: a part and its relationships.
    let mut package = open("signature/office-signed-docx-report.docx");
    package.set_bytes("customXml/item2.xml", b"<x/>".to_vec());
    package.set_override("customXml/item2.xml", "application/xml").unwrap();
    package.set_bytes("customXml/_rels/item2.xml.rels", b"<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"/>".to_vec());
    let changed = Package::open(package.save(Default::default()).unwrap()).unwrap();
    assert_eq!(scope_of(&changed).uncovered_parts, vec!["customXml/_rels/item2.xml.rels".to_string(), "customXml/item2.xml".to_string()]);
}

/// T-O1, T22 (R2): the document properties are not listed by Office: changing them, or a part that is none of the signature's, does not make them uncovered; the signature's own parts and
/// the content types are never asked about.
#[test]
fn the_document_properties_are_not_asked_about() {
    let mut package = open("signature/office-signed-docx-report.docx");
    let core = package.read("docProps/core.xml").unwrap();
    package.set_bytes("docProps/core.xml", [core, b"<!-- changed -->".to_vec()].concat());
    package.set_bytes("docProps/custom.xml", b"<Properties/>".to_vec());
    package.set_override("docProps/custom.xml", "application/xml").unwrap();
    let changed = Package::open(package.save(Default::default()).unwrap()).unwrap();
    assert!(scope_of(&changed).uncovered_parts.is_empty());
}

/// T18 (R7): the content type of a signed part changed in `[Content_Types].xml` (the bytes are the same): the digests agree and the part is reported with both types. A type that differs only in case is
/// the same.
#[test]
fn a_changed_content_type_of_a_signed_part_is_reported() {
    let scope = scope_of(&open("editing/opc-signed-ms-content-type.docx"));
    assert_eq!(scope.content_type_changes.len(), 1, "{scope:?}");
    assert_eq!(scope.content_type_changes[0].part, "word/document.xml");
    assert!(scope.content_type_changes[0].signed.contains("wordprocessingml.document.main+xml"));
    assert!(scope.content_type_changes[0].now.is_some());
    assert!(scope.uncovered_parts.is_empty());
    // Case only.
    let mut package = open("signature/office-signed-docx-report.docx");
    let kind = package.content_type("word/styles.xml").unwrap().unwrap();
    package.set_override("word/styles.xml", &kind.to_uppercase()).unwrap();
    let same = Package::open(package.save(Default::default()).unwrap()).unwrap();
    assert!(scope_of(&same).content_type_changes.is_empty());
}

/// T6 (R5): a signed part changed: its digest does not agree, and nothing is uncovered (the checks are as they were).
#[test]
fn a_changed_signed_part_has_nothing_uncovered() {
    let report = only_report(&open("editing/opc-signed-ms-text.docx"));
    assert_eq!(report.status, Status::Mismatch);
    assert_eq!(report.scope.clone().expect("scope"), ibis_ooxml::signature::Scope::default());
}

/// T10, T14, T16, T17 (R6): the relationships a signature lists are the ones its transform selects (Office lists every relationship of a signed relationships part by its id, but those of the
/// package's root other than the document's own); a relationship added after the signing, external or to a part, is not listed. Office's own files have none unlisted (the document properties and the
/// signature's origin are not asked about), and the digests agree: the part's digest looks only at the selected relationships.
#[test]
fn a_relationship_added_after_the_signing_is_reported_as_not_listed() {
    for (name, rels_source) in [("signature/office-signed-docx-report.docx", "word/document.xml"), ("signature/office-signed-xlsx-sales.xlsx", "xl/workbook.xml"), ("signature/office-signed-text-outline-glow.pptx", "ppt/presentation.xml")] {
        assert!(scope_of(&open(name)).unlisted_relationships.is_empty(), "{name}");
        let mut package = open(name);
        let id = package.add_relationship(rels_source, "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink", "https://example.com/", true).unwrap();
        let changed = Package::open(package.save(Default::default()).unwrap()).unwrap();
        let report = only_report(&changed);
        let scope = report.scope.clone().expect("scope");
        assert_eq!(scope.unlisted_relationships.len(), 1, "{name}: {:?}", scope.unlisted_relationships);
        assert_eq!(scope.unlisted_relationships[0].id, id, "{name}");
        assert!(scope.unlisted_relationships[0].external && scope.unlisted_relationships[0].target == "https://example.com/", "{name}");
        // The digests agree (the added relationship is not in the selection), and Office says the signature is invalid (Word, Excel and PowerPoint, T-O3, 2026-11-30): a Mismatch.
        assert!(report.references.iter().all(|r| r.check == Check::Match), "{name}: the digests agree");
        assert_eq!(report.status, Status::Mismatch, "{name}: {report:?}");
        // A relationship added to the package's root, to a part: also unlisted.
        let mut package = open(name);
        package.set_bytes("customXml/item9.xml", b"<x/>".to_vec());
        package.set_override("customXml/item9.xml", "application/xml").unwrap();
        let id = package.add_relationship("", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXml", "customXml/item9.xml", false).unwrap();
        let changed = Package::open(package.save(Default::default()).unwrap()).unwrap();
        let scope = scope_of(&changed);
        assert!(scope.unlisted_relationships.iter().any(|r| r.id == id && r.rels_part == "_rels/.rels"), "{name}: {:?}", scope.unlisted_relationships);
    }
}

/// T11 (R6): a relationship the signature lists, changed: the digest of the relationships part does not agree (and it is not "unlisted").
#[test]
fn a_changed_listed_relationship_is_a_mismatch_not_an_unlisted_one() {
    let mut package = open("signature/office-signed-docx-report.docx");
    let text = String::from_utf8(package.read("word/_rels/document.xml.rels").unwrap()).unwrap();
    package.set_bytes("word/_rels/document.xml.rels", text.replacen("Target=\"styles.xml\"", "Target=\"styles2.xml\"", 1).into_bytes());
    let changed = Package::open(package.save(Default::default()).unwrap()).unwrap();
    let report = only_report(&changed);
    assert_eq!(report.status, Status::Mismatch, "{report:?}");
    assert!(report.references.iter().any(|r| r.uri.starts_with("/word/_rels/document.xml.rels") && r.check == Check::Mismatch));
    assert!(report.scope.expect("scope").unlisted_relationships.is_empty());
}


/// T-O7 (R4): the content type of a signed part changed after the signing: PowerPoint says the signature is invalid, Word and Excel say it is valid (Office 365 COM, 2026-11-30, `Signature.IsValid` of the theme
/// part set to `application/xml`).
#[test]
fn a_changed_content_type_is_a_mismatch_for_a_presentation_only() {
    for (name, theme, mismatch) in [("signature/office-signed-docx-report.docx", "word/theme/theme1.xml", false), ("signature/office-signed-xlsx-sales.xlsx", "xl/theme/theme1.xml", false), ("signature/office-signed-text-outline-glow.pptx", "ppt/theme/theme1.xml", true)] {
        let mut package = open(name);
        package.set_override(theme, "application/xml").unwrap();
        let changed = Package::open(package.save(Default::default()).unwrap()).unwrap();
        let report = only_report(&changed);
        assert_eq!(report.scope.as_ref().expect("scope").content_type_changes.len(), 1, "{name}");
        assert_eq!(report.status, if mismatch { Status::Mismatch } else { Status::Consistent }, "{name}: {report:?}");
    }
}

/// R9: with several signatures, the parts no signature lists are those every one of them leaves out.
#[test]
fn the_parts_no_signature_lists_are_the_ones_every_signature_leaves_out() {
    use ibis_ooxml::signature::{Scope, SignatureReport, Status, uncovered_by_every_signature};
    let report = |uncovered: &[&str], unchecked: bool| SignatureReport {
        part: "_xmlsignatures/sig.xml".into(), status: Status::Consistent, malformed: None, signer: None, certificates: Vec::new(), signing_time: None, signature_value: None, references: Vec::new(),
        scope: Some(Scope { uncovered_parts: uncovered.iter().map(|s| s.to_string()).collect(), unchecked, ..Scope::default() }),
        timestamps: Vec::new(),
    };
    assert_eq!(uncovered_by_every_signature(&[report(&["a", "b"], false), report(&["b", "c"], false)]), vec!["b".to_string()]);
    assert_eq!(uncovered_by_every_signature(&[report(&["a"], false), report(&[], false)]), Vec::<String>::new(), "a signature that lists everything leaves none");
    assert_eq!(uncovered_by_every_signature(&[report(&["a"], false), report(&["a"], true)]), Vec::<String>::new(), "unchecked: not said");
    assert_eq!(uncovered_by_every_signature(&[report(&["x"], false)]), vec!["x".to_string()]);
}

/// T31, T-O5 (R9): a file Office signed twice (Word, Excel, PowerPoint: `signature/office-signed-twice-*`, `scripts/corpus/measure_signature_scope_win.ps1`): two signatures, each consistent, and Office says both are
/// valid (`Signature.IsValid` True, True, 2026-11-30). The second signature does not list the first's part (`_xmlsignatures/` is not signed); after a part is added, each lists it as not covered, and it is
/// the part no signature of the file lists.
#[test]
fn a_file_signed_twice_has_two_consistent_signatures_and_the_added_part_is_covered_by_none() {
    use ibis_ooxml::signature::uncovered_by_every_signature;
    for (name, added) in [("signature/office-signed-twice-docx.docx", "word/media/extra.png"), ("signature/office-signed-twice-xlsx.xlsx", "xl/media/extra.png"), ("signature/office-signed-twice-pptx.pptx", "ppt/media/extra.png")] {
        let mut package = open(name);
        let Inspection::Signed(reports) = inspect(&package) else { panic!("{name}: signed") };
        assert_eq!(reports.len(), 2, "{name}");
        for r in &reports {
            assert_eq!(r.status, Status::Consistent, "{name}: {r:?}");
            assert!(r.references.iter().all(|x| !x.uri.contains("_xmlsignatures")), "{name}: a signature does not list the signature parts");
        }
        assert!(uncovered_by_every_signature(&reports).is_empty(), "{name}");
        let changed = with_part(&mut package, added, "image/png", b"not a picture");
        let Inspection::Signed(reports) = inspect(&changed) else { panic!("{name}: signed") };
        assert!(reports.iter().all(|r| r.scope.as_ref().unwrap().uncovered_parts == vec![added.to_string()]), "{name}");
        assert_eq!(uncovered_by_every_signature(&reports), vec![added.to_string()], "{name}");
        assert!(reports.iter().all(|r| r.status == Status::Consistent), "{name}: Office says both are still valid");
    }
}
