// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0305: what is put right before Android's first release (`tasks/doc/test-design/android-first-release-fixes.md`; S90... are that document's numbers, W01... the ones added here for A12, A15 and
//! A16). A phone's side (Java, Objective-C) is played by `Phone`: folders of the scenario's own stand for the user's storage and for the app's. What only a device shows is the document's D and I
//! numbers.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ibis_formats::Kind;

use crate::shell::autorecover::{AutoRecoverConfig, load_autorecover_config, save_autorecover_config};
use crate::shell::mobile_os::{ForcedAndroidOs, ForcedMobileOs};
use crate::shell::scenario::{Scenario, button_probe, drawn_texts, forget_drawn_texts, repo_root};
use crate::shell::working_copy::{ForcedOriginals, Originals};

use gpui_kit::{TouchPhase, point};

use crate::docx::scenarios::DocSteps;
use crate::pptx::ext::*;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;

use super::scenario_fix::issue27_make_edit;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0305_s90_s92_a_file_saved_under_a_name_is_listed_by_its_name_and_place", s90_s92),
        ("shell::k0305_s93_a_listed_file_opens_from_the_original", s93),
        ("shell::k0305_s94_two_files_of_one_name_are_told_apart_by_place", s94),
        ("shell::k0305_s95_an_original_that_is_gone_says_so", s95),
        ("shell::k0305_s96_a_list_of_an_earlier_version_shows_no_inner_path", s96),
        ("shell::k0305_s98_a_reopened_file_is_saved_to_the_original", s98),
        ("shell::k0305_s99_a_save_the_original_did_not_take_is_a_failure", s99),
        ("shell::k0305_w01_the_content_is_kept_before_the_original_is_touched", w01),
        ("shell::k0305_w02_a_failed_save_of_a_document_not_edited_asks_at_the_closing", w02),
        ("shell::k0305_w03_a_failed_save_under_a_name_keeps_the_document_where_it_was", w03),
        ("shell::k0305_w04_every_export_that_did_not_reach_the_user_says_so", w04),
        ("shell::k0305_w05_a_workbook_exported_to_a_name_without_an_extension_goes_to_the_chosen_file", w05),
        ("shell::k0305_w06_the_second_file_of_an_export_says_what_was_written", w06),
        ("shell::k0305_w07_a_working_copy_is_not_renamed", w07),
        ("shell::k0305_s01_s06_edits_are_there_after_the_app_was_ended_in_the_background", s01_s06),
        ("shell::k0305_s07_two_tabs_are_both_recovered", s07),
        ("shell::k0305_s08_s09_nothing_is_offered_for_what_is_saved_or_not_edited", s08_s09),
        ("shell::k0305_s10_a_recovered_document_is_kept_again", s10),
        ("shell::k0305_s11_what_is_typed_in_a_cell_is_kept", s11),
        ("shell::k0305_s12_going_and_coming_back_changes_nothing", s12),
        ("shell::k0305_s13_with_the_recovery_off_the_background_still_keeps", s13),
        ("shell::k0305_s14_the_copy_of_a_protected_file_is_protected", s14),
        ("shell::k0305_s15_a_copy_goes_with_the_save_or_the_refusal", s15),
        ("shell::k0305_s16_edits_taken_back_are_not_offered", s16),
        ("shell::k0305_s17_a_copy_cut_in_the_writing_is_not_offered", s17),
        ("shell::k0305_w08_a_recovered_document_is_not_closed_without_asking", w08),
        ("shell::k0305_w09_both_phones_hand_their_lifecycle_over", w09),
        ("shell::k0305_w10_the_start_window_of_the_file_menu_is_the_same_window_on_a_phone", w10),
        ("shell::k0305_w11_a_file_menu_line_over_the_menu_below_is_the_one_a_finger_runs", w11),
        ("shell::k0305_w12_back_ends_the_slide_show_only", w12),
        ("shell::k0305_s80_s89_the_keyboard_goes_when_a_slide_show_starts", s80_s89),
        ("shell::k0305_w13_the_start_window_has_no_help_button", w13),
        ("shell::k0305_w14_android_shows_no_command_that_starts_the_program_again", w14),
        ("shell::k0327_w19_a_slide_show_is_black_to_the_edges", w19),
        ("shell::k0327_w22_no_handles_over_a_slide_show", w22),
        ("shell::k0305_w23_the_title_and_the_buttons_of_a_dialog_can_be_pressed", w23),
        ("shell::k0327_w21_what_each_back_closes", w21),
        ("shell::phone_w24_the_autorecover_settings_have_no_folder", w24),
        ("shell::k0327_w20_the_buttons_of_the_recovered_file_are_in_a_phones_window", w20),
        ("shell::k0327_w18_a_phone_has_no_command_of_several_windows", w18),
        ("shell::k0305_w16_android_reads_the_licences_of_the_bundled_parts_in_about", w16),
        ("shell::k0305_w17_the_android_licence_list_has_every_kind_of_part_and_no_path", w17),
    ]
}

const KINDS: [(Kind, &str); 3] = [(Kind::Document, "test/editing/docx-report.docx"), (Kind::Workbook, "test/editing/xlsx-sales.xlsx"), (Kind::Presentation, "test/editing/pptx-plan.pptx")];

