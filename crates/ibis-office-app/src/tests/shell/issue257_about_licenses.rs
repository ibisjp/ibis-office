// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #257, the rest (the user's decision of 2026-12-18, (a)): the About dialog lists the licences of what セットアップ downloaded, the fonts and
//! the full variant dictionary, read from their folders on this PC (`fonts/<id>/`, `resources/<id>/`). Test design `tasks/doc/test-design/issue-257-about-licenses.md`, T01 to T13.
//!
//! The contract these tests rely on (written in the design, section 3): each licence file is a control `about-license-<id>-<file>` in the About dialog (probed as
//! the dialog's other links are), the section's heading is the UI text `about.downloaded-licenses`, and pressing a control shows the file's text (in a dialog of its
//! own over About) or hands the file to the system (`external::open_url`, recorded in a test run). The folders are the scenarios' own; no network is used.
use crate::shell::dialog::InteractionLayer;
use crate::shell::i18n::{self, Language};
use crate::shell::scenario::{button_probe, Scenario};
use ibis_formats::Kind;
use std::path::PathBuf;

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue257_about_without_downloads_is_as_before", t01_nothing_downloaded),
        ("shell::issue257_about_lists_a_downloaded_font_and_its_licence", t02_one_font),
        ("shell::issue257_about_licence_control_shows_the_licence_text", t03_press_shows_text),
        ("shell::issue257_about_lists_every_licence_file_of_the_dictionary", t04_dictionary),
        ("shell::issue257_about_lists_fonts_and_dictionary_together", t05_font_and_dictionary),
        ("shell::issue257_about_lists_many_fonts_without_cut_text", t06_many_fonts),
        ("shell::issue257_about_skips_unfinished_and_empty_folders", t07_unfinished_not_listed),
        ("shell::issue257_about_lists_a_font_whose_licence_file_is_missing", t08_licence_missing),
        ("shell::issue257_about_follows_a_folder_removed_since_last_open", t09_removed_since),
        ("shell::issue257_about_licences_from_every_screen_and_language", t10_pairwise),
        ("shell::issue257_about_licences_change_no_setting_or_file", t11_nothing_changed),
        ("shell::issue257_about_with_licences_closes_by_esc_enter_and_button", t12_closing),
    ]
}

const FONT_LICENCE: &[u8] = b"T257 OFL licence text";
const NOTICE: &[u8] = b"T257 CC BY-SA 2.1 JP notice";
const MOZC: &[u8] = b"T257 BSD-3-Clause Mozc";
const DICT_ID: &str = "t257dict";

fn fonts_root() -> PathBuf {
    ibis_office_base::app_data::fonts_dir().expect("the scenarios' fonts folder")
}

fn resources_root() -> PathBuf {
    ibis_office_base::app_data::resources_dir().expect("the scenarios' resources folder")
}

/// A font as セットアップ leaves it: `fonts/<id>/<id>.ttf` with `OFL.txt` beside it (the font's bytes are Carlito's: a real font).
fn install_font(id: &str, with_licence: bool) {
    let dir = fonts_root().join(id);
    std::fs::create_dir_all(&dir).unwrap();
    let font = std::fs::read(crate::shell::scenario::repo_root().join("crates/ibis-office-render/fonts/carlito/Carlito-Regular.ttf")).expect("Carlito");
    std::fs::write(dir.join(format!("{id}.ttf")), font).unwrap();
    if with_licence {
        std::fs::write(dir.join("OFL.txt"), FONT_LICENCE).unwrap();
    }
}

/// The full dictionary as セットアップ leaves it: `resources/<id>/variant-clusters.zst` with `NOTICE.md` and `LICENSE-Mozc.txt` beside it.
fn install_dictionary() {
    let dir = resources_root().join(DICT_ID);
    std::fs::create_dir_all(&dir).unwrap();
    use ibis_doc_model::variant_clusters as vc;
    std::fs::write(dir.join(ibis_office_base::app_data::VARIANT_DICTIONARY_FILE), vc::stored_zstd(&vc::encode(&vc::basic_with(&[])))).unwrap();
    std::fs::write(dir.join("NOTICE.md"), NOTICE).unwrap();
    std::fs::write(dir.join("LICENSE-Mozc.txt"), MOZC).unwrap();
}

