// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A file that could not be written is told the same way by every way of writing one (the user's instruction, 2026-11-29): a message box that says "ファイルの保存に失敗しました。"
//! and, after a line break, "詳細: " and the reason (the app's own when there is one, else the system's error). The ways: 上書き保存, 名前を付けて保存, a copy, an export, a
//! password set (it saves), the AutoRecover snapshot of the timer. Each is made to fail by a place that is not there (the dialogs are answered with such a path).
use super::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::save_failed_overwrite", overwrite),
        ("shell::save_failed_save_as", save_as),
        ("shell::save_failed_copy", copy),
        ("shell::save_failed_export_pptx_formats", export_pptx),
        ("shell::save_failed_export_xltx", export_xltx),
        ("shell::save_failed_password_set", password),
        ("shell::save_failed_autorecover", autorecover),
        ("shell::save_failed_the_message_is_one_text", message_text),
    ]
}

/// A path in a folder that is not there.
fn nowhere(s: &Scenario, name: &str) -> std::path::PathBuf {
    s.dir().join("no-such-folder").join(name)
}

/// The message box is the failed-save one: its title, its first line and the line of the reason.
fn assert_told(s: &mut Scenario, way: &str) {
    s.settle();
    let (title, message) = s.with(|e, _| e.alert.clone()).unwrap_or_else(|| panic!("{way}: the failure is not in a message box"));
    assert_eq!(title.to_string(), ibis_office_shell::i18n::text("shell.save-failed.title").to_string(), "{way}: the title");
    let mut lines = message.lines();
    assert_eq!(lines.next(), Some(ibis_office_shell::i18n::text("file.save-failed-dialog").as_ref()), "{way}: the first line says the save failed: {message:?}");
    let reason = lines.next().unwrap_or_else(|| panic!("{way}: no line of the reason: {message:?}"));
    let label = ibis_office_shell::i18n::text("file.save-failed-detail").replace("{error}", "");
    assert!(reason.starts_with(label.as_str()) && reason.len() > label.len(), "{way}: the second line is the details with a reason: {reason:?}");
}

fn answered_with_nowhere(s: &mut Scenario, name: &str) {
    let path = nowhere(s, name);
    ibis_office_shell::scenario::button_probe::answer_paths_with(Some(path));
}

fn done() {
    ibis_office_shell::scenario::button_probe::answer_paths_with(None);
}

fn overwrite() {
    let mut s = Scenario::open("test/editing/save-as-sample.md");
    s.size(1200., 900.);
    s.type_text("x");
    let dir = s.with(|e, _| e.path.clone()).unwrap().parent().unwrap().to_path_buf();
    std::fs::remove_dir_all(&dir).unwrap();
    s.key("cmd-s");
    assert_told(&mut s, "上書き保存");
    assert!(s.with(|e, _| e.is_dirty()), "the document is still marked changed");
}

fn save_as() {
    let mut s = Scenario::open("test/editing/save-as-sample.md");
    s.size(1200., 900.);
    answered_with_nowhere(&mut s, "out.md");
    s.key("cmd-shift-s");
    assert_told(&mut s, "名前を付けて保存");
    done();
}

fn copy() {
    let mut s = Scenario::open("test/editing/save-as-sample.md");
    s.size(1200., 900.);
    answered_with_nowhere(&mut s, "copy.md");
    s.update(|e, window, cx| e.save_copy(window, cx));
    assert_told(&mut s, "コピーを作成");
    done();
}

fn export_pptx() {
    for way in ["export ppsx", "export potx", "export thmx", "export odp"] {
        let mut s = Scenario::open("test/benchmark/earnings-presentation.pptx");
        s.size(1200., 900.);
        answered_with_nowhere(&mut s, "out.bin");
        s.update(|e, w, cx| match way {
            "export ppsx" => e.export_ppsx(w, cx),
            "export potx" => e.export_potx(w, cx),
            "export thmx" => e.export_thmx(w, cx),
            _ => e.export_odp(w, cx),
        });
        assert_told(&mut s, way);
        done();
    }
}

fn export_xltx() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    answered_with_nowhere(&mut s, "out.xltx");
    s.update(|e, w, cx| e.export_xltx(w, cx));
    assert_told(&mut s, "export xltx");
    done();
}

fn password() {
    let mut s = Scenario::open("test/editing/save-as-sample.md");
    s.size(1200., 900.);
    let dir = s.with(|e, _| e.path.clone()).unwrap().parent().unwrap().to_path_buf();
    std::fs::remove_dir_all(&dir).unwrap();
    s.update(|e, w, cx| e.set_protection(Some("secret".to_string()), w, cx));
    assert_told(&mut s, "set a password");
}

fn autorecover() {
    let mut s = Scenario::open("test/editing/save-as-sample.md");
    s.size(1200., 900.);
    s.type_text("x");
    // A name whose folder is not there: the snapshot's file cannot be made.
    s.update(|e, _, _| e.file_name = Some("no-such-folder/x.md".into()));
    s.update(|e, _, cx| e.autorecover_tick_told(u64::MAX / 2, cx));
    assert_told(&mut s, "AutoRecover");
}

fn message_text() {
    let message = ibis_office_shell::save::save_failure_message("disk full");
    let mut lines = message.lines();
    assert_eq!(lines.next(), Some(ibis_office_shell::i18n::text("file.save-failed-dialog").as_ref()));
    assert!(lines.next().is_some_and(|l| l.contains("disk full")));
    assert_eq!(lines.next(), None);
}
