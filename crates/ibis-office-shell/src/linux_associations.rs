// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! 設定 > 拡張子の関連付け on Linux (K0111; the Windows page is K0106): the files each extension's check box writes, in the user's own folders and nothing else:
//!
//! * `~/.local/share/applications/ibisoffice.desktop`: a copy of the application's launcher whose `Exec` is the program that is running (the AppImage itself when there
//!   is one) and whose `MimeType` lists the types of the checked extensions;
//! * the default application of each checked type: `xdg-mime default ibisoffice.desktop <type>` (written to `~/.config/mimeapps.list`); an unchecked type that ibisOffice
//!   was the default of is taken out of that file again (`xdg-mime` has no command for that);
//! * `~/.local/share/thumbnailers/ibisoffice.thumbnailer` (the freedesktop thumbnailer entry file managers read) for the checked types, when the thumbnail switch is on:
//!   it runs `ibisOffice --export png --range 1 --width <size>` and moves the picture to the file the manager names.
//!
//! The text of the files and the edits of `mimeapps.list` are plain functions (the tests run them on every OS); [`apply`] does the writing and `xdg-mime` through
//! [`Runner`], which the tests replace. Design: `tasks/doc/design/K0111-linux-associations.md`.

use std::path::{Path, PathBuf};

use crate::settings_associations::FORMATS;

/// The launcher's name in the user's folder: the application's own name, so that it takes the place of one a package installed in the system's folders.
pub const DESKTOP_NAME: &str = "ibisoffice.desktop";
/// The thumbnailer's file name.
pub const THUMBNAILER_NAME: &str = "ibisoffice.thumbnailer";

/// The types of an extension (the first is the one the shared MIME database gives; the others are what other tools and Office call it), for the extensions the page lists.
pub fn mime_types(ext: &str) -> &'static [&'static str] {
    // K0185: the openable extensions' types come from the one list (`ibis_formats::document_types`); the rest (rtf, txt) are below.
    let listed = ibis_formats::document_types::linux_mimes(ext);
    if !listed.is_empty() {
        return listed;
    }
    match ext {
        "docx" => &["application/vnd.openxmlformats-officedocument.wordprocessingml.document"],
        "docm" => &["application/vnd.ms-word.document.macroEnabled.12"],
        "dotx" => &["application/vnd.openxmlformats-officedocument.wordprocessingml.template"],
        "odt" => &["application/vnd.oasis.opendocument.text"],
        "rtf" => &["application/rtf", "text/rtf"],
        "md" | "markdown" => &["text/markdown"],
        "txt" => &["text/plain"],
        "xlsx" => &["application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"],
        "xlsm" => &["application/vnd.ms-excel.sheet.macroEnabled.12"],
        "xltx" => &["application/vnd.openxmlformats-officedocument.spreadsheetml.template"],
        "ods" => &["application/vnd.oasis.opendocument.spreadsheet"],
        "csv" => &["text/csv"],
        "tsv" => &["text/tab-separated-values"],
        "pptx" => &["application/vnd.openxmlformats-officedocument.presentationml.presentation"],
        "pptm" => &["application/vnd.ms-powerpoint.presentation.macroEnabled.12"],
        "potx" => &["application/vnd.openxmlformats-officedocument.presentationml.template"],
        "ppsx" => &["application/vnd.openxmlformats-officedocument.presentationml.slideshow"],
        "odp" => &["application/vnd.oasis.opendocument.presentation"],
        "pdf" => &["application/pdf"],
        "xps" => &["application/vnd.ms-xpsdocument"],
        "oxps" => &["application/oxps"],
        "ofd" => &["application/ofd"],
        // IANA's type of DocuWorks documents.
        "xdw" => &["application/vnd.fujixerox.docuworks"],
        _ => &[],
    }
}