/// Nothing of these tests is left in the folders (only the folders these tests make: `t257*`).
fn forget() {
    for root in [fonts_root(), resources_root()] {
        if let Ok(read) = std::fs::read_dir(&root) {
            for f in read.flatten() {
                if f.file_name().to_string_lossy().starts_with("t257") {
                    let _ = std::fs::remove_dir_all(f.path());
                }
            }
        }
    }
    let _ = crate::shell::external::take_launched();
    i18n::show(Language::Japanese);
}

fn new_file(kind: Kind) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    s.settle();
    s
}

/// ヘルプ > ibisOffice について, as the user picks it; the dialog is open.
fn open_about(s: &mut Scenario) {
    s.menu("help.about");
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::About, "ヘルプ > ibisOffice について opens About");
}

/// The licence controls About draws now (`about-license-…`), sorted.
fn licence_controls() -> Vec<String> {
    let mut ids: Vec<String> = button_probe::all().into_iter().filter(|id| id.starts_with("about-license-")).collect();
    ids.sort();
    ids.dedup();
    ids
}

fn candidates(extra: &str) -> String {
    let mut c: String = ('A'..='Z').chain('a'..='z').chain('0'..='9').collect();
    c.push_str("!:,.()/-_ 　");
    c.push_str(extra);
    c
}

/// What the windows show now, one text a line.
fn shown(s: &mut Scenario, extra: &str) -> String {
    s.settle();
    s.ui_painted_runs(&candidates(extra)).into_iter().filter(|r| !r.hidden).map(|r| r.text).collect::<Vec<_>>().join("\n")
}

/// Press the control of `file` of `id` and see its text: shown in a dialog over About (then Esc goes back to About), or handed to the system (the path is recorded).
fn press_and_see(s: &mut Scenario, id: &str, file: &str, text: &[u8]) {
    let control = format!("about-license-{id}-{file}");
    let _ = crate::shell::external::take_launched();
    {
        let _probe = button_probe::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        button_probe::click(s, &control);
        s.settle();
    }
    let launched = crate::shell::external::take_launched();
    let text = String::from_utf8_lossy(text).to_string();
    let on_screen = shown(s, "").contains(&text);
    let handed = launched.iter().any(|l| l.contains(id) && l.contains(file));
    assert!(on_screen || handed, "{control}: the licence's text is shown, or the file is opened: launched {launched:?}");
    if on_screen {
        s.key("escape");
        s.settle();
        assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::About, "{control}: Esc closes the licence's text and About stays (a child of About)");
    }
}

/// With the probe on, About drawn: its licence controls.
fn about_controls(s: &mut Scenario) -> Vec<String> {
    let _probe = button_probe::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    licence_controls()
}

/// T01 (R5, R12): nothing downloaded: no licence control and no heading; the dialog shows what it showed before (version, the project's link, the copyright,
/// the licence, the HWP notice). Passes before the change too: it guards what must not change.
fn t01_nothing_downloaded() {
    forget();
    let mut s = new_file(Kind::Document);
    open_about(&mut s);
    assert!(about_controls(&mut s).is_empty(), "nothing downloaded: no licence control");
    let text = shown(&mut s, "");
    assert!(text.contains("Copyright (c) ibis inc."), "{text}");
    assert!(text.contains("github.com"), "the project's address: {text}");
    assert!(text.contains(crate::shell::about::version()), "the version: {text}");
    drop(s);
    forget();
}

/// T02 (R1, R2, R3): one font in fonts/<id>/: About names it and has the control of its licence file.
fn t02_one_font() {
    forget();
    install_font("t257a", true);
    let mut s = new_file(Kind::Document);
    open_about(&mut s);
    assert_eq!(about_controls(&mut s), vec!["about-license-t257a-OFL.txt".to_string()]);
    assert!(shown(&mut s, "").contains("t257a"), "the font is named");
    s.screenshot("issue257-about-one-font");
    drop(s);
    forget();
}

/// T03 (R4): pressing the control shows the file's text (or opens the file).
fn t03_press_shows_text() {
    forget();
    install_font("t257a", true);
    let mut s = new_file(Kind::Workbook);
    open_about(&mut s);
    press_and_see(&mut s, "t257a", "OFL.txt", FONT_LICENCE);
    drop(s);
    forget();
}

