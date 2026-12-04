// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0114 G01 on Linux: the gatekeeper of the person's own files. The scenarios that write file associations point them at folders of their own (`linux_associations::use_test_dirs`);
//! this reads `~/.config/mimeapps.list`, `~/.local/share/applications/`, `~/.local/share/mime/` and `~/.local/share/thumbnailers/` (the names and the contents) before the first scenario
//! and after the last, and fails when they differ. It only reads. The snapshot is kept in a file under `target/scenario-user-data`, so that the check also holds when the scenarios
//! run in chunks (one process each): the first chunk writes it, the last compares.

pub(crate) fn first() -> Vec<(&'static str, fn())> {
    #[cfg(target_os = "linux")]
    return vec![("shell::k0114_linux_guard_before_the_scenarios", before)];
    #[cfg(not(target_os = "linux"))]
    return vec![];
}

pub(crate) fn last() -> Vec<(&'static str, fn())> {
    #[cfg(target_os = "linux")]
    return vec![("shell::k0114_linux_guard_after_the_scenarios_the_users_files_are_as_before", after)];
    #[cfg(not(target_os = "linux"))]
    return vec![];
}

#[cfg(target_os = "linux")]
fn file() -> std::path::PathBuf {
    crate::shell::scenario::repo_root().join("target/scenario-user-data/k0114-linux-before.txt")
}

#[cfg(target_os = "linux")]
fn before() {
    let snapshot = users_files();
    let path = file();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &snapshot).expect("the snapshot is written");
    assert!(snapshot.contains("== mimeapps.list"), "the snapshot names the files it reads");
}

#[cfg(target_os = "linux")]
fn after() {
    let Ok(was) = std::fs::read_to_string(file()) else { panic!("no snapshot from before the scenarios (the run did not start with the first scenario)") };
    let now = users_files();
    if was != now {
        let (a, b): (Vec<&str>, Vec<&str>) = (was.lines().collect(), now.lines().collect());
        let removed: Vec<&&str> = a.iter().filter(|l| !b.contains(l)).take(20).collect();
        let added: Vec<&&str> = b.iter().filter(|l| !a.contains(l)).take(20).collect();
        panic!("the scenarios changed the person's own files.\nonly before: {removed:#?}\nonly now: {added:#?}");
    }
    let _ = std::fs::remove_file(file());
}

/// The names and contents of the files the associations live in, in the person's own folders (the real `HOME`: the scenarios' folders are others').
#[cfg(target_os = "linux")]
fn users_files() -> String {
    use std::path::Path;
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    let home = var("HOME").expect("HOME");
    let config = var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
    let data = var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path);
            }
        }
    }
    let mut text = String::new();
    text.push_str("== mimeapps.list\n");
    text.push_str(&std::fs::read_to_string(config.join("mimeapps.list")).unwrap_or_else(|_| "(none)\n".to_string()));
    for folder in ["applications", "mime", "thumbnailers"] {
        let mut files = Vec::new();
        walk(&data.join(folder), &mut files);
        files.sort();
        text.push_str(&format!("== {folder}\n"));
        for file in files {
            let content = std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            text.push_str(&format!("-- {}\n{content}\n", file.display()));
        }
    }
    text
}
