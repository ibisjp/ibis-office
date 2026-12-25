// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What the user has set is kept in small files in the app's own folders, and they are read and written by one part only, `ibis_office_base::kept_file`: it tells a file that is not there from one
//! that another program holds just now, so a setting is never lost to the defaults. A source file that knows one of the app's folders and opens files there by itself is found here.
//! What is not a setting (a cache, a log, a document's copy) is listed with the reason.

use std::path::{Path, PathBuf};

/// The ways to the app's folders.
const FOLDERS: [&str; 8] = ["mimeapps.list", "app_data::base()", "app_data::local_base()", "base_for(", "recent_files_path()", "settings::directory()", "join(\"ibisOffice\")", "\"APPDATA\""];
/// The calls that open a file.
const CALLS: [&str; 7] = ["fs::read(", "read_to_string(", "fs::write(", "fs::rename(", "fs::copy(", "File::create(", "OpenOptions::new()"];

/// (The source file, how many such calls it has, what they are.)
const NOT_SETTINGS: [(&str, usize, &str); 10] = [
    ("ibis-office-base/src/app_data.rs", 1, "reads the variant dictionary セットアップ downloaded (#257): a resource that is not changed, not a setting; says so in the log when it cannot"),
    ("ibis-mcp/src/live_link.rs", 1, "the named pipe or socket of the running app, not a file of settings"),
    ("ibis-office-base/src/cache_cleanup.rs", 1, "the lock that tells whether a log is in use"),
    ("ibis-office-base/src/data_migration.rs", 5, "moves whole files (fonts, unsaved documents) from the old folder to the new one, comparing before it deletes"),
    ("ibis-office-base/src/kept_file.rs", 6, "the part itself"),
    ("ibis-office-render/src/shape_view.rs", 4, "the index of the installed fonts: a cache, made again when it cannot be read"),
    ("ibis-office-shell/src/ai/send_log.rs", 1, "a log: a line is added at its end"),
    ("ibis-office-shell/src/autorecover.rs", 2, "the copies of unsaved documents: takes a free name for one (T27), and moves one"),
    ("ibis-office-shell/src/linux_associations.rs", 6, "the launcher and the thumbnailer, made from the settings at each start (the user's list of programs, mimeapps.list, goes through kept_file)"),
    ("ibis-office-xlsx/src/chart_template.rs", 2, "reads a chart template the user chose, and says so when it cannot"),
];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if entry.file_name() != "tests" {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && !entry.file_name().to_string_lossy().ends_with("tests.rs") {
            out.push(path);
        }
    }
}

/// How many times `source` opens a file by itself, when it knows one of the app's folders. The comments and the test module at the end do not count.
fn own_calls(source: &str) -> usize {
    let mut code = String::new();
    let mut test = false;
    for line in source.lines().map(str::trim_start) {
        if test && (line.starts_with("mod ") || line.starts_with("pub mod ") || line.starts_with("pub(crate) mod ")) {
            break;
        }
        test = line.starts_with("#[cfg(test)]") || line.starts_with("#[cfg(all(test") || (test && line.starts_with("#["));
        if !line.starts_with("//") {
            code.push_str(line);
            code.push('\n');
        }
    }
    if FOLDERS.iter().any(|f| code.contains(f)) { CALLS.iter().map(|c| code.matches(c).count()).sum() } else { 0 }
}

#[test]
fn the_kept_files_go_through_kept_file() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(crates).unwrap().flatten() {
        rust_files(&entry.path().join("src"), &mut files);
    }
    assert!(files.len() > 300, "found only {} files", files.len());
    let mut wrong = Vec::new();
    let mut seen = 0;
    for file in files {
        let name = file.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/");
        let calls = own_calls(&std::fs::read_to_string(&file).unwrap_or_default());
        let allowed = NOT_SETTINGS.iter().find(|(f, ..)| *f == name).map_or(0, |(_, n, _)| *n);
        seen += usize::from(allowed > 0);
        if calls != allowed {
            wrong.push(format!("{name}: {calls} (listed: {allowed})"));
        }
    }
    assert!(wrong.is_empty(), "files in the app's folders opened by themselves: use ibis_office_base::kept_file\n{}", wrong.join("\n"));
    assert_eq!(seen, NOT_SETTINGS.len(), "a listed file is gone");
}

#[test]
fn the_search_finds_them() {
    assert_eq!(own_calls("let p = app_data::base()?.join(\"a.tsv\");\nlet t = std::fs::read_to_string(&p);\nstd::fs::write(p, t);"), 2);
    assert_eq!(own_calls("std::fs::write(document, bytes);"), 0, "not one of the app's folders");
    assert_eq!(own_calls("// app_data::base()\nstd::fs::write(a, b);\n"), 0);
    assert_eq!(own_calls("let p = app_data::base();\nkept_file::read_text(&p);\n#[cfg(test)]\nmod tests {\nstd::fs::write(a, b);"), 0);
}