/// T04 (R1, R4, R6): the dictionary in resources/<id>/: a control for each licence file beside it (NOTICE.md and LICENSE-Mozc.txt), each shows its own text;
/// the dictionary file itself is not a licence.
fn t04_dictionary() {
    forget();
    install_dictionary();
    let mut s = new_file(Kind::Workbook);
    open_about(&mut s);
    assert_eq!(about_controls(&mut s), vec![format!("about-license-{DICT_ID}-LICENSE-Mozc.txt"), format!("about-license-{DICT_ID}-NOTICE.md")]);
    press_and_see(&mut s, DICT_ID, "NOTICE.md", NOTICE);
    press_and_see(&mut s, DICT_ID, "LICENSE-Mozc.txt", MOZC);
    drop(s);
    forget();
}

/// T05 (R1): a font and the dictionary: both are listed.
fn t05_font_and_dictionary() {
    forget();
    install_font("t257a", true);
    install_dictionary();
    let mut s = new_file(Kind::Presentation);
    open_about(&mut s);
    let ids = about_controls(&mut s);
    assert_eq!(ids.len(), 3, "{ids:?}");
    assert!(ids.contains(&"about-license-t257a-OFL.txt".to_string()) && ids.contains(&format!("about-license-{DICT_ID}-NOTICE.md")), "{ids:?}");
    drop(s);
    forget();
}

/// T06 (R7): twelve fonts (as many as the list offers): each has its control, each can be pressed (the list scrolls when it does not fit), and no text of them is cut or overlaps.
fn t06_many_fonts() {
    forget();
    let ids: Vec<String> = (0..12).map(|n| format!("t257m{n:02}")).collect();
    for id in &ids {
        install_font(id, true);
    }
    let mut s = new_file(Kind::Document);
    open_about(&mut s);
    let controls = about_controls(&mut s);
    assert_eq!(controls.len(), 12, "{controls:?}");
    let findings = s.ui_text_findings(&candidates(""));
    let ours: Vec<_> = findings.iter().filter(|f| format!("{f:?}").contains("t257m")).collect();
    assert!(ours.is_empty(), "the names are not cut, hidden or overlapping: {ours:?}");
    press_and_see(&mut s, "t257m11", "OFL.txt", FONT_LICENCE);
    s.screenshot("issue257-about-many");
    drop(s);
    forget();
}

/// T07 (R8): a font whose download did not finish (only `<file>.part`) and a folder with a licence file but no font are not downloaded: not listed.
fn t07_unfinished_not_listed() {
    forget();
    let part = fonts_root().join("t257p");
    std::fs::create_dir_all(&part).unwrap();
    std::fs::write(part.join("t257p.ttf.part"), b"half").unwrap();
    std::fs::write(part.join("OFL.txt"), FONT_LICENCE).unwrap();
    let empty = fonts_root().join("t257e");
    std::fs::create_dir_all(&empty).unwrap();
    std::fs::write(empty.join("OFL.txt"), FONT_LICENCE).unwrap();
    install_font("t257a", true);
    let mut s = new_file(Kind::Document);
    open_about(&mut s);
    assert_eq!(about_controls(&mut s), vec!["about-license-t257a-OFL.txt".to_string()], "only the finished font");
    drop(s);
    forget();
}

/// T08 (R9): a font whose licence file is gone (the user deleted it): it is still named (it is in use) and About opens and closes as before; no control
/// points at a file that is not there.
fn t08_licence_missing() {
    forget();
    install_font("t257n", false);
    let mut s = new_file(Kind::Document);
    open_about(&mut s);
    assert!(about_controls(&mut s).is_empty(), "no control for a missing file");
    assert!(shown(&mut s, "").contains("t257n"), "the font is still named");
    s.key("escape");
    s.settle();
    assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::Document);
    drop(s);
    forget();
}

/// T09 (R3, R10): the list is read when About opens: a font removed since the last opening is gone, one added is there (no restart).
fn t09_removed_since() {
    forget();
    install_font("t257a", true);
    let mut s = new_file(Kind::Document);
    open_about(&mut s);
    assert_eq!(about_controls(&mut s), vec!["about-license-t257a-OFL.txt".to_string()]);
    s.key("escape");
    s.settle();
    std::fs::remove_dir_all(fonts_root().join("t257a")).unwrap();
    install_font("t257b", true);
    open_about(&mut s);
    assert_eq!(about_controls(&mut s), vec!["about-license-t257b-OFL.txt".to_string()], "read again at each opening");
    drop(s);
    forget();
}

