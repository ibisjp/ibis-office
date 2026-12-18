// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0114 on Linux (request `tasks/doc/requests/2026-11-29-k0114-linux-write.md`): the table's cells write the files of their own (`linux_associations::apply_table`). Run on every OS, with a
//! folder of the scenario's own (`Dirs`) and a stand-in for `xdg-mime` and `update-desktop-database`; the page and the real `sh`, `xdg-mime` are checked on a Linux machine.
//!
//! The numbers are this file's (L1...): L1 the cells, L2 `mimeapps.list`, L3 H03, L4 a second start and a program that moved, L5 the automatic registration's gate.
use crate::shell::assoc_model::{self as model, Column};
use crate::shell::linux_associations as la;
use std::path::{Path, PathBuf};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    #[allow(unused_mut)]
    let mut all: Vec<(&'static str, fn())> = vec![
        ("shell::k0114_linux_l1_each_cell_writes_the_types_of_its_format_only", l1_cells),
        ("shell::k0114_linux_l2_mimeapps_lists_ours_added_and_never_takes_the_default", l2_mimeapps),
        ("shell::k0114_linux_l3_another_thumbnailer_makes_an_office_thumbnail_off_by_default", l3_other_thumbnailer),
        ("shell::k0114_linux_l4_a_second_start_writes_nothing_and_a_moved_program_is_written_again", l4_second_start),
        ("shell::k0114_linux_l5_only_a_distributed_ordinary_start_registers_by_itself", l5_gate),
    ];
    #[cfg(target_os = "linux")]
    all.extend([
        ("shell::k0114_linux_u1_table_page_and_what_a_press_writes", ui::table_page as fn()),
        ("shell::k0114_linux_u2_the_whole_cell_is_the_target_of_a_press", ui::whole_cell_is_the_target as fn()),
        ("shell::k0114_linux_u3_the_table_is_operated_by_the_keyboard", ui::table_by_keyboard as fn()),
        ("shell::k0114_linux_u4_office_thumbnail_with_another_thumbnailer_is_off_and_pressed_on_replaces", ui::another_thumbnailer as fn()),
        ("shell::k0203_linux_u5_the_columns_of_the_table_line_up_in_every_row", ui::columns_line_up as fn()),
    ]);
    all
}

const BASE: &str = include_str!("../../../linux/ibisoffice.desktop");
const DOCX: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const PPTX: &str = "application/vnd.openxmlformats-officedocument.presentationml.presentation";

