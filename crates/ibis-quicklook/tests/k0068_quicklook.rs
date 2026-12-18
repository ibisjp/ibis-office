// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0068・K0069: the tests of the design `tasks/doc/test-design/K0068-K0069.md` that need no renderer (Q3's bound, Q7, Q8's no-crash).
use ibis_quicklook::*;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scratch(name: &str, len: usize) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, vec![b'a'; len]).unwrap();
    path
}

/// The `<string>` values of the plist's `QLSupportedContentTypes` array.
fn types_of(plist: &str) -> Vec<String> {
    let after = plist.split("<key>QLSupportedContentTypes</key>").nth(1).expect("QLSupportedContentTypes");
    let array = after.split("</array>").next().unwrap();
    array.split("<string>").skip(1).map(|s| s.split("</string>").next().unwrap().to_string()).collect()
}

const PLISTS: [&str; 4] = ["apps/ios/quicklook/Info.plist", "apps/ios/quicklook/Info-thumbnail.plist", "apps/macos/quicklook/Info.plist", "apps/macos/quicklook/Info-thumbnail.plist"];

/// Q7: the extensions' type lists hold no type the OS keeps for itself (docx, xlsx, pptx, csv, rtf, pdf, doc, xls, ppt) and no old identifier of another maker.
#[test]
fn ql7_the_plist_lists_only_the_types_the_os_leaves() {
    let kept = [
        "org.openxmlformats.wordprocessingml.document",
        "org.openxmlformats.spreadsheetml.sheet",
        "org.openxmlformats.presentationml.presentation",
        "public.comma-separated-values-text",
        "public.rtf",
        "com.adobe.pdf",
        "com.microsoft.word.doc",
        "com.microsoft.excel.xls",
        "com.microsoft.powerpoint.ppt",
    ];
    for plist in PLISTS {
        let text = std::fs::read_to_string(root().join(plist)).unwrap();
        let types = types_of(&text);
        assert!(!types.is_empty(), "{plist}");
        for t in &types {
            assert!(!kept.contains(&t.as_str()), "{plist}: {t} is the OS's");
            assert!(!t.starts_with("dev.sorane."), "{plist}: {t} is an old identifier (the bundle ID is jp.ne.ibis.office)");
        }
        assert!(!text.contains("dev.sorane."), "{plist}: an old identifier");
    }
}

/// Q7: the types the extensions are for are there (tsv, markdown, the ODF ones, xlsb, and the fixed layout ones under jp.ne.ibis.office.*).
#[test]
fn ql7_the_plist_lists_the_types_ibisoffice_draws() {
    for plist in ["apps/ios/quicklook/Info.plist", "apps/ios/quicklook/Info-thumbnail.plist"] {
        let types = types_of(&std::fs::read_to_string(root().join(plist)).unwrap());
        for want in [
            "public.tab-separated-values-text",
            "net.daringfireball.markdown",
            "org.oasis-open.opendocument.text",
            "org.oasis-open.opendocument.spreadsheet",
            "org.oasis-open.opendocument.presentation",
            "jp.ne.ibis.ibisOffice.xps",
            "jp.ne.ibis.ibisOffice.oxps",
            "jp.ne.ibis.ibisOffice.xdw",
            "jp.ne.ibis.ibisOffice.xbd",
        ] {
            assert!(types.iter().any(|t| t == want), "{plist}: {want}");
        }
    }
}

/// Q3: a text file over the limit is read only as far as the limit (an 11 MB csv/tsv), a binary file over its limit is not read (`Limits::IOS` 1 MiB / 20 MiB for K0068, and platform `Limits::default()`).
#[test]
fn ql3_a_large_input_is_cut_not_read() {
    // Platform default limits (macOS: 4 MiB / 256 MiB per K0253; iOS: 1 MiB / 20 MiB per K0068).
    let defaults = Limits::default();
    let tsv = scratch("ql3.tsv", 11 << 20);
    let input = read_input(&tsv, defaults).unwrap();
    assert_eq!(input.bytes.len() as u64, defaults.text);
    assert!(input.cut);
    let small = scratch("ql3-small.tsv", 1000);
    let input = read_input(&small, defaults).unwrap();
    assert_eq!((input.bytes.len(), input.cut), (1000, false));
    let over_default = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ql3-over-default.xlsb");
    let over_file = std::fs::File::create(&over_default).unwrap();
    over_file.set_len(defaults.binary + 1).unwrap();
    assert_eq!(read_input(&over_default, defaults).unwrap_err(), Status::TooLarge);
    assert_eq!(judge("md", defaults.text + 1, defaults), Verdict::Read { cut: Some(defaults.text) });
    assert_eq!(judge("XPS", defaults.binary + 1, defaults), Verdict::TooLarge);

    // K0068 iOS 120 MB extension bounds (1 MiB text / 20 MiB binary) stay enforced identically.
    let ios = Limits::IOS;
    let input_ios = read_input(&tsv, ios).unwrap();
    assert_eq!(input_ios.bytes.len() as u64, 1 << 20);
    assert!(input_ios.cut);
    let xls = scratch("ql3.xlsb", (20 << 20) + 1);
    assert_eq!(read_input(&xls, ios).unwrap_err(), Status::TooLarge);
    let ok = scratch("ql3-ok.xlsb", 20 << 20);
    assert_eq!(read_input(&ok, ios).unwrap().bytes.len(), 20 << 20);
    // The decision is made from the size alone.
    assert_eq!(judge("md", 5 << 20, ios), Verdict::Read { cut: Some(1 << 20) });
    assert_eq!(judge("XPS", 21 << 20, ios), Verdict::TooLarge);
}

/// Q8: a file that cannot be read, a file nothing draws and a drawing that panics are statuses (the extension draws a card from them), never a crash.
#[test]
fn ql8_failure_gives_a_card_not_a_crash() {
    let missing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("no-such-file.tsv");
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ql8.pdf");
    assert_eq!(render_pdf(&missing, &out, Limits::default(), 1), Status::Failed);
    let garbage = scratch("ql8.xps", 100);
    assert_eq!(render_pdf(&garbage, &out, Limits::default(), 1), Status::Unsupported, "no renderer registered");
    assert_eq!(guarded(|| panic!("the drawing went wrong")), Status::Panicked);
    assert_eq!(guarded(|| Status::Ok), Status::Ok);
    // The C interface answers the same without crashing on a null or bad path.
    let status = unsafe { ibis_quicklook::ibis_ql_render_pdf(std::ptr::null(), std::ptr::null(), 0, 0, 1) };
    assert_eq!(status, Status::Failed as i32);
    assert_eq!(ibis_quicklook::ibis_ql_memory_ok(1 << 20), 1);
}
