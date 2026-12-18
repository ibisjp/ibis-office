// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0200 (design: `tasks/doc/test-design/K0200-save-progress.md`): a save shows the box of the opening with the window's own progress: the first half the parts of
//! the package made (`made / all`), the second the bytes written (`written / all`). The save is made and written on another thread (the window is drawn meanwhile),
//! from a copy of the model; no key changes the document until it is written (D7). The files are saved under new names in the scenario's folder (the fixtures stay).
use crate::shell::scenario::Scenario;
use std::path::{Path, PathBuf};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    // T19: the speed of a save, before (made and written on the window's thread, as it was) and after K0200, measured when asked (`IBIS_K0200_SAVE_BENCH`).
    if std::env::var_os("IBIS_K0200_SAVE_BENCH").is_some() {
        return vec![("shell::k0200_save_speed_before_and_after", save_speed)];
    }
    vec![
        ("shell::k0200_package_save_reports_parts_then_bytes", parts_then_bytes),
        ("shell::k0200_every_save_format_reports_progress", every_format),
        ("shell::k0200_save_shows_the_progress_box_from_every_entry", box_from_every_entry),
        ("shell::k0200_editing_while_saving", editing_while_saving),
        ("shell::k0200_failed_save_hides_the_box_and_tells", failed_save),
        ("shell::k0200_after_a_save_the_open_box_starts_at_zero", open_box_after_a_save),
        ("shell::k0200_other_work_does_not_move_the_windows_progress", own_progress),
        ("shell::k0200_streamed_protected_and_signed_saves", streamed_protected_signed),
        ("shell::k0200_exports_show_progress", exports),
        ("shell::k0200_two_windows_keep_their_own_progress", two_windows),
        ("shell::k0200_host_upload_progress", host_upload),
        ("shell::k0200_mcp_saves_and_the_window", mcp_saves),
        ("shell::k0200_every_entry_of_the_menus_and_keys", menus_and_keys),
        ("shell::k0200_a_drawing_saves_with_the_box", drawing),
    ]
}

const FILES: [&str; 3] = ["test/editing/docx-report.docx", "test/editing/active-tab-excel-style.xlsx", "test/editing/88-review-order.pptx"];

/// The values the window's progress went to in `save` (a `save_to` to `path`).
fn recorded_save(s: &mut Scenario, path: &Path) -> Vec<f32> {
    let target = path.to_path_buf();
    s.update(|e, window, _| {
        e.progress.record();
        // save-entry-ok: the test writes a file of its own under a name it chose
        e.save_to(target, window).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        e.progress.recorded()
    })
}

/// Change the open file (a letter typed in the document and in a cell, the title of the presentation), so that its save makes parts.
fn change(s: &mut Scenario, file: &str) {
    if file.ends_with(".pptx") {
        s.update(|e, _, _| {
            let mut properties = e.presentation().properties.clone();
            properties.title = Some("K0200".into());
            e.document.execute(vec![ibis_doc_model::Command::SetDocumentProperties { properties }]).unwrap()
        });
    } else {
        s.type_text("1");
        s.key("enter");
    }
    assert!(s.update(|e, _, _| e.document.is_dirty()), "{file}: changed");
}

fn assert_goes_from_0_to_1(name: &str, values: &[f32]) {
    assert!(!values.is_empty(), "{name}: reported");
    assert!(values.windows(2).all(|w| w[0] < w[1]), "{name}: never goes back: {values:?}");
    assert_eq!(values.last().copied(), Some(1.0), "{name}: ends at 1: {values:?}");
    assert!(values.contains(&0.5), "{name}: the first half ends at 1/2: {values:?}");
    let before_half = values.iter().position(|v| *v >= 0.5).unwrap();
    assert_eq!(values[before_half], 0.5, "{name}: does not pass 1/2 before the file is made: {values:?}");
}

