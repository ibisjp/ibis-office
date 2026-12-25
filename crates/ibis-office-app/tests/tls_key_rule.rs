// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Thread-local values of the app are written with `ibis_tls::thread_local!` (tasks/doc/test-design/android-tls-keys.md).
//!
//! On Android each static of the standard library's `thread_local!` takes one of the 128 pthread keys of the process for good. The app had
//! more than that and ended with "out of TLS keys" after a few minutes. The statics of `ibis_tls::thread_local!` share one key there, and are
//! the standard library's on the other systems. This looks for the standard library's in the source of what the Android app is built of,
//! and holds the number of keys the crates from outside can take (`tls-keys.tsv`, written by `scripts/tls-keys.py`).
//!
//! Tests (a `tests` directory, a file `tests.rs`) are left out: they are not in the app.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The keys of a process (`PTHREAD_KEYS_MAX` of Android; `tls_k10` reads it on a device).
const KEYS: usize = 128;
/// Kept free (tasks/doc/test-design/android-tls-keys.md, 6).
const SPARE: usize = 30;
/// What the system takes (Java, the C library, the graphics driver, the keyboard, the file picker): the 18 taken when our code starts and the 14
/// more of a whole tour, all counted as the system's though some of those are of the crates counted below (measured 2026-12-24, the same section).
const SYSTEM: usize = 32;

/// The forks in the Android build: (directory under forks/, the statics that take a key of their own there now). The forks do not use
/// ibis-tls: they are repositories of their own under Apache-2.0. A number only goes down, or is counted against the budget.
const FORKS: &[(&str, usize)] = &[("gpui-pre", 8), ("gpui-base", 3), ("gpui-component", 3), ("gpui-pre-wgpu", 0)];
/// The forks that are not in the Android build.
const OTHER_FORKS: &[&str] = &["gpui-pre-macos", "gpui-pre-web", "gpui-pre-windows", "gpui-pre-linux", "gpui-pre-apple"];

/// Where a static of our own may take a key: (path under crates/, what is written there, why).
const EXCEPTIONS: &[(&str, &str, &str)] = &[
    ("ibis-tls/src/lib.rs", "std::thread_local", "the way of the systems that are not Android: `cfg(not(any(target_os = \"android\", ...)))`"),
    ("ibis-tls/src/one_key.rs", "pthread_key_create", "the one key"),
    ("ibis-office-app/src/tls_probe.rs", "pthread_key_create", "counts what is left, for tests: feature `tls-probe`, not in what is given out"),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap().to_path_buf()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let (path, name) = (entry.path(), entry.file_name());
        if path.is_dir() {
            if !["tests", "benches", "examples", "target", ".git"].iter().any(|n| name == *n) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
            out.push(path);
        }
    }
}

/// `text` with its comments and the insides of its strings made blank (lines stay).
fn code_of(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let blank = |out: &mut String, from: usize, to: usize| out.extend(c[from..to.min(c.len())].iter().map(|c| if *c == '\n' { '\n' } else { ' ' }));
    let mut i = 0;
    while i < c.len() {
        let start = i;
        let word_before = i > 0 && (at(i - 1).is_alphanumeric() || at(i - 1) == '_');
        if at(i) == '/' && at(i + 1) == '/' {
            while i < c.len() && at(i) != '\n' {
                i += 1;
            }
        } else if at(i) == '/' && at(i + 1) == '*' {
            let mut depth = 1;
            i += 2;
            while i < c.len() && depth > 0 {
                match (at(i), at(i + 1)) {
                    ('/', '*') => (depth, i) = (depth + 1, i + 2),
                    ('*', '/') => (depth, i) = (depth - 1, i + 2),
                    _ => i += 1,
                }
            }
        } else if at(i) == 'r' && !word_before && (at(i + 1) == '"' || at(i + 1) == '#') && {
            let hashes = (i + 1..).take_while(|j| at(*j) == '#').count();
            at(i + 1 + hashes) == '"'
        } || (at(i) == 'b' && at(i + 1) == 'r' && !word_before && matches!(at(i + 2), '"' | '#'))
        {
            i += if at(i) == 'b' { 2 } else { 1 };
            let hashes = (i..).take_while(|j| at(*j) == '#').count();
            i += hashes + 1;
            while i < c.len() && !(at(i) == '"' && (1..=hashes).all(|h| at(i + h) == '#')) {
                i += 1;
            }
            i += hashes + 1;
        } else if at(i) == '"' {
            i += 1;
            while i < c.len() && at(i) != '"' {
                i += if at(i) == '\\' { 2 } else { 1 };
            }
            i += 1;
        } else if at(i) == '\'' && (at(i + 1) == '\\' || at(i + 2) == '\'') {
            // A character (not a lifetime).
            i += if at(i + 1) == '\\' { 3 } else { 2 };
            while i < c.len() && at(i) != '\'' {
                i += 1;
            }
            i += 1;
        } else {
            out.push(at(i));
            i += 1;
            continue;
        }
        blank(&mut out, start, i);
    }
    out
}

