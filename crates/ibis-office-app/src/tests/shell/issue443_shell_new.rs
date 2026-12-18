// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #443: 設定 > 拡張子の関連付け has "エクスプローラー連携" at its end: a check for each of docx, xlsx, pptx and md that puts the kind in Explorer's "New" menu
//! (tasks/doc/test-design/issue-443.md). Everything is written to a branch of the registry of the scenario's own, never to the user's keys.
use crate::shell::scenario::{Scenario, button_probe as buttons};
use crate::shell::settings_associations as assoc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::issue443_t01_a_start_writes_nothing_for_the_new_menu", start_writes_nothing as fn())]
}

/// Until #443 is done.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue443_t02_the_section_is_the_last_and_all_off", section as fn()),
        ("shell::issue443_t03_on_writes_and_off_takes_all_of_it_away", on_and_off),
        ("shell::issue443_t04_other_programs_entries_stay", others_stay),
        ("shell::issue443_t05_the_other_columns_do_not_touch_it", columns_apart),
        ("shell::issue443_t06_the_new_file_opens", new_file_opens),
    ]
}

const EXTS: [&str; 4] = ["docx", "xlsx", "pptx", "md"];

struct Branch(String);

impl Branch {
    fn new(tag: &str) -> Self {
        let name = format!("scenario-443-{tag}-{}", std::process::id());
        assoc::use_test_branch(Some(&name));
        Self(name)
    }
    fn classes(&self) -> String {
        format!(r"HKCU\Software\ibisOffice\ShellExtTest\{}\Classes", self.0)
    }
    /// Every key and value under the branch's `Classes\.<ext>` (read only).
    fn dump(&self, ext: &str) -> String {
        let out = std::process::Command::new("reg").args(["query", &format!(r"{}\.{ext}", self.classes()), "/s"]).output().expect("reg query");
        if out.status.success() { String::from_utf8_lossy(&out.stdout).into_owned() } else { String::new() }
    }
    fn add(&self, key: &str, name: &str, value: &str) {
        let key = format!(r"{}\{key}", self.classes());
        assert!(key.contains(r"\ShellExtTest\"), "only in the branch");
        let mut args = vec!["add", key.as_str()];
        args.extend(if name.is_empty() { vec!["/ve"] } else { vec!["/v", name] });
        args.extend(["/d", value, "/f"]);
        assert!(std::process::Command::new("reg").args(args).output().expect("reg add").status.success());
    }
}

impl Drop for Branch {
    fn drop(&mut self) {
        assoc::finish_test_branch(&self.0);
    }
}

fn shell_new_keys(dump: &str) -> Vec<String> {
    dump.lines().filter(|l| l.starts_with("HKEY") && l.to_ascii_lowercase().contains("shellnew")).map(str::to_string).collect()
}

fn page() -> Scenario {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_settings(crate::shell::settings_dialog::CATEGORY_ASSOCIATIONS, w, cx));
    s.settle();
    s
}

fn cell(ext: &str) -> String {
    format!("settings-explorer-new-{ext}")
}

/// Whether the check of `ext` is drawn as on.
fn is_on(ext: &str) -> Option<bool> {
    buttons::toggle_of(&cell(ext)).map(|(on, _, _)| on)
}

/// A real click on the check of `ext`, the page scrolled until it is in view.
fn press(s: &mut Scenario, id: &str) {
    let dialog = s.with(|e, _| e.dialog.bounds).expect("the dialog");
    let centre = (f32::from(dialog.center().x), f32::from(dialog.center().y));
    for _ in 0..40 {
        let b = buttons::bounds(id).unwrap_or_else(|| panic!("{id} is drawn"));
        if b.bottom() < dialog.bottom() - gpui_kit::px(70.) && b.top() > dialog.top() + gpui_kit::px(80.) {
            break;
        }
        s.wheel(centre, if b.center().y > dialog.center().y { -120. } else { 120. });
        s.settle();
    }
    let b = buttons::bounds(id).unwrap();
    s.click((f32::from(b.center().x), f32::from(b.center().y)));
    s.settle();
}

/// T01: what a start writes ("Open with", the settings' own sync) has nothing for the "New" menu, and opening the page writes nothing.
fn start_writes_nothing() {
    let branch = Branch::new("start");
    assoc::add_open_with_all(std::path::Path::new(r"C:\Apps\ibisOffice\ibisOffice.exe"));
    let after_start: Vec<String> = EXTS.iter().map(|e| branch.dump(e)).collect();
    assert!(after_start.iter().all(|d| !d.is_empty()), "the start's Open with is there: the branch is the one written to");
    for d in &after_start {
        assert_eq!(shell_new_keys(d), Vec::<String>::new());
    }
    let _s = page();
    assert_eq!(EXTS.iter().map(|e| branch.dump(e)).collect::<Vec<_>>(), after_start, "opening the page writes nothing");
}

/// T02: the four checks are below the table of the associations, in this order, and off.
fn section() {
    let _branch = Branch::new("section");
    let _probe = buttons::Probe::new();
    let s = page();
    let table = buttons::all().into_iter().filter(|k| k.starts_with("settings-assoc-") && !k.starts_with("settings-explorer")).filter_map(|k| buttons::bounds(&k)).map(|b| f32::from(b.top())).fold(0., f32::max);
    let tops: Vec<f32> = EXTS.iter().map(|e| f32::from(buttons::bounds(&cell(e)).unwrap_or_else(|| panic!("the check of {e}")).top())).collect();
    assert!(tops[0] > table && tops.windows(2).all(|w| w[1] > w[0]), "below the table ({table}), one under the other: {tops:?}");
    for ext in EXTS {
        assert_eq!(is_on(ext), Some(false), "{ext}: off until the user checks it");
    }
    drop(s);
}

/// T03: each kind alone: on writes a `ShellNew` for it alone, the page opened again shows it, off leaves the registry as it was before.
fn on_and_off() {
    let branch = Branch::new("onoff");
    let _probe = buttons::Probe::new();
    for ext in EXTS {
        let before: Vec<String> = EXTS.iter().map(|e| branch.dump(e)).collect();
        let mut s = page();
        press(&mut s, &cell(ext));
        for (other, was) in EXTS.iter().zip(&before) {
            let now = branch.dump(other);
            if *other == ext {
                assert_eq!(shell_new_keys(&now).len(), 1, "{ext}: one ShellNew: {now}");
            } else {
                assert_eq!(&now, was, "{ext} on: {other} is not touched");
            }
        }
        drop(s);
        let mut s = page();
        assert_eq!(is_on(ext), Some(true), "{ext}: on when the page is opened again");
        press(&mut s, &cell(ext));
        let after: Vec<String> = EXTS.iter().map(|e| branch.dump(e)).collect();
        assert_eq!(after, before, "{ext}: off leaves what was there before");
    }
}

/// T04: the entries of other programs for "New" (beside ours and in the same place) are as they were while ours is on, and after it is off.
fn others_stay() {
    let branch = Branch::new("others");
    let _probe = buttons::Probe::new();
    for (ext, progid) in [("docx", "Word.Document.12"), ("xlsx", "Excel.Sheet.12"), ("pptx", "PowerPoint.Show.12"), ("md", "Other.Editor")] {
        branch.add(&format!(".{ext}"), "", progid);
        branch.add(&format!(r".{ext}\ShellNew"), "FileName", r"C:\Other\blank.bin");
        branch.add(&format!(r".{ext}\{progid}\ShellNew"), "FileName", r"C:\Other\template.bin");
    }
    let before: Vec<String> = EXTS.iter().map(|e| branch.dump(e)).collect();
    for ext in EXTS {
        let mut s = page();
        press(&mut s, &cell(ext));
        drop(s);
    }
    for (ext, was) in EXTS.iter().zip(&before) {
        let now = branch.dump(ext);
        assert!(shell_new_keys(&now).len() > shell_new_keys(was).len(), "{ext}: ours is there too: {now}");
        for line in was.lines().filter(|l| !l.trim().is_empty()) {
            assert!(now.lines().any(|l| l == line), "{ext}: while ours is on, this is gone: {line}\n{now}");
        }
    }
    for ext in EXTS {
        let mut s = page();
        press(&mut s, &cell(ext));
        drop(s);
    }
    assert_eq!(EXTS.iter().map(|e| branch.dump(e)).collect::<Vec<_>>(), before, "off: as before");
}

/// T05: "Open with", the thumbnail and the preview of the same kind switched on and off leave the "New" entry, and the other way round.
fn columns_apart() {
    let branch = Branch::new("columns");
    let _probe = buttons::Probe::new();
    let mut s = page();
    press(&mut s, &cell("docx"));
    let ours = shell_new_keys(&branch.dump("docx"));
    assert_eq!(ours.len(), 1);
    for column in ["open", "thumbnail", "preview"] {
        let id = format!("settings-assoc-docx-{column}");
        press(&mut s, &id);
        assert_eq!(shell_new_keys(&branch.dump("docx")), ours, "after {id}");
        press(&mut s, &id);
        assert_eq!(shell_new_keys(&branch.dump("docx")), ours, "after {id} twice");
    }
    let open_with = assoc::opens_with("docx");
    press(&mut s, &cell("docx"));
    assert_eq!(assoc::opens_with("docx"), open_with, "the list of Open with is not touched");
}

/// T06: what Explorer would make of the entry is a file ibisOffice opens, with a page, a sheet, a slide.
fn new_file_opens() {
    let branch = Branch::new("file");
    let _probe = buttons::Probe::new();
    for ext in EXTS {
        let mut s = page();
        press(&mut s, &cell(ext));
        drop(s);
        let dump = branch.dump(ext);
        let shell_new = dump.split("HKEY").find(|k| k.lines().next().is_some_and(|l| l.to_ascii_lowercase().ends_with("shellnew"))).expect("the entry");
        let value = |name: &str| shell_new.lines().find_map(|l| l.trim().strip_prefix(name)?.trim().split_once(' ').map(|(_, v)| v.trim().to_string()));
        let bytes = if let Some(file) = value("FileName") {
            std::fs::read(&file).unwrap_or_else(|e| panic!("{ext}: the template {file}: {e}"))
        } else if let Some(hex) = value("Data") {
            (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).expect("hexadecimal")).collect()
        } else {
            assert!(shell_new.contains("NullFile"), "{ext}: {shell_new}");
            Vec::new()
        };
        let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("issue443-new.{ext}"));
        crate::shell::scenario::write_input(&path, bytes).unwrap();
        let mut s = Scenario::open(path.to_str().unwrap());
        assert!(s.with(|e, _| e.file_path().is_some()), "{ext}: the new file is opened");
    }
}