/// T1 (R2, R3, R4): a package's save goes 0.5·k/N for its N parts (N the parts of the file written), then 0.5 + 0.5·written/all, the last 1; never back. The file is changed
/// first (`change`): a file with no change is written as it was read, with no part made (one part, as a file that is not a package).
fn parts_then_bytes() {
    for file in FILES {
        let mut s = Scenario::open(file);
        change(&mut s, file);
        let name = Path::new(file).file_name().unwrap().to_string_lossy().into_owned();
        let path = s.dir().join(&name);
        let values = recorded_save(&mut s, &path);
        assert_goes_from_0_to_1(&name, &values);
        let parts = ibis_formats::ibis_ooxml::package::Package::open(std::fs::read(&path).unwrap()).unwrap().names().count() as u32;
        let mut first: Vec<f32> = (1..=parts).map(|k| (500 * k / parts) as f32 / 1000.0).collect();
        first.dedup();
        first.retain(|v| *v > 0.0);
        let made: Vec<f32> = values.iter().copied().filter(|v| *v <= 0.5).collect();
        assert_eq!(made, first, "{name}: the first half is the {parts} parts, one by one");
        let size = std::fs::metadata(&path).unwrap().len();
        let written: Vec<f32> = values.iter().copied().filter(|v| *v > 0.5).collect();
        let pieces = size.div_ceil(1 << 20) as usize;
        assert_eq!(written.len(), pieces, "{name}: the second half moves once a piece written ({size} bytes)");
    }
}

/// T2 (R5): every format a screen saves to goes from 0 to 1 and never back, the first half ending at 1/2 (a file that is not a package is one part, D2).
fn every_format() {
    let formats: [(&str, &[&str]); 3] = [(FILES[0], &["docx", "dotx", "odt", "md"]), (FILES[1], &["xlsx", "xltx", "xls", "ods", "csv", "tsv"]), (FILES[2], &["pptx", "ppsx", "potx", "odp"])];
    for (file, extensions) in formats {
        for extension in extensions {
            let mut s = Scenario::open(file);
            let path = s.dir().join(format!("saved.{extension}"));
            let values = recorded_save(&mut s, &path);
            assert_goes_from_0_to_1(&format!("{file} as .{extension}"), &values);
        }
    }
}

/// T4 (R1, R6, R10, R19): ⌘S, 名前を付けて保存 and the save of 閉じる's question write on another thread: until it is done the window shows the box of the opening (the same element)
/// saying 「{name} を保存しています…」, then the box goes, the status says 保存しました and the title has no mark of unsaved changes.
fn box_from_every_entry() {
    for file in FILES {
        let mut s = Scenario::open(file);
        let name = Path::new(file).file_name().unwrap().to_string_lossy().into_owned();
        let path = s.dir().join(&name);
        // ⌘S of a file with a path: the window's file is the copy in the scenario's folder.
        let first = path.clone();
        s.update(|e, window, _| e.save_to(first, window)).unwrap();
        type Entry = fn(&mut crate::shell::editor::BaseEditor, &mut gpui_kit::Window, &mut gpui_kit::Context<crate::shell::editor::BaseEditor>);
        let entries: [(&str, Entry); 2] = [
            ("⌘S", |e, w, cx| e.save(&crate::shell::actions::Save, w, cx)),
            ("the save of 閉じる's question", |e, w, cx| e.save_then(w, cx, |_, _, _| {})),
        ];
        for (entry, run) in entries {
            let shown = s.update_without_settling(|e, window, cx| {
                run(e, window, cx);
                (e.saving.clone(), e.render_loading(cx).is_some(), e.document.is_dirty())
            });
            let (label, boxed, _) = shown;
            assert_eq!(label.as_deref(), Some(format!("{name} を保存しています…").as_str()), "{file} {entry}: the box says what is saved");
            assert!(boxed, "{file} {entry}: the box of the opening is shown");
            s.settle();
            let (label, boxed, dirty, status) = s.update(|e, _, cx| (e.saving.clone(), e.render_loading(cx).is_some(), e.document.is_dirty(), e.status.clone()));
            assert!(label.is_none() && !boxed, "{file} {entry}: the box goes");
            assert!(!dirty, "{file} {entry}: saved");
            assert_eq!(status.as_deref(), Some("保存しました"), "{file} {entry}");
            assert_eq!(s.update(|e, _, _| e.progress.current()), 1.0, "{file} {entry}: the bar went to the end");
        }
    }
}