/// What in `text` takes a pthread key of its own: (line, what is written, the statics it declares).
fn takes_keys(text: &str) -> Vec<(usize, String, usize)> {
    let code = code_of(text);
    let mut found = Vec::new();
    for word in ["thread_local", "pthread_key_create"] {
        for (at, _) in code.match_indices(word) {
            let (before, after) = (code[..at].trim_end(), code[at + word.len()..].trim_start());
            if before.ends_with(|c: char| c.is_alphanumeric() || c == '_') && code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') || after.starts_with('_') || code[at + word.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                continue;
            }
            // The path written before it: `ibis_tls::`, `std::`, or none.
            let path: String = before.chars().rev().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':').collect::<Vec<_>>().into_iter().rev().collect();
            if path.ends_with("ibis_tls::") {
                continue;
            }
            let kind = if word == "pthread_key_create" {
                "pthread_key_create".to_string()
            } else if after.starts_with('!') {
                "thread_local!".to_string()
            } else if path == "std::" || path == "core::" || (path.is_empty() && before.ends_with('{') && before.contains("use std")) {
                // `use std::thread_local as x;`
                "std::thread_local".to_string()
            } else if before.ends_with("#[") {
                "#[thread_local]".to_string()
            } else {
                // The crate `thread_local`, a field or a function of that name.
                continue;
            };
            let mut statics = 1;
            if kind == "thread_local!" {
                let mut depth = 0;
                let body: String = after[1..].chars().take_while(|c| { depth += match c { '{' | '(' | '[' => 1, '}' | ')' | ']' => -1, _ => 0 }; depth > 0 || c.is_whitespace() }).collect();
                statics = body.match_indices("static ").filter(|(i, _)| !body[..*i].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == '\'')).count();
            }
            found.push((code[..at].matches('\n').count() + 1, kind, statics));
        }
    }
    found
}

#[test]
fn no_static_takes_a_key_of_its_own() {
    let crates = root().join("crates");
    let mut files = Vec::new();
    rust_files(&crates, &mut files);
    let mut found = Vec::new();
    for file in files {
        let path = file.strip_prefix(&crates).unwrap().to_string_lossy().replace('\\', "/");
        for (line, kind, _) in takes_keys(&std::fs::read_to_string(&file).unwrap()) {
            if !EXCEPTIONS.iter().any(|(p, k, _)| *p == path && *k == kind) {
                found.push(format!("crates/{path}:{line}: {kind}"));
            }
        }
    }
    assert!(found.is_empty(), "Android では std の thread_local! 1 つごとに pthread の鍵を 1 つ使い、128 個で落ちる。ibis_tls::thread_local! と書く（Cargo.toml に ibis-tls.workspace = true）:\n{}", found.join("\n"));
}

/// The forks take the keys they are counted with, no more (and the table is mended when they take fewer).
#[test]
fn the_forks_take_the_keys_they_are_counted_with() {
    for (fork, counted) in FORKS {
        let (files, statics) = fork_statics(fork);
        assert!(files > 0, "forks/{fork} is empty: git submodule update --init");
        assert_eq!(statics, *counted, "forks/{fork}: the statics that take a key; count them in FORKS (keys_of_the_dependencies_are_counted has the budget)");
    }
}

