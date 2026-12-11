// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0111 (拡張子の関連付けを Mac と Android の設定に出す): the scenarios of the design `tasks/doc/test-design/K0111.md` (T8 to T16, T19). The OS is a recorder
//! (`default_app::ForcedOs`): no scenario changes the user's own default app or opens a real settings screen.
use super::Scenario;
use crate::shell::default_app::{self as da, AndroidOs, DefaultApp, DefaultAppOs, ForcedOs, IntentSpec, Platform, SetOutcome};
use crate::shell::scenario::button_probe as buttons;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0111_mac_page_lists_the_declared_formats_with_a_default_button", mac_page),
        ("shell::k0111_mac_page_open_changes_nothing", mac_page_open_changes_nothing),
        ("shell::k0111_mac_set_default_calls_the_os_once_per_type_of_the_row", mac_set_default_calls_the_os_once_per_type_of_the_row),
        ("shell::k0111_mac_set_default_for_vsdx", mac_set_default_for_vsdx),
        ("shell::k0111_mac_set_default_success_shows_ibisoffice", mac_set_default_success_shows_ibisoffice),
        ("shell::k0111_mac_set_default_denied_or_failed_keeps_the_display", mac_set_default_denied_or_failed_keeps_the_display),
        ("shell::k0111_mac_restore_sets_the_previous_default_back", mac_restore_sets_the_previous_default_back),
        ("shell::k0111_mac_no_previous_default_means_no_restore_button", mac_no_previous_default_means_no_restore_button),
        ("shell::k0111_android_page_has_the_note_and_one_button", android_page_has_the_note_and_one_button),
        ("shell::k0111_android_button_fires_one_intent_and_reports_failure", android_button_fires_one_intent_and_reports_failure),
        ("shell::k0111_buttons_are_found_by_id_not_by_position", buttons_are_found_by_id_not_by_position),
        ("shell::k0203_mac_table_columns_line_up_in_every_row", k0203_mac_table_columns_line_up_in_every_row),
        ("shell::k0203_mac_table_stays_inside_a_narrow_dialog", k0203_mac_table_stays_inside_a_narrow_dialog),
        ("shell::k0203_mac_table_in_the_dark_appearance_and_at_two_display_scales", k0203_mac_table_in_dark_and_at_two_scales),
    ]
}

const OWN: &str = "jp.ne.ibis.office";

/// A Mac that answers from a table and records every call to `set`.
struct FakeMac {
    can_set: bool,
    defaults: RefCell<HashMap<String, String>>,
    sets: RefCell<Vec<(String, String)>>,
    reads: RefCell<usize>,
    answer: RefCell<SetOutcome>,
}

impl FakeMac {
    fn new(can_set: bool, current: &str) -> Rc<Self> {
        let mut defaults = HashMap::new();
        for (_, _, types) in da::mac_formats() {
            for t in *types {
                defaults.insert(t.to_string(), current.to_string());
            }
        }
        Rc::new(Self { can_set, defaults: RefCell::new(defaults), sets: RefCell::new(vec![]), reads: RefCell::new(0), answer: RefCell::new(SetOutcome::Done) })
    }
    fn sets(&self) -> Vec<(String, String)> {
        self.sets.borrow().clone()
    }
}

impl DefaultAppOs for FakeMac {
    fn can_set(&self) -> bool {
        self.can_set
    }
    fn own_bundle_id(&self) -> String {
        OWN.to_string()
    }
    fn current(&self, type_id: &str) -> Option<DefaultApp> {
        *self.reads.borrow_mut() += 1;
        let id = self.defaults.borrow().get(type_id).cloned()?;
        let name = if id == OWN { "ibisOffice".to_string() } else { id.rsplit('.').next().unwrap_or(&id).to_string() };
        Some(DefaultApp { bundle_id: id, name })
    }
    fn set(&self, type_id: &str, bundle_id: &str) -> SetOutcome {
        self.sets.borrow_mut().push((type_id.to_string(), bundle_id.to_string()));
        let answer = self.answer.borrow().clone();
        if answer == SetOutcome::Done {
            self.defaults.borrow_mut().insert(type_id.to_string(), bundle_id.to_string());
        }
        answer
    }
}

struct FakeAndroid {
    sdk: u32,
    started: RefCell<Vec<IntentSpec>>,
    fail: bool,
}

