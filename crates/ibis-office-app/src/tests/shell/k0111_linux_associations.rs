// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0111 (design `tasks/doc/design/K0111-linux-associations.md`): the files the Linux page of 設定 > 拡張子の関連付け writes (`linux_associations`), run on every OS with a folder of the
//! scenario's own and a stand-in for `xdg-mime`. The page itself and the real `xdg-mime` are checked on a Linux machine (`tasks/doc/requests/K0111-linux-check.md`).

use crate::shell::linux_associations as la;
use crate::shell::settings_associations::FORMATS;
use std::path::{Path, PathBuf};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0111_every_extension_of_the_page_has_a_mime_type", every_extension_has_a_type),
        ("shell::k0111_the_launcher_runs_the_running_program_and_lists_the_checked_types", launcher_text),
        ("shell::k0111_the_thumbnailer_passes_arguments_not_text_to_the_shell", thumbnailer_text),
        ("shell::k0111_mimeapps_loses_only_our_default", mimeapps_edit),
        ("shell::k0111_checking_writes_the_files_and_unchecking_takes_them_away", write_and_remove),
    ]
}

const BASE: &str = include_str!("../../../linux/ibisoffice.desktop");

fn work(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario/k0111").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// A stand-in for the system: `xdg-mime default` is written to a mimeapps.list as the real one does, the others are noted.
#[derive(Default)]
struct Fake {
    defaults: Vec<(String, String)>,
    databases: usize,
    mimeapps: Option<PathBuf>,
}

impl la::Runner for Fake {
    fn xdg_mime_default(&mut self, desktop: &str, mime: &str) -> Result<(), String> {
        self.defaults.push((desktop.to_string(), mime.to_string()));
        if let Some(path) = &self.mimeapps {
            let mut text = std::fs::read_to_string(path).unwrap_or_default();
            if !text.contains("[Default Applications]") {
                text.push_str("[Default Applications]\n");
            }
            text = text.replacen("[Default Applications]\n", &format!("[Default Applications]\n{mime}={desktop};\n"), 1);
            std::fs::write(path, text).unwrap();
        }
        Ok(())
    }
    fn update_desktop_database(&mut self, _: &Path) {
        self.databases += 1;
    }
}

fn every_extension_has_a_type() {
    for (name, exts) in FORMATS {
        for ext in *exts {
            let types = la::mime_types(ext);
            assert!(!types.is_empty() && types.iter().all(|t| t.contains('/') && !t.contains(' ')), "{name} .{ext}: {types:?}");
        }
    }
    // The launcher the application ships lists the Office types: the page's types for those formats are the ones it lists (a type listed there and a type the page writes are the same word).
    let shipped = BASE.lines().find_map(|l| l.strip_prefix("MimeType=")).unwrap();
    for ext in ["docx", "xlsx", "pptx", "ods", "odp", "csv"] {
        for t in la::mime_types(ext) {
            assert!(shipped.split(';').any(|s| s == *t), ".{ext}: {t} is not in the shipped launcher");
        }
    }
    // Each type once, in the order of the page.
    let mimes = la::mimes_of(&strings(&["pptx", "docx", "md", "markdown"]));
    assert_eq!(mimes, vec!["application/vnd.openxmlformats-officedocument.wordprocessingml.document", "text/markdown", "application/vnd.openxmlformats-officedocument.presentationml.presentation"]);
}

fn launcher_text() {
    let mimes = strings(&["application/pdf", "text/csv"]);
    let text = la::desktop_file(BASE, "/opt/ibis office/ibisOffice.AppImage", &mimes);
    assert!(text.contains("Exec=\"/opt/ibis office/ibisOffice.AppImage\" %F\n"), "a path with a space is quoted: {text}");
    assert!(text.contains("MimeType=application/pdf;text/csv;\n") && text.matches("MimeType=").count() == 1);
    assert!(text.contains("Name=ibisOffice") && text.contains("Icon=ibisoffice") && text.contains("Categories=Office;"), "the rest of the launcher is the application's own");
    assert!(!text.contains("Exec=ibisOffice"), "the system launcher's Exec is gone");
    let plain = la::desktop_file(BASE, "/home/u/bin/ibisOffice", &mimes);
    assert!(plain.contains("Exec=/home/u/bin/ibisOffice %F\n"), "{plain}");
    // A launcher with no MimeType line gets one.
    let bare = la::desktop_file("[Desktop Entry]\nName=x\nExec=x\n", "/x", &mimes);
    assert!(bare.ends_with("MimeType=application/pdf;text/csv;\n"), "{bare}");
}

fn thumbnailer_text() {
    let text = la::thumbnailer_file("/opt/ibisOffice", &strings(&["application/pdf"]));
    assert!(text.starts_with("[Thumbnailer Entry]\nTryExec=/opt/ibisOffice\nExec=sh -c \""), "{text}");
    assert!(text.contains(" \"/opt/ibisOffice\" %i %o %s\n"), "the program, the input, the output and the size are the arguments of sh: {text}");
    assert!(text.ends_with("MimeType=application/pdf;\n"));
    let exec = text.lines().find(|l| l.starts_with("Exec=")).unwrap();
    // The input and output names are never inside the script's own text (a file name with quotes or spaces cannot change what the shell runs).
    let script = &exec[exec.find("-c ").unwrap()..exec.rfind("\"/opt/ibisOffice\"").unwrap()];
    assert!(!script.contains("%i") && !script.contains("%o") && !script.contains("%s"), "{script}");
    assert!(script.contains("--export png --range 1 --width"), "{script}");
    // A program path with a quote is escaped as the Desktop Entry specification asks.
    let odd = la::thumbnailer_file("/opt/a\"b", &strings(&["application/pdf"]));
    assert!(odd.contains("\"/opt/a\\\\\"b\" %i %o %s"), "{odd}");
}

fn mimeapps_edit() {
    let text = "# comment\n[Default Applications]\napplication/pdf=ibisoffice.desktop;\ntext/csv=other.desktop;ibisoffice.desktop;\ntext/plain=ibisoffice.desktop;gedit.desktop;\nx/keep=a.desktop;\n\n[Added Associations]\napplication/pdf=ibisoffice.desktop;\n";
    let a = la::mimeapps_without_default(text, "application/pdf", la::DESKTOP_NAME);
    assert!(!a.contains("[Default Applications]\napplication/pdf="), "ours was the only default: the line goes: {a}");
    assert!(a.contains("[Added Associations]\napplication/pdf=ibisoffice.desktop;"), "another section is not touched: {a}");
    let b = la::mimeapps_without_default(&a, "text/csv", la::DESKTOP_NAME);
    assert!(b.contains("text/csv=other.desktop;\n"), "the other program stays: {b}");
    let c = la::mimeapps_without_default(&b, "text/plain", la::DESKTOP_NAME);
    assert!(c.contains("text/plain=gedit.desktop;\n"), "{c}");
    assert!(c.starts_with("# comment\n") && c.contains("x/keep=a.desktop;\n"), "comments and the other types stay: {c}");
    assert_eq!(la::mimeapps_without_default(&c, "x/keep", la::DESKTOP_NAME), c, "a type we were not the default of is unchanged");
}

fn write_and_remove() {
    let root = work("write");
    let dirs = la::Dirs { data: root.join("data"), config: root.join("config") };
    std::fs::create_dir_all(&dirs.config).unwrap();
    // Another program is the default of csv and pdf was ours before.
    std::fs::write(dirs.mimeapps(), "[Default Applications]\ntext/csv=other.desktop;\napplication/pdf=ibisoffice.desktop;\n").unwrap();
    let mut fake = Fake { mimeapps: Some(dirs.mimeapps()), ..Default::default() };
    let exe = "/home/u/ibisOffice";
    // Check docx and xlsx, thumbnails on.
    la::apply(&dirs, &mut fake, BASE, exe, &strings(&["docx", "xlsx"]), true).unwrap();
    let launcher = std::fs::read_to_string(dirs.desktop()).unwrap();
    assert!(launcher.contains("MimeType=application/vnd.openxmlformats-officedocument.wordprocessingml.document;application/vnd.openxmlformats-officedocument.spreadsheetml.sheet;\n"), "{launcher}");
    assert!(launcher.contains("Exec=/home/u/ibisOffice %F\n"));
    let thumbnailer = std::fs::read_to_string(dirs.thumbnailer()).unwrap();
    assert!(thumbnailer.contains("MimeType=application/vnd.openxmlformats-officedocument.wordprocessingml.document;application/vnd.openxmlformats-officedocument.spreadsheetml.sheet;\n"));
    assert_eq!(fake.defaults.len(), 2, "xdg-mime default for each checked type: {:?}", fake.defaults);
    assert!(fake.defaults.iter().all(|(d, _)| d == "ibisoffice.desktop"));
    assert!(fake.databases >= 1, "the launchers' cache is updated");
    let mimeapps = std::fs::read_to_string(dirs.mimeapps()).unwrap();
    assert!(!mimeapps.contains("application/pdf=ibisoffice.desktop"), "pdf is not checked: ibisOffice is taken out of its defaults: {mimeapps}");
    assert!(mimeapps.contains("text/csv=other.desktop;"), "another program's default stays: {mimeapps}");
    assert_eq!(la::extensions_in_launcher(&dirs), strings(&["docx", "xlsx"]));
    // Thumbnails off: the thumbnailer goes, the launcher stays.
    la::apply(&dirs, &mut fake, BASE, exe, &strings(&["docx", "xlsx"]), false).unwrap();
    assert!(!dirs.thumbnailer().exists() && dirs.desktop().exists());
    // Toggling xlsx off through `toggle_in`: the list shrinks, the launcher lists docx only.
    let list = la::toggle_in(&dirs, &mut fake, BASE, exe, &strings(&["docx", "xlsx"]), "xlsx", true).unwrap();
    assert_eq!(list, strings(&["docx"]));
    let launcher = std::fs::read_to_string(dirs.desktop()).unwrap();
    assert!(launcher.contains("MimeType=application/vnd.openxmlformats-officedocument.wordprocessingml.document;\n") && !launcher.contains("spreadsheetml.sheet;"), "{launcher}");
    assert!(!std::fs::read_to_string(dirs.mimeapps()).unwrap().contains("spreadsheetml.sheet=ibisoffice.desktop"), "xlsx is no longer ours by default");
    // Nothing checked: both files are gone.
    la::apply(&dirs, &mut fake, BASE, exe, &[], true).unwrap();
    assert!(!dirs.desktop().exists() && !dirs.thumbnailer().exists());
    assert!(std::fs::read_to_string(dirs.mimeapps()).unwrap().contains("text/csv=other.desktop;"));
    let _ = std::fs::remove_dir_all(&root);
}