/// The types of the extensions, each once, in the order of the page.
pub fn mimes_of(extensions: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, exts) in FORMATS {
        for ext in *exts {
            if extensions.iter().any(|e| e == ext) {
                for mime in mime_types(ext) {
                    if !out.iter().any(|m| m == mime) {
                        out.push((*mime).to_string());
                    }
                }
            }
        }
    }
    out
}

/// A word of an `Exec` line, in double quotes when `always` or when it holds a space or a character the Desktop Entry specification reserves: inside the quotes `"`, `` ` ``, `$` and
/// the backslash get a backslash (the specification), and every backslash of the result is doubled (the escape of the file's string values).
fn exec_word(text: &str, always: bool) -> String {
    const RESERVED: &str = " \t\n\"'\\><~|&;$*?#()`";
    if always || text.chars().any(|c| RESERVED.contains(c)) {
        let escaped: String = text.chars().flat_map(|c| if "\"`$\\".contains(c) { vec!['\\', c] } else { vec![c] }).collect();
        format!("\"{}\"", escaped.replace('\\', "\\\\"))
    } else {
        text.to_string()
    }
}

/// The launcher of the user's folder: the system launcher's text (`base`, the file the application ships) with `Exec` made the running program and `MimeType` the chosen types.
pub fn desktop_file(base: &str, exe: &str, mimes: &[String]) -> String {
    let mut out = String::new();
    let mut mime_written = false;
    for line in base.lines() {
        if line.starts_with("Exec=") {
            out.push_str(&format!("Exec={} %F\n", exec_word(exe, false)));
        } else if line.starts_with("TryExec=") {
            continue;
        } else if line.starts_with("MimeType=") {
            out.push_str(&format!("MimeType={}\n", mime_list(mimes)));
            mime_written = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !mime_written {
        out.push_str(&format!("MimeType={}\n", mime_list(mimes)));
    }
    out
}

fn mime_list(mimes: &[String]) -> String {
    if mimes.is_empty() { String::new() } else { format!("{};", mimes.join(";")) }
}

/// The thumbnailer entry: the picture of the first page at the size the manager asks for (`%s`), made by the program and moved to the file the manager names (`%o`; `%i` is the input).
pub fn thumbnailer_file(exe: &str, mimes: &[String]) -> String {
    // sh gets the program, the input, the output and the size as its arguments ($0, $1, $2, $3): none of them is put into the script's text (and the script has no `%`).
    let script = r#"d=$(mktemp -d) || exit 1; "$0" --export png --range 1 --width "$3" --out-dir "$d" "$1" && mv "$d"/*-01.png "$2"; r=$?; rm -rf "$d"; exit $r"#;
    format!("[Thumbnailer Entry]\nTryExec={}\nExec=sh -c {} {} %i %o %s\nMimeType={}\n", exe, exec_word(script, true), exec_word(exe, true), mime_list(mimes))
}

/// `mimeapps.list` with `mime` taken out of the default applications when ibisOffice is the (only) one listed for it. Other programs' lines, other sections and comments stay.
pub fn mimeapps_without_default(text: &str, mime: &str, desktop: &str) -> String {
    let mut out = String::new();
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_string();
        }
        if section == "[Default Applications]"
            && let Some((key, value)) = trimmed.split_once('=')
            && key.trim() == mime
        {
            let rest: Vec<&str> = value.split(';').filter(|v| !v.trim().is_empty() && v.trim() != desktop).collect();
            if rest.len() != value.split(';').filter(|v| !v.trim().is_empty()).count() {
                if !rest.is_empty() {
                    out.push_str(&format!("{key}={};\n", rest.join(";")));
                }
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

// ---- K0114: the table's cells (a format's "プログラムから開く" and サムネイル each write the files of their own) ----

/// The types of the formats (ids of the table's rows), each once, in the order of the page.
pub fn mimes_of_formats(ids: &[String]) -> Vec<String> {
    let extensions: Vec<String> = ids.iter().flat_map(|id| crate::assoc_model::extensions_of(id)).map(str::to_string).collect();
    mimes_of(&extensions)
}

/// The section `[Added Associations]` of `mimeapps.list` with `desktop` listed for `mime` (the other programs listed stay; a line is added where there is none, the section
/// where there is none). The default application is not touched: "プログラムから開く" puts ibisOffice among the programs a type opens with, and does not take the default.
pub fn mimeapps_with_added(text: &str, mime: &str, desktop: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let header = |l: &str| {
        let t = l.trim();
        t.starts_with('[') && t.ends_with(']')
    };
    let Some(start) = lines.iter().position(|l| l.trim() == "[Added Associations]") else {
        let mut out = text.to_string();
        if !out.is_empty() && !out.ends_with("\n\n") {
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out.push('\n');
        }
        out.push_str(&format!("[Added Associations]\n{mime}={desktop};\n"));
        return out;
    };
    let end = lines[start + 1..].iter().position(|l| header(l)).map_or(lines.len(), |i| start + 1 + i);
    // The line of the type, when there is one.
    if let Some(i) = (start + 1..end).find(|&i| lines[i].trim().split_once('=').is_some_and(|(k, _)| k.trim() == mime)) {
        let (key, value) = lines[i].trim().split_once('=').unwrap();
        if !value.split(';').any(|v| v.trim() == desktop) {
            let listed = value.trim().trim_end_matches(';');
            lines[i] = if listed.is_empty() { format!("{}={desktop};", key.trim()) } else { format!("{}={listed};{desktop};", key.trim()) };
        }
    } else {
        // At the end of the section's entries (before the blank lines that part it from the next).
        let mut at = end;
        while at > start + 1 && lines[at - 1].trim().is_empty() {
            at -= 1;
        }
        lines.insert(at, format!("{mime}={desktop};"));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// `mimeapps.list` with `desktop` taken out of `mime`'s entries in both sections (`[Added Associations]` and `[Default Applications]`): other programs' entries and the rest stay.
pub fn mimeapps_without(text: &str, mime: &str, desktop: &str) -> String {
    let mut out = String::new();
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_string();
        }
        if (section == "[Default Applications]" || section == "[Added Associations]")
            && let Some((key, value)) = trimmed.split_once('=')
            && key.trim() == mime
        {
            let rest: Vec<&str> = value.split(';').filter(|v| !v.trim().is_empty() && v.trim() != desktop).collect();
            if rest.len() != value.split(';').filter(|v| !v.trim().is_empty()).count() {
                if !rest.is_empty() {
                    out.push_str(&format!("{key}={};\n", rest.join(";")));
                }
                continue;
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// What [`apply_table`] needs to know of the table: the formats (their ids) whose "プログラムから開く" is on and those whose サムネイル is on.
pub struct Cells<'a> {
    pub open: &'a [String],
    pub thumbnail: &'a [String],
}

/// Make the user's files say what the table says, writing only the files that are not already so (a start with nothing to change writes nothing). Returns how many files it
/// wrote or removed.
///
/// * the launcher (`applications/ibisoffice.desktop`): `Exec` is `exe`, `MimeType` the types of the formats whose open cell is on; no format on: the file goes;
/// * `mimeapps.list`: ibisOffice is listed in `[Added Associations]` for those types, and taken out of both sections for the other types of the page (the default application is
///   never taken: another program's line stays);
/// * the thumbnailer (`thumbnailers/ibisoffice.thumbnailer`): the types of the formats whose thumbnail cell is on; none: the file goes.
pub fn apply_table(dirs: &Dirs, runner: &mut dyn Runner, base: &str, exe: &str, cells: &Cells) -> Result<usize, String> {
    let open = mimes_of_formats(cells.open);
    let thumbnail = mimes_of_formats(cells.thumbnail);
    let all_types = mimes_of(&FORMATS.iter().flat_map(|(_, exts)| exts.iter().map(|e| e.to_string())).collect::<Vec<_>>());
    let mut writes = 0;
    let write_or_remove = |path: &Path, want: Option<String>| -> Result<bool, String> {
        match want {
            Some(text) => {
                if std::fs::read_to_string(path).is_ok_and(|now| now == text) {
                    return Ok(false);
                }
                std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
                std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
                Ok(true)
            }
            None => {
                if path.exists() {
                    std::fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
        }
    };
    let desktop = dirs.desktop();
    if write_or_remove(&desktop, (!open.is_empty()).then(|| desktop_file(base, exe, &open)))? {
        writes += 1;
        runner.update_desktop_database(desktop.parent().unwrap());
    }
    if write_or_remove(&dirs.thumbnailer(), (!thumbnail.is_empty()).then(|| thumbnailer_file(exe, &thumbnail)))? {
        writes += 1;
    }
    let mimeapps = dirs.mimeapps();
    let text = std::fs::read_to_string(&mimeapps).unwrap_or_default();
    let mut edited = text.clone();
    for mime in &all_types {
        edited = if open.contains(mime) { mimeapps_with_added(&edited, mime, DESKTOP_NAME) } else { mimeapps_without(&edited, mime, DESKTOP_NAME) };
    }
    if edited != text && (std::path::Path::new(&mimeapps).exists() || !edited.trim().is_empty()) {
        std::fs::create_dir_all(mimeapps.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&mimeapps, edited).map_err(|e| format!("{}: {e}", mimeapps.display()))?;
        writes += 1;
    }
    Ok(writes)
}

/// The folders a file manager looks for thumbnailers in, in the order it reads them: the user's (`<data>/thumbnailers`), those of `$XDG_DATA_DIRS`, and the system's.
pub fn thumbnailer_dirs(user_data: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![user_data.join("thumbnailers")];
    #[cfg(feature = "scenarios")]
    if let Some(test) = TEST_SYSTEM_THUMBNAILERS.with(|d| d.borrow().clone()) {
        dirs.extend(test);
        return dirs;
    }
    let system = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    for d in system.split(':').filter(|d| !d.is_empty()) {
        let path = Path::new(d).join("thumbnailers");
        if !dirs.contains(&path) {
            dirs.push(path);
        }
    }
    dirs
}

/// The types other programs' thumbnailers (the `*.thumbnailer` files of `dirs` that are not ibisOffice's) have.
pub fn other_thumbnailer_mimes(dirs: &[PathBuf]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "thumbnailer") || path.file_name().is_some_and(|n| n == THUMBNAILER_NAME) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else { continue };
            for line in text.lines() {
                if let Some(list) = line.trim().strip_prefix("MimeType=") {
                    out.extend(list.split(';').map(str::trim).filter(|m| !m.is_empty()).map(str::to_string));
                }
            }
        }
    }
    out
}

/// Whether another program's thumbnailer (in `dirs`) draws a type of the format `id` (H03: the thumbnail cell of an Office format starts off then).
pub fn other_has_thumbnail(id: &str, dirs: &[PathBuf]) -> bool {
    let others = other_thumbnailer_mimes(dirs);
    mimes_of_formats(&[id.to_string()]).iter().any(|m| others.contains(m))
}

/// What the writing needs of the system: the user's folders and the commands. The tests give their own.
pub trait Runner {
    /// Run `xdg-mime default <desktop> <mime>`. An error says why it did not run (no `xdg-mime`, a failure).
    fn xdg_mime_default(&mut self, desktop: &str, mime: &str) -> Result<(), String>;
    /// `update-desktop-database <dir>` (the cache of the launchers), when it exists; ignored when it does not.
    fn update_desktop_database(&mut self, dir: &Path);
}

/// The user's folders (`$XDG_DATA_HOME`, else `~/.local/share`; `$XDG_CONFIG_HOME`, else `~/.config`).
#[derive(Clone, Debug)]
pub struct Dirs {
    pub data: PathBuf,
    pub config: PathBuf,
}

impl Dirs {
    pub fn of_user() -> Option<Self> {
        #[cfg(feature = "scenarios")]
        if let Some(test) = TEST_DIRS.with(|d| d.borrow().clone()) {
            return Some(test);
        }
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let home = var("HOME");
        Some(Self { data: var("XDG_DATA_HOME").or_else(|| home.clone().map(|h| h.join(".local/share")))?, config: var("XDG_CONFIG_HOME").or_else(|| home.map(|h| h.join(".config")))? })
    }
    pub fn desktop(&self) -> PathBuf {
        self.data.join("applications").join(DESKTOP_NAME)
    }
    pub fn thumbnailer(&self) -> PathBuf {
        self.data.join("thumbnailers").join(THUMBNAILER_NAME)
    }
    pub fn mimeapps(&self) -> PathBuf {
        self.config.join("mimeapps.list")
    }
}

#[cfg(feature = "scenarios")]
thread_local! {
    static TEST_DIRS: std::cell::RefCell<Option<Dirs>> = const { std::cell::RefCell::new(None) };
    static TEST_SYSTEM_THUMBNAILERS: std::cell::RefCell<Option<Vec<PathBuf>>> = const { std::cell::RefCell::new(None) };
}

/// For the scenarios (K0114): the user's folders are these (and the system's thumbnailer folders these, when given) until they are given as `None`: the page writes there, never
/// into the person's own `~/.config` and `~/.local/share` (`linux_guard` in the scenarios reads those before the first scenario and after the last).
#[cfg(feature = "scenarios")]
pub fn use_test_dirs(dirs: Option<Dirs>, system_thumbnailers: Option<Vec<PathBuf>>) {
    TEST_DIRS.with(|d| *d.borrow_mut() = dirs);
    TEST_SYSTEM_THUMBNAILERS.with(|d| *d.borrow_mut() = system_thumbnailers);
}

/// The program that is running, for `Exec`: the AppImage file when this is one (`$APPIMAGE`), else the executable.
pub fn running_program() -> Option<String> {
    std::env::var("APPIMAGE").ok().filter(|p| !p.is_empty()).or_else(|| std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned()))
}

/// Make the user's files say what the page says: `extensions` are checked (the other extensions of the page are not), `thumbnails` is the switch, `base` the text of the
/// application's own launcher, `exe` the program. Writes the launcher and the thumbnailer (removed when nothing is checked, or the switch is off), makes ibisOffice the default
/// application of the checked types and takes it out of the others'.
pub fn apply(dirs: &Dirs, runner: &mut dyn Runner, base: &str, exe: &str, extensions: &[String], thumbnails: bool) -> Result<(), String> {
    let checked = mimes_of(extensions);
    let all_types = mimes_of(&FORMATS.iter().flat_map(|(_, exts)| exts.iter().map(|e| e.to_string())).collect::<Vec<_>>());
    let desktop = dirs.desktop();
    if checked.is_empty() {
        let _ = std::fs::remove_file(&desktop);
    } else {
        std::fs::create_dir_all(desktop.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&desktop, desktop_file(base, exe, &checked)).map_err(|e| format!("{}: {e}", desktop.display()))?;
        runner.update_desktop_database(desktop.parent().unwrap());
    }
    let thumbnailer = dirs.thumbnailer();
    if checked.is_empty() || !thumbnails {
        let _ = std::fs::remove_file(&thumbnailer);
    } else {
        std::fs::create_dir_all(thumbnailer.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&thumbnailer, thumbnailer_file(exe, &checked)).map_err(|e| format!("{}: {e}", thumbnailer.display()))?;
    }
    // The types that are not checked: ibisOffice is taken out of the default applications. (Before the checked ones are set: a type is in one list or the other.)
    let mimeapps = dirs.mimeapps();
    if let Ok(text) = std::fs::read_to_string(&mimeapps) {
        let mut edited = text.clone();
        for mime in all_types.iter().filter(|m| !checked.contains(m)) {
            edited = mimeapps_without_default(&edited, mime, DESKTOP_NAME);
        }
        if edited != text {
            std::fs::write(&mimeapps, edited).map_err(|e| format!("{}: {e}", mimeapps.display()))?;
        }
    }
    let mut failed = Vec::new();
    for mime in &checked {
        if let Err(e) = runner.xdg_mime_default(DESKTOP_NAME, mime) {
            failed.push(format!("{mime}: {e}"));
        }
    }
    if failed.is_empty() { Ok(()) } else { Err(failed.join("; ")) }
}

/// The checked extensions the user's files show now: those whose types are all in the launcher's `MimeType` (for a page that was opened on its own, before the setting).
pub fn extensions_in_launcher(dirs: &Dirs) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(dirs.desktop()) else { return Vec::new() };
    let listed: Vec<&str> = text.lines().find_map(|l| l.strip_prefix("MimeType=")).map(|v| v.split(';').filter(|m| !m.is_empty()).collect()).unwrap_or_default();
    FORMATS.iter().flat_map(|(_, exts)| exts.iter()).filter(|e| !mime_types(e).is_empty() && mime_types(e).iter().all(|m| listed.contains(m))).map(|e| e.to_string()).collect()
}

/// The real system: `xdg-mime` and `update-desktop-database` as programs.
pub struct System;

impl Runner for System {
    fn xdg_mime_default(&mut self, desktop: &str, mime: &str) -> Result<(), String> {
        let output = std::process::Command::new("xdg-mime").args(["default", desktop, mime]).output().map_err(|e| format!("xdg-mime: {e}"))?;
        if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stderr).trim().to_string()) }
    }
    fn update_desktop_database(&mut self, dir: &Path) {
        let _ = std::process::Command::new("update-desktop-database").arg(dir).output();
    }
}

/// An extension's check box was pressed: `current` (the checked extensions) with `ext` turned the other way round, written to the user's files by [`apply`]. Returns the new list.
pub fn toggle_in(dirs: &Dirs, runner: &mut dyn Runner, base: &str, exe: &str, current: &[String], ext: &str, thumbnails: bool) -> Result<Vec<String>, String> {
    let mut list = current.to_vec();
    if let Some(i) = list.iter().position(|c| c == ext) {
        list.remove(i);
    } else {
        list.push(ext.to_string());
    }
    apply(dirs, runner, base, exe, &list, thumbnails)?;
    Ok(list)
}

/// K0111 on a real Linux (the real `xdg-mime`, the real `sh`): the user's folders are a folder of the test's own (`HOME`, `XDG_CONFIG_HOME` and `XDG_DATA_HOME` given to the
/// commands, the test process's own environment untouched), so nothing of the person who runs it is written. Skipped where `xdg-mime` is not installed.
#[cfg(all(test, target_os = "linux"))]
mod real_system_tests {
    use super::*;
    use std::process::Command;

    const BASE: &str = include_str!("../../ibis-office-app/linux/ibisoffice.desktop");
    const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
    const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

    /// `xdg-mime` as the real program, pointed at the test's own home.
    struct Homed(PathBuf, Dirs);
    impl Runner for Homed {
        fn xdg_mime_default(&mut self, desktop: &str, mime: &str) -> Result<(), String> {
            let out = self.command("xdg-mime").args(["default", desktop, mime]).output().map_err(|e| e.to_string())?;
            if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
        }
        fn update_desktop_database(&mut self, _dir: &Path) {}
    }
    impl Homed {
        fn command(&self, program: &str) -> Command {
            let mut c = Command::new(program);
            c.env("HOME", &self.0).env("XDG_CONFIG_HOME", &self.1.config).env("XDG_DATA_HOME", &self.1.data).env_remove("XDG_CONFIG_DIRS").env_remove("XDG_DATA_DIRS");
            c
        }
        fn default_of(&self, mime: &str) -> String {
            String::from_utf8_lossy(&self.command("xdg-mime").args(["query", "default", mime]).output().unwrap().stdout).trim().to_string()
        }
    }

    fn fresh(name: &str) -> Option<Homed> {
        Command::new("xdg-mime").arg("--version").output().ok()?;
        let home = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target").join(format!("k0111-real-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let dirs = Dirs { data: home.join("data"), config: home.join("config") };
        std::fs::create_dir_all(&dirs.config).unwrap();
        // Another program is the default of csv: a check box of ours must not touch that line.
        std::fs::write(dirs.mimeapps(), "[Default Applications]\ntext/csv=gedit.desktop\n").unwrap();
        Some(Homed(home, dirs))
    }

    fn exts(list: &[&str]) -> Vec<String> {
        list.iter().map(|e| e.to_string()).collect()
    }

    #[test]
    fn k0111_real_xdg_mime_checking_writes_the_launcher_the_default_and_the_thumbnailer() {
        let Some(mut sys) = fresh("check") else { return };
        let dirs = sys.1.clone();
        // A program that exists (`xdg-mime query default` looks the first word of `Exec` up with `which`, and does not read a quoted path with a space).
        let exe = "/bin/true";
        let dirs2 = dirs.clone();
        let step = |sys: &mut Homed, current: &[String], ext: &str, thumbs: bool| toggle_in(&dirs2, sys, BASE, exe, current, ext, thumbs).unwrap();
        let list = step(&mut sys, &[], "docx", true);
        let list = step(&mut sys, &list, "xlsx", true);
        let desktop = std::fs::read_to_string(dirs.desktop()).unwrap();
        assert!(desktop.contains("Exec=/bin/true %F"), "{desktop}");
        let mime_line = desktop.lines().find(|l| l.starts_with("MimeType=")).unwrap();
        assert!(mime_line.contains(DOCX) && mime_line.contains(XLSX) && !mime_line.contains("presentationml"), "{mime_line}");
        assert_eq!(sys.default_of(DOCX), DESKTOP_NAME);
        assert_eq!(sys.default_of(XLSX), DESKTOP_NAME);
        let thumbnailer = std::fs::read_to_string(dirs.thumbnailer()).unwrap();
        assert!(thumbnailer.starts_with("[Thumbnailer Entry]") && thumbnailer.contains("%i %o %s") && thumbnailer.contains(DOCX), "{thumbnailer}");
        // Unchecking xlsx: its type leaves the launcher and the default; docx stays; the other program's default (csv) is not touched.
        let list = step(&mut sys, &list, "xlsx", true);
        assert_eq!(list, exts(&["docx"]));
        assert_ne!(sys.default_of(XLSX), DESKTOP_NAME, "xlsx is no longer ours");
        assert_eq!(sys.default_of(DOCX), DESKTOP_NAME, "docx stays");
        assert!(std::fs::read_to_string(dirs.mimeapps()).unwrap().lines().any(|l| l == "text/csv=gedit.desktop"), "another program's default is left alone");
        assert!(!std::fs::read_to_string(dirs.desktop()).unwrap().contains(XLSX));
        // The thumbnail switch off: the thumbnailer goes, the launcher stays; on: it is back.
        let _ = step(&mut sys, &[], "docx", false);
        assert!(!dirs.thumbnailer().exists() && dirs.desktop().exists());
        let list = step(&mut sys, &exts(&["docx"]), "pptx", true);
        assert!(dirs.thumbnailer().exists());
        // Everything unchecked: both files go.
        let list = step(&mut sys, &list, "docx", true);
        let list = step(&mut sys, &list, "pptx", true);
        assert!(list.is_empty() && !dirs.desktop().exists() && !dirs.thumbnailer().exists());
        assert!(std::fs::read_to_string(dirs.mimeapps()).unwrap().lines().any(|l| l == "text/csv=gedit.desktop"), "the other program's default is still there");
        let _ = std::fs::remove_dir_all(&sys.0);
    }

    /// The thumbnailer's `Exec` run by the real `sh` with a program that is a script of the test's own: the arguments arrive as `$0 $1 $2 $3`, the picture is moved to the
    /// output the manager names, and a name with a space or a quote in it is no problem.
    #[test]
    fn k0111_real_sh_runs_the_thumbnailer_script_with_the_arguments_as_arguments() {
        let Some(sys) = fresh("thumb") else { return };
        let program = sys.0.join("fake program's name");
        std::fs::write(&program, "#!/bin/sh\n# the program as the thumbnailer calls it: --export png --range 1 --width W --out-dir D IN\nwhile [ $# -gt 1 ]; do case \"$1\" in --out-dir) d=\"$2\";; --width) w=\"$2\";; esac; shift; done\nprintf 'png-of-%s-at-%s' \"$1\" \"$w\" > \"$d/x-01.png\"\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let text = thumbnailer_file(&program.to_string_lossy(), &[DOCX.to_string()]);
        let exec = text.lines().find_map(|l| l.strip_prefix("Exec=")).unwrap();
        // A desktop-style Exec: sh -c "<script>" "<program>" %i %o %s; the reader of the entry file (the manager) splits it and fills in %i %o %s.
        let words = shell_words(exec);
        assert_eq!(words[..2], ["sh", "-c"]);
        let (input, output) = (sys.0.join("in put's.docx"), sys.0.join("out.png"));
        let mut cmd = Command::new(&words[0]);
        for w in &words[1..] {
            cmd.arg(match w.as_str() {
                "%i" => input.to_string_lossy().into_owned(),
                "%o" => output.to_string_lossy().into_owned(),
                "%s" => "256".into(),
                other => other.to_string(),
            });
        }
        let status = cmd.status().unwrap();
        assert!(status.success());
        assert_eq!(std::fs::read_to_string(&output).unwrap(), format!("png-of-{}-at-256", input.display()));
        let _ = std::fs::remove_dir_all(&sys.0);
    }

    /// A launcher that cannot be written (a folder without write permission) is an error, not a panic, and nothing else is written.
    #[test]
    fn k0111_real_unwritable_folder_is_an_error_not_a_stop() {
        let Some(mut sys) = fresh("ro") else { return };
        let dirs = sys.1.clone();
        let apps = dirs.data.join("applications");
        std::fs::create_dir_all(&apps).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&apps, std::fs::Permissions::from_mode(0o555)).unwrap();
        let writable_anyway = std::fs::write(apps.join("probe"), "x").is_ok(); // root ignores the mode
        let result = toggle_in(&dirs, &mut sys, BASE, "/bin/ibisOffice", &[], "docx", true);
        std::fs::set_permissions(&apps, std::fs::Permissions::from_mode(0o755)).unwrap();
        if !writable_anyway {
            let error = result.expect_err("the launcher cannot be written");
            assert!(error.contains("ibisoffice.desktop"), "{error}");
            assert!(!dirs.thumbnailer().exists(), "nothing after the failure is written");
        }
        let _ = std::fs::remove_dir_all(&sys.0);
    }

    /// The words of a desktop-entry `Exec` line, for the test: the file's own string escape first (`\\` is a backslash), then the Exec quoting (double quotes group; a
    /// backslash escapes the next character inside them).
    fn shell_words(line: &str) -> Vec<String> {
        let line = line.replace("\\\\", "\\");
        let (mut words, mut word, mut quoted, mut chars) = (Vec::new(), String::new(), false, line.chars().peekable());
        while let Some(c) = chars.next() {
            match c {
                '"' => quoted = !quoted,
                '\\' if quoted => word.extend(chars.next()),
                ' ' if !quoted => {
                    if !word.is_empty() {
                        words.push(std::mem::take(&mut word));
                    }
                }
                _ => word.push(c),
            }
        }
        if !word.is_empty() {
            words.push(word);
        }
        words
    }
}
