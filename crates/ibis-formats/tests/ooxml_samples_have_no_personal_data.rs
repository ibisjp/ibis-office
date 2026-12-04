// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The rule of the test files: no Office file (.docx .xlsx .pptx and the macro and template kinds) that git tracks under `test/` holds the name of a person or a PC in any of its parts, nor the path
//! it was saved at (`x15ac:absPath`, `C:\Users\...`, `/Users/...`). Office puts both in a file it writes (`docProps/core.xml`, `xl/workbook.xml`); `scripts/benchmark-data/scrub_ooxml.py` takes them
//! out. The words are read, never written in this source: `git config user.name` and `user.email` (and their parts), the PC's name and the user's name of the environment, and the lines of
//! `work/commander/personal-words.txt` (not committed; a file that is not there is left out). Looked for as UTF-8, UTF-16 and Shift_JIS.

/// Files that name somebody on purpose, and why: (file, the reason). The part is not named: a file here is not looked at for names (paths are still).
const NAMES_ALLOWED: [(&str, &str); 2] = [
    ("test/editing/xlsx-rowfit-issue-triage.xlsx", "a sheet of the public issue tracker's rows (the issue authors' public GitHub logins, the maintainer's among them)"),
    ("test/benchmark/earnings-presentation.pptx", "a hyperlink to the company's public investor relations page, in the public earnings deck"),
];

const EXTENSIONS: [&str; 9] = ["docx", "docm", "dotx", "xlsx", "xlsm", "xltx", "pptx", "pptm", "potx"];

fn words() -> Vec<String> {
    let git = |key: &str| std::process::Command::new("git").args(["config", key]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let mut words: Vec<String> = Vec::new();
    // (The domain of the address is the company's, public: only what comes before the @ is a person's.)
    let email = git("user.email");
    for value in [git("user.name"), email.split('@').next().unwrap_or_default().to_string(), std::env::var("COMPUTERNAME").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default()] {
        words.push(value.clone());
        words.extend(value.split(|c: char| c.is_whitespace() || c == '@').map(str::to_string));
    }
    let list = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../work/commander/personal-words.txt");
    if let Ok(text) = std::fs::read_to_string(list) {
        words.extend(text.lines().map(|l| l.trim().to_string()));
    }
    words.retain(|w| w.chars().count() >= 3);
    words.sort();
    words.dedup();
    words
}

fn patterns() -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    for word in words() {
        for variant in [word.clone(), word.to_lowercase(), word.to_uppercase()] {
            out.push(variant.as_bytes().to_vec());
            out.push(variant.encode_utf16().flat_map(|u| u.to_le_bytes()).collect());
            if let (bytes, _, false) = encoding_rs::SHIFT_JIS.encode(&variant) {
                out.push(bytes.into_owned());
            }
        }
    }
    out
}

fn found(bytes: &[u8], patterns: &[Vec<u8>]) -> Option<usize> {
    patterns.iter().position(|p| !p.is_empty() && bytes.windows(p.len()).any(|w| w == p.as_slice()))
}

fn paths_in(bytes: &[u8]) -> bool {
    [b"absPath".as_slice(), br"C:\Users\", b"/Users/", b"C:/Users/"].iter().any(|p| bytes.windows(p.len()).any(|w| w == *p))
}

#[test]
fn no_office_file_of_the_tests_names_anybody_or_a_path() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let listed = std::process::Command::new("git").current_dir(&root).args(["ls-files", "-z", "test"]).output().expect("git runs");
    let patterns = patterns();
    let mut wrong: Vec<String> = Vec::new();
    let mut looked_at = 0;
    for name in String::from_utf8_lossy(&listed.stdout).split('\0').filter(|n| !n.is_empty()) {
        let extension = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if !EXTENSIONS.contains(&extension.as_str()) {
            continue;
        }
        let Ok(data) = std::fs::read(root.join(name)) else { continue };
        let Ok(package) = ibis_formats::ibis_ooxml::Package::open(data) else { continue };
        looked_at += 1;
        for part in package.names().map(str::to_string).collect::<Vec<_>>() {
            let Ok(bytes) = package.read(&part) else { continue };
            if let Some(i) = found(&bytes, &patterns).filter(|_| !NAMES_ALLOWED.iter().any(|(f, _)| *f == name)) {
                wrong.push(format!("{name}: a name in {part} (word {i} of the list)"));
            }
            if paths_in(&bytes) {
                wrong.push(format!("{name}: a path of the PC it was made on in {part}"));
            }
        }
    }
    assert!(looked_at > 20, "only {looked_at} files were looked at");
    assert!(wrong.is_empty(), "{} places:\n{}", wrong.len(), wrong.join("\n"));
}