/// T9 (R13, D7): keys typed while the file is written do not change the document: the file is the document as the save began, and nothing was typed into it.
fn editing_while_saving() {
    let file = FILES[0];
    let mut s = Scenario::open(file);
    let path = s.dir().join("typed.docx");
    let first = path.clone();
    s.update(|e, window, _| e.save_to(first, window)).unwrap();
    s.type_text("a");
    let before = s.update(|e, _, _| {
        assert!(e.document.is_dirty(), "typed before the save");
        e.document.change_serial()
    });
    s.update_without_settling(|e, window, cx| e.save(&crate::shell::actions::Save, window, cx));
    s.type_text_without_drawing("xyz");
    s.key_without_drawing("backspace");
    s.settle();
    let (serial, dirty) = s.update(|e, _, _| (e.document.change_serial(), e.document.is_dirty()));
    assert_eq!(serial, before, "no key changed the document while it was written");
    assert!(!dirty, "saved, and nothing changed after");
    let saved = std::fs::read(&path).unwrap();
    let text = String::from_utf8_lossy(&ibis_formats::ibis_ooxml::package::Package::open(saved).unwrap().read("word/document.xml").unwrap()).into_owned();
    assert!(!text.contains("xyz"), "the keys typed while it was written are not in the file");
}

/// T11 (R15): a save that cannot be written (a folder is where the file would be): the box goes at once, one message box says the save failed, nothing is left beside it,
/// and the document is still unsaved.
fn failed_save() {
    let mut s = Scenario::open(FILES[0]);
    let blocked: PathBuf = s.dir().join("blocked.docx");
    std::fs::create_dir_all(&blocked).unwrap();
    s.type_text("a");
    assert!(s.update(|e, _, _| e.document.is_dirty()), "typed before the save");
    let target = blocked.clone();
    // save-entry-ok: the test writes a file of its own under a name it chose
    s.update(|e, window, cx| e.save_to_then(target, window, cx, |this, result, _, cx| this.report_save(result, cx)));
    s.settle();
    let (saving, alert, dirty) = s.update(|e, _, _| (e.saving.clone(), e.alert.clone(), e.document.is_dirty()));
    assert!(saving.is_none(), "the box goes");
    assert!(alert.is_some_and(|(title, message)| title == "ファイルの保存に失敗しました。" || message.contains("ファイルの保存に失敗しました。")), "one message box says so");
    assert!(dirty, "still unsaved");
    let left: Vec<String> = std::fs::read_dir(s.dir()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains("ibis-saving")).collect();
    assert!(left.is_empty(), "nothing half-written is left: {left:?}");
}

/// T16 (R19): the bar of a file opened after a save starts at 0 (the save's value is not left in it).
fn open_box_after_a_save() {
    let mut s = Scenario::open(FILES[1]);
    let path = s.dir().join("first.xlsx");
    recorded_save(&mut s, &path);
    assert_eq!(s.update(|e, _, _| e.progress.current()), 1.0);
    s.update_without_settling(|e, window, cx| e.begin_loading(ibis_formats::Kind::Workbook, "next.xlsx".into(), window, cx));
    let (loading, at) = s.update_without_settling(|e, _, _| (e.loading, e.progress.current()));
    assert!(loading, "the opening box is shown");
    assert_eq!(at, 0.0, "the bar starts at 0");
}

/// T7 (R12, in part): work of the process that is not this window's (a package written where no window gave its progress: the command line, the autosave's copy) does not move
/// the window's bar, and the window's save does not move the process's.
fn own_progress() {
    let mut s = Scenario::open(FILES[2]);
    let path = s.dir().join("own.pptx");
    recorded_save(&mut s, &path);
    s.update(|e, _, _| {
        e.progress.reset();
        let opened = ibis_formats::save::open(std::fs::read(&path).unwrap()).unwrap();
        let other = ibis_formats::progress::Progress::new();
        other.begin_save();
        other.run(|| opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap());
        assert!(other.current() >= 0.5, "the other progress moved");
        opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap();
        assert_eq!(e.progress.current(), 0.0, "the window's bar did not move");
    });
}

/// The values of `progress` since `record` follow T1 for the package at `path`: the first half its parts one by one, the second the bytes, a piece each.
fn assert_parts_then_bytes(name: &str, values: &[f32], path: &Path) {
    assert_goes_from_0_to_1(name, values);
    let parts = ibis_formats::ibis_ooxml::package::Package::open(std::fs::read(path).unwrap()).unwrap().names().count() as u32;
    let mut first: Vec<f32> = (1..=parts).map(|k| (500 * k / parts) as f32 / 1000.0).collect();
    first.dedup();
    first.retain(|v| *v > 0.0);
    let made: Vec<f32> = values.iter().copied().filter(|v| *v <= 0.5).collect();
    assert_eq!(made, first, "{name}: the first half is the {parts} parts, one by one");
}

