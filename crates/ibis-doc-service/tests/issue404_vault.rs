// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! `#404` stage 3b (2-F Vault folder -> Marp deck auto-generation) tests T17..T29.
//!
//! Design spec: `tasks/doc/test-design/issue-404-stage3-diagrams-vault.md` (§3.2, §4.2).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use ibis_doc_service::categories::category_of;
use ibis_doc_service::folder::{DEPTH_MAX, DiskFolder, FILES_MAX, MemoryFolder, READ_BYTES_MAX};
use ibis_doc_service::vault::{VaultOptions, VaultSort, generate_deck};
use ibis_doc_service::{Access, Limits, Service, catalog};
use serde_json::json;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "ibis-issue404-vault-{tag}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_file(root: &Path, rel: &str, bytes: &[u8]) {
    let full = root.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(&full, bytes).expect("write fixture file");
}

fn sample_vault_files() -> Vec<(&'static str, &'static [u8])> {
    vec![
        (
            "index.md",
            b"---\ntitle: Q4 Architecture Deck\nsubtitle: Automated Vault Summary\nauthor: Platform Team\n---\n# Q4 Architecture Deck\nOverview page.\n",
        ),
        (
            "concepts/cache.md",
            b"---\ntype: concept\ntitle: Edge Cache\ndate: '2026-10-01'\n---\n# Edge Cache\n- Sub-millisecond hit path\n- Automatic invalidation via [[concepts/queue]]\n- Backed by [[notes/ops-checklist]]\n",
        ),
        (
            "concepts/queue.md",
            b"---\ntype: concept\ntitle: Message Queue\ndate: '2026-10-02'\n---\n# Message Queue\n- Durable partitioned log\n- Consumers feed [[concepts/search|Search Index]]\n",
        ),
        (
            "concepts/search.md",
            b"---\ntype: concept\ntitle: Search Index\ndate: '2026-10-03'\n---\n# Search Index\n- Inverted index for full-text lookup\n- Incremental refresh every 60s\n",
        ),
        (
            "notes/ops-checklist.md",
            b"# Operations Checklist\n- Verify backup snapshots daily\n- Monitor p99 latency under 25ms\n",
        ),
        (
            "notes/roadmap.md",
            b"# Release Roadmap\n- Phase 1: Pure-Rust layout engine\n- Phase 2: Deterministic Vault sync\n",
        ),
    ]
}

fn populate_disk(root: &Path, files: &[(&str, &[u8])]) {
    for (rel, bytes) in files {
        write_file(root, rel, bytes);
    }
}

fn populate_memory(files: &[(&str, &[u8])]) -> MemoryFolder {
    let mut mem = MemoryFolder::new(
        files.iter().map(|(rel, bytes)| ((*rel).to_string(), bytes.len() as u64)),
        true,
    );
    for (rel, bytes) in files {
        mem.put(rel, bytes.to_vec());
    }
    mem
}