fn work(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/scenario/k0114-linux").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

fn dirs_of(root: &Path) -> la::Dirs {
    let dirs = la::Dirs { data: root.join("data"), config: root.join("config") };
    std::fs::create_dir_all(&dirs.config).unwrap();
    dirs
}

fn ids(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// Every format of the page.
fn every() -> Vec<String> {
    model::ids().into_iter().map(str::to_string).collect()
}

/// A stand-in for the system: what is run is noted (`xdg-mime default` must never be run by the table).
#[derive(Default)]
struct Fake {
    defaults: usize,
    databases: usize,
}

impl la::Runner for Fake {
    fn xdg_mime_default(&mut self, _: &str, _: &str) -> Result<(), String> {
        self.defaults += 1;
        Ok(())
    }
    fn update_desktop_database(&mut self, _: &Path) {
        self.databases += 1;
    }
}

fn mime_line(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().find_map(|l| l.strip_prefix("MimeType=")).map(|v| v.split(';').filter(|m| !m.is_empty()).map(str::to_string).collect()).unwrap_or_default()
}

fn apply(dirs: &la::Dirs, fake: &mut Fake, exe: &str, open: &[String], thumbnail: &[String]) -> usize {
    la::apply_table(dirs, fake, BASE, exe, &la::Cells { open, thumbnail }).unwrap()
}

/// L1: the thumbnail cell off for Word leaves its type out of the thumbnailer and in the launcher; the open cell off for Excel leaves it out of the launcher and `mimeapps.list`
/// and in the thumbnailer; both off for PowerPoint leaves it out of both; every cell off removes the two files; every cell on writes every type.
fn l1_cells() {
    let root = work("l1");
    let dirs = dirs_of(&root);
    let mut fake = Fake::default();
    let exe = "/home/u/ibisOffice";
    // Word: thumbnail off. Excel: open off. PowerPoint: both off. The rest of the page is on.
    let open: Vec<String> = every().into_iter().filter(|id| id != "xlsx" && id != "pptx").collect();
    let thumbnail: Vec<String> = every().into_iter().filter(|id| id != "docx" && id != "pptx").collect();
    apply(&dirs, &mut fake, exe, &open, &thumbnail);
    let launcher = mime_line(&dirs.desktop());
    let thumbnailer = mime_line(&dirs.thumbnailer());
    assert!(launcher.iter().any(|m| m == DOCX) && !launcher.iter().any(|m| m == XLSX) && !launcher.iter().any(|m| m == PPTX), "launcher: {launcher:?}");
    assert!(!thumbnailer.iter().any(|m| m == DOCX) && thumbnailer.iter().any(|m| m == XLSX) && !thumbnailer.iter().any(|m| m == PPTX), "thumbnailer: {thumbnailer:?}");
    let mimeapps = std::fs::read_to_string(dirs.mimeapps()).unwrap();
    assert!(mimeapps.contains(&format!("{DOCX}=ibisoffice.desktop;")) && !mimeapps.contains(&format!("{XLSX}=")) && !mimeapps.contains(&format!("{PPTX}=")), "{mimeapps}");
    assert_eq!(fake.defaults, 0, "no default application is taken");
    // Every cell off: both files go.
    apply(&dirs, &mut fake, exe, &[], &[]);
    assert!(!dirs.desktop().exists() && !dirs.thumbnailer().exists());
    assert!(!std::fs::read_to_string(dirs.mimeapps()).unwrap_or_default().contains("ibisoffice.desktop"), "ours is out of mimeapps.list");
    // Every cell on: every type of the page is in both.
    apply(&dirs, &mut fake, exe, &every(), &every());
    let all_types = la::mimes_of_formats(&every());
    assert_eq!(mime_line(&dirs.desktop()), all_types);
    assert_eq!(mime_line(&dirs.thumbnailer()), all_types);
    assert!(all_types.iter().any(|m| m == "text/tab-separated-values"), "the CSV row has TSV with it");
    assert_eq!(fake.defaults, 0);
    let _ = std::fs::remove_dir_all(&root);
}

/// L2: `[Added Associations]` gets `ibisoffice.desktop` for the types that are on (the other programs listed stay, a missing line or section is made); the default application is not
/// taken, and ours is taken out of both sections for a type that is off; a program the user chose stays the default.
fn l2_mimeapps() {
    let text = "# mine\n[Default Applications]\ntext/csv=gedit.desktop;\napplication/pdf=ibisoffice.desktop;\n\n[Added Associations]\ntext/csv=gedit.desktop;\n\n[Removed Associations]\nx/y=z.desktop;\n";
    let a = la::mimeapps_with_added(text, "text/csv", la::DESKTOP_NAME);
    assert!(a.contains("[Added Associations]\ntext/csv=gedit.desktop;ibisoffice.desktop;\n"), "the other program stays: {a}");
    assert!(a.contains("[Default Applications]\ntext/csv=gedit.desktop;\n"), "the default is not taken: {a}");
    let b = la::mimeapps_with_added(&a, "text/csv", la::DESKTOP_NAME);
    assert_eq!(a, b, "listed once");
    let c = la::mimeapps_with_added(&b, "application/rtf", la::DESKTOP_NAME);
    assert!(c.contains("text/csv=gedit.desktop;ibisoffice.desktop;\napplication/rtf=ibisoffice.desktop;\n\n[Removed Associations]"), "a new line goes at the end of the section: {c}");
    let d = la::mimeapps_with_added("", "text/csv", la::DESKTOP_NAME);
    assert_eq!(d, "[Added Associations]\ntext/csv=ibisoffice.desktop;\n", "a missing section is made");
    let e = la::mimeapps_without(&c, "application/pdf", la::DESKTOP_NAME);
    assert!(!e.contains("application/pdf="), "ours was the only default: the line goes: {e}");
    let f = la::mimeapps_without(&e, "text/csv", la::DESKTOP_NAME);
    assert!(f.contains("[Default Applications]\ntext/csv=gedit.desktop;\n") && f.contains("[Added Associations]\ntext/csv=gedit.desktop;\n"), "another program's lines stay: {f}");
    assert!(f.starts_with("# mine\n") && f.contains("[Removed Associations]\nx/y=z.desktop;\n"), "comments and the other sections stay: {f}");
    // Through the table: the user's own default (gedit for csv) survives every press.
    let root = work("l2");
    let dirs = dirs_of(&root);
    std::fs::write(dirs.mimeapps(), "[Default Applications]\ntext/csv=gedit.desktop;\n").unwrap();
    let mut fake = Fake::default();
    apply(&dirs, &mut fake, "/x/ibisOffice", &every(), &every());
    apply(&dirs, &mut fake, "/x/ibisOffice", &[], &[]);
    let kept = std::fs::read_to_string(dirs.mimeapps()).unwrap();
    assert!(kept.contains("[Default Applications]\ntext/csv=gedit.desktop;\n") && !kept.contains("ibisoffice.desktop"), "{kept}");
    let _ = std::fs::remove_dir_all(&root);
}

/// L3 (H03): an Office row whose types another program's thumbnailer has starts off (the other thumbnailers are those of the system's folders and of the user's that are not ours);
/// the other formats stay on; our own file is not "another"; turning it on puts ours in the user's folder (which is read first: it comes before the system's) and turning it off
/// takes the type out of ours again, so the other program's draws it.
fn l3_other_thumbnailer() {
    let root = work("l3");
    let dirs = dirs_of(&root);
    let system = root.join("usr-share-thumbnailers");
    std::fs::create_dir_all(&system).unwrap();
    // LibreOffice's thumbnailer has Word's and Excel's types; ours (a leftover) is in the user's folder too.
    std::fs::write(system.join("libreoffice-impress.thumbnailer"), format!("[Thumbnailer Entry]\nExec=lo %i %o\nMimeType={DOCX};{XLSX};application/vnd.oasis.opendocument.text;\n")).unwrap();
    std::fs::create_dir_all(dirs.data.join("thumbnailers")).unwrap();
    std::fs::write(dirs.thumbnailer(), format!("[Thumbnailer Entry]\nExec=x\nMimeType={PPTX};\n")).unwrap();
    let folders = vec![dirs.data.join("thumbnailers"), system.clone()];
    let other = |id: &str, column: Column| column == Column::Thumbnail && la::other_has_thumbnail(id, &folders);
    assert!(other("docx", Column::Thumbnail) && other("xlsx", Column::Thumbnail), "another thumbnailer has Word's and Excel's types");
    assert!(!other("pptx", Column::Thumbnail), "our own file is not another program's");
    assert!(!other("docx", Column::Open), "only the thumbnail has another maker");
    // The default: off for the Office rows that have another maker, on for the rest (ODF has another maker too, but it is not an Office format of H03).
    assert!(!model::default_of("docx", Column::Thumbnail, &other) && !model::default_of("xlsx", Column::Thumbnail, &other));
    assert!(model::default_of("pptx", Column::Thumbnail, &other) && model::default_of("odt", Column::Thumbnail, &other) && model::default_of("docx", Column::Open, &other));
    // Turning Word's thumbnail on: ours lists its type, in the user's folder, which is read before the system's.
    let mut fake = Fake::default();
    let open = every();
    let mut thumbnail: Vec<String> = every().into_iter().filter(|id| id != "docx" && id != "xlsx").collect();
    apply(&dirs, &mut fake, "/x/ibisOffice", &open, &thumbnail);
    assert!(!mime_line(&dirs.thumbnailer()).iter().any(|m| m == DOCX), "off: ours does not have Word's type");
    thumbnail.push("docx".to_string());
    apply(&dirs, &mut fake, "/x/ibisOffice", &open, &thumbnail);
    assert!(mime_line(&dirs.thumbnailer()).iter().any(|m| m == DOCX), "on: ours has it");
    assert_eq!(folders[0], dirs.data.join("thumbnailers"), "the user's folder is the first the managers read");
    // Back off: the type leaves ours, the other program's file is not touched.
    thumbnail.retain(|id| id != "docx");
    apply(&dirs, &mut fake, "/x/ibisOffice", &open, &thumbnail);
    assert!(!mime_line(&dirs.thumbnailer()).iter().any(|m| m == DOCX));
    assert!(std::fs::read_to_string(system.join("libreoffice-impress.thumbnailer")).unwrap().contains(DOCX), "the other program's file is as it was");
    let _ = std::fs::remove_dir_all(&root);
}

/// L4: a second start with nothing to change writes nothing (0 files); the program in another folder (an AppImage moved): the launcher's and the thumbnailer's `Exec` are written
/// again and nothing else.
fn l4_second_start() {
    let root = work("l4");
    let dirs = dirs_of(&root);
    let mut fake = Fake::default();
    let first = apply(&dirs, &mut fake, "/old/ibisOffice.AppImage", &every(), &every());
    assert!(first >= 3, "the first start writes the launcher, the thumbnailer and mimeapps.list: {first}");
    assert_eq!(apply(&dirs, &mut fake, "/old/ibisOffice.AppImage", &every(), &every()), 0, "a second start writes nothing");
    let moved = apply(&dirs, &mut fake, "/new place/ibisOffice.AppImage", &every(), &every());
    assert_eq!(moved, 2, "the launcher and the thumbnailer are written again, mimeapps.list is not");
    let launcher = std::fs::read_to_string(dirs.desktop()).unwrap();
    assert!(launcher.contains("Exec=\"/new place/ibisOffice.AppImage\" %F\n") && !launcher.contains("/old/"), "{launcher}");
    assert!(std::fs::read_to_string(dirs.thumbnailer()).unwrap().contains("/new place/ibisOffice.AppImage") && !std::fs::read_to_string(dirs.thumbnailer()).unwrap().contains("/old/"));
    assert_eq!(apply(&dirs, &mut fake, "/new place/ibisOffice.AppImage", &every(), &every()), 0);
    let _ = std::fs::remove_dir_all(&root);
}

/// L5: the gate of the start's registration (shared with Windows): a distributed build and an ordinary start only; a development build and a tool's start (`--export`...) write
/// nothing, and the build running these scenarios is not a distributed one.
fn l5_gate() {
    use crate::shell::settings_associations as sa;
    assert!(sa::auto_registration_allowed(true, true));
    assert!(!sa::auto_registration_allowed(true, false) && !sa::auto_registration_allowed(false, true) && !sa::auto_registration_allowed(false, false));
    assert!(!sa::is_distributed_build(), "the scenarios' build is a development build");
    assert_eq!(sa::auto_sync(true), 0, "a development build's start writes nothing");
}

/// The page of 設定 > 拡張子の関連付け on Linux, driven by real clicks and keys, in folders of the scenario's own (`use_test_dirs`: the person's files are not written; the guard
/// `linux_files_guard` reads them before and after).
#[cfg(target_os = "linux")]
mod ui {
    use super::*;
    use crate::shell::scenario::{Scenario, button_probe as buttons};

    /// The scenario's folders, away (and the settings of the table cleared) when it ends.
    struct Scoped(PathBuf);
    impl Drop for Scoped {
        fn drop(&mut self) {
            la::use_test_dirs(None, None);
            clear_settings();
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn clear_settings() {
        crate::shell::settings::remove(model::MIGRATED_KEY);
        for key in model::OLD_KEYS {
            crate::shell::settings::remove(key);
        }
        for id in model::ids() {
            for column in Column::ALL {
                crate::shell::settings::remove(&model::key(id, column));
            }
        }
    }

    /// The folders: the user's under `root`, the system's thumbnailers an empty folder (or the ones given).
    fn scoped(name: &str, system_files: &[(&str, String)]) -> (Scoped, la::Dirs, PathBuf) {
        let root = work(name);
        let dirs = dirs_of(&root);
        let system = root.join("system-thumbnailers");
        std::fs::create_dir_all(&system).unwrap();
        for (file, text) in system_files {
            std::fs::write(system.join(file), text).unwrap();
        }
        clear_settings();
        la::use_test_dirs(Some(dirs.clone()), Some(vec![system.clone()]));
        (Scoped(root), dirs, system)
    }

    fn open_table(s: &mut Scenario) {
        s.size(1200., 900.);
        s.update(|e, w, cx| e.open_settings(crate::shell::settings_dialog::CATEGORY_ASSOCIATIONS, w, cx));
        s.settle();
    }

    /// Press the cell `key` with a real click, the page scrolled with the wheel until the cell is in view.
    fn click_in_view(s: &mut Scenario, key: &str) {
        let dialog = s.with(|e, _| e.dialog.bounds).expect("the dialog");
        let inside = |b: gpui_kit::Bounds<gpui_kit::Pixels>| b.origin.y >= dialog.origin.y + gpui_kit::px(80.) && b.bottom() <= dialog.bottom() - gpui_kit::px(70.);
        let centre = (f32::from(dialog.origin.x + dialog.size.width * 0.7), f32::from(dialog.origin.y + dialog.size.height * 0.5));
        for _ in 0..30 {
            let b = buttons::bounds(key).expect("drawn");
            if inside(b) {
                break;
            }
            s.wheel(centre, if b.origin.y > dialog.origin.y + dialog.size.height * 0.5 { -120. } else { 120. });
            s.settle();
        }
        let b = buttons::bounds(key).expect("drawn");
        assert!(inside(b), "{key} is in view: {b:?} in {dialog:?}");
        s.click((f32::from(b.origin.x + b.size.width / 2.), f32::from(b.origin.y + b.size.height / 2.)));
    }

    const NONE: &dyn Fn(&str, Column) -> bool = &|_, _| false;

    /// K0203: the table is the shared `DataTable`: a column's cells have one left edge in the "すべて" row and in every format's row, and the rows are one height apart.
    pub fn columns_line_up() {
        let (_scope, _dirs, _) = scoped("u5", &[]);
        let _probe = buttons::Probe::new();
        let mut s = Scenario::open("test/editing/docx-report.docx");
        open_table(&mut s);
        for column in [Column::Open, Column::Thumbnail] {
            let mut lefts = vec![f32::from(buttons::bounds(&format!("settings-assoc-all-{}", column.name())).expect("the すべて cell").origin.x)];
            let mut tops = Vec::new();
            for id in model::ids() {
                if !model::has_column(id, column) {
                    continue;
                }
                let b = buttons::bounds(&format!("settings-assoc-{id}-{}", column.name())).unwrap_or_else(|| panic!("{id} {column:?}: drawn: {:?}", buttons::all()));
                lefts.push(f32::from(b.origin.x));
                tops.push(f32::from(b.origin.y));
            }
            assert!(lefts.iter().all(|x| (x - lefts[0]).abs() < 0.5), "{column:?}: one left edge: {lefts:?}");
            // (A format with no cell in this column leaves a gap of whole rows.)
            let pitch = tops.windows(2).map(|w| w[1] - w[0]).fold(f32::MAX, f32::min);
            assert!(pitch > 20.0 && tops.windows(2).all(|w| ((w[1] - w[0]) / pitch - ((w[1] - w[0]) / pitch).round()).abs() < 0.02), "{column:?}: one row height: {tops:?}");
        }
    }

    /// U1: a row of two cells for each format (settings_associations::FORMATS) (プログラムから開く, サムネイル: no preview column), two "すべて" cells; a press writes the cell's file: the thumbnail's "すべて" off removes the thumbnailer,
    /// one row on again puts its types back, a format's open cell off takes its types out of the launcher and `mimeapps.list`; the CSV row is one cell for CSV and TSV.
    pub fn table_page() {
        let (_scope, dirs, _) = scoped("u1", &[]);
        let _probe = buttons::Probe::new();
        let mut s = Scenario::open("test/editing/docx-report.docx");
        open_table(&mut s);
        s.screenshot("linux-associations-table");
        let keys = buttons::all();
        let cells: Vec<&String> = keys.iter().filter(|k| k.starts_with("settings-assoc-") && !k.starts_with("settings-assoc-table-") && !k.contains("-all-")).collect();
        let formats = crate::shell::settings_associations::FORMATS.len();
        assert_eq!(cells.len(), formats * 2, "two cells for each of the {formats} formats: {keys:?}");
        assert!(cells.iter().all(|k| k.ends_with("-open") || k.ends_with("-thumbnail")), "no preview column: {cells:?}");
        for column in [Column::Open, Column::Thumbnail] {
            assert!(buttons::bounds(&format!("settings-assoc-all-{}", column.name())).is_some(), "the すべて cell of {column:?}");
        }
        assert!(buttons::bounds("settings-assoc-all-preview").is_none());
        // Nothing is set: every cell is on (no other thumbnailer in the scenario's folders), and nothing is written until a press (the start's sync does that, in a distributed build).
        assert!(!dirs.desktop().exists() && !dirs.thumbnailer().exists());
        click_in_view(&mut s, "settings-assoc-all-thumbnail");
        assert_eq!(model::all_of(Column::Thumbnail, NONE), model::All::Off);
        assert_eq!(model::all_of(Column::Open, NONE), model::All::On, "the other column is not touched");
        assert!(!dirs.thumbnailer().exists(), "every thumbnail off: no thumbnailer");
        assert!(dirs.desktop().exists(), "the open cells are on: the launcher is there");
        click_in_view(&mut s, "settings-assoc-pdf-thumbnail");
        assert_eq!(mime_line(&dirs.thumbnailer()), vec!["application/pdf".to_string()], "one row on: its type only");
        click_in_view(&mut s, "settings-assoc-docx-open");
        assert!(!mime_line(&dirs.desktop()).iter().any(|m| m == DOCX) && mime_line(&dirs.desktop()).iter().any(|m| m == XLSX), "Word's open cell off: its type leaves the launcher");
        assert!(!std::fs::read_to_string(dirs.mimeapps()).unwrap_or_default().contains(&format!("{DOCX}=")), "and mimeapps.list");
        click_in_view(&mut s, "settings-assoc-csv-open");
        let launcher = mime_line(&dirs.desktop());
        assert!(!launcher.iter().any(|m| m == "text/csv" || m == "text/tab-separated-values"), "the CSV row is one cell for CSV and TSV: {launcher:?}");
        click_in_view(&mut s, "settings-assoc-csv-open");
        let launcher = mime_line(&dirs.desktop());
        assert!(launcher.iter().any(|m| m == "text/csv") && launcher.iter().any(|m| m == "text/tab-separated-values"), "both types at once: {launcher:?}");
        s.screenshot("linux-associations-table-after");
    }

    /// U2: the whole cell is the target (its corners and its middle), as in Windows' table.
    pub fn whole_cell_is_the_target() {
        let (_scope, dirs, _) = scoped("u2", &[]);
        let _probe = buttons::Probe::new();
        let mut s = Scenario::open("test/editing/docx-report.docx");
        open_table(&mut s);
        let b = buttons::bounds("settings-assoc-odt-thumbnail").expect("the cell");
        let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
        assert!(w >= 60. && h >= 28., "the cell is as big as a table cell: {w} x {h}");
        let mut expected = true;
        for (dx, dy) in [(2.0, 2.0), (w - 3.0, 2.0), (2.0, h - 3.0), (w - 3.0, h - 3.0), (w / 2.0, h / 2.0)] {
            s.click((x0 + dx, y0 + dy));
            expected = !expected;
            assert_eq!(model::value("odt", Column::Thumbnail, NONE), expected, "a click {dx},{dy} in the cell toggles it");
            let listed = mime_line(&dirs.thumbnailer()).iter().any(|m| m == "application/vnd.oasis.opendocument.text");
            assert_eq!(listed, expected, "and the thumbnailer follows");
        }
    }

    /// U3: the table by the keyboard: Tab along the cells (the "すべて" row, then the rows), Space presses, Shift-Tab goes back; the other cells stay.
    pub fn table_by_keyboard() {
        let (_scope, _dirs, _) = scoped("u3", &[]);
        let _probe = buttons::Probe::new();
        let mut s = Scenario::open("test/editing/docx-report.docx");
        open_table(&mut s);
        buttons::focus(&mut s, "settings-assoc-all-open");
        assert_eq!(buttons::focused(&mut s).as_deref(), Some("settings-assoc-all-open"));
        s.key("space");
        assert_eq!(model::all_of(Column::Open, NONE), model::All::Off, "Space presses the focused すべて cell");
        s.key("space");
        assert_eq!(model::all_of(Column::Open, NONE), model::All::On, "and again");
        s.key("tab");
        assert_eq!(buttons::focused(&mut s).as_deref(), Some("settings-assoc-all-thumbnail"));
        s.key("tab");
        assert_eq!(buttons::focused(&mut s).as_deref(), Some("settings-assoc-docx-open"), "the first row's first cell");
        s.key("space");
        assert!(!model::value("docx", Column::Open, NONE), "Space presses the cell in a row");
        s.key("tab");
        assert_eq!(buttons::focused(&mut s).as_deref(), Some("settings-assoc-docx-thumbnail"));
        s.key("space");
        assert!(!model::value("docx", Column::Thumbnail, NONE));
        s.key("shift-tab");
        assert_eq!(buttons::focused(&mut s).as_deref(), Some("settings-assoc-docx-open"), "Shift-Tab goes back");
        assert!(model::value("odt", Column::Open, NONE) && model::value("odt", Column::Thumbnail, NONE), "the other cells were not touched");
    }

    /// U4 (H03 on the page): another program's thumbnailer (LibreOffice's, in the system's folder) has Word's type: Word's thumbnail cell is off at first and its row has the ※; pressing it
    /// on puts Word's type in ours (the user's folder, read first); pressing it off takes it out again and the other program's file is as it was.
    pub fn another_thumbnailer() {
        let other = format!("[Thumbnailer Entry]\nExec=lo %i %o\nMimeType={DOCX};\n");
        let (_scope, dirs, system) = scoped("u4", &[("libreoffice.thumbnailer", other)]);
        let _probe = buttons::Probe::new();
        let mut s = Scenario::open("test/editing/docx-report.docx");
        open_table(&mut s);
        let other_has = |id: &str, c: Column| crate::shell::settings_associations::other_has(id, c);
        assert!(other_has("docx", Column::Thumbnail) && !other_has("xlsx", Column::Thumbnail));
        assert!(!model::value("docx", Column::Thumbnail, &other_has), "Word's thumbnail is off by default where another program's thumbnailer has it");
        assert!(model::value("xlsx", Column::Thumbnail, &other_has) && model::value("docx", Column::Open, &other_has));
        click_in_view(&mut s, "settings-assoc-docx-thumbnail");
        assert!(model::value("docx", Column::Thumbnail, &other_has));
        assert!(mime_line(&dirs.thumbnailer()).iter().any(|m| m == DOCX), "on: ours has Word's type, in the user's folder");
        click_in_view(&mut s, "settings-assoc-docx-thumbnail");
        assert!(!mime_line(&dirs.thumbnailer()).iter().any(|m| m == DOCX), "off: ours does not");
        assert!(std::fs::read_to_string(system.join("libreoffice.thumbnailer")).unwrap().contains(DOCX), "the other program's file is as it was");
    }
}