/// T10 (R11, R12, R13): the pairwise combinations of the screen (start window, document, workbook, presentation), what is downloaded (a font, the dictionary,
/// both) and the language (Japanese, English): each pair of two axes' values once (12 cases). The heading is the UI text in the language, the controls as T02/T04.
fn t10_pairwise() {
    #[derive(Clone, Copy, Debug)]
    enum Has {
        Font,
        Dictionary,
        Both,
    }
    // Screen x what: all 12 pairs; the language alternates so that every (screen, language) and (what, language) pair occurs.
    let cases: [(Option<Kind>, Has, Language); 12] = [
        (None, Has::Font, Language::Japanese),
        (None, Has::Dictionary, Language::English),
        (None, Has::Both, Language::Japanese),
        (Some(Kind::Document), Has::Font, Language::English),
        (Some(Kind::Document), Has::Dictionary, Language::Japanese),
        (Some(Kind::Document), Has::Both, Language::English),
        (Some(Kind::Workbook), Has::Font, Language::Japanese),
        (Some(Kind::Workbook), Has::Dictionary, Language::English),
        (Some(Kind::Workbook), Has::Both, Language::English),
        (Some(Kind::Presentation), Has::Font, Language::English),
        (Some(Kind::Presentation), Has::Dictionary, Language::Japanese),
        (Some(Kind::Presentation), Has::Both, Language::Japanese),
    ];
    for (kind, has, language) in cases {
        forget();
        i18n::show(language);
        if matches!(has, Has::Font | Has::Both) {
            install_font("t257a", true);
        }
        if matches!(has, Has::Dictionary | Has::Both) {
            install_dictionary();
        }
        let mut s = match kind {
            Some(kind) => new_file(kind),
            None => Scenario::start_view(),
        };
        open_about(&mut s);
        let ids = about_controls(&mut s);
        let want = match has {
            Has::Font => 1,
            Has::Dictionary => 2,
            Has::Both => 3,
        };
        assert_eq!(ids.len(), want, "{kind:?} {has:?} {language:?}: {ids:?}");
        let heading = i18n::text("about.downloaded-licenses").to_string();
        assert!(!heading.is_empty() && heading != "about.downloaded-licenses", "the heading is a UI text in {language:?}");
        assert!(shown(&mut s, &heading).contains(&heading), "{kind:?} {has:?} {language:?}: the heading {heading:?} is shown");
        drop(s);
    }
    forget();
}

/// T11 (R14): opening About and pressing a licence changes no setting and no file of the folders (nothing written, nothing removed).
fn t11_nothing_changed() {
    forget();
    install_font("t257a", true);
    install_dictionary();
    const OTHER: &str = "issue257.about.other";
    crate::shell::settings::set(OTHER, "kept");
    let listing = || -> Vec<(PathBuf, u64)> {
        let mut out = Vec::new();
        for root in [fonts_root(), resources_root()] {
            for d in std::fs::read_dir(&root).into_iter().flatten().flatten() {
                for f in std::fs::read_dir(d.path()).into_iter().flatten().flatten() {
                    out.push((f.path(), f.metadata().map(|m| m.len()).unwrap_or(0)));
                }
            }
        }
        out.sort();
        out
    };
    let before = listing();
    let mut s = new_file(Kind::Document);
    open_about(&mut s);
    press_and_see(&mut s, "t257a", "OFL.txt", FONT_LICENCE);
    s.key("escape");
    s.settle();
    assert_eq!(listing(), before, "the folders are as they were");
    assert_eq!(crate::shell::settings::get(OTHER).as_deref(), Some("kept"), "the settings stay");
    crate::shell::settings::remove(OTHER);
    drop(s);
    forget();
}

/// T12 (R15): with the list shown, About still closes by Esc, by Enter and by 閉じる, back to the document.
fn t12_closing() {
    forget();
    install_font("t257a", true);
    let mut s = new_file(Kind::Document);
    for how in ["escape", "enter", "button"] {
        open_about(&mut s);
        assert_eq!(about_controls(&mut s).len(), 1, "{how}");
        if how == "button" {
            let _probe = button_probe::Probe::new();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            button_probe::click(&mut s, "about-close");
        } else {
            s.key(how);
        }
        s.settle();
        assert_eq!(s.with(|e, _| e.interaction_layer()), InteractionLayer::Document, "{how} closes About");
    }
    drop(s);
    forget();
}
