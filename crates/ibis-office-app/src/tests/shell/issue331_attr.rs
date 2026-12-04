// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #331, the file's read-only attribute (`attrib +R`), the same on the three screens. Word, Excel and PowerPoint measured (`scripts/corpus/k0331_office_readonly_attr_win.ps1`, 2026-12-01): the file
//! opens editable, the title says 読み取り専用 after the name, and Save does not write it (Word opens 名前を付けて保存, PowerPoint says to save under another name). So here: it is not
//! "uneditable" (the editing marks of the document screen stay, `is_view_only_window`), the title says 読み取り専用 (`window_title_of`), and every Save entry asks for another name
//! (`can_overwrite_own_file`) and writes nothing to the file.

use crate::shell::scenario::{button_probe, Scenario};

const FILES: [&str; 3] = ["test/editing/docx-report.docx", "test/editing/active-tab-excel-style.xlsx", "test/editing/pptx-menu-states.pptx"];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue331_attr_t1_title_says_read_only_on_the_three_screens", t1_title),
        ("shell::issue331_attr_t2_save_entries_ask_another_name_and_write_nothing", t2_save_entries),
        ("shell::issue331_attr_t3_the_attribute_is_not_uneditable_and_follows_the_file", t3_not_uneditable),
        ("shell::issue331_attr_t5_a_password_set_on_the_file_waits_for_save_as_and_protects_the_copy", t5_password),
        ("shell::issue331_attr_t4_title_and_save_go_through_one_place", t4_rule),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// Puts the attribute on the file and takes it off when dropped (a failed test leaves no read-only file behind).
struct Attribute(std::path::PathBuf);

impl Attribute {
    fn set(path: &std::path::Path, on: bool) {
        let mut perms = std::fs::metadata(path).expect("meta").permissions();
        perms.set_readonly(on);
        std::fs::set_permissions(path, perms).expect("the attribute");
    }
    fn on(path: &std::path::Path) -> Self {
        Self::set(path, true);
        Self(path.to_path_buf())
    }
}

impl Drop for Attribute {
    fn drop(&mut self) {
        Self::set(&self.0, false);
    }
}

fn read_only_word() -> String {
    crate::shell::i18n::text("shell.infobar.host.readonly.title").to_string()
}

fn t1_title() {
    for file in FILES {
        let mut s = Scenario::open(file);
        let path = s.with(|e, _| e.path.clone()).expect("the file");
        assert_eq!(s.with(|e, _| e.window_title_of("a.x")), "a.x - ibisOffice", "{file}: a writable file has the plain title");
        let _attribute = Attribute::on(&path);
        s.update(|e, w, _| {
            e.set_file_path(Some(path.clone()));
            e.refresh_window_title(w);
        });
        let name = s.with(|e, _| e.display_title_formatted());
        let title = s.with(|e, _| e.window_title_of(&name));
        assert!(title.contains(&format!(" - {} - ibisOffice", read_only_word())), "{file}: the title says read-only after the name: {title}");
        assert!(title.starts_with(&name), "{file}: the name comes first: {title}");
    }
}

fn t2_save_entries() {
    for file in FILES {
        let mut s = Scenario::open(file);
        let path = s.with(|e, _| e.path.clone()).expect("the file");
        let before = std::fs::read(&path).expect("read");
        let _attribute = Attribute::on(&path);
        s.update(|e, _, _| e.set_file_path(Some(path.clone())));
        assert!(!s.with(|e, _| e.can_overwrite_own_file()), "{file}: the file is not written over");
        button_probe::catch_save_as(true);
        s.update(|e, w, cx| e.save(&crate::shell::actions::Save, w, cx));
        let by_save = button_probe::save_as_asks();
        s.update(|e, w, cx| e.save_then(w, cx, |_, _, _| panic!("closed before a name was given")));
        button_probe::catch_save_as(false);
        // (The Save of closing asks by the picker itself, which a scenario cannot see; it must not have gone on to close or have written the file.)
        assert_eq!(by_save, 1, "{file}: Save asks for another name (not an error of the disk)");
        assert_eq!(std::fs::read(&path).expect("read again"), before, "{file}: nothing is written to the file");
        let status = s.with(|e, _| e.status.as_ref().map(|t| t.to_string()).unwrap_or_default());
        assert!(!status.contains("os error"), "{file}: no error of the disk is told: {status}");
    }
}