/// Puts an environment variable back as it was.
struct Setting(&'static str, Option<std::ffi::OsString>);

impl Setting {
    fn set(name: &'static str, value: &str) -> Self {
        let old = std::env::var_os(name);
        // SAFETY: the scenarios of a process run one after the other, on this thread.
        unsafe { std::env::set_var(name, value) };
        Self(name, old)
    }
}

impl Drop for Setting {
    fn drop(&mut self) {
        // SAFETY: as above.
        unsafe {
            match &self.1 {
                Some(old) => std::env::set_var(self.0, old),
                None => std::env::remove_var(self.0),
            }
        }
    }
}

/// T3 (R9): the saves with a step of their own go as T1 does. Streamed (#323 (d), the file read by position): the parts one by one, then the bytes written, which are the size of the
/// file. With a password (D5: the encryption is in the first half): the bytes are the encrypted file's. Signed and changed: the signatures go, and it goes as T1. With the backup
/// on (D5): the backup is made, and it goes from 0 to 1.
fn streamed_protected_signed() {
    {
        let _setting = Setting::set("IBIS_POSITIONED_READ_FROM", "1");
        let file = "test/editing/pptx-plan.pptx";
        let mut s = Scenario::open(file);
        assert!(s.with(|e, _| e.source.as_ref().is_some_and(|source| source.is_file_backed())), "opened by position");
        change(&mut s, file);
        let path = s.dir().join("streamed.pptx");
        let values = recorded_save(&mut s, &path);
        assert_parts_then_bytes("streamed", &values, &path);
        let size = std::fs::metadata(&path).unwrap().len();
        assert_eq!(s.with(|e, _| e.progress.bytes_total()), size, "streamed: the bytes counted are the file's");
    }
    {
        let mut s = Scenario::open(FILES[0]);
        change(&mut s, FILES[0]);
        s.update(|e, _, _| e.protection_password = Some("ibis123".into()));
        let path = s.dir().join("protected.docx");
        let values = recorded_save(&mut s, &path);
        assert_goes_from_0_to_1("protected", &values);
        let size = std::fs::metadata(&path).unwrap().len();
        assert_eq!(s.with(|e, _| e.progress.bytes_total()), size, "protected: the bytes are the encrypted file's");
        assert!(ibis_formats::ibis_ooxml::package::Package::open(std::fs::read(&path).unwrap()).is_err(), "protected: not a plain package");
    }
    {
        let file = "test/signature/signed-docx-paste-source.docx";
        let mut s = Scenario::open(file);
        assert!(s.with(|e, _| e.signature.present), "signed");
        change(&mut s, file);
        let path = s.dir().join("signed.docx");
        let values = recorded_save(&mut s, &path);
        // The package made holds its signatures' parts, which are taken out of the file written: the first half is the parts made, more than the file's.
        assert_goes_from_0_to_1("signed", &values);
        let names: Vec<String> = ibis_formats::ibis_ooxml::package::Package::open(std::fs::read(&path).unwrap()).unwrap().names().map(str::to_string).collect();
        assert!(!names.iter().any(|n| n.contains("_xmlsignatures/sig")), "signed: the signatures went: {names:?}");
    }
    {
        // (The backup copy is the document screen's: ファイル > 常にバックアップ コピーを作成する.)
        let mut s = Scenario::open(FILES[0]);
        let path = s.dir().join("backed-up.docx");
        recorded_save(&mut s, &path);
        change(&mut s, FILES[0]);
        s.update(|e, _, cx| e.toggle_doc_backup(cx));
        let values = recorded_save(&mut s, &path);
        s.update(|e, _, cx| e.toggle_doc_backup(cx));
        assert_parts_then_bytes("backup", &values, &path);
        let copies: Vec<String> = std::fs::read_dir(s.dir()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.contains("backed-up") && n != "backed-up.docx").collect();
        assert!(!copies.is_empty(), "backup: the copy was made");
    }
}

/// T5 (R7, D3): the exports that make their file in the program's `--export` (PDF, PNG, GIF) and those made here (ODP, PPSX, POTX, THMX): the window's bar goes from 0 to 1 and never
/// back, and the box goes when the file is written; the first half of the drawn ones moves once a slide at least (the pages the program reports).
fn exports() {
    // A deck of four slides, not FILES[2]'s 78: the GIF and PNG exports draw every slide (at the program's own size), so the run's time follows the slides (K0200-time: 9 minutes on a Mac).
    let file = "test/editing/pptx-plan.pptx";
    let slides = {
        let mut s = Scenario::open(file);
        s.with(|e, _| e.presentation().slides.len())
    };
    assert!(slides >= 3, "a presentation of some slides");
    let entries: [(&str, &str, bool); 7] = [
        ("pdf", "file.export.pdf", true),
        ("png", "file.export.png", true),
        ("gif", "file.export.gif", true),
        ("odp", "file.export.odp", false),
        ("ppsx", "pptx.export-ppsx", false),
        ("potx", "pptx.export-potx", false),
        ("thmx", "pptx.export-thmx", false),
    ];
    for (extension, command, drawn) in entries {
        let mut s = Scenario::open(file);
        let path = s.dir().join(format!("exported.{extension}"));
        ibis_office_shell::scenario::button_probe::answer_paths_with(Some(path.clone()));
        let handler = s.with(|e, _| {
            let mut menus = e.menus();
            let item = menus.find_mut(command).unwrap_or_else(|| panic!("no menu item {command}"));
            item.handler.clone().expect("an enabled item has a handler")
        });
        s.update_without_settling(|e, window, cx| {
            e.progress.record();
            handler(e, window, cx)
        });
        // The dialog's answer comes on a later turn, and the scenario's clock runs the job to its end in the same settle: the box's words are those of `busy_label` (T4 sees
        // them in a frame of a save; T17 on the screen).
        s.settle();
        ibis_office_shell::scenario::button_probe::answer_paths_with(None);
        let (saving, values, alert) = s.update(|e, _, _| (e.saving.clone(), e.progress.recorded(), e.alert.clone()));
        assert!(alert.is_none(), "{extension}: {alert:?}");
        assert!(saving.is_none(), "{extension}: the box goes");
        let written = if extension == "png" { s.dir().join("exported-01.png") } else { path.clone() };
        assert!(written.exists(), "{extension}: written ({})", written.display());
        assert_goes_from_0_to_1(extension, &values);
        if drawn {
            let first = values.iter().filter(|v| **v < 0.5).count();
            assert!(first >= slides, "{extension}: the first half moves once a slide at least ({first} values for {slides} slides: {values:?})");
        }
    }
}

/// T7 (R12): two windows: A's save and B's save at once each go on their own bar (each as T1 for its own file); B's automatic recovery copy, written while A saves, moves neither.
fn two_windows() {
    let _separate = crate::shell::settings::MultipleFilesModeGuard::separate_windows();
    let mut s = Scenario::open(FILES[0]);
    change(&mut s, FILES[0]);
    let a = s.with(|e, _| e.progress.clone());
    let other = crate::shell::scenario::fixture(FILES[2]);
    s.with_app(|cx| crate::shell::app::open_path_in_app(other, cx));
    s.settle();
    assert!(s.use_window_showing(|e| e.file_name.as_deref().is_some_and(|n| n.ends_with(".pptx"))), "B is open");
    change(&mut s, FILES[2]);
    let b = s.with(|e, _| e.progress.clone());
    assert_eq!(b.current(), 1.0, "B's own opening went to its end");
    let (path_a, path_b) = (s.dir().join("a.docx"), s.dir().join("b.pptx"));
    // A's save begins; then B's (B's window), and B's recovery copy; then both are written.
    assert!(s.use_window_showing(|e| e.file_name.as_deref().is_some_and(|n| n.ends_with(".docx"))));
    let target = path_a.clone();
    s.update_without_settling(|e, window, cx| {
        e.progress.record();
        // save-entry-ok: the test writes a file of its own under a name it chose
        e.save_to_then(target, window, cx, |this, result, _, cx| this.report_save(result, cx));
    });
    assert!(s.use_window_showing(|e| e.file_name.as_deref().is_some_and(|n| n.ends_with(".pptx"))));
    assert_eq!(b.current(), 1.0, "A's save does not move B's bar");
    let target = path_b.clone();
    s.update_without_settling(|e, window, cx| {
        e.progress.record();
        // save-entry-ok: the test writes a file of its own under a name it chose
        e.save_to_then(target, window, cx, |this, result, _, cx| this.report_save(result, cx));
    });
    let a_before = a.current();
    let copy = s.update_without_settling(|e, _, _| e.write_autorecover_snapshot()).expect("B's recovery copy");
    assert_eq!(a.current(), a_before, "B's recovery copy does not move A's bar");
    s.settle();
    s.update(|e, _, _| e.cleanup_active_autorecover_file());
    let _ = std::fs::remove_file(copy);
    assert_parts_then_bytes("A", &a.recorded(), &path_a);
    assert_parts_then_bytes("B", &b.recorded(), &path_b);
}

/// T12 (R16, D9): a host's `saveFile` that takes its time: the box is there while the host has not answered, with the file made (1/2); when it answers the bar goes to the end and
/// the box goes. A conflict: the box goes, one message box, still unsaved (as T11).
fn host_upload() {
    use crate::shell::host::{self, HostCapabilities, HostOptions, HostReason, HostFailure, MemoryHost};
    let host = MemoryHost::new();
    let folder = host.add_folder(None, "Sales", true);
    let bytes = std::fs::read(crate::shell::scenario::fixture(FILES[1])).unwrap();
    let file = host.add_file(Some(&folder), "sales.xlsx", &bytes);
    host::install(std::rc::Rc::new(host.clone()), HostCapabilities::all(), HostOptions::default());
    host.set_current(Some(&file));
    let mut s = Scenario::start_view();
    let version = host.version_of(&file).expect("version");
    s.update(|e, w, cx| e.host_load("sales.xlsx".into(), bytes.clone(), version, Some(folder.clone()), false, None, true, w, cx).expect("the host's document opens"));
    s.quit_with_last_window();
    change(&mut s, FILES[1]);
    host.hold_saves(true);
    s.update(|e, w, cx| {
        e.progress.record();
        e.save(&crate::shell::actions::Save, w, cx)
    });
    let (label, at) = s.with(|e, _| (e.saving.clone(), e.progress.current()));
    assert_eq!(label.as_deref(), Some("sales.xlsx を保存しています…"), "the box while the host takes it");
    assert_eq!(at, 0.5, "the file is made: the first half");
    host.hold_saves(false);
    s.settle();
    let (label, values, dirty) = s.with(|e, _| (e.saving.clone(), e.progress.recorded(), e.document.is_dirty()));
    assert!(label.is_none() && !dirty, "saved, the box gone");
    assert_eq!(values.last().copied(), Some(1.0));
    assert!(values.windows(2).all(|w| w[0] < w[1]), "never back: {values:?}");
    // A conflict.
    change(&mut s, FILES[1]);
    host.fail_next("saveFile", HostFailure::new(HostReason::Conflict, "somebody saved it first"));
    s.update(|e, w, cx| e.save(&crate::shell::actions::Save, w, cx));
    s.settle();
    let (label, alert, dirty) = s.with(|e, _| (e.saving.clone(), e.alert.clone(), e.document.is_dirty()));
    assert!(label.is_none(), "the box goes");
    assert!(alert.is_some_and(|(_, m)| m.as_ref() == "somebody saved it first"), "one message box");
    assert!(dirty, "still unsaved");
    host::uninstall();
}

/// T14 (R17, D10): the link's `app_save_document` of a window's document (a copy under another name): the window shows the box of a save with its own bar while the copy is written
/// on another thread, takes no key meanwhile, and keeps its document (still unsaved); the bar goes as T1. The tools without a window (the service, the command line) save as before.
fn mcp_saves() {
    use ibis_doc_service::{Limits, LiveHost, LivePolicy};
    let mut s = Scenario::open(FILES[0]);
    change(&mut s, FILES[0]);
    let serial = s.with(|e, _| e.document.change_serial());
    let id = s.with_app(|cx| ibis_office_shell::live_access::list(cx).first().map(|w| w.id.clone())).expect("the window is listed");
    let path = s.dir().join("copy-by-link.docx");
    let args = serde_json::json!({ "document_id": id, "path": path.to_string_lossy(), "overwrite": true });
    let (window_id, target) = crate::live_windows::SavingWindow::of_call("app_save_document", &args).expect("a window's save");
    assert_eq!(target, "copy-by-link.docx");
    assert!(crate::live_windows::SavingWindow::of_call("docx_get_text", &args).is_none(), "only a save");
    let save = s.with_app(|cx| ibis_office_shell::live_access::begin_save(cx, &window_id, &target)).expect("the window's save begins");
    let progress = save.progress.clone();
    progress.record();
    let (label, locked) = s.with(|e, _| (e.saving.clone(), e.document.is_locked()));
    assert_eq!(label.as_deref(), Some("copy-by-link.docx を保存しています…"), "the box over the window");
    assert!(locked, "no edit while it is written");
    assert!(s.with_app(|cx| ibis_office_shell::live_access::begin_save(cx, &window_id, &target)).is_err(), "a second save of the window waits for the first");
    s.type_text_without_drawing("xyz");
    let mut docs = crate::live_windows::SavingWindow::new(&window_id, save);
    let dir = s.dir().to_path_buf();
    let result = std::thread::spawn(move || {
        let mut host = LiveHost::new("test", None);
        let policy = LivePolicy { allow_dirs: vec![dir], read_only: false, limits: Limits::default() };
        progress.run(|| host.call(&mut docs, policy, "app_save_document", &args))
    })
    .join()
    .unwrap();
    s.with_app(|cx| ibis_office_shell::live_access::end_save(cx, &window_id));
    result.expect("the copy is written");
    let (label, dirty, now, values) = s.with(|e, _| (e.saving.clone(), e.document.is_dirty(), e.document.change_serial(), e.progress.recorded()));
    assert!(label.is_none(), "the box goes");
    assert!(dirty, "the window's document is still unsaved (a copy was written)");
    assert_eq!(now, serial, "no key changed it meanwhile");
    assert_parts_then_bytes("link", &values, &path);
    // Without a window: the service saves (and nothing is shown).
    let opened = ibis_formats::save::open(std::fs::read(&path).unwrap()).unwrap();
    let bytes = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("the service's save");
    assert!(!bytes.is_empty());
}

/// T4 (R1, R6, R10): the other ways in: ファイル > 上書き保存 (the menu item, which the title bar's button runs: `quick_access_buttons` takes the item's handler), ⌘S (Ctrl+S), 名前を
/// 付けて保存 (⇧⌘S and the dialog), コピーを保存. Each shows the box, goes from 0 to 1 and the box goes.
fn menus_and_keys() {
    let file = FILES[1];
    let mut s = Scenario::open(file);
    let path = s.dir().join("entries.xlsx");
    let first = path.clone();
    s.update(|e, window, _| e.save_to(first, window)).unwrap();
    let ways: [&str; 2] = ["file.save", "cmd-s"];
    for way in ways {
        change(&mut s, file);
        if way.starts_with("file.") {
            let handler = s.with(|e, _| e.menus().find_mut(way).and_then(|i| i.handler.clone()).expect("the menu item"));
            s.update_without_settling(|e, window, cx| {
                e.progress.record();
                handler(e, window, cx)
            });
        } else {
            s.update_without_settling(|e, _, _| e.progress.record());
            s.key_without_drawing(way);
        }
        let label = s.update_without_settling(|e, _, _| e.saving.clone());
        assert_eq!(label.as_deref(), Some("entries.xlsx を保存しています…"), "{way}: the box");
        s.settle();
        let (label, dirty, values) = s.with(|e, _| (e.saving.clone(), e.document.is_dirty(), e.progress.recorded()));
        assert!(label.is_none() && !dirty, "{way}: saved, the box gone");
        assert_parts_then_bytes(way, &values, &path);
    }
    for (way, name) in [("cmd-shift-s", "entries-as.xlsx"), ("file.copy", "entries-copy.xlsx")] {
        change(&mut s, file);
        let target = s.dir().join(name);
        ibis_office_shell::scenario::button_probe::answer_paths_with(Some(target.clone()));
        s.update_without_settling(|e, _, _| e.progress.record());
        if way.starts_with("file.") {
            let handler = s.with(|e, _| e.menus().find_mut(way).and_then(|i| i.handler.clone()).expect("the menu item"));
            s.update(|e, window, cx| handler(e, window, cx));
        } else {
            s.key(way);
        }
        s.settle();
        ibis_office_shell::scenario::button_probe::answer_paths_with(None);
        let (label, values) = s.with(|e, _| (e.saving.clone(), e.progress.recorded()));
        assert!(label.is_none(), "{way}: the box goes");
        assert!(target.exists(), "{way}: written");
        assert_parts_then_bytes(way, &values, &target);
    }
}

/// T4 (R1): a drawing (a vsdx ibisOffice wrote) by ⌘S: the box says what is saved, goes from 0 to 1, and goes.
fn drawing() {
    // The vsdx a new drawing is written as (the drawing's `pdf_job` writes it for the program's `--export`), opened as a file.
    let bytes = {
        let mut s = Scenario::new_document(ibis_formats::Kind::Diagram);
        s.with(|e, _| crate::shell::format::with_format!(e, pdf_job(e, false))).expect("the drawing written").bytes
    };
    let made = crate::shell::scenario::repo_root().join("target").join("k0200-drawing.vsdx");
    std::fs::write(&made, bytes).unwrap();
    let mut s = Scenario::open(&made.to_string_lossy());
    let path = s.dir().join("drawing.vsdx");
    let first = path.clone();
    s.update(|e, window, _| e.save_to(first, window)).unwrap();
    let shown = s.update_without_settling(|e, window, cx| {
        e.progress.record();
        e.save(&crate::shell::actions::Save, window, cx);
        (e.saving.clone(), e.render_loading(cx).is_some())
    });
    assert_eq!(shown.0.as_deref(), Some("drawing.vsdx を保存しています…"), "drawing: the box says what is saved");
    assert!(shown.1, "drawing: the box is drawn");
    s.settle();
    let (label, values) = s.with(|e, _| (e.saving.clone(), e.progress.recorded()));
    assert!(label.is_none(), "drawing: the box goes");
    assert_goes_from_0_to_1("drawing", &values);
    drop(s);
    let _ = std::fs::remove_file(&made);
}

/// T19: each of a big document, workbook and presentation (`test/benchmark/`), changed, saved 5 times each way, alternately: as before K0200 (the file made from the model and written
/// whole, on this thread: `Source::save` and a write, or the stream of #323 (d) for a file read by position) and as now (`save_to_then`: the model copied, made and written on another
/// thread, reporting its parts and bytes). The medians in milliseconds, printed (`K0200SPEED` lines).
fn save_speed() {
    let files = ["test/benchmark/securities-registration-statement.docx", "test/benchmark/coffee-chain-sales-report.xlsx", "test/benchmark/earnings-presentation.pptx"];
    for file in files {
        let mut s = Scenario::open(file);
        let name = Path::new(file).file_name().unwrap().to_string_lossy().into_owned();
        let (mut before, mut after, mut copied, mut on_this_thread) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for round in 0..5 {
            change(&mut s, file);
            let old_path = s.dir().join(format!("before-{round}-{name}"));
            let started = crate::clock::Instant::now();
            s.with(|e, _| {
                let source = e.source.as_ref().expect("a source");
                let model = e.document.presentation();
                if source.is_file_backed() {
                    let out = std::fs::File::create(&old_path).unwrap();
                    source.save_streaming(model, ibis_formats::SaveOptions::default(), out).unwrap().expect("streamed");
                } else {
                    let bytes = source.save(model, ibis_formats::SaveOptions::default()).unwrap();
                    std::fs::write(&old_path, bytes).unwrap();
                }
            });
            before.push(started.elapsed().as_secs_f64() * 1000.0);
            let new_path = s.dir().join(format!("after-{round}-{name}"));
            let started = crate::clock::Instant::now();
            // The time to the save's end (its `then`), not the frames drawn after it.
            let ended = std::rc::Rc::new(std::cell::Cell::new(None));
            let end = ended.clone();
            // save-entry-ok: the test writes a file of its own under a name it chose
            s.update(|e, window, cx| {
                e.save_to_then(new_path.clone(), window, cx, move |this, result, _, cx| {
                    end.set(Some(started.elapsed()));
                    this.report_save(result, cx)
                })
            });
            after.push(ended.get().expect("the save ended").as_secs_f64() * 1000.0);
            // Its steps: the copy of the model, and the same save on this thread (`save_to`).
            let started = crate::clock::Instant::now();
            let copy = s.with(|e, _| e.presentation().clone());
            copied.push(started.elapsed().as_secs_f64() * 1000.0);
            drop(copy);
            change(&mut s, file);
            let sync_path = s.dir().join(format!("sync-{round}-{name}"));
            let target = sync_path.clone();
            let took = s.update(|e, window, _| {
                let started = crate::clock::Instant::now();
                // save-entry-ok: the test writes a file of its own under a name it chose
                e.save_to(target, window).unwrap();
                started.elapsed()
            });
            on_this_thread.push(took.as_secs_f64() * 1000.0);
            let _ = std::fs::remove_file(&sync_path);
            assert!(new_path.exists());
            let _ = std::fs::remove_file(&old_path);
            let _ = std::fs::remove_file(&new_path);
        }
        let median = |v: &mut Vec<f64>| {
            v.sort_by(|a, b| a.total_cmp(b));
            v[v.len() / 2]
        };
        let (b, a) = (median(&mut before), median(&mut after));
        let (c, t) = (median(&mut copied), median(&mut on_this_thread));
        println!("K0200SPEED\t{name}\tbefore_ms={b:.0}\tafter_ms={a:.0}\tratio={:.3}\tcopy_ms={c:.0}\tsave_to_ms={t:.0}", a / b);
    }
}