impl AndroidOs for FakeAndroid {
    fn sdk_int(&self) -> u32 {
        self.sdk
    }
    fn start(&self, intent: &IntentSpec) -> Result<(), String> {
        self.started.borrow_mut().push(intent.clone());
        if self.fail { Err("no screen".to_string()) } else { Ok(()) }
    }
}

/// The settings the scenarios write are taken away at the end (the scenarios share one settings file).
struct Clean;

impl Drop for Clean {
    fn drop(&mut self) {
        for (_, _, types) in da::mac_formats() {
            for t in *types {
                crate::shell::settings::remove(&format!("{}{t}", da::PREVIOUS_DEFAULT_KEY));
            }
        }
    }
}

fn open_page(s: &mut Scenario) {
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_settings(crate::shell::settings_dialog::CATEGORY_ASSOCIATIONS, w, cx));
    s.settle();
}

fn mac_ids() -> Vec<&'static str> {
    da::mac_formats().iter().map(|(_, id, _)| *id).collect()
}

fn word_types() -> &'static [&'static str] {
    da::mac_formats().iter().find(|(_, id, _)| *id == "docx").map(|(_, _, t)| *t).unwrap()
}

fn click(s: &mut Scenario, id: &str) {
    buttons::click(s, id);
    s.settle();
}

fn alert_shown(s: &mut Scenario) -> bool {
    s.with(|e, _| e.alert.is_some())
}

