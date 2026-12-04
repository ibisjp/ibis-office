// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #347 T13 (design: `tasks/doc/test-design/issue-347.md`): a password-protected OpenDocument file (its manifest has `encryption-data`: `test/editing/odf-encrypted.ods`, the sample
//! `xlsx-legacy-at.ods` with that entry on `content.xml`) and an encrypted HWP 5.0 file (a file header with the flag) are refused with a reason, not shown as a broken file or opened as nothing.

fn editing(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(name)).unwrap()
}

#[test]
fn t13_an_encrypted_opendocument_file_is_refused_with_a_reason() {
    if !fixtures_present() { return; }
    let plain = editing("xlsx-legacy-at.ods");
    assert!(!ibis_odf::is_encrypted(&plain));
    assert!(ibis_odf::open(plain).is_ok());
    let encrypted = editing("odf-encrypted.ods");
    assert!(ibis_odf::is_encrypted(&encrypted));
    let said = ibis_odf::open(encrypted).err().expect("refused").to_string();
    assert!(said.contains("password") && said.contains("OpenDocument"), "{said}");
}

#[test]
fn t13_an_encrypted_hwp_is_refused_with_a_reason() {
    if !fixtures_present() { return; }
    let mut header = vec![0u8; 256];
    header[..17].copy_from_slice(b"HWP Document File");
    header[35] = 5;
    header[36..40].copy_from_slice(&2u32.to_le_bytes());
    let file = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("FileHeader", header)]);
    assert!(ibis_formats::hwp::is_hwp(&file));
    let said = ibis_formats::hwp::open(&file).err().expect("refused").to_string();
    assert!(said.contains("encrypted"), "{said}");
}

/// T14, T15: a protected package whose method is not one of those read (Extensible, 3.3), whose `EncryptionInfo` is cut short, or whose version is unknown is refused with a reason (an error, not a
/// package read as empty, and not "wrong password"); a wrong password stays `WrongPassword`.
#[test]
fn t14_unsupported_or_damaged_protection_is_refused_with_a_reason() {
    if !fixtures_present() { return; }
    use ibis_ooxml::cfb::{self, Item};
    use ibis_formats::DecryptError;
    let file = editing("docx-encrypted.docx");
    assert_eq!(ibis_formats::decrypt(&file, "ibis124"), Err(DecryptError::WrongPassword));
    let info = cfb::stream(&file, "EncryptionInfo").unwrap();
    let package = cfb::stream(&file, "EncryptedPackage").unwrap();
    let made = |info: Vec<u8>, package: Vec<u8>| cfb::write(&[Item::stream("EncryptionInfo", info), Item::stream("EncryptedPackage", package)]);
    let mut extensible = info.clone();
    extensible[0..4].copy_from_slice(&[3, 0, 3, 0]);
    let unknown = {
        let mut i = info.clone();
        i[0..4].copy_from_slice(&[9, 0, 9, 0]);
        i
    };
    for (what, file) in [("Extensible 3.3", made(extensible, package.clone())), ("an unknown version", made(unknown, package.clone())), ("a cut EncryptionInfo", made(info[..20].to_vec(), package.clone())), ("an empty EncryptedPackage", made(info.clone(), Vec::new()))] {
        assert!(ibis_formats::is_encrypted(&file), "{what}: still a protected file");
        let error = ibis_formats::decrypt(&file, "ibis123").expect_err(what);
        assert_ne!(error, DecryptError::WrongPassword, "{what}: is not a wrong password");
        assert!(!error.to_string().is_empty(), "{what}: says why");
    }
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}
