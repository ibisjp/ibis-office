// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The app projects (`apps/`) are not in the public tree (2026-12-22, the user: they stay private; `scripts/copyToGitHub.sh` copies `crates`
//! but not `apps`), so a test that reads `apps/` directly fails there (GitHub #252, six tests in a clone of the public repository). Every read of
//! `apps/` in the Rust code goes through `ibis_doc_model::test_fixture` (`app_text`, `app_bytes`, `app_path`, `require_app_text`,
//! `apps_present`), which skips in a tree without `apps/`. This test finds the code that does not (design: tasks/doc/test-design/apps-tree-skip.md).
use std::path::{Path, PathBuf};

fn top() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The files that name `apps/` and may: what they do with it, and why that needs no helper.
const ALLOWED: [(&str, &str); 3] = [
    ("crates/ibis-doc-model/src/test_fixture.rs", "the helper itself: it is what skips"),
    ("crates/ibis-office-app/tests/k0189_extension_list_rule.rs", "walks apps/ for extension lists only when apps/ is a folder (is_dir)"),
    ("crates/ibis-doc-model/tests/apps_tree_rule.rs", "this rule: its examples"),
];

/// A string literal that starts a path of `apps/` (`"apps/…"`, `"../apps/…"`, `"../../apps/…"`) or is the folder (`"apps"`).
fn names_apps(line: &str) -> bool {
    let mut rest = line;
    while let Some(at) = rest.find('"') {
        let after = &rest[at + 1..];
        let mut path = after;
        while let Some(p) = path.strip_prefix("../") {
            path = p;
        }
        if path.starts_with("apps/") || path.starts_with("apps\"") {
            return true;
        }
        rest = after;
    }
    false
}

/// The code of a line (no comment line, no doc comment, nothing after `//` that is outside a string).
fn code(line: &str) -> &str {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") {
        return "";
    }
    let mut in_string = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_string => i += 1,
            b'"' => in_string = !in_string,
            b'/' if !in_string && bytes.get(i + 1) == Some(&b'/') => return &line[..i],
            _ => {}
        }
        i += 1;
    }
    line
}

/// What is wrong with the code of a file (`text`) as for `apps/`: each line that reads it directly, and a file that names it without the helper.
fn faults(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut named = false;
    for (n, line) in text.lines().enumerate() {
        let code = code(line);
        if !names_apps(code) {
            continue;
        }
        named = true;
        if code.contains("include_str!") || code.contains("include_bytes!") {
            out.push(format!("{}: takes a file of apps/ into the build (the public tree cannot build it)", n + 1));
        } else if !code.contains("test_fixture::")
            && ["std::fs::", "fs::read", "read_to_string(", ".join(", "File::open"].iter().any(|r| code.contains(r))
        {
            out.push(format!("{}: reads apps/ directly (use ibis_doc_model::test_fixture::app_text and the like)", n + 1));
        }
    }
    let helper = ["test_fixture::app_", "test_fixture::apps_present", "test_fixture::require_app"].iter().any(|h| text.contains(h));
    if named && !helper {
        out.push("names apps/ but never asks ibis_doc_model::test_fixture for it".to_string());
    }
    out
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n != "target") {
                rust_files(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// A1: no Rust file of `crates/` reads `apps/` without the helper.
#[test]
fn a1_every_read_of_apps_goes_through_the_helper() {
    let root = top();
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    assert!(files.len() > 100, "the Rust files of crates/: {}", files.len());
    let mut wrong = Vec::new();
    for f in &files {
        let rel = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if ALLOWED.iter().any(|(a, _)| *a == rel) {
            continue;
        }
        let text = std::fs::read_to_string(f).unwrap();
        for fault in faults(&text) {
            wrong.push(format!("{rel}:{fault}"));
        }
    }
    assert!(wrong.is_empty(), "apps/ is not in the public tree: read it through ibis_doc_model::test_fixture\n{}", wrong.join("\n"));
}

/// A2: the files the allow list names are still there and still name `apps/` (an entry that is no longer needed is taken out).
#[test]
fn a2_the_allow_list_is_current() {
    for (file, why) in ALLOWED {
        let text = std::fs::read_to_string(top().join(file)).unwrap_or_else(|e| panic!("{file} ({why}): {e}"));
        assert!(text.lines().any(|l| names_apps(code(l))), "{file} no longer names apps/: take it out of the list");
    }
}

/// A3: the rule finds what it is for and passes the helper's ways (its own test, so that a change of the rule that finds nothing is seen).
#[test]
fn a3_the_rule_finds_the_direct_reads() {
    let bad = [
        r#"let t = std::fs::read_to_string(root.join("apps/ios/main.m")).unwrap();"#,
        r#"let x = read_to_string(root().join("apps/android/AndroidManifest.xml"));"#,
        r#"for native in ["../apps/ios/main.m"] { let t = std::fs::read_to_string(native); }"#,
        r#"const PLIST: &str = include_str!("../../../apps/ios/Info.plist");"#,
        r#"let p = root.join("apps").join("ios");"#,
    ];
    for b in bad {
        assert!(!faults(b).is_empty(), "not found: {b}");
    }
    let good = [
        r#"let Some(t) = ibis_doc_model::test_fixture::app_text("apps/ios/main.m") else { return };"#,
        r#"let t = test_fixture::require_app_text("apps/android/res/values/styles.xml");"#,
        "// read apps/ios/main.m\nlet x = 1;",
        r#"let rel = format!("icons/hicolor/{size}/apps/{APP_ID}.png");"#,
        r#"register(Path::new("/opt/apps/ibisOffice.AppImage"));"#,
    ];
    for g in good {
        assert!(faults(g).is_empty(), "found in a good line: {g}: {:?}", faults(g));
    }
    // A file that names apps/ in a list and reads the list's items through the helper elsewhere passes; without the helper it does not.
    let listed = "const PLISTS: [&str; 1] = [\"apps/ios/quicklook/Info.plist\"];\nfn t() { for p in PLISTS { let Some(t) = ibis_doc_model::test_fixture::app_text(p) else { return }; } }";
    assert!(faults(listed).is_empty(), "{:?}", faults(listed));
    let listed_bad = "const PLISTS: [&str; 1] = [\"apps/ios/quicklook/Info.plist\"];\nfn t() { for p in PLISTS { let t = std::fs::read_to_string(root().join(p)).unwrap(); } }";
    assert!(!faults(listed_bad).is_empty());
}