fn snapshot_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, cur: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(cur).unwrap().flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let ft = entry.file_type().unwrap();
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                walk(base, &path, out);
            } else if ft.is_file() {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

// T17: Fictional Vault (cover metadata + 3 OKF concept notes + 2 plain notes + Wiki links)
// generates valid Marp Markdown with frontmatter, cover, overview, headings, bullets, and links.
#[test]
fn issue404_vault_t17_generates_marp_deck_from_okf_and_markdown_notes() {
    let dir = temp_dir("t17");
    let files = sample_vault_files();
    populate_disk(&dir, &files);

    let res = generate_deck(&DiskFolder(&dir), &VaultOptions::default()).expect("generate deck");
    assert!(res.markdown.starts_with("---\nmarp: true\n"), "frontmatter: {}", res.markdown);
    assert!(res.markdown.contains("<!-- _layout: cover -->"));
    assert!(res.markdown.contains("# Q4 Architecture Deck"));
    assert!(res.markdown.contains("Automated Vault Summary"));
    assert!(res.markdown.contains("# Overview"));
    assert!(res.markdown.contains("# Edge Cache"));
    assert!(res.markdown.contains("Type: concept"));
    assert!(res.markdown.contains("Sub-millisecond hit path"));
    assert!(res.markdown.contains("Related: Message Queue, Operations Checklist"));
    assert!(res.markdown.contains("# Operations Checklist"));
    assert!(res.markdown.contains("# Release Roadmap"));
    assert_eq!(res.sources.len(), 5);
    assert_eq!(res.total_matching, 5);
    assert_eq!(res.truncated, 0);
    // Cover + Overview + 5 note slides = 7 slides
    assert_eq!(res.slide_count, 7);
    assert!(res.complete);
    assert_eq!(res.pii_warnings, 0);

    let _ = fs::remove_dir_all(&dir);
}

// T18: Generated Marp `.md` opens via `ibis_formats::marp::open` as `Kind::Presentation`,
// passes `pptx_get_slide_layout` with 0 out-of-bounds and 0 overlaps on every slide,
// and saves to a valid `.pptx` package with matching slide XML parts.
#[test]
fn issue404_vault_t18_generated_deck_opens_and_exports_cleanly() {
    let dir = temp_dir("t18");
    populate_disk(&dir, &sample_vault_files());
    let output_md = dir.join("deck.md");

    let mut svc = Service::new(&[dir.clone()], false, Limits::default());
    let created = svc
        .call(
            "pptx_add_slides_from_folder",
            &json!({ "output_path": output_md.to_string_lossy() }),
        )
        .expect("pptx_add_slides_from_folder");
    let doc_id = created["document_id"].as_str().unwrap().to_string();
    let slide_count = created["slide_count"].as_u64().unwrap() as usize;
    assert_eq!(created["kind"], "pptx");
    assert_eq!(slide_count, 7);

    // Re-open generated `.md` directly through `ibis_formats::marp::open`.
    let md_bytes = fs::read(&output_md).expect("read generated md");
    let opened = ibis_formats::marp::open(&md_bytes, None).expect("marp::open");
    assert_eq!(ibis_formats::Kind::of(&opened.presentation), ibis_formats::Kind::Presentation);
    assert_eq!(opened.presentation.slides.len(), slide_count);

    // Check every slide with `pptx_get_slide_layout`: 0 out-of-bounds, 0 overlaps.
    for slide_no in 1..=slide_count {
        let layout = svc
            .call("pptx_get_slide_layout", &json!({ "document_id": doc_id, "slide": slide_no }))
            .expect("pptx_get_slide_layout");
        let oob = layout["summary"]["out_of_bounds_shapes"].as_u64().unwrap();
        let overlaps = layout["overlaps"].as_array().unwrap();
        assert_eq!(oob, 0, "slide {slide_no} out_of_bounds_shapes: {layout}");
        assert!(overlaps.is_empty(), "slide {slide_no} overlaps: {overlaps:?}");
    }

    // Save as `.pptx` via `app_save_document` and verify slide XML parts in ZIP.
    let output_pptx = dir.join("deck.pptx");
    let saved = svc
        .call(
            "app_save_document",
            &json!({ "document_id": doc_id, "path": output_pptx.to_string_lossy() }),
        )
        .expect("save pptx");
    assert_eq!(saved["saved"], true);
    let pptx_bytes = fs::read(&output_pptx).expect("read pptx");
    assert!(pptx_bytes.starts_with(b"PK\x03\x04"), "valid pptx zip header");
    let reopened = ibis_formats::open(pptx_bytes).expect("reopen saved pptx");
    assert_eq!(ibis_formats::Kind::of(&reopened.presentation), ibis_formats::Kind::Presentation);
    assert_eq!(reopened.presentation.slides.len(), slide_count);

    let _ = fs::remove_dir_all(&dir);
}

// T19: Hidden folders/files, traversal, outside absolute paths, symlinks pointing outside,
// and binary files are never read or included in the deck.
#[test]
fn issue404_vault_t19_excludes_hidden_symlinks_traversal_and_binaries() {
    let dir = temp_dir("t19");
    let vault = dir.join("vault");
    let outside = dir.join("outside");
    fs::create_dir_all(&vault).unwrap();
    fs::create_dir_all(&outside).unwrap();

    write_file(&vault, "visible.md", b"# Visible Note\n- Safe public content\n");
    write_file(&vault, ".obsidian/workspace.json", b"{\"secret\": \"OBSIDIAN_MARKER\"}");
    write_file(&vault, ".obsidian/hidden.md", b"# Hidden Obsidian\nOBSIDIAN_MD_MARKER\n");
    write_file(&vault, ".git/config", b"[core]\nGIT_CONFIG_MARKER\n");
    write_file(&vault, ".env", b"API_KEY=DOTENV_MARKER\n");
    write_file(&vault, ".hidden.md", b"# Dotfile\nDOTFILE_MARKER\n");
    write_file(&vault, "photo.png", b"\x89PNG\r\n\x1a\nPNG_BINARY_MARKER\0\0");
    write_file(&vault, "data.sqlite", b"SQLite format 3\0SQLITE_MARKER");
    write_file(&vault, "doc.pdf", b"%PDF-1.7\nPDF_MARKER\0");
    write_file(&vault, "fake-binary.md", b"# Fake\n\0BINARY_MD_MARKER");
    write_file(&outside, "escaped.md", b"# Escaped\nOUTSIDE_SYMLINK_MARKER\n");

    // Attempt to create both file and directory symlinks pointing outside the Vault
    // (on Windows without Developer Mode, symlink creation may return PermissionDenied;
    // DiskFolder::scan also skips symlinks and DiskFolder::entry canonicalizes boundaries).
    #[cfg(unix)]
    {
        let _ = std::os::unix::fs::symlink(outside.join("escaped.md"), vault.join("link-file.md"));
        let _ = std::os::unix::fs::symlink(&outside, vault.join("link-dir"));
    }
    #[cfg(windows)]
    {
        let _ = std::os::windows::fs::symlink_file(outside.join("escaped.md"), vault.join("link-file.md"));
        let _ = std::os::windows::fs::symlink_dir(&outside, vault.join("link-dir"));
    }

    let res = generate_deck(&DiskFolder(&vault), &VaultOptions::default()).expect("generate");
    assert_eq!(res.sources, vec!["visible.md"]);
    assert_eq!(res.excluded.binary, 1);
    for forbidden in [
        "OBSIDIAN_MARKER",
        "OBSIDIAN_MD_MARKER",
        "GIT_CONFIG_MARKER",
        "DOTENV_MARKER",
        "DOTFILE_MARKER",
        "PNG_BINARY_MARKER",
        "SQLITE_MARKER",
        "PDF_MARKER",
        "BINARY_MD_MARKER",
        "OUTSIDE_SYMLINK_MARKER",
    ] {
        assert!(!res.markdown.contains(forbidden), "leaked {forbidden}");
    }

    // Traversal and outside paths are rejected by MCP tool.
    let mut svc = Service::new(&[vault.clone()], false, Limits::default());
    let err_outside = svc
        .call(
            "pptx_add_slides_from_folder",
            &json!({ "folder": outside.to_string_lossy() }),
        )
        .unwrap_err();
    assert_eq!(err_outside.code, "not_allowed_path");
    let err_traversal = svc
        .call(
            "pptx_add_slides_from_folder",
            &json!({ "folder": vault.join("..").join("outside").to_string_lossy() }),
        )
        .unwrap_err();
    assert_eq!(err_traversal.code, "not_allowed_path");
    let err_out_path = svc
        .call(
            "pptx_add_slides_from_folder",
            &json!({ "output_path": outside.join("leak.md").to_string_lossy() }),
        )
        .unwrap_err();
    assert_eq!(err_out_path.code, "not_allowed_path");

    let _ = fs::remove_dir_all(&dir);
}

// T20: Draft/private/publish:false notes and sensitive filenames are excluded;
// sensitive numeric patterns in normal notes trigger PII preflight warnings in metadata.
#[test]
fn issue404_vault_t20_excludes_draft_private_secrets_and_reports_pii() {
    let dir = temp_dir("t20");
    write_file(&dir, "draft-note.md", b"---\ndraft: true\ntitle: Draft\n---\nDRAFT_SECRET_TEXT\n");
    write_file(&dir, "private-note.md", b"---\nprivate: true\ntitle: Private\n---\nPRIVATE_SECRET_TEXT\n");
    write_file(&dir, "unpub-note.md", b"---\npublish: false\ntitle: Unpub\n---\nUNPUB_SECRET_TEXT\n");
    write_file(&dir, "secrets.md", b"# Secrets\nSECRETS_FILE_TEXT\n");
    write_file(&dir, "credentials.md", b"# Credentials\nCREDENTIALS_FILE_TEXT\n");
    write_file(&dir, "team/db-password.md", b"# DB\nPASSWORD_FILE_TEXT\n");
    write_file(&dir, "tls/server.key", b"PRIVATE_KEY_RAW_TEXT\n");
    write_file(&dir, "tls/cert.pem", b"CERT_PEM_RAW_TEXT\n");
    write_file(
        &dir,
        "public-report.md",
        b"# Public Summary\n- 1234-5678-9012\n- \xe6\x82\xa3\xe8\x80\x85ID: 12345678\n- Links to [[draft-note]] and [[secrets]]\n",
    );

    let res = generate_deck(&DiskFolder(&dir), &VaultOptions::default()).expect("generate");
    assert_eq!(res.sources, vec!["public-report.md"]);
    assert_eq!(res.excluded.draft, 2);
    assert_eq!(res.excluded.private, 1);
    assert_eq!(res.excluded.sensitive, 5);
    for forbidden in [
        "DRAFT_SECRET_TEXT",
        "PRIVATE_SECRET_TEXT",
        "UNPUB_SECRET_TEXT",
        "SECRETS_FILE_TEXT",
        "CREDENTIALS_FILE_TEXT",
        "PASSWORD_FILE_TEXT",
        "PRIVATE_KEY_RAW_TEXT",
        "CERT_PEM_RAW_TEXT",
        "Related:",
    ] {
        assert!(!res.markdown.contains(forbidden), "leaked {forbidden} in {}", res.markdown);
    }
    // `pii_preflight` detects both 12-digit personal number and 患者ID pattern.
    assert!(res.pii_warnings >= 2, "pii_warnings={}", res.pii_warnings);
    assert!(res.pii_sensitive_hits >= 2, "pii_sensitive_hits={}", res.pii_sensitive_hits);

    let _ = fs::remove_dir_all(&dir);
}

// T21: Byte-for-byte determinism across repeated runs and reversed file creation order.
#[test]
fn issue404_vault_t21_output_is_byte_deterministic() {
    let dir_a = temp_dir("t21-a");
    let dir_b = temp_dir("t21-b");
    let files = sample_vault_files();
    populate_disk(&dir_a, &files);
    let rev: Vec<_> = files.iter().copied().rev().collect();
    populate_disk(&dir_b, &rev);

    let r1 = generate_deck(&DiskFolder(&dir_a), &VaultOptions::default()).unwrap();
    let r2 = generate_deck(&DiskFolder(&dir_a), &VaultOptions::default()).unwrap();
    let r3 = generate_deck(&DiskFolder(&dir_b), &VaultOptions::default()).unwrap();
    assert_eq!(r1.markdown.as_bytes(), r2.markdown.as_bytes());
    assert_eq!(r1.markdown.as_bytes(), r3.markdown.as_bytes());

    let _ = fs::remove_dir_all(&dir_a);
    let _ = fs::remove_dir_all(&dir_b);
}

// T22: `query: "type:concept"`, `theme: "gaia"`, `max_slides: 3`, `sort: "title"`
// includes only matching notes in title order, capped to 3 slides, reporting `truncated`.
#[test]
fn issue404_vault_t22_query_theme_sort_and_max_slides_cap() {
    let dir = temp_dir("t22");
    populate_disk(&dir, &sample_vault_files());
    // Add one more concept note whose title sorts first ("Alpha Gateway") even though path sorts last.
    write_file(
        &dir,
        "z-last/gateway.md",
        b"---\ntype: concept\ntitle: Alpha Gateway\ndate: '2026-10-04'\n---\n# Alpha Gateway\n- Entry proxy\n",
    );

    let opts = VaultOptions {
        query: "type:concept".into(),
        max_slides: 3,
        theme: Some("gaia".into()),
        sort: VaultSort::Title,
        title: None,
    };
    let res = generate_deck(&DiskFolder(&dir), &opts).expect("generate");
    assert_eq!(res.theme, "gaia");
    assert!(res.markdown.contains("theme: gaia\n"));
    assert!(res.slide_count <= 3, "slide_count={}", res.slide_count);
    assert_eq!(res.slide_count, 3);
    assert_eq!(res.total_matching, 4);
    assert_eq!(res.sources, vec!["z-last/gateway.md", "concepts/cache.md"]);
    assert_eq!(res.truncated, 2);
    assert!(!res.markdown.contains("Operations Checklist"));
    assert!(!res.markdown.contains("Release Roadmap"));

    let _ = fs::remove_dir_all(&dir);
}

// T23: Desktop `DiskFolder` and Web `MemoryFolder` produce byte-identical Markdown and metadata.
#[test]
fn issue404_vault_t23_disk_folder_and_memory_folder_produce_identical_md() {
    let dir = temp_dir("t23");
    let files = sample_vault_files();
    populate_disk(&dir, &files);
    let mem = populate_memory(&files);

    let opts = VaultOptions {
        query: String::new(),
        max_slides: 20,
        theme: Some("uncover".into()),
        sort: VaultSort::Date,
        title: None,
    };
    let disk_res = generate_deck(&DiskFolder(&dir), &opts).expect("disk");
    let mem_res = generate_deck(&mem, &opts).expect("memory");

    assert_eq!(disk_res.markdown.as_bytes(), mem_res.markdown.as_bytes());
    assert_eq!(disk_res.slide_count, mem_res.slide_count);
    assert_eq!(disk_res.sources, mem_res.sources);
    assert_eq!(disk_res.total_matching, mem_res.total_matching);
    assert_eq!(disk_res.truncated, mem_res.truncated);
    assert_eq!(disk_res.pii_warnings, mem_res.pii_warnings);

    let _ = fs::remove_dir_all(&dir);
}

// T24: MCP tool contract (`pptx_add_slides_from_folder`), naming rule, category, `returns_content: false`,
// `expected_revision` schema injection, read-only refusal, and `output_path` overwrite protection.
#[test]
fn issue404_vault_t24_mcp_tool_contract_and_naming_rule() {
    let tool = catalog()
        .iter()
        .find(|t| t.name == "pptx_add_slides_from_folder")
        .expect("pptx_add_slides_from_folder in catalog");
    assert_eq!(tool.access, Access::File);
    assert!(!tool.returns_content);
    assert_eq!(category_of(tool.name), Some("pptx-slides"));
    let schema = (tool.schema)();
    assert_eq!(schema["type"], "object");
    assert!(schema["properties"].get("expected_revision").is_some());
    assert!(schema["properties"].get("folder").is_some());
    assert!(schema["properties"].get("output_path").is_some());
    assert!(schema["properties"].get("max_slides").is_some());

    let dir = temp_dir("t24");
    populate_disk(&dir, &sample_vault_files());

    // Read-only server must reject `Access::File` tool.
    let mut ro = Service::new(&[dir.clone()], true, Limits::default());
    let err = ro.call("pptx_add_slides_from_folder", &json!({})).unwrap_err();
    assert_eq!(err.code, "read_only");

    // In-memory call (no `output_path`) opens presentation and returns metadata only (no raw markdown).
    let mut svc = Service::new(&[dir.clone()], false, Limits::default());
    let res = svc.call("pptx_add_slides_from_folder", &json!({})).expect("in-memory call");
    assert!(res.get("markdown").is_none());
    assert!(res.get("text").is_none());
    let doc_id = res["document_id"].as_str().unwrap();
    let slides = svc
        .call("pptx_list_slides", &json!({ "document_id": doc_id }))
        .expect("list slides");
    assert_eq!(slides["slides"].as_array().unwrap().len(), 7);

    // Writing `output_path`: succeeds once, refuses overwrite by default, succeeds with `overwrite: true`.
    let out = dir.join("out.md");
    let written = svc
        .call(
            "pptx_add_slides_from_folder",
            &json!({ "output_path": out.to_string_lossy() }),
        )
        .expect("write output_path");
    assert!(written["bytes"].as_u64().unwrap() > 50);
    let err_exists = svc
        .call(
            "pptx_add_slides_from_folder",
            &json!({ "output_path": out.to_string_lossy() }),
        )
        .unwrap_err();
    assert_eq!(err_exists.code, "already_exists");
    let overwritten = svc
        .call(
            "pptx_add_slides_from_folder",
            &json!({ "output_path": out.to_string_lossy(), "overwrite": true }),
        )
        .expect("overwrite output_path");
    assert_eq!(overwritten["slide_count"], 7);

    let _ = fs::remove_dir_all(&dir);
}

// T26: Empty Vault, image-only Vault, and `.obsidian`-only Vault never panic and return clean error.
#[test]
fn issue404_vault_t26_empty_or_no_markdown_vault_handled_safely() {
    let empty = temp_dir("t26-empty");
    let err = generate_deck(&DiskFolder(&empty), &VaultOptions::default())
        .err()
        .expect("empty vault error");
    assert_eq!(err.0, "no_markdown_files");

    let img_only = temp_dir("t26-img");
    write_file(&img_only, "diagram.png", b"\x89PNG\r\n\x1a\n");
    let err = generate_deck(&DiskFolder(&img_only), &VaultOptions::default())
        .err()
        .expect("image-only vault error");
    assert_eq!(err.0, "no_markdown_files");

    let obs_only = temp_dir("t26-obs");
    write_file(&obs_only, ".obsidian/app.json", b"{}");
    write_file(&obs_only, ".obsidian/note.md", b"# Hidden\n");
    let err = generate_deck(&DiskFolder(&obs_only), &VaultOptions::default())
        .err()
        .expect("obsidian-only vault error");
    assert_eq!(err.0, "no_markdown_files");

    let _ = fs::remove_dir_all(&empty);
    let _ = fs::remove_dir_all(&img_only);
    let _ = fs::remove_dir_all(&obs_only);
}

// T27: Cyclic Wiki links (`a.md` <-> `b.md`), UTF-8 BOM + CRLF, and broken/unclosed frontmatter.
#[test]
fn issue404_vault_t27_cyclic_wikilinks_bom_crlf_and_broken_frontmatter() {
    let mut mem = MemoryFolder::new(
        [
            ("a.md".into(), 64),
            ("b.md".into(), 64),
            ("bom-crlf.md".into(), 128),
            ("broken-unclosed.md".into(), 128),
            ("broken-draft.md".into(), 128),
        ],
        true,
    );
    mem.put("a.md", b"# Alpha\nSee [[b]] and [[a]]\n".to_vec());
    mem.put("b.md", b"# Beta\nSee [[a]]\n".to_vec());
    mem.put(
        "bom-crlf.md",
        b"\xef\xbb\xbf---\r\ntype: concept\r\ntitle: Windows Note\r\n---\r\n# Windows Note\r\n- CRLF bullet\r\n"
            .to_vec(),
    );
    mem.put(
        "broken-unclosed.md",
        b"---\ntitle: [broken\n# Unclosed Frontmatter\n- Still extracted safely\n".to_vec(),
    );
    // Malformed YAML with `draft: true` on a separate line must still be excluded fail-safely.
    mem.put(
        "broken-draft.md",
        b"---\ndraft: true\ntags: [unclosed\n---\n# Must Not Leak\nSHOULD_NOT_APPEAR\n".to_vec(),
    );

    let res = generate_deck(&mem, &VaultOptions::default()).expect("edge cases handled safely");
    assert_eq!(res.sources.len(), 4);
    assert_eq!(res.excluded.draft, 1);
    assert!(res.markdown.contains("# Windows Note"));
    assert!(res.markdown.contains("CRLF bullet"));
    assert!(res.markdown.contains("# Unclosed Frontmatter"));
    assert!(res.markdown.contains("Related: Beta"));
    assert!(res.markdown.contains("Related: Alpha"));
    assert!(!res.markdown.contains("SHOULD_NOT_APPEAR"));
}

// T28: Scale limits (`FILES_MAX`, `DEPTH_MAX`, `READ_BYTES_MAX`) cap safely with `complete: false`.
#[test]
fn issue404_vault_t28_respects_folder_files_depth_and_size_limits() {
    // 1. FILES_MAX + 25 in MemoryFolder -> complete == false, bounded cleanly.
    let mut entries = Vec::with_capacity(FILES_MAX + 25);
    for i in 0..(FILES_MAX + 25) {
        entries.push((format!("n/{i:05}.md"), 16u64));
    }
    let mut mem = MemoryFolder::new(entries, true);
    mem.put("n/00000.md", b"# First\n- One\n".to_vec());
    let res = generate_deck(&mem, &VaultOptions::default()).expect("files_max handled");
    assert!(!res.complete, "FILES_MAX overflow must set complete=false");
    assert_eq!(res.sources, vec!["n/00000.md"]);

    // 2. DEPTH_MAX exceeded on DiskFolder -> complete == false.
    let deep_dir = temp_dir("t28-deep");
    write_file(&deep_dir, "top.md", b"# Top\n- Visible\n");
    let mut nested = deep_dir.clone();
    for level in 0..=(DEPTH_MAX + 2) {
        nested = nested.join(format!("d{level}"));
    }
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("too-deep.md"), b"# Deep\nTOO_DEEP_MARKER\n").unwrap();
    let res_deep = generate_deck(&DiskFolder(&deep_dir), &VaultOptions::default()).expect("deep dir");
    assert!(!res_deep.complete, "DEPTH_MAX overflow must set complete=false");
    assert!(!res_deep.markdown.contains("TOO_DEEP_MARKER"));

    // 3. READ_BYTES_MAX exceeded -> skipped with excluded.oversized == 1 and complete == false.
    let mut big_mem = MemoryFolder::new(
        [
            ("small.md".into(), 20),
            ("huge.md".into(), READ_BYTES_MAX + 1),
        ],
        true,
    );
    big_mem.put("small.md", b"# Small\n- Ok\n".to_vec());
    big_mem.put("huge.md", b"# Huge\n".to_vec());
    let res_big = generate_deck(&big_mem, &VaultOptions::default()).expect("oversized skipped");
    assert!(!res_big.complete);
    assert_eq!(res_big.excluded.oversized, 1);
    assert_eq!(res_big.sources, vec!["small.md"]);

    let _ = fs::remove_dir_all(&deep_dir);
}

