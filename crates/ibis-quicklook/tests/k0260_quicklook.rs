// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0260 Quick Look tests (T18, T19).

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ibis_quicklook::{InputClass, Limits, Status, Verdict, classify, judge, render_pdf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn test_tmp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// K0260 T18: `.eml` is classified as `InputClass::Binary` (D1-A), respects iOS 20 MiB and macOS 256 MiB
/// exact boundaries (`TooLarge` at +1 byte), and renders first-page PDF via `ql_render` (on the OS
/// main thread so macOS `MacPlatform` succeeds cleanly) with zero external network requests.
#[test]
fn eml_t18_quicklook_classify_limits_and_pdf_no_network() {
    assert_eq!(classify("eml"), InputClass::Binary);
    assert_eq!(classify("EML"), InputClass::Binary);

    // Exact iOS 20 MiB boundary and +1 byte -> TooLarge.
    assert_eq!(judge("eml", Limits::IOS.binary, Limits::IOS), Verdict::Read { cut: None });
    assert_eq!(judge("eml", Limits::IOS.binary + 1, Limits::IOS), Verdict::TooLarge);

    // Exact macOS 256 MiB boundary and +1 byte -> TooLarge.
    assert_eq!(judge("eml", Limits::MACOS.binary, Limits::MACOS), Verdict::Read { cut: None });
    assert_eq!(judge("eml", Limits::MACOS.binary + 1, Limits::MACOS), Verdict::TooLarge);

    // Local TCP listener monitoring any unexpected HTTP connection during real Quick Look PDF render.
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback monitor");
    let addr = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let hits_bg = Arc::clone(&hits);
    let stop_bg = Arc::clone(&stop);
    let monitor = std::thread::spawn(move || {
        while !stop_bg.load(Ordering::Relaxed) {
            if listener.accept().is_ok() {
                hits_bg.fetch_add(1, Ordering::SeqCst);
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    });

    let tmp = test_tmp_dir("ibis_k0260_t18");
    let eml_path = tmp.join("sample.eml");
    let out_pdf = tmp.join("out.pdf");
    // 1x1 valid PNG (base64) for cid: inline image test alongside remote HTTP image.
    const TINY_PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let eml = format!(
        "From: alice@example.com\r\n\
         To: bob@example.com\r\n\
         Subject: Quick Look Test\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: multipart/related; boundary=\"qlrel\"\r\n\r\n\
         --qlrel\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n\
         <html><body><p>Hello Quick Look</p><img src=\"cid:logo@example.com\" alt=\"logo\"/><img src=\"http://{addr}/pixel.png\" alt=\"remote\"/></body></html>\r\n\
         --qlrel\r\n\
         Content-Type: image/png\r\n\
         Content-Transfer-Encoding: base64\r\n\
         Content-ID: <logo@example.com>\r\n\r\n\
         {TINY_PNG_B64}\r\n\
         --qlrel--\r\n"
    );
    std::fs::write(&eml_path, eml.as_bytes()).unwrap();

    // Run `ql_render` in a subprocess so `ibis_ql_prepare()` runs on the process main thread
    // (required by `MacPlatform::new` on macOS, and matches the real Quick Look extension flow).
    let output = Command::new(env!("CARGO_BIN_EXE_ql_render"))
        .arg(&eml_path)
        .arg(&out_pdf)
        .arg("--pages")
        .arg("1")
        .env("HOME", &tmp)
        .env("IBIS_DATA_DIR", &tmp)
        .output()
        .expect("spawn ql_render");

    stop.store(true, Ordering::Relaxed);
    let _ = monitor.join();

    assert!(
        output.status.success(),
        "ql_render failed: status={:?} stdout={} stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let status_code: i32 = String::from_utf8_lossy(&output.stdout)
        .lines()
        .last()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or_else(|| {
            panic!(
                "missing numeric status from ql_render: stdout={} stderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )
        });
    assert_eq!(status_code, Status::Ok as i32, "Quick Look PDF render for .eml must succeed");
    let pdf_bytes = std::fs::read(&out_pdf).expect("Quick Look PDF must exist");
    assert!(pdf_bytes.starts_with(b"%PDF-"), "Quick Look output must be a valid PDF");
    assert_eq!(hits.load(Ordering::SeqCst), 0, "Quick Look must make 0 external network requests");

    // Verify oversized file returns Status::TooLarge without invoking renderer or crashing.
    let status_too_large = render_pdf(&eml_path, &tmp.join("too-large.pdf"), Limits { text: 10, binary: 10 }, 1);
    assert_eq!(status_too_large, Status::TooLarge);

    // Verify sparse file exceeding platform default binary limit (macOS 256 MiB + 1 byte) returns TooLarge via `ql_render`.
    let oversized_path = tmp.join("oversized.eml");
    let oversized_pdf = tmp.join("oversized.pdf");
    let oversized_file = std::fs::File::create(&oversized_path).unwrap();
    oversized_file.set_len(Limits::default().binary + 1).unwrap();
    let over_out = Command::new(env!("CARGO_BIN_EXE_ql_render"))
        .arg(&oversized_path)
        .arg(&oversized_pdf)
        .arg("--pages")
        .arg("1")
        .env("HOME", &tmp)
        .env("IBIS_DATA_DIR", &tmp)
        .output()
        .expect("spawn ql_render for oversized .eml");
    assert!(over_out.status.success(), "ql_render must not crash on oversized .eml");
    let over_code: i32 = String::from_utf8_lossy(&over_out.stdout)
        .lines()
        .last()
        .and_then(|s| s.trim().parse().ok())
        .expect("oversized status code");
    assert_eq!(over_code, Status::TooLarge as i32, "oversized .eml must return Status::TooLarge");
    assert!(!oversized_pdf.exists(), "oversized .eml must not produce a PDF");

    let _ = std::fs::remove_dir_all(&tmp);
}

/// K0260 T19: macOS Quick Look, iOS Quick Look, and iOS app Info.plist all declare `com.apple.mail.email`.
#[test]
fn eml_t19_quicklook_plist_declares_com_apple_mail_email() {
    let plists = [
        "apps/macos/quicklook/Info.plist",
        "apps/macos/quicklook/Info-thumbnail.plist",
        "apps/ios/quicklook/Info.plist",
        "apps/ios/quicklook/Info-thumbnail.plist",
        "apps/ios/Info.plist",
    ];
    for rel in plists {
        let Some(text) = ibis_doc_model::test_fixture::app_text(rel) else { return };
        assert!(
            text.contains("<string>com.apple.mail.email</string>"),
            "{rel} must declare UTI com.apple.mail.email"
        );
    }
}

/// K0260 T44 regression guard (Bugs A, B, C):
/// - Bug A: every `fn ibis_ios_*` extern imported by `crates/gpui-ios/src/bridge.rs` must have a strong
///   definition in `apps/ios/main.m`, a host stub in `apps/ios/quicklook/IbisQLHost.m`, and a weak stub
///   in `crates/ibis-office-app/src/ios_host_stubs.rs`.
/// - Bug B: `apps/ios/Info.plist`'s `UTImportedTypeDeclarations` must import `com.apple.mail.email`
///   (`.eml`, `message/rfc822`) so iOS without Apple Mail (Simulator or Mail uninstalled) still resolves `.eml`.
/// - Bug C: `apps/ios/quicklook/PreviewProvider.m` must flip its CoreGraphics bitmap context before
///   calling `IbisQLDrawCard`, while `ThumbnailProvider.m` draws in UIKit's already-flipped current context.
#[test]
fn eml_t44_ios_quicklook_stubs_imported_uti_and_card_orientation() {
    let root = repo_root();

    // Bug A: verify every `fn ibis_ios_*` in gpui-ios/src/bridge.rs is backed in all 3 iOS host files.
    let bridge = std::fs::read_to_string(root.join("crates/gpui-ios/src/bridge.rs")).unwrap();
    // The iOS app and its Quick Look extension are in apps/, which the public tree leaves out: there only the crate's own files are checked.
    let main_m = ibis_doc_model::test_fixture::app_text("apps/ios/main.m");
    let ql_host = main_m.as_ref().and_then(|_| ibis_doc_model::test_fixture::app_text("apps/ios/quicklook/IbisQLHost.m"));
    let weak_stubs = std::fs::read_to_string(root.join("crates/ibis-office-app/src/ios_host_stubs.rs")).unwrap();

    let mut extern_fns = Vec::new();
    let mut in_extern = false;
    for line in bridge.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("unsafe extern \"C\"") || trimmed.starts_with("extern \"C\"") {
            in_extern = true;
            continue;
        }
        if in_extern && trimmed == "}" {
            in_extern = false;
            continue;
        }
        if in_extern {
            if let Some(rest) = trimmed.strip_prefix("fn ") {
                if let Some(name) = rest.split('(').next() {
                    let name = name.trim();
                    if name.starts_with("ibis_ios_") {
                        extern_fns.push(name.to_string());
                    }
                }
            }
        }
    }
    assert!(
        extern_fns.iter().any(|n| n == "ibis_ios_set_keyboard_type"),
        "expected ibis_ios_set_keyboard_type in gpui-ios/src/bridge.rs extern block"
    );
    for name in &extern_fns {
        if let (Some(main_m), Some(ql_host)) = (&main_m, &ql_host) {
            assert!(
                main_m.contains(&format!("{name}(")),
                "apps/ios/main.m missing definition for {name}"
            );
            assert!(
                ql_host.contains(&format!("{name}(")),
                "apps/ios/quicklook/IbisQLHost.m missing stub for {name}"
            );
        }
        assert!(
            weak_stubs.contains(&format!(".weak_definition _{name}")),
            "crates/ibis-office-app/src/ios_host_stubs.rs missing weak stub for {name}"
        );
    }

    // Bug B: apps/ios/Info.plist UTImportedTypeDeclarations must import non-CoreTypes external UTIs (.eml and .md/.markdown).
    if main_m.is_none() {
        return;
    }
    let ios_plist = ibis_doc_model::test_fixture::app_text("apps/ios/Info.plist").expect("apps/ is here");
    let imported = ios_plist
        .split("<key>UTImportedTypeDeclarations</key>")
        .nth(1)
        .expect("apps/ios/Info.plist must contain UTImportedTypeDeclarations");
    let eml_dict = imported
        .split("<key>UTTypeIdentifier</key><string>com.apple.mail.email</string>")
        .nth(1)
        .expect("UTImportedTypeDeclarations must declare com.apple.mail.email")
        .split("</dict>\n\t\t<dict>")
        .next()
        .unwrap_or("");
    assert!(
        eml_dict.contains("<string>eml</string>"),
        "com.apple.mail.email imported declaration must bind filename extension eml"
    );
    assert!(
        eml_dict.contains("<string>message/rfc822</string>"),
        "com.apple.mail.email imported declaration must bind MIME message/rfc822"
    );
    let md_dict = imported
        .split("<key>UTTypeIdentifier</key><string>net.daringfireball.markdown</string>")
        .nth(1)
        .expect("UTImportedTypeDeclarations must declare net.daringfireball.markdown")
        .split("</dict>\n\t\t<dict>")
        .next()
        .unwrap_or("");
    assert!(
        md_dict.contains("<string>md</string>") && md_dict.contains("<string>markdown</string>"),
        "net.daringfireball.markdown imported declaration must bind filename extensions md and markdown"
    );
    assert!(
        md_dict.contains("<string>text/markdown</string>"),
        "net.daringfireball.markdown imported declaration must bind MIME text/markdown"
    );

    // Bug C: iOS PreviewProvider must flip CoreGraphics bitmap context before IbisQLDrawCard.
    let preview_m = ibis_doc_model::test_fixture::app_text("apps/ios/quicklook/PreviewProvider.m").expect("apps/ is here");
    let card_pos = preview_m.find("IbisQLDrawCard(").expect("PreviewProvider.m calls IbisQLDrawCard");
    let before_card = &preview_m[..card_pos];
    assert!(
        before_card.contains("CGContextTranslateCTM(ctx, 0, size.height)")
            && before_card.contains("CGContextScaleCTM(ctx, 1, -1)"),
        "apps/ios/quicklook/PreviewProvider.m must flip CGContext vertically before calling IbisQLDrawCard"
    );
}
