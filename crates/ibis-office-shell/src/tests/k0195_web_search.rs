// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0195 (design `tasks/doc/test-design/K0195.md`; the numbers are that document's): the settings window's AI page has a check box 「AIがWeb検索を使う」, before 「AIが文章を変えるとき」, on by
//! default, kept in the settings file, and what it says goes to the send (the connection's target).
//! - S1: the check box is there, is the common one, is on in fresh settings and stands between the send key's row and the apply radios;
//! - S2: a click turns it off and it is saved (`app.ai.web-search`), it stays off when the settings are opened again, and a second click turns it on;
//! - S4: the target of a send to OpenAI, Claude and Gemini says web search when it is on, and does not when it is off.
//!
//! The marks they read: `settings-ai-web-search` (the check box, `button_probe::record_toggle` through `settings_checkbox`), `settings-ai-apply-auto` and `settings-ai-send-enter` (there now).
//! The send's target: `chat::Target::web_search` and `BaseEditor::ai_target` (pub(crate)) (section 3 of the design).
use super::{Scenario, button_probe as buttons};
use crate::settings_dialog as dialog;

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0195_s1_the_ai_page_has_the_web_search_check_box_on_before_the_apply_choice", s1_check_box_on_and_placed),
        ("shell::k0195_s2_the_web_search_check_box_is_saved_and_read_again", s2_saved_and_read_again),
        ("shell::k0195_s4_the_send_says_web_search_as_the_check_box_does", s4_target_follows_the_check_box),
    ]
}

pub fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const BOX: &str = "settings-ai-web-search";
const KEY: &str = "app.ai.web-search";

/// The settings of this scenario only (a folder of its own; none of the user's).
struct Fresh;
impl Fresh {
    fn new(name: &str) -> Self {
        let dir = crate::scenario::scenario_dir(name).join("settings");
        let _ = std::fs::remove_dir_all(&dir);
        // SAFETY: the scenarios run one at a time on the main thread; nothing else reads the environment meanwhile.
        unsafe { std::env::set_var("IBIS_SETTINGS_DIR", &dir) };
        crate::qat::reload();
        Fresh
    }
}
impl Drop for Fresh {
    fn drop(&mut self) {
        // SAFETY: as in `new`.
        unsafe { std::env::remove_var("IBIS_SETTINGS_DIR") };
        crate::qat::reload();
        crate::i18n::show(crate::i18n::Language::Japanese);
    }
}

fn open_ai_page(s: &mut Scenario) {
    s.update(|e, window, cx| e.open_settings(dialog::CATEGORY_AI, window, cx));
    s.settle();
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn close_settings(s: &mut Scenario) {
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.settings.is_none()), "the settings closed");
}

/// `(on, disabled)` of the check box as it was drawn last.
fn shown(id: &str) -> (bool, bool) {
    let (on, disabled, radio) = buttons::toggle_of(id).unwrap_or_else(|| panic!("{id} is drawn"));
    assert!(!radio, "{id} is a check box, not a radio");
    (on, disabled)
}

/// S1 (R1, R2, R4): in fresh settings the AI page has the check box, drawn by the common check box (a toggle of the probe), on and not disabled, below the send key's row and above the
/// apply radios (「AIが文章を変えるとき」の前). The label is 「AIがWeb検索を使う」 (S3 reads the table).
fn s1_check_box_on_and_placed() {
    let _fresh = Fresh::new("shell::k0195_s1");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    open_ai_page(&mut s);
    assert_eq!(buttons::kind_of(BOX), Some("toggle"), "the check box is the common one (settings_checkbox)");
    assert_eq!(shown(BOX), (true, false), "on by default, and it can be changed");
    assert!(crate::settings::get(KEY).is_none() || crate::settings::get(KEY).as_deref() == Some("1"), "nothing but on is written before the person changes it");
    let web = buttons::bounds(BOX).expect("the check box's place");
    let apply = buttons::bounds("settings-ai-apply-auto").expect("the apply radios are drawn");
    let send = buttons::bounds("settings-ai-send-enter").expect("the send key's row is drawn");
    assert!(web.bottom() <= apply.top(), "before 「AIが文章を変えるとき」: {web:?} {apply:?}");
    assert!(send.bottom() <= web.top(), "after the send key's row: {send:?} {web:?}");
}

/// S2 (R2, R3): a click turns it off, at once saved under `app.ai.web-search` ("0"); closed and opened again it is off; a second click turns it on ("1"). In English the same.
fn s2_saved_and_read_again() {
    let _fresh = Fresh::new("shell::k0195_s2");
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    open_ai_page(&mut s);
    buttons::click(&mut s, BOX);
    s.settle();
    assert_eq!(crate::settings::get(KEY).as_deref(), Some("0"), "off is saved at once");
    close_settings(&mut s);
    open_ai_page(&mut s);
    assert_eq!(shown(BOX), (false, false), "off when the settings are opened again");
    buttons::click(&mut s, BOX);
    s.settle();
    assert_eq!(crate::settings::get(KEY).as_deref(), Some("1"), "on again is saved");
    close_settings(&mut s);
    crate::i18n::show(crate::i18n::Language::English);
    open_ai_page(&mut s);
    assert_eq!(shown(BOX), (true, false), "the English page has it too, on");
}

/// S4 (R5, R6): with a key for each of OpenAI, Claude and Gemini, the target a send is made from says web search while the box is on (the default), and not once it is clicked off.
fn s4_target_follows_the_check_box() {
    use crate::ai::connection::{self, Connection, Service, Status};
    let _fresh = Fresh::new("shell::k0195_s4");
    let _probe = buttons::Probe::new();
    connection::replace_vault_for_scenarios();
    let services = [Service::OpenAi, Service::Claude, Service::Gemini];
    for service in services {
        let id = format!("k195-{}", service.id());
        connection::save(&Connection { id: id.clone(), name: id.clone(), service, base_url: service.fixed_url().unwrap().into(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
        connection::save_key(&id, "sk-test-K0195");
    }
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    let says = |s: &mut Scenario| -> Vec<(Service, bool)> {
        s.with(|e, _| {
            services
                .iter()
                .map(|&service| {
                    let c = connection::find(&format!("k195-{}", service.id())).expect("the connection");
                    (service, e.ai_target(&c).expect("a target (the key is there)").web_search)
                })
                .collect()
        })
    };
    assert!(says(&mut s).iter().all(|(_, on)| *on), "on by default: {:?}", says(&mut s));
    open_ai_page(&mut s);
    buttons::click(&mut s, BOX);
    s.settle();
    close_settings(&mut s);
    assert!(says(&mut s).iter().all(|(_, on)| !*on), "off once clicked off: {:?}", says(&mut s));
}