// T29: Vault is strictly read-only (0 bytes modified), and existing `app_list_folder_files` /
// `app_get_folder_file` behavior is completely unchanged.
#[test]
fn issue404_vault_t29_vault_is_read_only_and_existing_folder_tools_unchanged() {
    let dir = temp_dir("t29");
    populate_disk(&dir, &sample_vault_files());
    let before = snapshot_tree(&dir);

    let mut svc = Service::new(&[dir.clone()], false, Limits::default());
    let _ = svc
        .call("pptx_add_slides_from_folder", &json!({}))
        .expect("generate in memory");

    let after = snapshot_tree(&dir);
    assert_eq!(before, after, "Vault must remain byte-for-byte read-only");

    // Existing folder tools unchanged.
    let listed = svc
        .call("app_list_folder_files", &json!({ "query": "type:concept" }))
        .expect("app_list_folder_files");
    assert_eq!(
        listed["files"],
        json!(["concepts/cache.md", "concepts/queue.md", "concepts/search.md"])
    );
    let read = svc
        .call(
            "app_get_folder_file",
            &json!({ "path": "[[queue]]", "from": "concepts/cache.md" }),
        )
        .expect("app_get_folder_file");
    assert_eq!(read["path"], "concepts/queue.md");
    assert!(read["text"].as_str().unwrap().contains("Durable partitioned log"));

    let _ = fs::remove_dir_all(&dir);
}
