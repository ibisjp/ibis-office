// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! PDFs with an open password (GitHub issue #352): the user password and the owner password open them, no password and a
//! wrong one are told apart by `ErrorKind`. Fixtures: `scripts/make-pdf-password-fixtures.py` (user `user1`, owner `own1`).

use ibis_pdf::{ErrorKind, PdfContainer};

const WITH_USER: [(&str, &[u8]); 5] = [
    ("RC4 40-bit, R2", include_bytes!("fixtures/password/rc4-40.pdf")),
    ("RC4 128-bit, R3", include_bytes!("fixtures/password/rc4-128.pdf")),
    ("AES-128, R4", include_bytes!("fixtures/password/aes-128.pdf")),
    ("AES-256, R6", include_bytes!("fixtures/password/aes-256.pdf")),
    ("AES-256 with a Japanese password, R6", include_bytes!("fixtures/password/aes-256-japanese.pdf")),
];
/// "Password text 0352" as the hex string the page writes.
const HEX: &str = "50617373776f726420746578742030333532";
const JAPANESE: &str = "ぱすわーど１";

fn user_password(name: &str) -> &'static str {
    if name.contains("Japanese") { JAPANESE } else { "user1" }
}

fn page_text(container: &mut PdfContainer) -> String {
    let pages = ibis_pdf::scene::collect_pages(container).expect("pages");
    let page = container.resolve(pages[0].object_id).expect("page");
    let mut contents = container.deref(page.as_dict().expect("dict").get(b"Contents").expect("contents")).expect("stream");
    if let ibis_pdf::CosObj::Array(parts) = &contents {
        contents = container.deref(&parts[0]).expect("first part");
    }
    let ibis_pdf::CosObj::Stream { dict, data } = contents else { panic!("contents not a stream") };
    String::from_utf8_lossy(&container.decode_stream(&dict, &data).expect("decoded")).into_owned()
}

#[test]
fn no_password_says_a_password_is_needed_and_a_wrong_one_says_it_is_wrong() {
    for (name, bytes) in WITH_USER {
        let none = PdfContainer::from_bytes(bytes.to_vec()).err().unwrap_or_else(|| panic!("{name}: opened"));
        assert_eq!(none.kind(), ErrorKind::NeedsPassword, "{name}");
        let wrong = PdfContainer::from_bytes_with_password(bytes.to_vec(), "nope").err().unwrap_or_else(|| panic!("{name}: opened"));
        assert_eq!(wrong.kind(), ErrorKind::WrongPassword, "{name}");
    }
}

#[test]
fn the_user_password_and_the_owner_password_open_the_file() {
    for (name, bytes) in WITH_USER {
        for password in [user_password(name), "own1"] {
            let mut container = PdfContainer::from_bytes_with_password(bytes.to_vec(), password).unwrap_or_else(|e| panic!("{name} {password}: {e}"));
            assert!(container.is_encrypted(), "{name}");
            let text = page_text(&mut container);
            assert!(text.contains(HEX), "{name} {password}: {text}");
        }
    }
}

#[test]
fn a_file_only_the_owner_restricts_opens_without_a_password() {
    for bytes in [include_bytes!("fixtures/password/rc4-128-owner-only.pdf").as_slice(), include_bytes!("fixtures/password/aes-256-owner-only.pdf")] {
        let mut container = PdfContainer::from_bytes(bytes.to_vec()).expect("opens");
        assert!(page_text(&mut container).contains(HEX));
    }
}

#[test]
fn a_long_or_odd_password_does_not_panic() {
    for (_, bytes) in WITH_USER {
        for password in ["", "€", "😀😀😀", &"あ".repeat(300), " user1 "] {
            let _ = PdfContainer::from_bytes_with_password(bytes.to_vec(), password);
        }
    }
}

#[test]
fn a_file_written_again_with_its_encryption_opens_with_the_same_passwords_and_keeps_its_page() {
    for (name, bytes) in WITH_USER {
        let mut opened = PdfContainer::from_bytes_with_password(bytes.to_vec(), user_password(name)).expect("opens");
        let encryption = opened.encryption().expect("encrypted").clone();
        // The clear file (what the window reads), then written again with the encryption of the original.
        let clear = opened.save(ibis_pdf::SaveMode::FullRewrite).expect("clear");
        assert!(!clear.windows(8).any(|w| w == b"/Encrypt"), "{name}");
        let mut again = PdfContainer::from_bytes(clear).expect("clear opens");
        let sealed = again.save_encrypted(&encryption).expect("sealed");
        assert!(sealed.windows(8).any(|w| w == b"/Encrypt"), "{name}");
        assert!(PdfContainer::from_bytes(sealed.clone()).err().is_some_and(|e| e.kind() == ErrorKind::NeedsPassword), "{name}: asks again");
        for password in [user_password(name), "own1"] {
            let mut reopened = PdfContainer::from_bytes_with_password(sealed.clone(), password).unwrap_or_else(|e| panic!("{name} {password}: {e}"));
            assert!(page_text(&mut reopened).contains(HEX), "{name} {password}");
        }
    }
}

#[test]
fn permissions_are_the_files_for_the_user_password_and_everything_for_the_owner_password() {
    for (name, bytes) in [("RC4 128", include_bytes!("fixtures/password/restricted-rc4-128.pdf").as_slice()), ("AES 256", include_bytes!("fixtures/password/restricted-aes-256.pdf"))] {
        let user = PdfContainer::from_bytes_with_password(bytes.to_vec(), "user1").expect("user");
        assert_eq!(user.permissions(), ibis_pdf::Permissions { print: false, modify: false, copy: false, annotate: false }, "{name}");
        let owner = PdfContainer::from_bytes_with_password(bytes.to_vec(), "own1").expect("owner");
        assert_eq!(owner.permissions(), ibis_pdf::Permissions::ALL, "{name}");
    }
    // A file with no restriction gives everything to the user password too.
    let free = PdfContainer::from_bytes_with_password(include_bytes!("fixtures/password/aes-256.pdf").to_vec(), "user1").expect("user");
    assert_eq!(free.permissions(), ibis_pdf::Permissions::ALL);
}
