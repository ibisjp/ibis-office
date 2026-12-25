// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The `pdftotext` of Poppler for the tests that read a PDF's words with their boxes (`-bbox`, `-bbox-layout`). The first `pdftotext` on the PATH may be another program's (the MSYS
//! one of Git Bash is Xpdf's: no `-bbox`, so it printed nothing and the tests failed without the environment that puts Poppler first on the PATH). So Poppler's is looked for: the
//! `PDFTOTEXT` variable, the PATH, and where winget puts it; a `pdftotext` that says "poppler" for `-v` is the one taken.

#[cfg(any(test, feature = "scenarios", not(windows)))]
use std::process::Command;
#[cfg(any(test, feature = "scenarios", not(windows)))]
use std::sync::OnceLock;

// Poppler's pdftotext: its users on Windows are the tests of `cargo test --lib` and the scenarios.
#[cfg(any(test, feature = "scenarios", not(windows)))]
fn is_poppler(program: &std::path::Path) -> bool {
    Command::new(program).arg("-v").output().is_ok_and(|o| String::from_utf8_lossy(&o.stderr).to_ascii_lowercase().contains("poppler") || String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("poppler"))
}

#[cfg(any(test, feature = "scenarios", not(windows)))]
fn candidates() -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    if let Some(p) = std::env::var_os("PDFTOTEXT") {
        found.push(p.into());
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in ["pdftotext.exe", "pdftotext"] {
                let p = dir.join(name);
                if p.is_file() {
                    found.push(p);
                }
            }
        }
    }
    // winget: %LOCALAPPDATA%\Microsoft\WinGet\Packages\*Poppler*\poppler-*\Library\bin\pdftotext.exe
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let packages = std::path::Path::new(&local).join("Microsoft/WinGet/Packages");
        for package in std::fs::read_dir(packages).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().contains("poppler")) {
            for version in std::fs::read_dir(package.path()).into_iter().flatten().flatten() {
                let p = version.path().join("Library/bin/pdftotext.exe");
                if p.is_file() {
                    found.push(p);
                }
            }
        }
    }
    found
}

#[cfg(any(test, feature = "scenarios", not(windows)))]
/// A command for Poppler's `pdftotext` (the first that says it is Poppler's; else the PATH's, as before).
pub(crate) fn pdftotext() -> Command {
    static PROGRAM: OnceLock<std::path::PathBuf> = OnceLock::new();
    Command::new(PROGRAM.get_or_init(|| candidates().into_iter().find(|p| is_poppler(p)).unwrap_or_else(|| "pdftotext".into())))
}

/// A command for Poppler's `pdftoppm` (the one beside the Poppler `pdftotext` found above; else the PATH's): for the tests that measure a PDF's ink as pixels
/// (today only `xlsx_issue189_print`, built on Windows with the export: the same condition here, so no other build warns that it is never used).
#[cfg(all(test, target_os = "windows", feature = "export"))]
pub(crate) fn pdftoppm() -> Command {
    static PROGRAM: OnceLock<std::path::PathBuf> = OnceLock::new();
    Command::new(PROGRAM.get_or_init(|| {
        candidates()
            .into_iter()
            .find(|p| is_poppler(p))
            .map(|p| p.with_file_name(if cfg!(windows) { "pdftoppm.exe" } else { "pdftoppm" }))
            .filter(|p| p.is_file())
            .unwrap_or_else(|| "pdftoppm".into())
    }))
}

/// A folder of the test's own for what it writes (`target/test-out/<process number>/<thread>/<name>`), made empty: tests of the same process do not share a `name`, and two runs of the
/// tests at once (the full run is laid out in bundles that run side by side) do not write over one another's files, as the fixed `target/export-cli-...` folders did. The
/// folders of runs that are over (older than an hour) are removed the first time.
pub(crate) fn private_dir(name: &str) -> std::path::PathBuf {
    static PRUNED: std::sync::Once = std::sync::Once::new();
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/test-out");
    PRUNED.call_once(|| {
        for entry in std::fs::read_dir(&base).into_iter().flatten().flatten() {
            let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > std::time::Duration::from_secs(3600));
            if old {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    });
    // The thread's own folder too: two tests that draw through one helper (the handouts' frames of A4 and of A3 and Letter) ask for the same name at once, and the one that makes it empty
    // takes the other's files away ("already exists" on Windows, the pdf missing elsewhere).
    let thread: String = format!("{:?}", std::thread::current().id()).chars().filter(char::is_ascii_digit).collect();
    let dir = base.join(std::process::id().to_string()).join(thread).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    // Windows answers "already exists" to a folder made by two threads at once (the process's folder is the parent of every test's) or while a removed one is still going away: ask again.
    let mut made = std::fs::create_dir_all(&dir);
    for _ in 0..20 {
        if made.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        made = std::fs::create_dir_all(&dir);
    }
    made.expect("a folder for the test's files");
    dir
}