/// What the phone's side does with the next content it is given.
#[derive(Clone, Copy, PartialEq)]
enum Takes {
    All,
    /// It answers this, and the original keeps what it had.
    Nothing(&'static str),
    /// It answers this, and the original is cut.
    Half(&'static str),
}

struct State {
    /// The app's working copy -> the user's file.
    originals: RefCell<HashMap<PathBuf, PathBuf>>,
    takes: Cell<Takes>,
    /// What was given, and the recovery files there were at that moment.
    given: RefCell<Vec<(Vec<u8>, Vec<PathBuf>)>>,
}

/// An Android phone (or an iPhone): `Download`, `Documents`: the user's folders; `app/opened/<hash>`: the app's.
struct Phone {
    root: PathBuf,
    state: Rc<State>,
    before: AutoRecoverConfig,
    _originals: ForcedOriginals,
    _android: Option<ForcedAndroidOs>,
    _ios: Option<ForcedMobileOs>,
}

fn files_in(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).map(|all| all.map(|e| e.unwrap().path()).collect()).unwrap_or_default();
    files.sort();
    files
}

impl Phone {
    fn new(name: &str, android: bool) -> Self {
        let root = repo_root().join("target/scenario-input").join(format!("k0305-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["Download", "Documents", "app/opened", "recovery"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        let before = load_autorecover_config();
        save_autorecover_config(&AutoRecoverConfig { enabled: true, interval_minutes: 10, keep_last_unsaved: true, custom_location: Some(root.join("recovery")) });
        crate::shell::recent_files::reset_for_test();
        let state = Rc::new(State { originals: RefCell::default(), takes: Cell::new(Takes::All), given: RefCell::default() });
        let is_copy = |path: &Path| crate::shell::working_copy::is_copy_path(path, true);
        let (deliver, known, refresh, place) = (state.clone(), state.clone(), state.clone(), state.clone());
        let recovery = root.join("recovery");
        let originals = ForcedOriginals::new(Originals {
            deliver: Box::new(move |path, from| {
                let content = std::fs::read(from).unwrap();
                let Some(original) = deliver.originals.borrow().get(path).cloned() else { return if is_copy(path) { "lost" } else { "none" }.into() };
                deliver.given.borrow_mut().push((content.clone(), files_in(&recovery)));
                match deliver.takes.get() {
                    Takes::All => {
                        std::fs::write(original, content).unwrap(); // input-ok: the phone's side writes the original
                        String::new()
                    }
                    Takes::Nothing(answer) => answer.into(),
                    Takes::Half(answer) => {
                        std::fs::write(original, &content[..content.len() / 2]).unwrap(); // input-ok: the phone's side, cut
                        answer.into()
                    }
                }
            }),
            known: Box::new(move |path| known.originals.borrow().contains_key(path)),
            refresh: Box::new(move |path| match refresh.originals.borrow().get(path) {
                None if is_copy(path) => Err(()),
                None => Ok(false),
                Some(original) => {
                    let _ = std::fs::remove_file(path);
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::copy(original, path).map(|_| true).map_err(|_| ()) // input-ok: the phone's side makes the working copy
                }
            }),
            place: Box::new(move |path| place.originals.borrow().get(path).and_then(|o| o.parent()?.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
        });
        let (android, ios) = if android { (Some(ForcedAndroidOs::new()), None) } else { (None, Some(ForcedMobileOs::new())) };
        Self { root, state, before, _originals: originals, _android: android, _ios: ios }
    }

    /// The user's file `folder/name`, and the working copy the app is given for it.
    fn file(&self, folder: &str, name: &str) -> (PathBuf, PathBuf) {
        let original = self.root.join(folder).join(name);
        let copy = real(&self.root).join("app/opened").join(format!("{folder}-{}", name.replace('.', "-"))).join(name);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        self.state.originals.borrow_mut().insert(copy.clone(), original.clone());
        (original, copy)
    }

    /// A user's file with the content of `fixture`.
    fn file_of(&self, folder: &str, name: &str, fixture: &str) -> (PathBuf, PathBuf) {
        let (original, copy) = self.file(folder, name);
        std::fs::copy(repo_root().join(fixture), &original).unwrap();
        (original, copy)
    }

    fn takes(&self, takes: Takes) {
        self.state.takes.set(takes);
    }

    fn given(&self) -> usize {
        self.state.given.borrow().len()
    }

    fn recovery(&self) -> Vec<PathBuf> {
        files_in(&self.root.join("recovery"))
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        button_probe::answer_paths_with(None);
        save_autorecover_config(&self.before);
        crate::shell::recent_files::reset_for_test();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn name_of(kind: Kind, stem: &str) -> String {
    format!("{stem}.{}", match kind {
        Kind::Document => "docx",
        Kind::Workbook => "xlsx",
        _ => "pptx",
    })
}

fn edit(s: &mut Scenario, kind: Kind) {
    issue27_make_edit(s, kind);
    if kind == Kind::Workbook {
        s.key("enter");
    }
    s.settle();
}

fn new_edited(kind: Kind) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(kind, window, cx));
    s.settle();
    edit(&mut s, kind);
    s
}

/// `path` as the app names a file: the real path, without the `\\?\` Windows' `canonicalize` puts before it (the app's paths and its recent files do not have it, so a
/// working copy named with it is not found among the originals).
fn real(path: &Path) -> PathBuf {
    let real = std::fs::canonicalize(path).unwrap();
    real.to_str().and_then(|p| p.strip_prefix(r"\\?\")).map(PathBuf::from).unwrap_or(real)
}

/// The copy is opened as a row of the recent files opens it.
fn open(copy: &Path) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.open_path_or_raise(copy.to_path_buf(), window, cx));
    s.settle();
    s
}

fn save_as(s: &mut Scenario, to: &Path) {
    button_probe::answer_paths_with(Some(to.to_path_buf()));
    s.key("cmd-shift-s");
    s.settle();
    button_probe::answer_paths_with(None);
}

/// The lines of the start window with its recent files.
fn start_window_texts() -> Vec<String> {
    // (Before the window: a line it laid out once is kept, and is not laid out again.)
    forget_drawn_texts();
    let mut s = Scenario::start_view();
    s.wait(200);
    s.render_frame();
    s.settle();
    drawn_texts()
}

fn no_inner_path(texts: &[String], what: &str) {
    for text in texts {
        for inner in ["saf_save", "/data/", "cache", "opened", "app/", "scenario-input"] {
            assert!(!text.contains(inner), "{what}: {text:?} shows a place of the app's own");
        }
    }
}

/// The failure is told with `reason`, and nothing says it was saved.
fn told(s: &mut Scenario, reason: &str, what: &str) {
    let (title, message) = s.with(|e, _| e.alert.clone()).unwrap_or_else(|| panic!("{what}: no message box"));
    assert_eq!(title.to_string(), crate::shell::i18n::text("shell.save-failed.title").to_string(), "{what}");
    assert!(message.contains(crate::shell::i18n::text(reason).as_ref()), "{what}: the reason {reason}: {message:?}");
    no_inner_path(&[message.to_string()], what);
    let saved = crate::shell::i18n::text("_shell.saved").to_string();
    let status = s.with(|e, _| e.status.clone()).map(|t| t.to_string()).unwrap_or_default();
    assert!(!status.is_empty() && status != saved, "{what}: the status says {status:?}");
    no_inner_path(&[status], what);
    s.update(|e, _, cx| e.dismiss_alert(cx));
}

fn s90_s92() {
    for android in [true, false] {
        for (kind, _) in KINDS {
            let phone = Phone::new("s90", android);
            let (original, copy) = phone.file("Download", &name_of(kind, "Chosen"));
            let mut s = new_edited(kind);
            save_as(&mut s, &copy);
            assert_eq!(s.with(|e, _| e.alert.clone()), None, "{kind:?}");
            assert_eq!(std::fs::read(&original).unwrap(), std::fs::read(&copy).unwrap(), "{kind:?}: the user's file has what was saved");
            assert!(!s.with(|e, _| e.is_dirty()), "{kind:?}: saved");
            drop(s);
            let texts = start_window_texts();
            assert_eq!(texts.iter().filter(|t| **t == name_of(kind, "Chosen")).count(), 1, "{kind:?}: {texts:?}");
            assert!(texts.iter().any(|t| t == "Download"), "{kind:?}: the place is shown: {texts:?}");
            no_inner_path(&texts, "the start window");
        }
    }
}

fn s93() {
    for (kind, fixture) in KINDS {
        let phone = Phone::new("s93", true);
        let (original, copy) = phone.file_of("Download", &name_of(kind, "Kept"), fixture);
        // The working copy of an earlier run is not there, or holds something else.
        for left in [None, Some(b"old".as_slice())] {
            match left {
                None => drop(std::fs::remove_file(&copy)),
                Some(old) => std::fs::write(&copy, old).unwrap(),
            }
            let mut s = open(&copy);
            assert!(s.with(|e, _| e.has_document && e.alert.is_none()), "{kind:?}: opened");
            assert_eq!(std::fs::read(&copy).unwrap(), std::fs::read(&original).unwrap(), "{kind:?}: what opened is the original");
        }
    }
}

fn s94() {
    let phone = Phone::new("s94", true);
    let one = phone.file("Download", "Same.docx").1;
    let two = phone.file("Documents", "Same.docx").1;
    for copy in [&one, &two] {
        let mut s = new_edited(Kind::Document);
        save_as(&mut s, copy);
        assert_eq!(s.with(|e, _| e.alert.clone()), None);
    }
    assert_eq!(crate::shell::recent_files::load(), [two, one], "both are listed");
    let texts = start_window_texts();
    assert!(["Same.docx", "Download", "Documents"].iter().all(|t| texts.iter().any(|x| x == t)), "{texts:?}");
}

fn s95() {
    let phone = Phone::new("s95", true);
    let (original, copy) = phone.file_of("Download", "Gone.docx", KINDS[0].1);
    drop(open(&copy));
    std::fs::remove_file(&original).unwrap();
    std::fs::copy(repo_root().join(KINDS[0].1), &copy).unwrap();
    let mut s = open(&copy);
    assert!(!s.with(|e, _| e.has_document), "the old copy is not opened");
    let shown = s.with(|e, _| e.alert.clone()).expect("a message box").1.to_string();
    assert!(shown.contains(crate::shell::i18n::text("shell.open-original-unreadable").as_ref()), "{shown:?}");
    no_inner_path(&[shown], "the message");
}

fn s96() {
    let phone = Phone::new("s96", true);
    // Android's cache as an earlier version left it: the file is there, its original is not known.
    let old = real(&phone.root).join("cache/saf_save/1734940000000/Old.docx");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::copy(repo_root().join(KINDS[0].1), &old).unwrap();
    let known = phone.file_of("Download", "Known.docx", KINDS[0].1).1;
    crate::shell::recent_files::add(&old);
    crate::shell::recent_files::add(&known);
    let texts = start_window_texts();
    assert!(texts.iter().any(|t| t == "Old.docx") && texts.iter().any(|t| t == "Known.docx"), "{texts:?}");
    no_inner_path(&texts, "the start window");
    assert!(!open(&old).with(|e, _| e.has_document), "a copy whose original is not known is not opened as if it were the user's file");
    assert!(open(&known).with(|e, _| e.has_document));
}

fn s98() {
    for (kind, fixture) in KINDS {
        let phone = Phone::new("s98", true);
        let (original, copy) = phone.file_of("Download", &name_of(kind, "Back"), fixture);
        let before = std::fs::read(&original).unwrap();
        let mut s = open(&copy);
        edit(&mut s, kind);
        assert!(s.with(|e, _| e.is_dirty()));
        s.key("cmd-s");
        s.settle();
        assert_eq!(s.with(|e, _| e.alert.clone()), None, "{kind:?}");
        assert_eq!(phone.given(), 1, "{kind:?}: given once");
        let after = std::fs::read(&original).unwrap();
        assert!(after != before && after == std::fs::read(&copy).unwrap(), "{kind:?}: the original has the new content");
        assert!(!s.with(|e, _| e.is_dirty()), "{kind:?}: the mark is gone");
        assert_eq!(phone.recovery(), Vec::<PathBuf>::new(), "{kind:?}: no recovery copy is left");
    }
}

fn s99() {
    for android in [true, false] {
        for (kind, fixture) in KINDS {
            for (takes, reason) in [
                (Takes::Nothing("missing:untouched"), "file.original.missing"),
                (Takes::Nothing("denied:untouched"), "file.original.denied"),
                (Takes::Nothing("full:restored"), "file.original.restored"),
                (Takes::Half("incomplete:damaged"), "file.original.damaged"),
            ] {
                let what = format!("{kind:?} {reason}");
                let phone = Phone::new("s99", android);
                let (original, copy) = phone.file_of("Download", &name_of(kind, "Lost"), fixture);
                let mut s = open(&copy);
                edit(&mut s, kind);
                phone.takes(takes);
                s.key("cmd-s");
                s.settle();
                told(&mut s, reason, &what);
                assert!(s.with(|e, _| e.is_dirty() && e.has_document), "{what}: still not saved");
                assert_ne!(std::fs::read(&copy).unwrap(), phone.state.given.borrow()[0].0, "{what}: the working copy is not taken for the saved file");
                // The question at the closing.
                assert!(!s.simulate_window_should_close(), "{what}: the closing asks");
                s.update(|e, _, cx| e.close_save_confirm_dialog(cx));
                // Another name.
                phone.takes(Takes::All);
                let (other, chosen) = phone.file("Documents", &name_of(kind, "Other"));
                save_as(&mut s, &chosen);
                assert_eq!(s.with(|e, _| e.alert.clone()), None, "{what}: saved under another name");
                assert_eq!(std::fs::read(&other).unwrap(), std::fs::read(&chosen).unwrap(), "{what}");
                assert!(!s.with(|e, _| e.is_dirty()), "{what}");
                assert_eq!(phone.recovery(), Vec::<PathBuf>::new(), "{what}: the recovery copy goes with the save");
                drop(original);
            }
        }
    }
}

/// The new content is a recovery copy at the moment the original is opened (which empties it), and stays one after a failure: the app may end at any point.
fn w01() {
    for (kind, fixture) in KINDS {
        let phone = Phone::new("w01", true);
        let (_, copy) = phone.file_of("Download", &name_of(kind, "Kept"), fixture);
        let mut s = open(&copy);
        edit(&mut s, kind);
        phone.takes(Takes::Half("incomplete:damaged"));
        s.key("cmd-s");
        s.settle();
        let (content, at_that_moment) = phone.state.given.borrow()[0].clone();
        let kept = phone.recovery();
        assert_eq!((kept.len(), &at_that_moment), (1, &kept), "{kind:?}: there before the original was touched, and after the failure");
        assert_eq!(std::fs::read(&kept[0]).unwrap(), content, "{kind:?}: all that was to be saved");
        assert!(ibis_formats::open(content.as_slice()).is_ok(), "{kind:?}: a whole file");
        s.update(|e, _, cx| e.open_recover_unsaved(cx));
        assert!(s.with(|e, _| e.recover_unsaved.as_ref().unwrap().entries.iter().any(|e| e.path == kept[0])), "{kind:?}: the recovery lists it");
    }
}

fn w02() {
    let phone = Phone::new("w02", true);
    let (_, copy) = phone.file_of("Download", "Same.docx", KINDS[0].1);
    let mut s = open(&copy);
    assert!(!s.with(|e, _| e.is_dirty()));
    phone.takes(Takes::Half("incomplete:damaged"));
    s.key("cmd-s");
    s.settle();
    told(&mut s, "file.original.damaged", "a document not edited");
    assert!(s.with(|e, _| e.is_dirty()), "the user's file is cut: there is something to save");
}

fn w03() {
    for (kind, fixture) in KINDS {
        let phone = Phone::new("w03", true);
        let (_, copy) = phone.file_of("Download", &name_of(kind, "Own"), fixture);
        let (_, chosen) = phone.file("Documents", &name_of(kind, "New"));
        let mut s = open(&copy);
        edit(&mut s, kind);
        phone.takes(Takes::Nothing("full:restored"));
        save_as(&mut s, &chosen);
        told(&mut s, "file.original.full", "save as");
        assert_eq!(s.with(|e, _| e.path.clone()), Some(copy), "{kind:?}: the document is still the file it was");
        assert!(s.with(|e, _| e.is_dirty()), "{kind:?}");
        assert!(!crate::shell::recent_files::load().contains(&chosen), "{kind:?}: a file that was not written is not listed");
    }
}

fn w04() {
    type Export = fn(&mut Scenario);
    let ways: [(&str, Kind, &str, Export); 9] = [
        ("copy", Kind::Document, "docx", |s| s.update(|e, w, cx| e.save_copy(w, cx))),
        ("text", Kind::Document, "txt", |s| s.menu("docx.file.export.txt")),
        ("rtf", Kind::Document, "rtf", |s| s.menu("docx.file.export.rtf")),
        ("csv", Kind::Workbook, "csv", |s| s.menu("xlsx.export-csv")),
        ("csv sjis", Kind::Workbook, "csv", |s| s.menu("xlsx.export-csv-sjis")),
        ("ods", Kind::Workbook, "ods", |s| s.menu("xlsx.export-ods")),
        ("xls", Kind::Workbook, "xls", |s| s.menu("xlsx.export-xls")),
        ("xltx", Kind::Workbook, "xltx", |s| s.menu("xlsx.export-xltx")),
        ("odp", Kind::Presentation, "odp", |s| s.update(|e, w, cx| e.export_odp(w, cx))),
    ];
    for (way, kind, extension, export) in ways {
        let phone = Phone::new("w04", true);
        let fixture = KINDS.iter().find(|k| k.0 == kind).unwrap().1;
        let (_, copy) = phone.file_of("Download", &name_of(kind, "Source"), fixture);
        let (original, chosen) = phone.file("Documents", &format!("Out.{extension}"));
        let mut s = open(&copy);
        button_probe::answer_paths_with(Some(chosen.clone()));
        export(&mut s);
        s.settle();
        assert_eq!(s.with(|e, _| e.alert.clone()), None, "{way}: written");
        assert!(phone.given() == 1 && std::fs::metadata(&original).unwrap().len() > 0, "{way}: the user has the file");
        let status = s.with(|e, _| e.status.clone()).map(|t| t.to_string()).unwrap_or_default();
        no_inner_path(&[status], way);
        phone.takes(Takes::Nothing("denied:untouched"));
        export(&mut s);
        s.settle();
        told(&mut s, "file.original.denied", way);
        button_probe::answer_paths_with(None);
    }
}

fn w05() {
    let phone = Phone::new("w05", true);
    let (_, copy) = phone.file_of("Download", "Book.xlsx", KINDS[1].1);
    let (original, chosen) = phone.file("Documents", "Table");
    let mut s = open(&copy);
    button_probe::answer_paths_with(Some(chosen));
    s.menu("xlsx.export-csv");
    s.settle();
    assert_eq!(s.with(|e, _| e.alert.clone()), None);
    assert!(std::fs::metadata(&original).is_ok_and(|m| m.len() > 0), "the file the user chose has the table");
}

/// A15: on a phone only the file the user chose is theirs; a second one beside it is told of, with what was written.
fn w06() {
    let phone = Phone::new("w06", true);
    let (original, chosen) = phone.file("Download", "Pages-01.png");
    crate::shell::save::write_beside(None, &chosen, b"one").unwrap();
    assert_eq!(std::fs::read(original).unwrap(), b"one");
    let error = crate::shell::save::write_beside(Some(&chosen), &chosen.with_file_name("Pages-02.png"), b"two").unwrap_err();
    assert!(error.contains("Pages-01.png") && error.contains("Pages-02.png") && error.contains(crate::shell::i18n::text("file.only-one-file").as_ref()), "{error:?}");
    no_inner_path(&[error], "the message");
}

/// A16: the name of the working copy is not the original's: changing it leaves the user's file as it is and loses the way back to it.
fn w07() {
    let phone = Phone::new("w07", true);
    let (_, copy) = phone.file_of("Download", "Name.docx", KINDS[0].1);
    let mut s = open(&copy);
    let id = s.with(|e, _| e.active_document_id());
    let entries = s.update(|e, _, _| e.file_name_menu_entries_for_tab(id, false)).unwrap();
    for item in ["shell.file-name-menu.rename", "shell.file-name-menu.copy-path"] {
        assert!(crate::shell::scenario::find_item(&entries, item).unwrap().disabled, "{item}");
    }
}

// ---- A1: the app is ended in the background ----

/// The system puts the app in the background (what both entries of `ibis-office-app` call).
fn background(s: &mut Scenario) {
    s.with_app(|cx| crate::shell::lifecycle::on_phase(gpui_kit::gpui::AppLifecyclePhase::Background, cx));
    s.settle();
}

/// The app is ended with no closing, and started again.
fn started_again(s: Scenario) -> Scenario {
    drop(s);
    let mut s = Scenario::start_view();
    s.with_app(crate::shell::lifecycle::on_launch);
    s.settle();
    s
}

fn offered(s: &mut Scenario) -> usize {
    s.with(|e, _| e.recover_unsaved.as_ref().map_or(0, |p| p.entries.len()))
}

fn recover(s: &mut Scenario, index: usize) {
    s.update(|e, window, cx| e.open_recovered_entry(index, window, cx));
    s.settle();
}

fn write_in(s: &mut Scenario, kind: Kind, words: &'static str) {
    match kind {
        Kind::Workbook => {
            s.click_cell("A1");
            s.type_text(words);
            s.key("enter");
        }
        Kind::Document => {
            let (id, _) = s.paragraph(0);
            s.click_text(ibis_doc_model::FlowPos::new(id, 0));
            s.type_text(words);
        }
        _ => s.update(|e, _, cx| {
            let slide = e.current_slide;
            let id = e.document.ids().new_shape_id();
            let frame = ibis_doc_model::EmuRect::new(0, 0, 914_400, 914_400);
            e.execute(vec![ibis_doc_model::Command::InsertShape { slide, shapes: vec![(0, ibis_doc_model::Shape::text_box(id, frame, words))] }], cx);
        }),
    }
    s.settle();
}

fn has(s: &mut Scenario, words: &str) -> bool {
    s.with(|e, _| format!("{:?}", e.document.presentation()).contains(words))
}

fn new_with(kind: Kind, words: &'static str) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(kind, window, cx));
    s.settle();
    write_in(&mut s, kind, words);
    s
}

fn s01_s06() {
    for android in [true, false] {
        for (kind, fixture) in KINDS {
            for existing in [false, true] {
                let what = format!("{kind:?} android {android} existing {existing}");
                let phone = Phone::new("s01", android);
                let (original, copy) = phone.file_of("Download", &name_of(kind, "Mine"), fixture);
                let before = std::fs::read(&original).unwrap();
                let mut s = if existing { open(&copy) } else { new_with(kind, "KEEP0") };
                write_in(&mut s, kind, "KEEP1");
                background(&mut s);
                forget_drawn_texts();
                let mut s = started_again(s);
                assert_eq!(offered(&mut s), 1, "{what}: offered");
                s.render_frame();
                s.settle();
                let title = crate::shell::i18n::text("shell.autorecover.recover-title").to_string();
                assert!(drawn_texts().iter().any(|t| t.contains(&title)), "{what}: on the screen");
                recover(&mut s, 0);
                assert!(has(&mut s, "KEEP1"), "{what}: the last edit");
                assert!(s.with(|e, _| e.is_recovered && e.is_dirty() && e.path.is_none()), "{what}");
                assert_eq!(std::fs::read(&original).unwrap(), before, "{what}: the user's file is as it was");
            }
        }
    }
}

fn s07() {
    let phone = Phone::new("s07", true);
    let copy = phone.file_of("Download", "Second.xlsx", KINDS[1].1).1;
    let mut s = new_with(Kind::Document, "KEEP1");
    assert_eq!(crate::shell::working_copy::refresh_from_original(&copy), crate::shell::working_copy::Refresh::Made, "setup: the working copy is made, as every opening makes it");
    s.update(|e, window, cx| e.open_path_in_new_tab(copy, None, window, cx));
    // The file is read on another thread, which `settle` does not wait for.
    for _ in 0..200 {
        s.settle();
        if s.with(|e, _| e.has_document && !e.loading) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    write_in(&mut s, Kind::Workbook, "KEEP2");
    assert_eq!(s.with(|e, _| e.tabs.len()), 2);
    assert!(has(&mut s, "KEEP2"), "setup: the workbook took the typing: {:?}", s.with(|e, _| (e.status.clone(), e.alert.clone(), e.loading)));
    background(&mut s);
    let states: Vec<_> = s.with(|e, _| e.tabs.iter().map(|t| (t.format.kind(), t.document.is_dirty(), t.active_autorecover_file.clone())).collect());
    assert_eq!(phone.recovery().len(), 2, "{states:?} {:?}", s.with(|e, _| e.status.clone()));
    let mut s = started_again(s);
    assert_eq!(offered(&mut s), 2);
    recover(&mut s, 0);
    let first = has(&mut s, "KEEP1");
    assert!(first || has(&mut s, "KEEP2"));
    assert_eq!(offered(&mut s), 1, "the other one is still offered");
    recover(&mut s, 0);
    assert!(has(&mut s, if first { "KEEP2" } else { "KEEP1" }));
    assert_eq!((s.with(|e, _| e.tabs.len()), offered(&mut s)), (2, 0), "each in its tab");
    assert_eq!(phone.recovery().len(), 2, "both are kept until they are saved");
}

fn s08_s09() {
    for (kind, fixture) in KINDS {
        let phone = Phone::new("s08", true);
        let copy = phone.file_of("Download", &name_of(kind, "Still"), fixture).1;
        let mut s = open(&copy);
        background(&mut s);
        let mut s = started_again(s);
        assert_eq!((offered(&mut s), phone.recovery().len()), (0, 0), "{kind:?}: not edited");
        assert!(s.with(|e, _| e.recover_unsaved.is_none()), "{kind:?}: no panel");
        drop(s);
        let mut s = open(&copy);
        write_in(&mut s, kind, "KEEP1");
        background(&mut s);
        assert_eq!(phone.recovery().len(), 1, "{kind:?}");
        s.key("cmd-s");
        s.settle();
        background(&mut s);
        assert_eq!(phone.recovery().len(), 0, "{kind:?}: saved");
        let mut s = started_again(s);
        assert_eq!(offered(&mut s), 0, "{kind:?}: saved");
    }
}

fn s10() {
    for (kind, _) in KINDS {
        let phone = Phone::new("s10", true);
        let mut s = new_with(kind, "KEEP1");
        background(&mut s);
        let name = phone.recovery()[0].clone();
        for words in ["KEEP2", "KEEP3", "KEEP4"] {
            s = started_again(s);
            assert_eq!(offered(&mut s), 1, "{kind:?} {words}");
            recover(&mut s, 0);
            // (In a book of one cell the words take the place of those before.)
            write_in(&mut s, kind, words);
            background(&mut s);
            assert_eq!(phone.recovery(), [name.clone()], "{kind:?} {words}: one copy, under its first name");
        }
        let mut s = started_again(s);
        recover(&mut s, 0);
        assert!(has(&mut s, "KEEP4"), "{kind:?}");
    }
}

/// Gone to another app for a value: the typing goes on where it was, and is in the copy too, a formula that is not one yet as text.
fn s11() {
    for (typed, formula) in [("KEEP2", None), ("=SUM(", None), ("=1+", None), ("=1+2", Some("1+2"))] {
        let phone = Phone::new("s11", true);
        let mut s = new_with(Kind::Workbook, "KEEP1");
        s.click_cell("B2");
        s.type_text(typed);
        // (In a formula an arrow points at a cell, and writes its name.)
        if !typed.starts_with('=') {
            s.key("left");
        }
        let state = |s: &mut Scenario| s.with(|e, _| (e.cell_edit().map(|c| (c.text.clone(), c.caret, c.anchor)), e.document.undo_len(), e.alert.is_some(), e.status.clone()));
        let before = state(&mut s);
        background(&mut s);
        assert!(state(&mut s) == before, "{typed}: the typing, the caret and undo are as they were, and nothing is told");
        assert_eq!(phone.recovery().len(), 1, "{typed}");
        let mut s = started_again(s);
        recover(&mut s, 0);
        assert!(has(&mut s, "KEEP1"), "{typed}");
        let cell = s.with(|e, _| ibis_doc_model::sheet_calc::sheet_of_slide(e.slide()).unwrap().cell(1, 1).cloned()).unwrap();
        match formula {
            Some(f) => assert_eq!((cell.formula.as_deref(), cell.text.as_str()), (Some(f), "3"), "{typed}"),
            None => assert_eq!((cell.formula.as_deref(), cell.text.as_str()), (None, typed), "{typed}"),
        }
        drop(s);
        // Typed in a file with no other edit: kept too; taken back with Escape: no copy.
        let phone = Phone::new("s11", true);
        let copy = phone.file_of("Download", "Cell.xlsx", KINDS[1].1).1;
        let mut s = open(&copy);
        s.click_cell("B2");
        s.type_text(typed);
        background(&mut s);
        assert_eq!(phone.recovery().len(), 1, "{typed}: the only edit");
        s.key("escape");
        background(&mut s);
        assert_eq!(phone.recovery().len(), 0, "{typed}: taken back");
    }
    // A cell only opened for editing is no edit.
    let phone = Phone::new("s11", true);
    let copy = phone.file_of("Download", "Cell.xlsx", KINDS[1].1).1;
    let mut s = open(&copy);
    s.click_cell("A1");
    s.key("f2");
    background(&mut s);
    assert_eq!(phone.recovery().len(), 0);
}

fn s12() {
    for (kind, _) in KINDS {
        let phone = Phone::new("s12", true);
        let mut s = new_with(kind, "KEEP0");
        for words in ["KEEP1", "KEEP2", "KEEP3"] {
            write_in(&mut s, kind, words);
            let state = |s: &mut Scenario| s.with(|e, _| (e.document.undo_len(), e.selection.clone(), e.is_dirty(), e.has_document));
            let before = state(&mut s);
            background(&mut s);
            s.with_app(|cx| crate::shell::lifecycle::on_phase(gpui_kit::gpui::AppLifecyclePhase::Foreground, cx));
            s.settle();
            assert!(state(&mut s) == before, "{kind:?} {words}: as it was");
            assert_eq!((offered(&mut s), phone.recovery().len()), (0, 1), "{kind:?} {words}");
        }
        s.key("cmd-z");
        assert!(!has(&mut s, "KEEP3"), "{kind:?}: undo works");
        s.key("cmd-shift-z");
        background(&mut s);
        let mut s = started_again(s);
        recover(&mut s, 0);
        assert!(has(&mut s, "KEEP3"), "{kind:?}: the last edit");
    }
}

fn s13() {
    for (kind, _) in KINDS {
        let phone = Phone::new("s13", true);
        save_autorecover_config(&AutoRecoverConfig { enabled: false, interval_minutes: 10, keep_last_unsaved: true, custom_location: Some(phone.root.join("recovery")) });
        let mut s = new_with(kind, "KEEP1");
        let later = crate::clock::unix_millis() + 3_600_000;
        s.update(|e, _, cx| e.autorecover_tick_told(later, cx));
        assert_eq!(phone.recovery().len(), 0, "{kind:?}: the clock writes nothing");
        background(&mut s);
        let mut s = started_again(s);
        assert_eq!(offered(&mut s), 1, "{kind:?}");
        recover(&mut s, 0);
        assert!(has(&mut s, "KEEP1"), "{kind:?}");
        // Saved.
        let chosen = phone.file("Documents", &name_of(kind, "Saved")).1;
        save_as(&mut s, &chosen);
        assert_eq!(phone.recovery().len(), 0, "{kind:?}: saved");
        // Closed without saving.
        write_in(&mut s, kind, "KEEP2");
        background(&mut s);
        assert_eq!(phone.recovery().len(), 1, "{kind:?}");
        s.update(|e, window, cx| {
            e.preserve_or_cleanup_autorecover_on_discard();
            e.force_close_file(window, cx)
        });
        assert_eq!(phone.recovery().len(), 0, "{kind:?}: closed without saving");
        // The recovery is refused.
        drop(s);
        let mut s = new_with(kind, "KEEP3");
        background(&mut s);
        let mut s = started_again(s);
        recover(&mut s, 0);
        s.update(|e, _, cx| e.dismiss_recovery_banner(cx));
        background(&mut s);
        assert_eq!(phone.recovery().len(), 0, "{kind:?}: refused");
    }
}

fn s14() {
    for (kind, _) in KINDS {
        let phone = Phone::new("s14", true);
        let mut s = new_with(kind, "KEEP1");
        s.update(|e, _, _| e.protection_password = Some("sesame".into()));
        background(&mut s);
        let kept = phone.recovery();
        assert_eq!(kept.len(), 1, "{kind:?}");
        let bytes = std::fs::read(&kept[0]).unwrap();
        assert!(bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0]), "{kind:?}: a protected file, not a zip anyone reads");
        assert!(crate::shell::read_file::read_file(&kept[0]).is_err_and(|e| e == crate::shell::read_file::NEEDS_PASSWORD), "{kind:?}");
        let mut s = started_again(s);
        recover(&mut s, 0);
        assert!(s.with(|e, _| e.password_dialog.is_some() && !e.is_recovered), "{kind:?}: the password is asked for");
        s.update(|e, window, cx| e.give_password("sesame", window, cx));
        for _ in 0..100 {
            if s.with(|e, _| e.has_document && !e.loading) {
                break;
            }
            s.wait(50);
        }
        assert!(has(&mut s, "KEEP1"), "{kind:?}");
        assert!(s.with(|e, _| e.is_recovered && e.path.is_none() && e.protection_password.is_some()), "{kind:?}: the recovered work, still protected");
        assert!(crate::shell::recent_files::load().is_empty(), "{kind:?}: the copy is not a file to come back to");
        write_in(&mut s, kind, "KEEP2");
        background(&mut s);
        assert!(phone.recovery().iter().all(|p| std::fs::read(p).unwrap().starts_with(&[0xd0, 0xcf])), "{kind:?}: protected again");
        assert_eq!(phone.recovery().len(), 1, "{kind:?}");
    }
}

fn s15() {
    for (kind, _) in KINDS {
        let phone = Phone::new("s15", true);
        let other = phone.root.join("recovery/Other_autorecover_1.docx");
        std::fs::copy(repo_root().join(KINDS[0].1), &other).unwrap();
        for way in ["save", "recover and save", "delete"] {
            let mut s = new_with(kind, "KEEP1");
            background(&mut s);
            assert_eq!(phone.recovery().len(), 2, "{kind:?} {way}");
            if way != "save" {
                s = started_again(s);
                let index = s.with(|e, _| e.recover_unsaved.as_ref().unwrap().entries.iter().position(|e| e.path != other)).unwrap();
                if way == "delete" {
                    s.update(|e, _, cx| e.delete_recovered_entry(index, cx));
                } else {
                    recover(&mut s, index);
                    s.update(|e, window, cx| e.close_dialog(window, cx));
                }
            }
            if way != "delete" {
                let chosen = phone.file("Documents", &name_of(kind, "Kept")).1;
                save_as(&mut s, &chosen);
            }
            assert_eq!(phone.recovery(), [other.clone()], "{kind:?} {way}: its own copy goes, the other stays");
        }
    }
}

fn s16() {
    for (kind, _) in KINDS {
        let phone = Phone::new("s16", true);
        let copy = phone.file_of("Download", &name_of(kind, "Undone"), KINDS.iter().find(|k| k.0 == kind).unwrap().1).1;
        let mut s = open(&copy);
        write_in(&mut s, kind, "KEEP1");
        background(&mut s);
        assert_eq!(phone.recovery().len(), 1, "{kind:?}");
        for _ in 0..10 {
            if !s.with(|e, _| e.document.can_undo()) {
                break;
            }
            s.key("cmd-z");
        }
        background(&mut s);
        let mut s = started_again(s);
        assert_eq!((offered(&mut s), phone.recovery().len()), (0, 0), "{kind:?}: the edits taken back are not offered");
    }
}

fn s17() {
    let phone = Phone::new("s17", true);
    let whole = std::fs::read(repo_root().join(KINDS[0].1)).unwrap();
    let dir = phone.root.join("recovery");
    let good = dir.join("Mine_autorecover_1.docx");
    for (name, bytes) in [("Mine_autorecover_1.docx", &whole[..]), ("Mine_autorecover_2.docx", &whole[..whole.len() / 2]), ("Mine_autorecover_3.docx", &[]), (".Mine_autorecover_1.docx.ibis-saving", &whole[..9])] {
        std::fs::write(dir.join(name), bytes).unwrap(); // input-ok: what a run that was ended while it wrote leaves
    }
    let mut s = Scenario::start_view();
    s.with_app(crate::shell::lifecycle::on_launch);
    s.settle();
    assert_eq!(s.with(|e, _| e.recover_unsaved.as_ref().unwrap().entries.iter().map(|e| e.path.clone()).collect::<Vec<_>>()), [good.clone()], "only the whole one");
    recover(&mut s, 0);
    assert!(s.with(|e, _| e.is_recovered && e.has_document));
    assert_eq!(std::fs::read(good).unwrap(), whole);
}

/// A recovered document is work not saved yet: it was closed without a question, and its copy went with it.
fn w08() {
    let phone = Phone::new("w08", true);
    let mut s = new_with(Kind::Document, "KEEP1");
    background(&mut s);
    let mut s = started_again(s);
    recover(&mut s, 0);
    assert!(!s.simulate_window_should_close(), "asked");
    assert_eq!(phone.recovery().len(), 1);
}

/// The system's word reaches `shell::lifecycle` from both entries (only a phone runs them: read in the code).
fn w09() {
    let entry = std::fs::read_to_string(repo_root().join("crates/ibis-office-app/src/lib.rs")).unwrap();
    for start in ["mod android_entry", "mod ios_entry"] {
        let code = &entry[entry.find(start).unwrap()..];
        let code = &code[..code.find("\n}\n").unwrap()];
        for call in ["follow_lifecycle(", "lifecycle::on_launch("] {
            assert!(code.contains(call), "{start}: {call}");
        }
    }
    // (Not in the public tree: nothing to look at there.)
    let Some(manifest) = ibis_doc_model::test_fixture::app_text("apps/android/AndroidManifest.xml") else { return };
    let line = manifest.lines().find(|l| l.contains("configChanges")).unwrap();
    for change in ["fontScale", "locale", "layoutDirection", "orientation", "screenSize", "density", "uiMode"] {
        assert!(line.contains(change), "{change}: the activity is not made again for it");
    }
}

/// ファイル > スタートウィンドウ on a phone: the one window shows the start view (a second window closed Android's screen, A19), and edits not saved are asked about first.
fn w10() {
    for android in [true, false] {
        for (kind, fixture) in KINDS {
            let phone = Phone::new("w10", android);
            let copy = phone.file_of("Download", &name_of(kind, "Start"), fixture).1;
            let mut s = open(&copy);
            let start = |s: &mut Scenario| {
                s.menu("file.start-window");
                s.settle();
            };
            edit(&mut s, kind);
            start(&mut s);
            assert!(s.with(|e, _| e.save_confirm_dialog_open && e.has_document), "{kind:?}: asked first");
            s.update(|e, _, cx| e.close_save_confirm_dialog(cx));
            assert!(s.with(|e, _| e.is_dirty() && e.has_document), "{kind:?}: cancelled, the file as it was");
            s.key("cmd-s");
            s.settle();
            start(&mut s);
            assert!(!s.with(|e, _| e.has_document), "{kind:?}: the start view");
            assert_eq!(s.with_app(|cx| cx.windows().len()), 1, "{kind:?}: in the one window");
        }
        // The logo of a tablet's menu bar opens the start window too.
        let _probe = button_probe::Probe::new();
        let phone = Phone::new("w10-logo", android);
        let copy = phone.file_of("Download", "Logo.docx", KINDS[0].1).1;
        let mut s = open(&copy);
        s.size(1280., 800.);
        s.update(|_, _, cx| cx.notify());
        button_probe::click(&mut s, "editor-app-logo");
        s.settle();
        assert!(!s.with(|e, _| e.has_document), "the logo: the start view");
        assert_eq!(s.with_app(|cx| cx.windows().len()), 1, "the logo: in the one window");
    }
}

/// ファイル > 書き出し on a phone's narrow screen: its list lies over the menu, and a finger on 「PDF」 ran 「未保存の…の回復」 under it (A20, seen on a phone).
fn w11() {
    let _phone = Phone::new("w11", true);
    for (kind, fixture) in KINDS {
        let mut s = Scenario::open(fixture);
        s.use_test_clock();
        s.size(360., 760.);
        s.update(|e, _, _| e.set_touch_seen(true));
        s.settle();
        s.update(|e, w, cx| e.open_menu_at(0, w, cx));
        s.settle();
        let menu = s.with(|e, _| e.open_menu.as_ref().map(|m| m.popup_entity().clone())).expect("the menu is open");
        let rows = s.with_app(|cx| menu.read(cx).painted_rows());
        let (mut taps, mut opened) = (0, 0);
        for (row, _) in rows.iter().filter(|(_, submenu)| *submenu) {
            s.finger_tap((row.center().x.into(), row.center().y.into()));
            s.wait(350);
            // (A line that cannot be chosen now opens nothing: 「最近使ったファイル」 with no file.)
            let Some(front) = s.with_app(|cx| menu.read(cx).shown_submenu()) else { continue };
            opened += 1;
            let (lines, front_bounds, below) = s.with_app(|cx| (front.read(cx).painted_rows(), front.read(cx).painted_bounds(), menu.read(cx).painted_rows()));
            // A finger goes down on each line with one of the menu below under it: the submenu stays, and the menu below selects nothing. (It is taken away again: the line does not run.)
            for (line, _) in lines {
                // (The submenu may cover the right of the menu only: the middle of what the two share.)
                let at = point((front_bounds.left().max(row.left()) + front_bounds.right().min(row.right())) / 2., line.center().y);
                if !front_bounds.contains(&at) || !below.iter().any(|(b, submenu)| b.contains(&at) && !submenu) {
                    continue;
                }
                taps += 1;
                s.dispatch(vec![Scenario::finger_event(7, TouchPhase::Started, at)]);
                s.settle();
                assert!(s.with_app(|cx| menu.read(cx).shown_submenu()) == Some(front.clone()), "{kind:?}: the submenu is still there under the finger at {at:?}");
                s.dispatch(vec![Scenario::finger_event(7, TouchPhase::Cancelled, at)]);
                s.settle();
            }
            s.with_app(|cx| menu.update(cx, |m, cx| m.close_submenu(cx)));
            s.settle();
        }
        assert!(opened >= 2, "{kind:?}: setup: 新規作成 and 書き出し open under a finger ({opened} of {rows:?})");
        assert!(taps > 0, "{kind:?}: setup: a submenu lies over the menu at this width");
        s.update(|e, _, cx| e.close_menu(cx));
    }
}

/// Android's Back in a slide show ends the show; the next one leaves the file, asking about the edits (A21).
fn w12() {
    use crate::shell::back_button::BackOutcome::{Consumed, ReturnedToStart};
    let phone = Phone::new("w12", true);
    let copy = phone.file_of("Download", "Show.pptx", KINDS[2].1).1;
    let mut s = open(&copy);
    let back = |s: &mut Scenario| {
        let outcome = s.update(|e, w, cx| e.handle_back(w, cx));
        s.settle();
        outcome
    };
    let showing = |s: &mut Scenario| s.update(|e, _, _| e.slideshow_mut().is_some());
    edit(&mut s, Kind::Presentation);
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();
    assert!(showing(&mut s), "setup: the show is on");
    assert_eq!(back(&mut s), Consumed);
    assert!(!showing(&mut s) && s.with(|e, _| e.has_document && e.is_dirty() && !e.save_confirm_dialog_open), "the show only");
    assert_eq!(back(&mut s), Consumed);
    assert!(s.with(|e, _| e.save_confirm_dialog_open), "then the file, as without a show");
    s.update(|e, _, cx| e.close_save_confirm_dialog(cx));
    s.key("cmd-s");
    s.settle();
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();
    assert_eq!(back(&mut s), Consumed);
    assert_eq!(back(&mut s), ReturnedToStart);
}

/// The keyboard does not cover a slide show, what was typed stays, and it comes back with a tap on the text (A9).
fn s80_s89() {
    use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
    let _phone = Phone::new("s80", true);
    let keyboard = SoftKeyboard { height: 300., kind: KeyboardKind::Docked, duration: 0.25 };
    for start in ["slideshow.from-start", "slideshow.from-current", "the button"] {
        let mut s = Scenario::open("test/editing/pptx-plan.pptx");
        s.size(1000., 800.);
        s.update(|e, _, cx| {
            e.keyboard_closed = false;
            cx.notify();
        });
        s.double_click_shape(1);
        assert!(s.with(|e, _| e.text_editing().is_some()), "{start}: setup: the text is edited");
        s.key("end");
        s.type_text("KEEP");
        s.update(|e, _, cx| {
            e.soft_keyboard = keyboard;
            cx.notify();
        });
        s.settle();
        match start {
            "the button" => s.update(|e, w, cx| e.start_slideshow(w, cx)),
            id => s.menu(id),
        }
        s.settle();
        let check = |s: &mut Scenario, when: &str| {
            assert!(s.with(|e, _| !e.soft_keyboard.visible()), "{start}, {when}: the keyboard is put away");
            assert!(!s.update(|e, w, cx| e.accepts_text_now(w, cx)), "{start}, {when}: and is not asked for again");
        };
        assert!(s.update(|e, _, _| e.slideshow_mut().is_some()), "{start}: the show is on");
        check(&mut s, "at the start");
        s.finger_tap((500., 400.));
        s.settle();
        check(&mut s, "after a tap");
        s.key("escape");
        s.settle();
        assert!(s.update(|e, _, _| e.slideshow_mut().is_none()), "{start}: the show is over");
        let text = s.with(|e, _| e.presentation().slides[0].shapes[1].text_body().unwrap().text());
        assert!(text.ends_with("KEEP"), "{start}: what was typed stays: {text:?}");
        s.update(|e, w, cx| e.start_slideshow(w, cx));
        s.key("escape");
        s.key("cmd-z");
        assert_ne!(s.with(|e, _| e.presentation().slides[0].shapes[1].text_body().unwrap().text()), text, "{start}: and can be undone");
    }
}

/// The ? of the start window did nothing (A6).
fn w13() {
    let _probe = button_probe::Probe::new();
    for phone in [false, true] {
        let _os = phone.then(ForcedMobileOs::new);
        let mut s = Scenario::start_view();
        s.size(1000., 800.);
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(button_probe::all().iter().any(|id| id == "start-app-logo"), "setup: the start view is drawn");
        assert!(!button_probe::all().iter().any(|id| id == "help"), "phone {phone}: no ?");
    }
}

/// What needs a second run of the program (pictures, printing) is in no menu, no search and no key of Android; the PDF stays (A13). A computer has them all.
fn w14() {
    use crate::shell::chrome::{MenuEntry, NOT_ON_ANDROID};
    fn ids(entries: &[MenuEntry], out: &mut Vec<&'static str>) {
        for entry in entries {
            match entry {
                MenuEntry::Item(item) => out.push(item.id),
                MenuEntry::Submenu(sub) => {
                    out.push(sub.id);
                    ids(&sub.items, out);
                }
                _ => {}
            }
        }
    }
    let mut on_a_computer: Vec<&str> = Vec::new();
    for android in [false, true] {
        let _os = android.then(ForcedAndroidOs::new);
        for (kind, fixture) in KINDS {
            let mut s = Scenario::open(fixture);
            let shown = s.with(|e, _| {
                let mut out = Vec::new();
                for menus in [e.menus(), e.menu_bar_menus()] {
                    for (_, entries) in &menus.menus {
                        ids(entries, &mut out);
                    }
                }
                out.extend(e.command_search_items().iter().map(|i| i.id));
                out
            });
            assert!(shown.contains(&"file.export.pdf"), "{kind:?}, android {android}: the PDF is there");
            if android {
                let left: Vec<_> = NOT_ON_ANDROID.iter().filter(|id| shown.contains(id)).collect();
                assert!(left.is_empty(), "{kind:?}: {left:?} is shown on Android");
                let status = s.with(|e, _| e.status.clone());
                s.key("cmd-p");
                s.settle();
                assert_eq!(s.with(|e, _| e.status.clone()), status, "{kind:?}: ⌃P prints nothing");
            } else {
                on_a_computer.extend(shown);
            }
        }
    }
    for id in NOT_ON_ANDROID {
        assert!(on_a_computer.contains(id), "setup: {id} is a command of a computer");
    }
}

/// Android's About opens the licences of the bundled parts in the app (A22): the list is drawn from its head, scrolls, and Back goes to About, then out of it. The computers' packages have
/// the file beside the program, and no line of it in About.
fn w16() {
    let _probe = button_probe::Probe::new();
    for (phone, kind) in [(false, None), (true, None), (true, Some(Kind::Document)), (true, Some(Kind::Workbook)), (true, Some(Kind::Presentation))] {
        let _os = phone.then(ForcedAndroidOs::new);
        let mut s = Scenario::start_view();
        s.size(400., 800.);
        if let Some(kind) = kind {
            s.update(|e, w, cx| e.new_file(kind, w, cx));
        }
        s.update(|e, _, cx| e.show_about(cx));
        s.settle();
        assert_eq!(button_probe::all().iter().any(|id| id == "about-licenses"), phone, "{kind:?}: the line of About, phone {phone}");
        if !phone {
            continue;
        }
        // (Only what is laid out anew is in the record: the lines that come into sight.)
        forget_drawn_texts();
        button_probe::click(&mut s, "about-licenses");
        s.settle();
        let head = drawn_texts();
        assert!(head.iter().any(|t| t.contains("presetShapeDefinitions.xml")), "{kind:?}: the head of the list is drawn: {head:?}");
        assert!(head.len() < 400, "{kind:?}: only the lines in sight are laid out ({})", head.len());
        forget_drawn_texts();
        for _ in 0..20 {
            s.wheel((200., 400.), -300.);
        }
        s.settle();
        let below = drawn_texts();
        assert!(below.iter().any(|t| t.contains("crates.io") || t.contains("github.com")), "{kind:?}: it scrolls to the crates: {below:?}");
        s.key("escape");
        s.settle();
        assert_eq!(s.with(|e, _| e.interaction_layer()), crate::shell::dialog::InteractionLayer::About, "{kind:?}: back to About");
        s.key("escape");
        s.settle();
        assert_ne!(s.with(|e, _| e.interaction_layer()), crate::shell::dialog::InteractionLayer::About, "{kind:?}: and out of it");
    }
}

/// What `scripts/gen-web-licenses.py android` wrote (A22): the parts of the PDF made in the app (A13), the typefaces, icons and data in the program, the texts of the licences, and no path
/// of the machine that made it (A8).
fn w17() {
    let list = include_str!("../../../android/license.md");
    for row in ["| krilla | ", "| subsetter | ", "| gpui-pre-wgpu | ", "| Carlito | ", "| Material Symbols（Google） | ", "| Lucide | ", "| ECMA-376 presetShapeDefinitions.xml | "] {
        assert!(list.lines().any(|l| l.starts_with(row)), "a row of {row}");
    }
    for part in ["### Noto Sans Devanagari", "### Noto Sans Thai", "### Noto Sans Arabic", "### Noto Sans Hebrew", "SIL OPEN FONT LICENSE", "### Apache-2.0", "### MIT", "### MPL-2.0"] {
        assert!(list.contains(part), "{part}");
    }
    assert!(!list.contains("gen-web-licenses"), "how the file is made is not the reader's");
    for path in ["/Users/", "/home/", ":\\Users\\", ".cargo/registry"] {
        assert!(!list.contains(path), "a path of a machine: {path}");
    }
}

/// K0327: the commands of several windows are in no menu, search or key of a phone, and what is still asked for by an action opens no second window.
fn w18() {
    use crate::shell::chrome::{MenuEntry, NOT_IN_ONE_WINDOW};
    fn ids(entries: &[MenuEntry], out: &mut Vec<&'static str>) {
        for entry in entries {
            match entry {
                MenuEntry::Item(item) => out.push(item.id),
                MenuEntry::Submenu(sub) => {
                    out.push(sub.id);
                    ids(&sub.items, out);
                }
                _ => {}
            }
        }
    }
    let mut on_a_computer: Vec<&str> = Vec::new();
    for phone in ["", "android", "ios"] {
        let _android = (phone == "android").then(ForcedAndroidOs::new);
        let _ios = (phone == "ios").then(ForcedMobileOs::new);
        for (kind, fixture) in KINDS {
            let mut s = Scenario::open(fixture);
            let shown = s.with(|e, _| {
                let mut out = Vec::new();
                for menus in [e.menus(), e.menu_bar_menus()] {
                    for (_, entries) in &menus.menus {
                        ids(entries, &mut out);
                    }
                }
                out.extend(e.command_search_items().iter().map(|i| i.id));
                out
            });
            if phone.is_empty() {
                on_a_computer.extend(shown);
                continue;
            }
            let left: Vec<_> = NOT_IN_ONE_WINDOW.iter().filter(|id| shown.contains(id)).collect();
            assert!(left.is_empty(), "{kind:?}, {phone}: {left:?} is shown");
            let windows = s.with(|_, cx| cx.windows().len());
            s.key("cmd-shift-n");
            s.update(|e, _, cx| e.new_window(cx));
            s.update(|_, _, cx| crate::shell::app::open_window_with(cx, |e, window, cx| e.new_file(Kind::Workbook, window, cx)));
            s.settle();
            s.with(|e, cx| {
                assert_eq!(cx.windows().len(), windows, "{kind:?}, {phone}: no second window");
                assert_eq!((e.tab_count(), e.kind()), (2, Kind::Workbook), "{kind:?}, {phone}: what would be in another window is in another tab");
            });
        }
    }
    for id in NOT_IN_ONE_WINDOW {
        assert!(on_a_computer.contains(id), "setup: {id} is a command of a computer");
    }
}

/// K0327: the bands above and below a slide show are black, and the title row's colour again after it.
fn w19() {
    let _area = crate::shell::safe_area::ForcedSafeArea::new([0., 40., 0., 30.]);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1000., 800.);
    // (The middle of the band above, and of the one below.)
    let bands = |s: &mut Scenario| {
        let (w, raw) = s.picture();
        let h = raw.len() / 4 / w as usize;
        [20., 785.].map(|y: f32| {
            let i = ((h as f32 * y / 800.) as usize * w as usize + w as usize / 2) * 4;
            [raw[i], raw[i + 1], raw[i + 2]]
        })
    };
    let before = bands(&mut s);
    assert!(before.iter().flatten().all(|c| *c > 100), "setup: the bands are light in the light appearance: {before:?}");
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();
    s.screenshot("show");
    assert_eq!(bands(&mut s), [[0; 3]; 2], "black in the show");
    s.key("escape");
    s.settle();
    assert_eq!(bands(&mut s), before, "as before after the show");
}

/// A dialog's title with its x and its buttons are inside the window's safe area and above the soft keyboard (under the clock a press is the system's), and what is drawn there takes the press: a high
/// dialog (the list of the recovery) and one that fills the height (the field's), upright, on its side with a cutout, in a low window, with a keyboard and without, and when the safe area is told after
/// the dialog has opened.
fn w23() {
    use crate::docx::ext::*;
    use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
    use crate::shell::safe_area::ForcedSafeArea;
    let phone = Phone::new("w23", true);
    let _probe = button_probe::Probe::new();
    let copy = std::fs::read(repo_root().join(KINDS[0].1)).unwrap();
    for i in 0..12 {
        std::fs::write(phone.root.join(format!("recovery/Mine_autorecover_{i}.docx")), &copy).unwrap(); // input-ok: what a run that was ended left
    }
    let screens = [("upright", (411., 914.), [0., 50., 0., 24.], 300.), ("on its side", (914., 411.), [48., 24., 40., 20.], 180.), ("low", (800., 320.), [0., 24., 0., 0.], 120.)];
    for (what, (width, height), area, keyboard) in screens {
        for covered in [0., keyboard] {
            for list in [true, false] {
                for button in ["panel-close", if list { "dialog-cancel" } else { "close_field" }] {
                    let at = format!("{what}, keyboard {covered}, {}, {button}", if list { "the list" } else { "the field's" });
                    let mut s = Scenario::open(KINDS[0].1);
                    s.size(width, height);
                    s.update(|e, w, cx| {
                        e.set_touch_seen(true);
                        if list { e.open_recover_unsaved(cx) } else { e.open_field_panel(w, cx) }
                    });
                    s.settle();
                    // (Told only now, as a phone does.)
                    let _area = ForcedSafeArea::new(area);
                    s.update(|e, _, cx| {
                        e.soft_keyboard = if covered > 0. { SoftKeyboard { height: covered, kind: KeyboardKind::Docked, duration: 0.25 } } else { SoftKeyboard::HIDDEN };
                        cx.notify();
                    });
                    s.settle();
                    s.screenshot(&format!("{what}-{covered}-{list}"));
                    assert!(s.with(|e, _| e.dialog.active), "setup, {at}: the dialog is open");
                    let b = button_probe::bounds(button).unwrap_or_else(|| panic!("setup, {at}: the button is drawn"));
                    let (left, top, right, bottom) = (f32::from(b.left()), f32::from(b.top()), f32::from(b.right()), f32::from(b.bottom()));
                    assert!(left >= area[0] && top >= area[1] && right <= width - area[2] && bottom <= height - area[3] - covered, "{at}: {b:?} is in the part that takes a press");
                    s.tap(((left + right) / 2., (top + bottom) / 2.));
                    s.settle();
                    assert!(s.with(|e, _| e.recover_unsaved.is_none() && !e.dialog.active), "{at}: the press closes the dialog");
                }
            }
        }
    }
}

/// K0327: the handles of the text that was selected are not over a slide show.
fn w22() {
    let _phone = Phone::new("w22", true);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1000., 800.);
    s.double_click_shape(1);
    s.key("home");
    for _ in 0..4 {
        s.key("shift-right");
    }
    // (The mouse that opened the text turned the use of the window to a mouse: a finger again.)
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 2, "setup: the selected text has its handles");
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.is_touch_device()), "setup: still a finger's window");
    assert_eq!(s.with(|e, _| e.touch_text_handles().len()), 0, "no handle over the show");
}