fn fork_statics(fork: &str) -> (usize, usize) {
    let mut files = Vec::new();
    rust_files(&root().join("forks").join(fork).join("src"), &mut files);
    let statics = files.iter().map(|f| production_of(&std::fs::read_to_string(f).unwrap())).flat_map(|t| takes_keys(&t)).map(|(.., statics)| statics).sum();
    (files.len(), statics)
}

/// `text` up to its test module, which is the last thing of a file.
fn production_of(text: &str) -> String {
    let end = text.match_indices("#[cfg(test)]").find(|(i, m)| text[i + m.len()..].trim_start().starts_with("mod ") && text[i + m.len()..].lines().find(|l| l.contains("mod ")).is_some_and(|l| l.trim_end().ends_with('{'))).map_or(text.len(), |(i, _)| i);
    text[..end].to_string()
}

#[test]
fn the_search_finds_them() {
    let kinds = |text: &str| takes_keys(text).into_iter().map(|(line, kind, statics)| format!("{line} {kind} {statics}")).collect::<Vec<_>>();
    for (text, expected) in [
        ("thread_local! {\n    /// doc\n    static A: Cell<&'static str> = const { Cell::new(\"\") };\n    pub static B: u8 = 0;\n}", "1 thread_local! 2"),
        ("\nstd::thread_local! { static A: u8 = 0; }", "2 thread_local! 1"),
        ("fn f() { thread_local!(static A: u8 = 0); }", "1 thread_local! 1"),
        ("thread_local!{static A:u8=0;static B:u8=1}", "1 thread_local! 2"),
        ("thread_local !\n[ static A: u8 = 0 ]", "1 thread_local! 1"),
        ("#[cfg(x)] thread_local! { #[allow(y)] pub(crate) static A: u8 = { 0 }; }", "1 thread_local! 1"),
        ("macro_rules! m { ($n:ident) => { thread_local! { static $n: u8 = 0; } } }", "1 thread_local! 1"),
        ("use std::thread_local as tls;", "1 std::thread_local 1"),
        ("#[thread_local]\nstatic A: u8 = 0;", "1 #[thread_local] 1"),
        ("unsafe { libc::pthread_key_create(&mut key, None) };", "1 pthread_key_create 1"),
        ("let c = '\"'; thread_local! { static A: u8 = 0; }", "1 thread_local! 1"),
        ("fn f<'a>(a: &'a str) {} thread_local! { static A: u8 = 0; }", "1 thread_local! 1"),
    ] {
        assert_eq!(kinds(text), [expected], "{text}");
    }
    for text in [
        "// thread_local! { static A: u8 = 0; }",
        "/// kept in a `thread_local!`\n//! thread_local! {",
        "/* /* thread_local! {} */ thread_local! {} */",
        "let words = [\"thread_local!\", \"\\\"thread_local!\"];",
        "let s = r#\"thread_local! { static A: u8 = 0; }\"#;",
        "use thread_local::ThreadLocal;",
        "ibis_tls::thread_local! {\n    static A: u8 = 0;\n}",
        "ibis_tls::thread_local!(static A: u8 = 0);",
        "$crate::one_key_thread_local!(@declare);",
        "fn my_thread_local() {} fn thread_local_values() {}",
    ] {
        assert!(kinds(text).is_empty(), "{text}: {:?}", kinds(text));
    }
}

/// The search is not reading an empty tree, and the statics are where they were.
#[test]
fn the_search_reads_every_tree() {
    let mut files = Vec::new();
    rust_files(&root().join("crates"), &mut files);
    let ours: usize = files.iter().map(|f| code_of(&std::fs::read_to_string(f).unwrap()).matches("ibis_tls::thread_local!").count()).sum();
    assert!(files.len() > 900, "{} files under crates/", files.len());
    assert!(ours > 120, "{ours} blocks of ibis_tls::thread_local! under crates/");
    for (fork, least) in [("gpui-pre", 60), ("gpui-base", 20), ("gpui-component", 100), ("gpui-pre-wgpu", 5)] {
        let (files, _) = fork_statics(fork);
        assert!(files >= least, "{files} files under forks/{fork}: git submodule update --init");
    }
}

