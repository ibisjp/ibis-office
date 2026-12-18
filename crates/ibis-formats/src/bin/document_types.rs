// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! `ibis-document-types macos|ios`: the document types of the app's Info.plist (`ibis_formats::document_types`), printed. The macOS bundle script puts the output in the
//! plist at each bundle; the iOS one is checked in between the marks of `apps/ios/Info.plist` (a test compares).
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("macos") => print!("{}", ibis_formats::document_types::macos_fragment()),
        Some("ios") => print!("{}", ibis_formats::document_types::ios_fragment()),
        Some("android") => print!("{}", ibis_formats::document_types::android_manifest_mimes()),
        Some("android-send") => print!("{}", ibis_formats::document_types::android_send_manifest_mimes()),
        Some("linux-desktop-mime") => println!("{}", ibis_formats::document_types::linux_desktop_mime_line()),
        Some("linux-mime-xml") => print!("{}", ibis_formats::document_types::linux_mime_xml()),
        Some("windows-kinds") => {
            for (progid, extensions) in ibis_formats::document_types::windows_kinds() {
                println!("{progid}\t{}", extensions.join(" "));
            }
        }
        _ => {
            eprintln!("usage: ibis-document-types macos|ios|android|android-send|linux-desktop-mime|linux-mime-xml|windows-kinds");
            std::process::exit(64);
        }
    }
}