/// K0327: the band over a recovered file keeps its buttons in a phone's window.
fn w20() {
    let _phone = Phone::new("w20", true);
    let _probe = button_probe::Probe::new();
    for width in [360., 411.] {
        for (kind, fixture) in KINDS {
            let mut s = Scenario::open(fixture);
            s.size(width, 800.);
            s.update(|e, _, cx| {
                e.set_touch_seen(true);
                e.is_recovered = true;
                cx.notify();
            });
            s.settle();
            s.screenshot(&format!("{kind:?}-{width}"));
            let b = button_probe::bounds("autorecover-banner-buttons").expect("setup: the band is shown");
            assert!(f32::from(b.origin.x) >= 0. && f32::from(b.right()) <= width, "{kind:?}, {width}: the buttons {b:?} are in the window");
        }
    }
}

/// The settings of the AutoRecover on a phone have no folder to choose (the app's own is the only one); a computer has it.
fn w24() {
    for phone in [false, true] {
        let _phone = phone.then(|| Phone::new("w24", true));
        let _probe = button_probe::Probe::new();
        let mut s = Scenario::open(KINDS[0].1);
        s.size(411., 900.);
        s.update(|e, w, cx| e.open_autorecover_settings(w, cx));
        s.settle();
        s.screenshot(if phone { "phone" } else { "computer" });
        assert!(button_probe::bounds("autorecover-now").is_some(), "setup: the settings are open");
        assert_eq!(button_probe::bounds("autorecover-reset").is_some(), !phone, "the folder's button (a phone: {phone})");
    }
}