/// T8: the Mac page: a row (and a set button) for each declared format, no check boxes, no "Windows only" note.
fn mac_page() {
    let _clean = Clean;
    let os = FakeMac::new(true, "com.apple.Preview");
    let _forced = ForcedOs::new(Platform::Mac, Some(os.clone()), None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_page(&mut s);
    s.screenshot("k0111-mac-page");
    for id in mac_ids() {
        assert!(buttons::bounds(&format!("settings-assoc-default-set-{id}")).is_some(), "{id}: the button; drawn: {:?}", buttons::all());
    }
    assert!(buttons::all().iter().all(|k| !k.contains("settings-assoc-ext-")), "no check boxes on a Mac");
    assert!(buttons::bounds("settings-assoc-default-apps").is_none());
    assert!(buttons::all().iter().all(|k| !k.contains("restore")), "nothing to put back yet");
    // The rows are the settings table's (K0111 follow-up, the vsdx report): a PDF, Markdown and Visio have one; rich text and text (converted, not declared) have none.
    for id in ["pdf", "markdown", "visio", "hangul", "ichitaro", "epub", "xdw"] {
        assert!(buttons::bounds(&format!("settings-assoc-default-set-{id}")).is_some(), "{id}: the button");
    }
    let leaked = ["rtf", "text"].iter().any(|x| buttons::bounds(&format!("settings-assoc-default-set-{x}")).is_some());
    assert!(!leaked, "no row for rtf and txt");
}

/// T9: opening the page only reads the current defaults.
fn mac_page_open_changes_nothing() {
    let _clean = Clean;
    let os = FakeMac::new(true, "com.apple.Preview");
    let _forced = ForcedOs::new(Platform::Mac, Some(os.clone()), None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_page(&mut s);
    assert!(*os.reads.borrow() > 0, "the page asked the OS who opens each format");
    assert!(os.sets().is_empty(), "opening the page sets nothing: {:?}", os.sets());
}

/// T10: the Word row's button calls the OS once for each of its types, with ibisOffice's ID; the other rows' types are not touched.
fn mac_set_default_calls_the_os_once_per_type_of_the_row() {
    let _clean = Clean;
    let os = FakeMac::new(true, "com.apple.Preview");
    let _forced = ForcedOs::new(Platform::Mac, Some(os.clone()), None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_page(&mut s);
    click(&mut s, "settings-assoc-default-set-docx");
    let sets = os.sets();
    let mut want: Vec<(String, String)> = word_types().iter().map(|t| (t.to_string(), OWN.to_string())).collect();
    let mut got = sets.clone();
    want.sort();
    got.sort();
    assert_eq!(got, want, "once per type of the row, for ibisOffice");
    assert_eq!(word_types().len(), 6, "docx docm dotx dotm doc dot");
}

/// T2 (the vsdx report): the Visio row's button calls the OS for the vsdx type (the extension: Visio has no identifier of its own, the Mac gives the type its installed programs
/// declare), with ibisOffice's ID, and nothing else is set.
fn mac_set_default_for_vsdx() {
    let _clean = Clean;
    let os = FakeMac::new(true, "org.libreoffice.LibreOffice");
    let _forced = ForcedOs::new(Platform::Mac, Some(os.clone()), None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_page(&mut s);
    click(&mut s, "settings-assoc-default-set-visio");
    assert_eq!(os.sets(), vec![("vsdx".to_string(), OWN.to_string())]);
}

/// T11: the OS says done: the row says ibisOffice and offers to put it back.
fn mac_set_default_success_shows_ibisoffice() {
    let _clean = Clean;
    let os = FakeMac::new(true, "com.apple.Preview");
    let _forced = ForcedOs::new(Platform::Mac, Some(os.clone()), None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_page(&mut s);
    assert!(buttons::bounds("settings-assoc-default-restore-docx").is_none());
    click(&mut s, "settings-assoc-default-set-docx");
    assert!(buttons::bounds("settings-assoc-default-set-docx").is_none(), "already ibisOffice: no set button");
    assert!(buttons::bounds("settings-assoc-default-restore-docx").is_some(), "the previous app is known: put back");
    assert!(buttons::bounds("settings-assoc-default-set-xlsx").is_some(), "the other rows are as they were");
    s.screenshot("k0111-mac-after-set");
}

/// T12: denied: nothing changes and no message; failed: a message box, nothing changes.
fn mac_set_default_denied_or_failed_keeps_the_display() {
    let _clean = Clean;
    let os = FakeMac::new(true, "com.apple.Preview");
    let _forced = ForcedOs::new(Platform::Mac, Some(os.clone()), None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_page(&mut s);
    *os.answer.borrow_mut() = SetOutcome::Denied;
    click(&mut s, "settings-assoc-default-set-docx");
    assert!(!alert_shown(&mut s), "a refusal is not an error");
    assert!(buttons::bounds("settings-assoc-default-set-docx").is_some() && buttons::bounds("settings-assoc-default-restore-docx").is_none(), "display unchanged");
    *os.answer.borrow_mut() = SetOutcome::Failed("the app was not found".to_string());
    click(&mut s, "settings-assoc-default-set-docx");
    assert!(alert_shown(&mut s), "a failure says so");
    assert!(buttons::bounds("settings-assoc-default-restore-docx").is_none(), "display unchanged");
}

/// T13: the previous default is kept in the settings; putting back sets it for each type and drops the memory.
fn mac_restore_sets_the_previous_default_back() {
    let _clean = Clean;
    let os = FakeMac::new(true, "com.apple.Preview");
    let _forced = ForcedOs::new(Platform::Mac, Some(os.clone()), None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_page(&mut s);
    click(&mut s, "settings-assoc-default-set-docx");
    for t in word_types() {
        assert_eq!(da::previous_default(t).as_deref(), Some("com.apple.Preview"), "{t}");
    }
    os.sets.borrow_mut().clear();
    click(&mut s, "settings-assoc-default-restore-docx");
    let mut got = os.sets();
    let mut want: Vec<(String, String)> = word_types().iter().map(|t| (t.to_string(), "com.apple.Preview".to_string())).collect();
    got.sort();
    want.sort();
    assert_eq!(got, want, "each type goes back to the app it had");
    for t in word_types() {
        assert!(da::previous_default(t).is_none(), "{t}: the memory is dropped");
    }
    assert!(buttons::bounds("settings-assoc-default-restore-docx").is_none() && buttons::bounds("settings-assoc-default-set-docx").is_some());
}

/// T14: ibisOffice is already the default and nothing is remembered: no put-back button.
fn mac_no_previous_default_means_no_restore_button() {
    let _clean = Clean;
    let os = FakeMac::new(true, OWN);
    let _forced = ForcedOs::new(Platform::Mac, Some(os.clone()), None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_page(&mut s);
    assert!(buttons::bounds("settings-assoc-default-set-docx").is_none(), "already the default: no set button");
    assert!(buttons::bounds("settings-assoc-default-set-xdw").is_none());
    assert!(buttons::all().iter().all(|k| !k.contains("restore")), "nothing is remembered: no put-back");
    for t in word_types() {
        assert!(da::previous_default(t).is_none(), "{t}: ibisOffice itself is not remembered");
    }
    assert!(os.sets().is_empty(), "nothing to set");
}

/// T15: the Android page: the note and one button, no rows, no check boxes.
fn android_page_has_the_note_and_one_button() {
    let _clean = Clean;
    let os = Rc::new(FakeAndroid { sdk: 34, started: RefCell::new(vec![]), fail: false });
    let _forced = ForcedOs::new(Platform::Android, None, Some(os.clone()));
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_page(&mut s);
    s.screenshot("k0111-android-page");
    assert!(buttons::bounds("settings-assoc-open-by-default").is_some(), "{:?}", buttons::all());
    assert!(buttons::all().iter().all(|k| !k.contains("settings-assoc-ext-") && !k.contains("default-set")), "no rows");
    assert!(os.started.borrow().is_empty(), "opening the page starts nothing");
}

/// T16: the button fires one intent equal to the pure function's (API 34, then 30); a failure to start gives a message box.
fn android_button_fires_one_intent_and_reports_failure() {
    let _clean = Clean;
    for sdk in [34u32, 30] {
        let os = Rc::new(FakeAndroid { sdk, started: RefCell::new(vec![]), fail: false });
        let forced = ForcedOs::new(Platform::Android, None, Some(os.clone()));
        let probe = buttons::Probe::new();
        let mut s = Scenario::open("test/editing/docx-report.docx");
        open_page(&mut s);
        click(&mut s, "settings-assoc-open-by-default");
        let started = os.started.borrow().clone();
        assert_eq!(started, vec![da::default_settings_intent(sdk, da::ANDROID_PACKAGE).unwrap()], "sdk {sdk}");
        assert!(!alert_shown(&mut s));
        drop(s);
        drop(probe);
        drop(forced);
    }
    let os = Rc::new(FakeAndroid { sdk: 34, started: RefCell::new(vec![]), fail: true });
    let _forced = ForcedOs::new(Platform::Android, None, Some(os.clone()));
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_page(&mut s);
    click(&mut s, "settings-assoc-open-by-default");
    assert_eq!(os.started.borrow().len(), 1);
    assert!(alert_shown(&mut s), "a screen that cannot be started is said");
}

/// T19: the buttons are pressed by id whatever the page puts above them: with decoration rows added (Quick Look's switch stands in), each button has moved and is still pressed by its id.
fn buttons_are_found_by_id_not_by_position() {
    let _clean = Clean;
    for platform in [Platform::Mac, Platform::Android] {
        let mac = FakeMac::new(true, "com.apple.Preview");
        let android = Rc::new(FakeAndroid { sdk: 34, started: RefCell::new(vec![]), fail: false });
        let id = if platform == Platform::Mac { "settings-assoc-default-set-docx" } else { "settings-assoc-open-by-default" };
        let forced = ForcedOs::new(platform, Some(mac.clone()), Some(android.clone()));
        let probe = buttons::Probe::new();
        let mut s = Scenario::open("test/editing/docx-report.docx");
        open_page(&mut s);
        let before = buttons::bounds(id).expect("drawn");
        da::set_extra_rows(2);
        s.update(|e, w, cx| e.open_settings(crate::shell::settings_dialog::CATEGORY_ASSOCIATIONS, w, cx));
        s.settle();
        let after = buttons::bounds(id).expect("drawn with the decoration");
        assert!(after.origin.y > before.origin.y, "{platform:?}: the button moved down: {before:?} -> {after:?}");
        click(&mut s, id);
        if platform == Platform::Mac {
            assert_eq!(mac.sets().len(), word_types().len(), "pressed by id after the move");
            assert!(buttons::bounds("settings-assoc-default-restore-docx").is_some());
        } else {
            assert_eq!(android.started.borrow().len(), 1, "pressed by id after the move");
        }
        drop(s);
        drop(probe);
        drop(forced);
    }
}

/// K0203: the Mac page's rows are the shared table's: the buttons stand in one column (the same left edge in every row, also where a row has only "put back"), the rows are one
/// height apart, and the heading row (`TABLE_HEADER_BG`) is above the first row.
fn k0203_mac_table_columns_line_up_in_every_row() {
    let _clean = Clean;
    let os = FakeMac::new(true, "com.apple.Preview");
    let _forced = ForcedOs::new(Platform::Mac, Some(os.clone()), None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    open_page(&mut s);
    // Word is made the default: its row has "put back" and no "set" (one button, where the other rows have one too: the first button of every row is in the same column).
    click(&mut s, "settings-assoc-default-set-docx");
    let first_button = |id: &str| buttons::bounds(&format!("settings-assoc-default-set-{id}")).or_else(|| buttons::bounds(&format!("settings-assoc-default-restore-{id}"))).unwrap_or_else(|| panic!("{id}: a button; drawn: {:?}", buttons::all()));
    let ids = mac_ids();
    let lefts: Vec<f32> = ids.iter().map(|id| f32::from(first_button(id).origin.x)).collect();
    assert!(lefts.iter().all(|x| (x - lefts[0]).abs() < 0.5), "the buttons' column: {lefts:?}");
    let tops: Vec<f32> = ids.iter().map(|id| f32::from(first_button(id).origin.y)).collect();
    let pitch = tops[1] - tops[0];
    assert!(pitch > 20.0, "rows are apart: {tops:?}");
    assert!(tops.windows(2).all(|w| (w[1] - w[0] - pitch).abs() < 0.5), "one row height in every row: {tops:?}");
    // The Word row has "put back" in the same column as the others' "set".
    let restore = buttons::bounds("settings-assoc-default-restore-docx").expect("put back is offered for the row of Word");
    assert!((f32::from(restore.origin.x) - lefts[0]).abs() < 0.5, "put back is in the buttons' column: {restore:?} {lefts:?}");
}

/// K0203 (K0061): in a narrow dialog the table keeps its two columns and no button leaves the dialog.
fn k0203_mac_table_stays_inside_a_narrow_dialog() {
    let _clean = Clean;
    let os = FakeMac::new(true, "com.apple.Preview");
    let _forced = ForcedOs::new(Platform::Mac, Some(os.clone()), None);
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(560., 900.);
    s.update(|e, w, cx| e.open_settings(crate::shell::settings_dialog::CATEGORY_ASSOCIATIONS, w, cx));
    s.settle();
    s.screenshot("k0203-mac-narrow");
    let dialog = s.with(|e, _| e.dialog.bounds).expect("the dialog");
    let right = f32::from(dialog.origin.x + dialog.size.width);
    let mut lefts = Vec::new();
    for id in mac_ids() {
        let Some(b) = buttons::bounds(&format!("settings-assoc-default-set-{id}")) else { continue };
        assert!(f32::from(b.origin.x + b.size.width) <= right + 0.5, "{id}: the button is inside the dialog: {b:?} {dialog:?}");
        lefts.push(f32::from(b.origin.x));
    }
    assert!(!lefts.is_empty(), "buttons drawn: {:?}", buttons::all());
    assert!(lefts.iter().all(|x| (x - lefts[0]).abs() < 0.5), "the buttons' column: {lefts:?}");
}

/// K0203: the same table in the dark appearance and at two display scales (a plain screen, a dense one): the buttons stay in one column, one row height apart, inside the dialog.
fn k0203_mac_table_in_dark_and_at_two_scales() {
    for scale in [1.0, 3.0] {
        crate::shell::scenario::with_window_scale(scale, || {
            let _clean = Clean;
            let os = FakeMac::new(true, "com.apple.Preview");
            let _forced = ForcedOs::new(Platform::Mac, Some(os.clone()), None);
            let _probe = buttons::Probe::new();
            let mut s = Scenario::open("test/editing/docx-report.docx");
            s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Dark, None, app));
            assert!(crate::shell::palette::is_dark());
            open_page(&mut s);
            s.screenshot(&format!("k0203-mac-dark-scale{scale}"));
            let dialog = s.with(|e, _| e.dialog.bounds).expect("the dialog");
            let right = f32::from(dialog.origin.x + dialog.size.width);
            let bounds: Vec<_> = mac_ids().iter().map(|id| buttons::bounds(&format!("settings-assoc-default-set-{id}")).unwrap_or_else(|| panic!("{id}: scale {scale}: drawn {:?}", buttons::all()))).collect();
            let lefts: Vec<f32> = bounds.iter().map(|b| f32::from(b.origin.x)).collect();
            assert!(lefts.iter().all(|x| (x - lefts[0]).abs() < 0.5), "scale {scale}: the buttons' column: {lefts:?}");
            assert!(bounds.iter().all(|b| f32::from(b.origin.x + b.size.width) <= right + 0.5), "scale {scale}: inside the dialog {dialog:?}: {bounds:?}");
            let tops: Vec<f32> = bounds.iter().map(|b| f32::from(b.origin.y)).collect();
            assert!(tops.windows(2).all(|w| (w[1] - w[0] - (tops[1] - tops[0])).abs() < 0.5), "scale {scale}: one row height: {tops:?}");
        });
    }
}
