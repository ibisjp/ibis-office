// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0260 structural rules & CLI offline export tests (T31, T32).

use std::collections::BTreeMap;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn parse_tsv(path: &Path) -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    let mut map = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('\t') {
            map.insert(k.to_string(), v.to_string());
        }
    }
    map
}

/// K0260 T31 (R10/R14): External resource banner uses the shared `shell/infobar.rs` (`InfoBarKind::ExternalResources`)
/// component (no custom banner div/popover in `external_resources.rs`) and all 19 locales have all 8 required i18n keys.
#[test]
fn k0260_t31_infobar_uses_shared_component_and_19_locales() {
    let root = repo_root();

    // 1. Verify InfoBarKind::ExternalResources is wired through `shell/infobar.rs`.
    let infobar_src = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/infobar.rs")).unwrap();
    assert!(infobar_src.contains("InfoBarKind::ExternalResources"), "infobar.rs must define InfoBarKind::ExternalResources");
    assert!(infobar_src.contains("infobar-external-resources"), "infobar.rs must register bar id");
    assert!(infobar_src.contains("infobar-btn-load-external-resources"), "infobar.rs must register button id");

    // 2. Verify `external_resources.rs` does not hand-roll a custom banner/popup/popover.
    let ext_src = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/external_resources.rs")).unwrap();
    for forbidden in ["div()", "deferred(", "anchored(", "POPUP_PRIORITY", "cx.theme().popover"] {
        assert!(!ext_src.contains(forbidden), "external_resources.rs must not hand-roll UI element `{forbidden}`");
    }

    // 3. Verify all 19 locales contain every K0260 i18n key with non-empty values.
    let required_keys = [
        "file.open-filter.eml",
        "settings.assoc.eml",
        "shell.infobar.external-resources.title",
        "shell.infobar.external-resources.message",
        "shell.infobar.external-resources.load",
        "shell.infobar.external-resources.loaded",
        "shell.infobar.external-resources.partial-failed",
        "shell.infobar.external-resources.failed",
    ];
    let i18n_root = root.join("crates/ibis-office-base/i18n");
    let mut locale_dirs: Vec<PathBuf> = std::fs::read_dir(&i18n_root)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("shell.tsv").exists())
        .collect();
    locale_dirs.sort();
    assert_eq!(locale_dirs.len(), ibis_office_base::i18n::Language::ALL.len(), "expected all locale directories under i18n/, found {}", locale_dirs.len());

    for dir in &locale_dirs {
        let locale = dir.file_name().unwrap().to_string_lossy();
        let table = parse_tsv(&dir.join("shell.tsv"));
        for key in required_keys {
            let val = table
                .get(key)
                .unwrap_or_else(|| panic!("locale `{locale}` missing key `{key}` in shell.tsv"));
            assert!(!val.trim().is_empty(), "locale `{locale}` has empty value for `{key}`");
        }
    }
}

/// K0260 T32 (R9): CLI `--export pdf`, `--export png`, and `--export docx` on an `.eml` with remote images
/// make ZERO HTTP requests to a local listener and produce valid output files.
#[test]
fn k0260_t32_cli_export_eml_makes_zero_network_requests() {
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

    let tmp = std::env::temp_dir().join(format!("ibis_k0260_t32_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();

    let eml_path = tmp.join("offline-mail.eml");
    let eml = format!(
        "From: sender@example.com\r\n\
         To: receiver@example.com\r\n\
         Subject: CLI Export Offline Test\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n\
         <html><body>\
         <h1>CLI Offline Test</h1>\
         <p>Body paragraph without network access.</p>\
         <img src=\"http://{addr}/tracker.png\" alt=\"RemoteTracker\"/>\
         <img src=\"http://{addr}/banner.jpg\" alt=\"RemoteBanner\"/>\
         </body></html>"
    );
    std::fs::write(&eml_path, eml.as_bytes()).unwrap();

    let exe = env!("CARGO_BIN_EXE_ibisOffice");

    // 1. --export pdf
    let pdf_dir = tmp.join("pdf");
    std::fs::create_dir_all(&pdf_dir).unwrap();
    let pdf_out = Command::new(exe)
        .args(["--export", "pdf", "--out-dir"])
        .arg(&pdf_dir)
        .arg(&eml_path)
        .output()
        .expect("run ibisOffice --export pdf");
    assert!(
        pdf_out.status.success(),
        "--export pdf failed: stderr={}",
        String::from_utf8_lossy(&pdf_out.stderr)
    );
    let pdf_file = pdf_dir.join("offline-mail.pdf");
    assert!(pdf_file.exists(), "PDF output must exist");
    assert!(std::fs::read(&pdf_file).unwrap().starts_with(b"%PDF-"), "PDF magic header required");

    // 2. --export png
    let png_dir = tmp.join("png");
    std::fs::create_dir_all(&png_dir).unwrap();
    let png_out = Command::new(exe)
        .args(["--export", "png", "--range", "1", "--width", "600", "--out-dir"])
        .arg(&png_dir)
        .arg(&eml_path)
        .output()
        .expect("run ibisOffice --export png");
    assert!(
        png_out.status.success(),
        "--export png failed: stderr={}",
        String::from_utf8_lossy(&png_out.stderr)
    );
    let png_file = png_dir.join("offline-mail-01.png");
    assert!(png_file.exists(), "PNG output must exist");
    assert!(std::fs::read(&png_file).unwrap().starts_with(&[0x89, b'P', b'N', b'G']), "PNG magic header required");

    // 3. --export docx
    let docx_dir = tmp.join("docx");
    std::fs::create_dir_all(&docx_dir).unwrap();
    let docx_out = Command::new(exe)
        .args(["--export", "docx", "--out-dir"])
        .arg(&docx_dir)
        .arg(&eml_path)
        .output()
        .expect("run ibisOffice --export docx");
    assert!(
        docx_out.status.success(),
        "--export docx failed: stderr={}",
        String::from_utf8_lossy(&docx_out.stderr)
    );
    let docx_file = docx_dir.join("offline-mail.docx");
    assert!(docx_file.exists(), "DOCX output must exist");
    assert!(std::fs::read(&docx_file).unwrap().starts_with(b"PK\x03\x04"), "DOCX ZIP header required");

    stop.store(true, Ordering::Relaxed);
    let _ = monitor.join();
    assert_eq!(hits.load(Ordering::SeqCst), 0, "CLI --export must make ZERO HTTP requests");

    let _ = std::fs::remove_dir_all(&tmp);
}