fn t3_not_uneditable() {
    for file in FILES {
        let mut s = Scenario::open(file);
        let path = s.with(|e, _| e.path.clone()).expect("the file");
        let _attribute = Attribute::on(&path);
        s.update(|e, _, _| e.set_file_path(Some(path.clone())));
        assert_eq!(s.with(|e, _| (e.file_read_only, e.is_uneditable(), e.is_view_only_window(), e.can_overwrite_own_file())), (true, false, false, false), "{file}: editable, saved elsewhere");
        // Saved under another name (a copy that is writable) the window is a plain one again.
        let copy = s.dir().join("copy-of-file").with_extension(path.extension().expect("extension"));
        s.update(|e, w, _| {
            e.save_to(copy.clone(), w).unwrap_or_else(|err| panic!("{file}: {err}"));
        });
        assert_eq!(s.with(|e, _| (e.file_read_only, e.can_overwrite_own_file())), (false, true), "{file}: after saving under another name Save writes that file");
        let title = s.with(|e, _| e.window_title_of("a"));
        assert!(title.ends_with(" - ibisOffice") && !title.contains(&read_only_word()), "{file}: the title is plain again");
    }
}

/// T5: a password set (`set_protection`) on a file with the attribute is not written over the file (the bytes stay), is kept by the window, and the next Save As writes it: the copy is an
/// encrypted file that opens only with the password, and Save then writes that copy (no longer waiting).
fn t5_password() {
    for file in FILES {
        let mut s = Scenario::open(file);
        let path = s.with(|e, _| e.path.clone()).expect("the file");
        let before = std::fs::read(&path).expect("read");
        let _attribute = Attribute::on(&path);
        s.update(|e, _, _| e.set_file_path(Some(path.clone())));
        s.update(|e, w, cx| e.set_protection(Some("secret".to_string()), w, cx));
        assert_eq!(std::fs::read(&path).expect("read again"), before, "{file}: the password is not written over the file with the attribute");
        assert_eq!(s.with(|e, _| e.protection_password.clone()), Some("secret".to_string()), "{file}: the window keeps the password for Save As");
        let status = s.with(|e, _| e.status.as_ref().map(|t| t.to_string()).unwrap_or_default());
        assert!(!status.contains("os error"), "{file}: no error of the disk is told: {status}");
        let copy = s.dir().join("protected-copy").with_extension(path.extension().expect("extension"));
        s.update(|e, w, _| {
            e.save_to(copy.clone(), w).unwrap_or_else(|err| panic!("{file}: {err}"));
        });
        let bytes = std::fs::read(&copy).expect("the copy");
        assert!(ibis_formats::is_encrypted(&bytes), "{file}: the copy is encrypted");
        assert!(ibis_formats::decrypt(&bytes, "wrong").is_err(), "{file}: a wrong password does not open the copy");
        assert!(ibis_formats::decrypt(&bytes, "secret").is_ok(), "{file}: the password opens the copy");
        assert!(s.with(|e, _| e.can_overwrite_own_file()), "{file}: the copy is the window's file now");
    }
}

fn source(relative: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

/// Rule: the title of a file's window is made by `window_title_of` alone (a place that formats "… - ibisOffice" itself would not say 読み取り専用), and the saves that write the file's own path ask
/// `can_overwrite_own_file` (not `is_modify_locked` or the attribute by itself), so a way in cannot be added with half the reasons.
fn t4_rule() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src");
    for file in std::fs::read_dir(folder).expect("the shell's sources").flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "rs")) {
        let text = std::fs::read_to_string(&file).expect("read");
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.starts_with("//") || !line.contains("- ibisOffice\"") || !line.contains("format!(") {
                continue;
            }
            // The title of the update log, and the host's files (the host has no attribute of a file of the disk) are not a file of the disk.
            let ok = line.contains("fix.update.log-title") || file.ends_with("host_editor.rs") || (file.ends_with("rename_file.rs") && line.contains("renamed.name"));
            let inside_title_function = text.lines().take(n).collect::<Vec<_>>().iter().rev().take(6).any(|l| l.contains("pub fn window_title_of"));
            assert!(ok || inside_title_function, "{}:{}: a window title is made by `window_title_of`: {line}", file.display(), n + 1);
        }
    }
    let save = source("ibis-office-shell/src/save.rs");
    let own_path_filters: Vec<&str> = save.lines().filter(|l| l.contains("self.path.clone().filter(")).collect();
    assert!(own_path_filters.len() >= 2, "Save and Save-then ask whether the file's own path is written");
    for l in own_path_filters {
        assert!(l.contains("can_overwrite_own_file"), "a save of the file's own path asks `can_overwrite_own_file`: {l}");
    }
}
