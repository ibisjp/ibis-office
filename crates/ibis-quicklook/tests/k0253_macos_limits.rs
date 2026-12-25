// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0253 (design `tasks/doc/test-design/K0253.md`): raise macOS Quick Look file size limits so large files
//! such as a 37 MB `.odp` preview and thumbnail cleanly on macOS, while keeping iOS's 120 MB extension memory
//! protection (binary 20 MiB, text 1 MiB) intact.
use ibis_quicklook::*;
#[cfg(target_os = "macos")]
use std::ffi::CString;
#[cfg(target_os = "macos")]
use std::fs::File;
#[cfg(target_os = "macos")]
use std::path::Path;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[cfg(target_os = "macos")]
fn tmp_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Temporary directory removed automatically on drop (including on panic).
#[cfg(target_os = "macos")]
struct TempDir(PathBuf);

#[cfg(target_os = "macos")]
impl TempDir {
    fn new(name: &str) -> Self {
        Self(tmp_dir(name))
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

#[cfg(target_os = "macos")]
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Create a file of `len` bytes using `set_len` (fast sparse allocation on APFS; zeroed bytes when read).
#[cfg(target_os = "macos")]
fn make_sized_file(dir: &Path, name: &str, len: u64) -> PathBuf {
    let path = dir.join(name);
    let file = File::create(&path).unwrap();
    file.set_len(len).unwrap();
    path
}

#[cfg(target_os = "macos")]
fn c_path(path: &Path) -> CString {
    CString::new(path.to_str().expect("UTF-8 path")).unwrap()
}

/// Minimum macOS default binary limit required by K0253 R1 (comfortably accepts 37 MB `.odp` and up to 100 MiB packages).
#[cfg(target_os = "macos")]
const MACOS_MIN_BINARY: u64 = 100 << 20;
/// Maximum macOS default binary limit (must stay finite so multi-GB files are still safely refused as `TooLarge`).
#[cfg(target_os = "macos")]
const MACOS_MAX_BINARY: u64 = 512 << 20;
/// Minimum macOS default text limit required by K0253 R1 (raised above iOS's 1 MiB).
#[cfg(target_os = "macos")]
const MACOS_MIN_TEXT: u64 = 2 << 20;
/// Maximum macOS default text limit (still truncates 11 MiB+ CSV/TSV files to avoid multi-GB cell expansion).
#[cfg(target_os = "macos")]
const MACOS_MAX_TEXT: u64 = 10 << 20;

/// T1 (R1): On macOS, default limits accept a 37 MB `.odp` (user report) as well as 100 MiB binary packages
/// and >1 MiB text files, across both Rust APIs and the C ABI (`ibis_ql_render_pdf` with `0, 0` for preview and thumbnail).
#[cfg(target_os = "macos")]
#[test]
fn k0253_t1_macos_default_limits_accept_37mb_odp_and_larger_text() {
    let limits = Limits::default();
    assert!(
        limits.binary >= MACOS_MIN_BINARY && limits.binary <= MACOS_MAX_BINARY,
        "macOS default binary limit must be in 100..=512 MiB, got {} MiB",
        limits.binary >> 20
    );
    assert!(
        limits.text >= MACOS_MIN_TEXT && limits.text <= MACOS_MAX_TEXT,
        "macOS default text limit must be in 2..=10 MiB, got {} MiB",
        limits.text >> 20
    );

    // 37 MiB (user's ODP) and 100 MiB binary packages are accepted across supported extensions.
    for ext in ["odp", "ODP", "ods", "odt", "xlsb", "xps", "oxps", "xdw", "xbd", "ofd"] {
        assert_eq!(judge(ext, 37 << 20, limits), Verdict::Read { cut: None }, "{ext} 37 MiB");
        assert_eq!(judge(ext, MACOS_MIN_BINARY, limits), Verdict::Read { cut: None }, "{ext} 100 MiB");
    }
    // Text files larger than iOS's 1 MiB (e.g. 2 MiB) are read without truncation on macOS.
    for ext in ["tsv", "TSV", "md", "MD", "txt"] {
        assert_eq!(judge(ext, MACOS_MIN_TEXT, limits), Verdict::Read { cut: None }, "{ext} 2 MiB");
    }

    // Actual file read and C ABI entry (preview max_pages=0 and thumbnail max_pages=1) do not return TooLarge for 37 MiB .odp.
    let dir = TempDir::new("k0253-t1");
    let odp = make_sized_file(dir.path(), "earnings-presentation.odp", 37 << 20);
    let input = read_input(&odp, limits).expect("37 MiB .odp must not fail with TooLarge on macOS");
    assert_eq!(input.bytes.len() as u64, 37 << 20);
    assert!(!input.cut);

    let out = dir.path().join("out.pdf");
    let c_in = c_path(&odp);
    let c_out = c_path(&out);
    for max_pages in [0u32, 1u32] {
        let rc = unsafe { ibis_ql_render_pdf(c_in.as_ptr(), c_out.as_ptr(), 0, 0, max_pages) };
        assert_ne!(
            rc,
            Status::TooLarge as i32,
            "ibis_ql_render_pdf(0, 0, max_pages={max_pages}) must not return TooLarge for 37 MiB .odp on macOS"
        );
        // No renderer is registered in this unit test binary, so passing the size gate yields Status::Unsupported.
        assert_eq!(rc, Status::Unsupported as i32, "expected Unsupported after passing size check (max_pages={max_pages})");
    }
}

/// T2 (R2): Exact boundary values (limit, limit + 1) and edge cases (0 bytes, 1 byte, uppercase/no extension,
/// 11 MiB text truncation) on macOS.
#[cfg(target_os = "macos")]
#[test]
fn k0253_t2_macos_boundary_exact_limit_plus_one_and_edge_cases() {
    let limits = Limits::default();
    assert!(limits.binary >= MACOS_MIN_BINARY, "macOS binary limit must be raised first (got {} MiB)", limits.binary >> 20);
    assert!(limits.text >= MACOS_MIN_TEXT && limits.text <= MACOS_MAX_TEXT, "macOS text limit out of range (got {} MiB)", limits.text >> 20);

    // Exact binary boundary: `limits.binary` passes, `limits.binary + 1` is TooLarge.
    assert_eq!(judge("odp", limits.binary, limits), Verdict::Read { cut: None });
    assert_eq!(judge("odp", limits.binary + 1, limits), Verdict::TooLarge);
    assert_eq!(judge("", limits.binary + 1, limits), Verdict::TooLarge, "extensionless file is classified as binary");

    // Sparse file of `limits.binary + 1` bytes is rejected by metadata check without reading it into memory.
    let dir = TempDir::new("k0253-t2");
    let over = make_sized_file(dir.path(), "over-limit.odp", limits.binary + 1);
    assert_eq!(read_input(&over, limits).unwrap_err(), Status::TooLarge);
    let out = dir.path().join("out.pdf");
    let (c_over, c_out) = (c_path(&over), c_path(&out));
    for max_pages in [0u32, 1u32] {
        let rc = unsafe { ibis_ql_render_pdf(c_over.as_ptr(), c_out.as_ptr(), 0, 0, max_pages) };
        assert_eq!(rc, Status::TooLarge as i32, "binary_limit + 1 must return TooLarge (max_pages={max_pages})");
    }

    // Exact text boundary: `limits.text` is uncut, `limits.text + 1` and 11 MiB are truncated to `limits.text`.
    assert_eq!(judge("tsv", limits.text, limits), Verdict::Read { cut: None });
    assert_eq!(judge("tsv", limits.text + 1, limits), Verdict::Read { cut: Some(limits.text) });
    assert_eq!(judge("md", 11 << 20, limits), Verdict::Read { cut: Some(limits.text) });
    let big_tsv = make_sized_file(dir.path(), "big.tsv", 11 << 20);
    let cut_input = read_input(&big_tsv, limits).expect("large text is truncated, not TooLarge");
    assert_eq!(cut_input.bytes.len() as u64, limits.text);
    assert!(cut_input.cut);

    // Edge cases: 0-byte empty files and 1-byte files.
    for (name, len) in [("empty.odp", 0u64), ("empty.tsv", 0u64), ("tiny.odp", 1u64), ("tiny.MD", 1u64)] {
        let f = make_sized_file(dir.path(), name, len);
        let inp = read_input(&f, limits).unwrap_or_else(|e| panic!("{name} failed: {e:?}"));
        assert_eq!(inp.bytes.len() as u64, len, "{name}");
        assert!(!inp.cut, "{name}");
    }
}

/// T3 (R3): Explicit non-zero `text_limit` / `binary_limit` arguments to `ibis_ql_render_pdf` override defaults
/// in both directions (tighter than default and looser than default), while 0 falls back to the platform default.
#[cfg(target_os = "macos")]
#[test]
fn k0253_t3_explicit_c_limits_override_defaults_both_ways() {
    let limits = Limits::default();
    assert!(limits.binary >= MACOS_MIN_BINARY, "macOS binary limit must be raised first (got {} MiB)", limits.binary >> 20);

    let dir = TempDir::new("k0253-t3");
    let odp_37 = make_sized_file(dir.path(), "sample-37m.odp", 37 << 20);
    let odp_over = make_sized_file(dir.path(), "sample-over.odp", limits.binary + 1);
    let out = dir.path().join("out.pdf");
    let (c_37, c_over, c_out) = (c_path(&odp_37), c_path(&odp_over), c_path(&out));

    // 1) Explicit tighter binary_limit (20 MiB, iOS-level) rejects 37 MiB .odp even on macOS.
    let rc_tight = unsafe { ibis_ql_render_pdf(c_37.as_ptr(), c_out.as_ptr(), 0, 20 << 20, 0) };
    assert_eq!(rc_tight, Status::TooLarge as i32, "explicit 20 MiB binary_limit must reject 37 MiB .odp");

    // 2) Explicit text_limit with binary_limit=0 keeps macOS default binary limit (37 MiB .odp still passes).
    let rc_text_only = unsafe { ibis_ql_render_pdf(c_37.as_ptr(), c_out.as_ptr(), 512, 0, 0) };
    assert_eq!(rc_text_only, Status::Unsupported as i32, "binary_limit=0 must still apply macOS default binary limit");

    // 3) Default rejects `limits.binary + 1`, but explicit looser binary_limit accepts it.
    let rc_default_over = unsafe { ibis_ql_render_pdf(c_over.as_ptr(), c_out.as_ptr(), 0, 0, 1) };
    assert_eq!(rc_default_over, Status::TooLarge as i32, "default must reject binary_limit + 1");
    let rc_loose_over = unsafe { ibis_ql_render_pdf(c_over.as_ptr(), c_out.as_ptr(), 0, limits.binary + 2, 1) };
    assert_eq!(rc_loose_over, Status::Unsupported as i32, "explicit looser binary_limit must override default");
}

/// Build a valid ~38 MiB `.odp` by copying `test/editing/pptx-legacy-rich.odp` and adding a stored media payload.
#[cfg(target_os = "macos")]
fn build_38mb_valid_odp(dest: &Path) {
    use ibis_ooxml::zip::{Archive, EntryMeta, STORED, Writer, crc32};
    use std::sync::Arc;

    let src = std::fs::read(root().join("test/editing/pptx-legacy-rich.odp")).expect("read sample .odp");
    let archive = Archive::new(Arc::from(src)).expect("parse sample .odp zip");
    let mut writer = Writer::new();
    for entry in archive.entries() {
        let raw = archive.raw(entry).expect("read raw entry");
        writer.add_raw(&entry.name, entry.meta, entry.method, entry.crc, entry.size, &raw).expect("copy zip entry");
    }
    let payload = vec![0x5Au8; 38 << 20];
    writer
        .add_raw("Pictures/k0253-large-media.bin", EntryMeta::default(), STORED, crc32(&payload), payload.len(), &payload)
        .expect("add 38 MiB stored payload");
    let bytes = writer.finish().expect("finish 38 MiB .odp");
    assert!(bytes.len() > (37 << 20), "generated .odp must exceed 37 MiB");
    std::fs::write(dest, bytes).expect("write 38 MiB .odp");
}

/// Count `/Type /Page` entries (excluding `/Pages`) in PDF bytes.
#[cfg(target_os = "macos")]
fn pdf_pages(bytes: &[u8]) -> usize {
    let text = String::from_utf8_lossy(bytes);
    text.match_indices("/Type")
        .filter(|(i, _)| {
            let rest = text[*i + 5..].trim_start();
            rest.starts_with("/Page") && !rest.starts_with("/Pages")
        })
        .count()
}

/// T4 (R1, R4): End-to-end subprocess check via `ql_render` on macOS: a valid ~38 MiB `.odp` renders a real PDF
/// for both preview (`max_pages = 0`) and thumbnail (`--pages 1`), while an over-limit `.odp` still returns `TooLarge` (1).
#[cfg(target_os = "macos")]
#[test]
fn k0253_t4_ql_render_renders_38mb_odp_preview_and_thumbnail_to_pdf() {
    use std::process::Command;

    let dir = TempDir::new("k0253-t4");
    let odp = dir.path().join("earnings-38mb.odp");
    build_38mb_valid_odp(&odp);

    let run_ql = |file: &Path, out: &Path, pages: u32| -> i32 {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ql_render"));
        cmd.arg(file).arg(out);
        if pages > 0 {
            cmd.arg("--pages").arg(pages.to_string());
        }
        let output = cmd.env("HOME", dir.path()).env("IBIS_DATA_DIR", dir.path()).output().expect("spawn ql_render");
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .find_map(|l| l.trim().parse::<i32>().ok())
            .unwrap_or_else(|| panic!("no status from ql_render: stdout={} stderr={}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
    };

    // 1) Preview (all pages, max_pages = 0)
    let preview_pdf = dir.path().join("preview.pdf");
    let rc_preview = run_ql(&odp, &preview_pdf, 0);
    assert_eq!(rc_preview, Status::Ok as i32, "38 MiB .odp preview must succeed (not TooLarge=1)");
    let preview_bytes = std::fs::read(&preview_pdf).expect("preview PDF written");
    assert!(preview_bytes.starts_with(b"%PDF"), "preview output must be a valid PDF");
    assert!(preview_bytes.len() > 1500, "preview PDF must contain rendered content ({} bytes)", preview_bytes.len());

    // 2) Thumbnail (first page only, --pages 1)
    let thumb_pdf = dir.path().join("thumb.pdf");
    let rc_thumb = run_ql(&odp, &thumb_pdf, 1);
    assert_eq!(rc_thumb, Status::Ok as i32, "38 MiB .odp thumbnail must succeed (not TooLarge=1)");
    let thumb_bytes = std::fs::read(&thumb_pdf).expect("thumbnail PDF written");
    assert!(thumb_bytes.starts_with(b"%PDF"), "thumbnail output must be a valid PDF");
    assert_eq!(pdf_pages(&thumb_bytes), 1, "thumbnail PDF must have exactly 1 page");

    // 3) Over-limit file still yields Status::TooLarge (1) cleanly without crashing.
    let over = make_sized_file(dir.path(), "too-huge.odp", Limits::default().binary + 1);
    let over_pdf = dir.path().join("over.pdf");
    let rc_over = run_ql(&over, &over_pdf, 1);
    assert_eq!(rc_over, Status::TooLarge as i32, "over-limit .odp must return TooLarge (1)");
    assert!(!over_pdf.exists(), "over-limit .odp must not produce a PDF");
}

/// T5 (R5): Untouched state stays untouched — iOS's 120 MiB extension memory protection, 20 MiB binary / 1 MiB text
/// defaults, iOS Objective-C guards, macOS TooLarge card messages, and crash/null-pointer safety are preserved.
#[test]
fn k0253_t5_ios_limits_memory_guard_and_untouched_contracts_preserved() {
    // 1) iOS memory limit constant unchanged (120 MiB).
    assert_eq!(EXTENSION_LIMIT, 120 << 20, "iOS EXTENSION_LIMIT must remain 120 MiB");

    // 2) ibis-quicklook source retains iOS-only memory guard and iOS 1 MiB / 20 MiB defaults.
    let lib_src = std::fs::read_to_string(root().join("crates/ibis-quicklook/src/lib.rs")).expect("read ibis-quicklook/src/lib.rs");
    assert!(lib_src.contains("1 << 20"), "iOS 1 MiB text limit must remain in ibis-quicklook/src/lib.rs");
    assert!(lib_src.contains("20 << 20"), "iOS 20 MiB binary limit must remain in ibis-quicklook/src/lib.rs");
    assert!(lib_src.contains("#[cfg(target_os = \"ios\")]"), "iOS cfg guards must remain in ibis-quicklook/src/lib.rs");
    assert!(lib_src.contains("bound_memory(EXTENSION_LIMIT)"), "iOS bound_memory(EXTENSION_LIMIT) must remain intact");

    // 3) and 4) read the extensions' code in apps/, which the public tree leaves out: skipped there (the rest is checked).
    if ibis_doc_model::test_fixture::apps_present("apps/ios/quicklook, apps/macos/quicklook") {
        // 3) iOS Objective-C extension keeps its memory protection and default (0, 0) limit handoff untouched.
        let ios_common = ibis_doc_model::test_fixture::app_text("apps/ios/quicklook/IbisQLCommon.m").expect("apps/ is here");
        assert!(ios_common.contains("60ull << 20"), "iOS kNeededBytes (60 MiB) must remain untouched");
        assert!(ios_common.contains("ibis_ql_memory_ok(kNeededBytes)"), "iOS memory_ok check must remain untouched");
        assert!(ios_common.contains("ibis_ql_render_pdf(file.fileSystemRepresentation, out.fileSystemRepresentation, 0, 0, maxPages)"), "iOS must keep using its own (0, 0) default limits");
        let ios_header = ibis_doc_model::test_fixture::app_text("apps/ios/quicklook/IbisQLCommon.h").expect("apps/ is here");
        assert!(ios_header.contains("#define kIbisQLPreviewPages 5u"), "iOS preview page cap must remain untouched");

        // 4) macOS Objective-C TooLarge card messages remain intact (over-limit files still show the user message).
        let mac_common = ibis_doc_model::test_fixture::app_text("apps/macos/quicklook/IbisQLCommon.m").expect("apps/ is here");
        assert!(mac_common.contains("ファイルが大きいため、プレビューを作りません。"), "macOS Japanese TooLarge message intact");
        assert!(mac_common.contains("The file is too large to preview."), "macOS English TooLarge message intact");
    }

    // 5) Explicit iOS limits (1 MiB text / 20 MiB binary) continue to cut/reject identically.
    let ios_limits = Limits { text: 1 << 20, binary: 20 << 20 };
    assert_eq!(judge("tsv", 11 << 20, ios_limits), Verdict::Read { cut: Some(1 << 20) });
    assert_eq!(judge("odp", 20 << 20, ios_limits), Verdict::Read { cut: None });
    assert_eq!(judge("odp", (20 << 20) + 1, ios_limits), Verdict::TooLarge);
    assert_eq!(judge("odp", 37 << 20, ios_limits), Verdict::TooLarge);

    // 6) Panic guard and C ABI null safety stay intact.
    assert_eq!(guarded(|| panic!("k0253 panic check")), Status::Panicked);
    let rc_null = unsafe { ibis_ql_render_pdf(std::ptr::null(), std::ptr::null(), 0, 0, 0) };
    assert_eq!(rc_null, Status::Failed as i32);
}