#[test]
fn every_exception_still_stands() {
    for (path, kind, _) in EXCEPTIONS {
        let text = std::fs::read_to_string(root().join("crates").join(path)).unwrap();
        assert_eq!(takes_keys(&text).iter().filter(|(_, k, _)| k == kind).count(), 1, "{path}: {kind}");
    }
    let lib = std::fs::read_to_string(root().join("crates/ibis-tls/src/lib.rs")).unwrap();
    assert!(lib.contains("#[cfg(not(any(target_os = \"android\", all(unix, feature = \"one-key\"))))]\npub use std::thread_local;"), "the standard library's is not for Android");
    // The way of Android is not turned on for a build that is given out.
    let mut scripts = Vec::new();
    for dir in ["scripts", ".cargo"] {
        scripts.extend(std::fs::read_dir(root().join(dir)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file()));
    }
    for script in scripts {
        assert!(!String::from_utf8_lossy(&std::fs::read(&script).unwrap()).contains("one-key-tls"), "{}", script.display());
    }
}

/// A new fork is put in one of the two lists, and a crate of our own that a member of the workspace is: it is under crates/, which is
/// read whole.
#[test]
fn every_tree_of_the_android_build_is_searched() {
    let manifest = std::fs::read_to_string(root().join("Cargo.toml")).unwrap();
    for line in manifest.lines().filter(|l| l.contains("path = \"")) {
        let path = line.split("path = \"").nth(1).unwrap().split('"').next().unwrap();
        let known = path.starts_with("crates/") || path.strip_prefix("forks/").is_some_and(|f| FORKS.iter().any(|(n, _)| *n == f) || OTHER_FORKS.contains(&f));
        assert!(known, "{path}: is it in the Android build? Put it in FORKS or OTHER_FORKS");
    }
}

/// The packages of Cargo.lock are the counted ones, and all their keys leave [`SPARE`] free.
#[test]
fn keys_of_the_dependencies_are_counted() {
    let table = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/tls-keys.tsv")).unwrap();
    let counted: BTreeMap<(&str, &str), &str> = table
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let mut cells = l.split('\t');
            ((cells.next().unwrap(), cells.next().unwrap()), cells.next().unwrap())
        })
        .collect();
    let lock = std::fs::read_to_string(root().join("Cargo.lock")).unwrap().replace("\r\n", "\n");
    let field = |package: &str, name: &str| package.lines().find_map(|l| l.strip_prefix(&format!("{name} = \""))?.strip_suffix('"').map(str::to_string));
    let locked: Vec<(String, String)> = lock.split("[[package]]").filter(|p| field(p, "source").is_some()).map(|p| (field(p, "name").unwrap(), field(p, "version").unwrap())).collect();
    assert!(locked.len() > 500, "{} packages in Cargo.lock", locked.len());
    let missing: Vec<_> = locked.iter().filter(|(n, v)| !counted.contains_key(&(n.as_str(), v.as_str()))).collect();
    let gone: Vec<_> = counted.keys().filter(|(n, v)| !locked.iter().any(|(ln, lv)| ln == n && lv == v)).collect();
    assert!(missing.is_empty() && gone.is_empty(), "Cargo.lock が変わった。python3 scripts/tls-keys.py を流して tls-keys.tsv を作り直す\nnot counted: {missing:?}\nnot in Cargo.lock: {gone:?}");
    let outside: usize = counted.values().filter_map(|k| k.parse::<usize>().ok()).sum();
    let forks: usize = FORKS.iter().map(|(_, n)| n).sum();
    let all = SYSTEM + 1 + forks + outside;
    assert!(all + SPARE <= KEYS, "{SYSTEM} (the system) + 1 (ibis-tls) + {forks} (forks) + {outside} (crates from outside) + {SPARE} (spare) > {KEYS}");
    println!("keys: ibis-tls 1, forks {forks}, crates from outside at most {outside}");
}