/// K0327: what the first and the next Back close, while a text is typed, while an input method composes, with a dialog and in a slide show: one thing a press, and nothing typed is lost. Escape
/// (a hardware keyboard's) never leaves the file.
fn w21() {
    use crate::shell::back_button::BackOutcome::Consumed;
    use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard};
    let _phone = Phone::new("w21", true);
    let keyboard = SoftKeyboard { height: 300., kind: KeyboardKind::Docked, duration: 0.25 };
    let back = |s: &mut Scenario| {
        let outcome = s.update(|e, w, cx| e.handle_back(w, cx));
        s.settle();
        outcome
    };
    let raise = |s: &mut Scenario| {
        s.update(|e, _, cx| {
            e.soft_keyboard = keyboard;
            e.keyboard_closed = false;
            cx.notify();
        });
        s.settle();
    };
    let type_in = |s: &mut Scenario, kind: Kind| {
        if kind == Kind::Presentation {
            s.double_click_shape(1);
            s.key("end");
            s.type_text("a");
        } else {
            issue27_make_edit(s, kind);
        }
    };
    let asks = |s: &mut Scenario| s.with(|e, _| e.has_document && e.save_confirm_dialog_open);
    let kept = |s: &mut Scenario, kind: Kind, what: &str| {
        s.update(|e, _, cx| e.close_save_confirm_dialog(cx));
        s.settle();
        let text = match kind {
            Kind::Workbook => {
                // (A cell still being edited is entered; one that was is only left.)
                s.key("enter");
                s.shown("A1")
            }
            Kind::Presentation => s.with(|e, _| e.presentation().slides[0].shapes[1].text_body().unwrap().text()),
            _ => s.paragraph(0).1,
        };
        assert!(text.contains(what), "{kind:?}: {what} is kept: {text:?}");
    };
    for (kind, fixture) in KINDS {
        let open = |what: &str| {
            let mut s = Scenario::open(fixture);
            s.size(1000., 800.);
            s.update(|e, _, cx| {
                e.set_touch_seen(true);
                cx.notify();
            });
            assert!(s.with(|e, _| e.has_document), "{kind:?}, {what}");
            s
        };
        // A text is typed: the keyboard, then the file (which asks).
        let mut s = open("typing");
        type_in(&mut s, kind);
        raise(&mut s);
        assert_eq!(back(&mut s), Consumed);
        assert!(s.with(|e, _| e.has_document && !e.soft_keyboard.visible() && !e.save_confirm_dialog_open), "{kind:?}, typing, 1: the keyboard only");
        assert_eq!(back(&mut s), Consumed);
        assert!(asks(&mut s), "{kind:?}, typing, 2: the file, which asks");
        kept(&mut s, kind, "a");
        drop(s);
        // An input method composes: what is composed becomes the text and the keyboard goes; then the file.
        let mut s = open("composing");
        type_in(&mut s, kind);
        raise(&mut s);
        s.ime_compose("かな");
        assert_eq!(back(&mut s), Consumed);
        assert!(s.with(|e, _| e.has_document && !e.soft_keyboard.visible() && !e.save_confirm_dialog_open), "{kind:?}, composing, 1: the keyboard only");
        assert_eq!(back(&mut s), Consumed);
        assert!(asks(&mut s), "{kind:?}, composing, 2: the file, which asks");
        kept(&mut s, kind, "かな");
        drop(s);
        // A dialog with its keyboard: the keyboard, the dialog, the file.
        let mut s = open("dialog");
        edit(&mut s, kind);
        s.update(|e, w, cx| e.open_zoom_dialog(w, cx));
        s.settle();
        raise(&mut s);
        assert_eq!(back(&mut s), Consumed);
        assert!(s.with(|e, _| e.zoom_dialog_open && !e.soft_keyboard.visible()), "{kind:?}, dialog, 1: its keyboard only");
        assert_eq!(back(&mut s), Consumed);
        assert!(s.with(|e, _| !e.zoom_dialog_open && e.has_document && !e.save_confirm_dialog_open), "{kind:?}, dialog, 2: the dialog only");
        assert_eq!(back(&mut s), Consumed);
        assert!(asks(&mut s), "{kind:?}, dialog, 3: the file, which asks");
        drop(s);
        // Escape, however often, leaves the file open and asks nothing.
        let mut s = open("escape");
        type_in(&mut s, kind);
        for _ in 0..4 {
            s.key("escape");
            s.settle();
        }
        assert!(s.with(|e, _| e.has_document && !e.save_confirm_dialog_open), "{kind:?}: Escape is not Back");
    }
}
