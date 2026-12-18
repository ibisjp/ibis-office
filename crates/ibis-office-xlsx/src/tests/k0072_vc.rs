// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0072 stage 2: the verifiable credentials pane of the spreadsheet screen (tasks/doc/test-design/K0072-xlsx-vc.md: U1-U3, K2-K4, K6, K8,
//! K10, S2-S5, P3, P5, P7, P8, G2, N1, O2). The keys the scenarios make are the scenarios' own (target/scenario-user-data) and are deleted at the end.
use std::io::{Read as _, Write as _};
use std::net::TcpListener;

use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use crate::shell::scenario::button_probe;
use crate::verifiable_credential_keys::{self as keys, KeyRole};
use crate::verifiable_credentials::{Tab, VerifiableCredentialsPanel};
use gpui_kit::Entity;
use gpui_kit::component::input::InputState;
use ibis_vc::{Es256KeyPair, SdJwtTemplateKind, extract_sheet_claims};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::k0072_data_menu_opens_the_panel", data_menu_opens_the_panel),
        ("xlsx::k0072_menu_only_on_spreadsheet", menu_only_on_spreadsheet),
        ("xlsx::k0072_tabs_and_escape", tabs_and_escape),
        ("xlsx::k0072_panel_never_shows_private_key", panel_never_shows_private_key),
        ("xlsx::k0072_stored_keys_are_sealed", stored_keys_are_sealed),
        ("xlsx::k0072_saved_workbook_has_no_private_key", saved_workbook_has_no_private_key),
        ("xlsx::k0072_delete_key_removes_it", delete_key_removes_it),
        ("xlsx::k0072_no_key_no_issue", no_key_no_issue),
        ("xlsx::k0072_copy_buttons_never_copy_private_key", copy_buttons_never_copy_private_key),
        ("xlsx::k0072_apply_template_undo", apply_template_undo),
        ("xlsx::k0072_bind_selection_undo_redo", bind_selection_undo_redo),
        ("xlsx::k0072_bindings_survive_save_reopen", bindings_survive_save_reopen),
        ("xlsx::k0072_import_verified_only", import_verified_only),
        ("xlsx::k0072_present_refuses_without_audience_or_nonce", present_refuses_without_nonce),
        ("xlsx::k0072_direct_post_to_fake_verifier", direct_post_to_fake_verifier),
        ("xlsx::k0072_direct_post_does_not_follow_redirects", direct_post_does_not_follow_redirects),
        ("xlsx::k0072_pasting_a_request_makes_no_connection", pasting_a_request_makes_no_connection),
        ("xlsx::k0072_errors_are_translated", errors_are_translated),
        ("xlsx::k0072_names_follow_the_rule", names_follow_the_rule),
        ("xlsx::k0072_no_ai_tools_yet", no_ai_tools_yet),
        ("xlsx::k0072_mdl_panel_issues_complete_mso_and_verifies", mdl_panel_issues_complete_mso_and_verifies),
        ("xlsx::k0072_child_dialog_returns_to_panel", child_dialog_returns_to_panel),
        ("xlsx::k0072_panel_light_dark", panel_light_dark),
        ("xlsx::k0072_panel_narrow_window", panel_narrow_window),
        ("xlsx::k0072_large_request_and_many_claims", large_request_and_many_claims),
        ("xlsx::k0072_panel_rtl", panel_rtl),
    ]
}

const MENU: &str = "xlsx.show-verifiable-credentials";

fn forget_keys() {
    keys::delete(KeyRole::Issuer);
    keys::delete(KeyRole::Holder);
}

/// A workbook with an empty sheet first (a file, so that it can be saved), the pane open and no keys.
fn open_pane() -> Scenario {
    forget_keys();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    let first = s.with(|e, _| e.current_slide);
    s.update(|e, window, cx| e.insert_sheet(window, cx));
    assert!(s.with(|e, _| e.current_slide != first), "the new sheet is shown");
    s.menu(MENU);
    s
}

fn panel<R>(s: &mut Scenario, f: impl FnOnce(&VerifiableCredentialsPanel) -> R) -> R {
    s.with(|e, _| f(e.sheet_state().and_then(|st| st.panels.verifiable_credentials.as_ref()).expect("the pane is open")))
}

fn message(s: &mut Scenario) -> String {
    panel(s, |p| p.message.clone())
}

fn set_input(s: &mut Scenario, pick: fn(&VerifiableCredentialsPanel) -> Entity<InputState>, value: &str) {
    let field = panel(s, pick);
    let value = value.to_string();
    s.update(|_, window, cx| field.update(cx, |state, cx| state.set_value(value, window, cx)));
}

fn set_area(s: &mut Scenario, pick: fn(&VerifiableCredentialsPanel) -> Entity<gpui_kit::component::input::TextareaState>, value: &str) {
    let field = panel(s, pick);
    let value = value.to_string();
    s.update(|_, window, cx| field.update(cx, |state, cx| state.set_value(value, window, cx)));
}

fn tab(s: &mut Scenario, t: Tab) {
    s.update(|e, _, cx| e.set_verifiable_credentials_tab(t as usize, cx));
}

/// The private scalar of a key: Base64url, hex and upper-case hex.
fn private_forms(key: &Es256KeyPair) -> Vec<String> {
    let jwk = key.to_private_jwk_json();
    let at = jwk.find("\"d\":\"").expect("a private JWK") + 5;
    let d = jwk[at..at + jwk[at..].find('"').unwrap()].to_string();
    let bytes = ibis_vc::base64url_decode(&d).expect("Base64url");
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    vec![d, hex.clone(), hex.to_uppercase()]
}

fn both_keys(s: &mut Scenario) -> Vec<String> {
    s.update(|e, _, cx| {
        e.create_verifiable_credential_key(KeyRole::Issuer, cx);
        e.create_verifiable_credential_key(KeyRole::Holder, cx);
    });
    let mut forms = private_forms(&keys::load(KeyRole::Issuer).unwrap().unwrap());
    forms.extend(private_forms(&keys::load(KeyRole::Holder).unwrap().unwrap()));
    forms
}

fn assert_no_private(text: &str, forms: &[String], what: &str) {
    for form in forms {
        assert!(!text.contains(form.as_str()), "{what} has a private key");
    }
}

/// U1: Data > 検証可能な資格情報… opens the pane, and the Window menu's sidebar table has it.
fn data_menu_opens_the_panel() {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    let data = s.with(|e, _| {
        let menus = e.menu_bar_menus();
        menus.menus.iter().find(|(id, _)| *id == crate::shell::chrome::MenuId::Data).map(|(_, entries)| entries.iter().filter_map(|x| match x {
            crate::shell::chrome::MenuEntry::Item(i) => Some(i.id),
            _ => None,
        }).collect::<Vec<_>>()).unwrap_or_default()
    });
    assert!(data.contains(&MENU), "{data:?}");
    assert_eq!(s.menu_state(MENU).map(|(enabled, _)| enabled), Some(true));
    s.menu(MENU);
    assert!(s.with(|e, _| e.sheet_state().is_some_and(|st| st.panels.verifiable_credentials.is_some())));
    assert!(crate::sidebars::SIDEBARS.iter().any(|d| d.cmd == Some(MENU)));
    let title = crate::shell::i18n::text("xlsx.verifiable-credential.title").to_string();
    assert!(crate::shell::scenario::drawn_texts().iter().any(|t| t.contains(&title)), "the pane's title is drawn");
    forget_keys();
}

/// U2: only the spreadsheet screen has it: the menu layout has the id once, in the sheet's Data menu, and the other screens' sources do not name it.
fn menu_only_on_spreadsheet() {
    let root = crate::shell::scenario::repo_root();
    let layout = std::fs::read_to_string(root.join("crates/ibis-office-shell/src/menu_layout_data.rs")).unwrap();
    assert_eq!(layout.matches(MENU).count(), 1);
    let at = layout.find(MENU).unwrap();
    let sheet = layout.find("const SHEET: &[MenuSpec]").expect("the sheet's menus");
    let slide = layout.find("const SLIDE: &[MenuSpec]").expect("the slides' menus");
    assert!(sheet < at && at < slide, "in the sheet's menus");
    for dir in ["crates/ibis-office-docx/src", "crates/ibis-office-pptx/src", "crates/ibis-office-app/src/start"] {
        let mut stack = vec![root.join(dir)];
        while let Some(d) = stack.pop() {
            let Ok(read) = std::fs::read_dir(&d) else { continue };
            for entry in read.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|x| x == "rs") {
                    assert!(!std::fs::read_to_string(&path).unwrap_or_default().contains(MENU), "{}", path.display());
                }
            }
        }
    }
}

/// U3: the three tabs, and Esc closes the pane back to the sheet.
fn tabs_and_escape() {
    let mut s = open_pane();
    assert_eq!(panel(&mut s, |p| p.tab), Tab::Issue as usize, "no claims: 発行 first");
    for t in [Tab::Present, Tab::Verify, Tab::Issue] {
        tab(&mut s, t);
        assert_eq!(panel(&mut s, |p| p.tab), t as usize);
    }
    s.update(|e, _, cx| e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx));
    s.update(|e, _, _| e.wb_mut().panels.close());
    s.menu(MENU);
    assert_eq!(panel(&mut s, |p| p.tab), Tab::Present as usize, "the sheet has claims: 提示 first");
    // The pane's close button (the resident right panes have no Esc of their own): the sheet again.
    let _probe = button_probe::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.draw_once();
    button_probe::click(&mut s, "panel-close");
    s.with(|e, _| assert!(!e.sidebar_open, "closed"));
    forget_keys();
}

/// K2: making and reading keys never shows a private key on the pane (its thumbprint only), and a broken JWK's message does not echo it.
fn panel_never_shows_private_key() {
    let mut s = open_pane();
    crate::shell::scenario::forget_drawn_texts();
    let forms = both_keys(&mut s);
    for t in [Tab::Issue, Tab::Present, Tab::Verify] {
        tab(&mut s, t);
        s.draw_once();
    }
    let drawn = crate::shell::scenario::drawn_texts().join("\n");
    assert_no_private(&drawn, &forms, "the pane");
    let thumb = keys::load(KeyRole::Issuer).unwrap().unwrap().thumbprint_short();
    assert!(drawn.contains(&thumb), "the issuer's thumbprint is shown");
    // A broken JWK (a public key only) in a file: refused, and the message has none of its text.
    let dir = s.dir();
    let file = dir.join("public-only.jwk");
    let public = keys::load(KeyRole::Holder).unwrap().unwrap().to_public_jwk_json();
    std::fs::write(&file, &public).unwrap();
    s.update(|e, _, cx| e.import_verifiable_credential_key_file(KeyRole::Holder, &file, cx));
    let said = message(&mut s);
    assert_eq!(said, crate::shell::i18n::text("xlsx.verifiable-credential.error.not-a-private-key").to_string());
    assert!(!said.contains("\"x\"") && !said.contains("EC\""), "{said}");
    // A private JWK in a file is read, and its d is not shown.
    let other = Es256KeyPair::generate();
    let private = other.to_private_jwk_json();
    std::fs::write(&file, private.as_bytes()).unwrap();
    crate::shell::scenario::forget_drawn_texts();
    s.update(|e, _, cx| e.import_verifiable_credential_key_file(KeyRole::Holder, &file, cx));
    s.draw_once();
    assert_eq!(keys::load(KeyRole::Holder).unwrap().unwrap().thumbprint_short(), other.thumbprint_short());
    assert_no_private(&crate::shell::scenario::drawn_texts().join("\n"), &private_forms(&other), "the pane after reading a key");
    let _ = std::fs::remove_file(&file);
    forget_keys();
}

/// K3: after keys are made, no file of the user data folder has a private key in plain text (only the sealed value).
fn stored_keys_are_sealed() {
    let mut s = open_pane();
    let forms = both_keys(&mut s);
    let base = ibis_office_base::app_data::base().expect("the scenarios' user data");
    let mut stack = vec![base];
    let mut read = 0;
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if entry.metadata().is_ok_and(|m| m.len() < 8 << 20) {
                let bytes = std::fs::read(&path).unwrap_or_default();
                assert_no_private(&String::from_utf8_lossy(&bytes), &forms, &path.display().to_string());
                read += 1;
            }
        }
    }
    assert!(read > 0);
    assert!(crate::shell::settings::get(KeyRole::Issuer.setting()).is_some_and(|v| !v.contains("\"d\"")));
    forget_keys();
}

/// K4: a workbook issued from and saved has no private key in any of its parts.
fn saved_workbook_has_no_private_key() {
    let mut s = open_pane();
    let forms = both_keys(&mut s);
    s.update(|e, _, cx| {
        e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx);
        e.issue_verifiable_credential(cx);
    });
    assert!(panel(&mut s, |p| p.issued.is_some()), "{}", message(&mut s));
    let path = s.save_as("k0072-keys.xlsx");
    let bytes = std::fs::read(&path).unwrap();
    for (name, part) in ibis_ooxml_zip(&bytes) {
        assert_no_private(&String::from_utf8_lossy(&part), &forms, &name);
    }
    forget_keys();
}

/// The parts of a zip (stored or deflated).
fn ibis_ooxml_zip(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let archive = ibis_formats::ibis_ooxml::zip::Archive::new(bytes.to_vec().into()).expect("a zip");
    archive.entries().iter().map(|entry| (entry.name.clone(), archive.read(entry).unwrap_or_default())).collect()
}

/// K6: 削除 forgets the key: it is gone from the settings and the pane says none.
fn delete_key_removes_it() {
    let mut s = open_pane();
    both_keys(&mut s);
    s.update(|e, _, cx| e.delete_verifiable_credential_key(KeyRole::Issuer, cx));
    assert!(crate::shell::settings::get(KeyRole::Issuer.setting()).is_none());
    assert!(keys::load(KeyRole::Issuer).unwrap().is_none());
    assert!(panel(&mut s, |p| p.issuer_thumbprint.is_none()));
    s.update(|e, _, _| e.wb_mut().panels.close());
    s.menu(MENU);
    assert!(panel(&mut s, |p| p.issuer_thumbprint.is_none() && p.holder_thumbprint.is_some()), "opened again: no issuer's key");
    // The fork's places are not used: no vc-keys.json beside the settings.
    let base = ibis_office_base::app_data::base().unwrap();
    assert!(!base.join("vc-keys.json").exists());
    forget_keys();
}

/// K8: with no key, 発行 makes nothing and the pane says how to make one.
fn no_key_no_issue() {
    // The text system lays out a line once and keeps it: what the pane shows is recorded from its first frame (opened on 発行: the sheet has no claims).
    crate::shell::scenario::forget_drawn_texts();
    let mut s = open_pane();
    s.draw_once();
    let drawn = crate::shell::scenario::drawn_texts();
    s.update(|e, _, cx| e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx));
    tab(&mut s, Tab::Issue);
    let _probe = button_probe::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.draw_once();
    button_probe::click(&mut s, "vc-issue");
    assert!(panel(&mut s, |p| p.issued.is_none()), "nothing issued without a key");
    let guide = crate::shell::i18n::text("xlsx.verifiable-credential.no-issuer-key-guide").to_string();
    // The guide wraps in the narrow pane: its first words are on a line of their own.
    let head: String = guide.chars().take(6).collect();
    assert!(drawn.iter().any(|t| t.contains(&head)), "the guide is shown: {head} in {drawn:?}");
    // Called directly (not by the disabled button): it refuses with the guide.
    s.update(|e, _, cx| e.issue_verifiable_credential(cx));
    assert!(panel(&mut s, |p| p.issued.is_none()));
}

/// K10: every copy button (the public keys, SD-JWT, mdoc, vp_token) puts no private key on the clipboard.
fn copy_buttons_never_copy_private_key() {
    let mut s = open_pane();
    let forms = both_keys(&mut s);
    let clip = |s: &mut Scenario| s.update(|_, _, cx| cx.read_from_clipboard().and_then(|c| c.text())).unwrap_or_default();
    s.update(|e, _, cx| {
        e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx);
        e.issue_verifiable_credential(cx);
    });
    let mut copied = Vec::new();
    for role in [KeyRole::Issuer, KeyRole::Holder] {
        s.update(|e, _, cx| e.copy_verifiable_credential_public_key(role, cx));
        copied.push(clip(&mut s));
    }
    s.update(|e, _, cx| e.copy_verifiable_credential_sd_jwt(cx));
    copied.push(clip(&mut s));
    s.update(|e, _, cx| e.copy_verifiable_credential_mdoc(cx));
    copied.push(clip(&mut s));
    set_area(&mut s, |p| p.request.clone(), &request_json("https://verifier.example.org/post", true));
    s.update(|e, _, cx| {
        e.read_verifiable_credential_request(cx);
        e.create_verifiable_credential_presentation(cx);
        e.copy_verifiable_credential_vp_token(cx);
    });
    copied.push(clip(&mut s));
    assert_eq!(copied.len(), 5);
    for text in &copied {
        assert!(!text.is_empty());
        assert_no_private(text, &forms, "the clipboard");
    }
    assert!(copied[0].contains("\"x\"") && !copied[0].contains("\"d\""), "the public JWK");
    forget_keys();
}

fn claims(s: &mut Scenario) -> Vec<(String, bool)> {
    s.with(|e, _| extract_sheet_claims(e.presentation(), e.current_slide).map(|b| b.claims.iter().map(|c| (c.path_str.clone(), c.selective)).collect()).unwrap_or_default())
}

/// S5: a template makes the labels and names, and one undo takes it back.
fn apply_template_undo() {
    for kind in [SdJwtTemplateKind::Pid, SdJwtTemplateKind::Iso18013Mdl] {
        let mut s = open_pane();
        s.update(|e, _, cx| e.apply_verifiable_credential_template(kind, cx));
        let made = claims(&mut s);
        assert!(made.len() >= 9, "{made:?}");
        assert!(made.iter().any(|(p, _)| p == "family_name"));
        let label = s.shown("A1");
        assert!(!label.is_empty() && !label.contains("xlsx.verifiable-credential"), "{label}");
        s.menu("edit.undo");
        assert!(claims(&mut s).is_empty(), "one undo takes the template back");
        assert_eq!(s.shown("A1"), "");
    }
}

/// S2: a selected range made a selective claim: named, gone after one undo, back after a redo.
fn bind_selection_undo_redo() {
    let mut s = open_pane();
    s.click_cell("B2");
    s.type_text("12345\n");
    s.click_cell("B2");
    set_input(&mut s, |p| p.claim_name.clone(), "member_id");
    s.update(|e, _, cx| e.bind_verifiable_credential_claim(true, cx));
    assert_eq!(claims(&mut s), vec![("member_id".to_string(), true)], "{}", message(&mut s));
    s.menu("edit.undo");
    assert!(claims(&mut s).is_empty());
    s.menu("edit.redo");
    assert_eq!(claims(&mut s), vec![("member_id".to_string(), true)]);
    // 常に開示: a claim.* name.
    s.click_cell("B3");
    s.type_text("x\n");
    s.click_cell("B3");
    set_input(&mut s, |p| p.claim_name.clone(), "plan");
    s.update(|e, _, cx| e.bind_verifiable_credential_claim(false, cx));
    assert!(claims(&mut s).contains(&("plan".to_string(), false)));
}

/// S3: the names and the checks are kept through save and reopen, and make the same claims.
fn bindings_survive_save_reopen() {
    let mut s = open_pane();
    s.update(|e, _, cx| e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx));
    s.update(|e, _, cx| e.toggle_verifiable_credential_disclosure("given_name", cx));
    let before = s.with(|e, _| extract_sheet_claims(e.presentation(), e.current_slide).unwrap());
    s.save_as("k0072-bindings.xlsx");
    let reopened = s.reopen();
    let after = reopened.slides.iter().find_map(|sl| extract_sheet_claims(&reopened, sl.id).filter(|b| !b.claims.is_empty())).expect("the names are kept");
    let shape = |b: &ibis_vc::SheetClaimBindings| b.claims.iter().map(|c| (c.path_str.clone(), c.selective, c.disclose, c.value.clone())).collect::<Vec<_>>();
    assert_eq!(shape(&after), shape(&before));
    assert!(!after.claims.iter().find(|c| c.path_str == "given_name").unwrap().disclose, "the unchecked disclosure is kept");
}

/// S4: a credential is read into the sheet only when it is verified (or when 検証できないものも読み込む is checked); one undo takes it back.
fn import_verified_only() {
    let mut s = open_pane();
    both_keys(&mut s);
    s.update(|e, _, cx| {
        e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx);
        e.issue_verifiable_credential(cx);
    });
    let sd_jwt = panel(&mut s, |p| p.issued.as_ref().unwrap().sd_jwt.clone());
    let issuer_public = keys::load(KeyRole::Issuer).unwrap().unwrap().to_public_jwk_json();
    let mdoc = panel(&mut s, |p| p.issued.as_ref().unwrap().mdoc.clone());
    drop(s);
    // A new workbook: an empty sheet.
    let mut t = Scenario::new_document(ibis_formats::Kind::Workbook);
    t.menu(MENU);
    tab(&mut t, Tab::Verify);
    set_area(&mut t, |p| p.credential.clone(), &sd_jwt);
    // Another key: not verified, and not read.
    set_area(&mut t, |p| p.issuer_public_key.clone(), &Es256KeyPair::generate().to_public_jwk_json());
    t.update(|e, _, cx| e.verify_verifiable_credential(cx));
    assert!(panel(&mut t, |p| p.checked.as_ref().is_some_and(|c| !c.is_verified())));
    t.update(|e, _, cx| e.import_verifiable_credential(cx));
    assert_eq!(t.shown("A1"), "", "a credential that is not verified is not written");
    assert_eq!(message(&mut t), crate::shell::i18n::text("xlsx.verifiable-credential.not-verified").to_string());
    // The issuer's key: verified, read, and one undo.
    set_area(&mut t, |p| p.issuer_public_key.clone(), &issuer_public);
    t.update(|e, _, cx| e.verify_verifiable_credential(cx));
    assert!(panel(&mut t, |p| p.checked.as_ref().is_some_and(|c| c.is_verified())), "{}", message(&mut t));
    t.update(|e, _, cx| e.import_verifiable_credential(cx));
    assert!(!t.shown("A1").is_empty(), "the claims' table");
    t.menu("edit.undo");
    assert_eq!(t.shown("A1"), "", "one undo");
    // The mdoc, too.
    set_area(&mut t, |p| p.credential.clone(), &mdoc);
    t.update(|e, _, cx| e.verify_verifiable_credential(cx));
    assert!(panel(&mut t, |p| p.checked.as_ref().is_some_and(|c| c.is_verified())), "the mdoc: {}", message(&mut t));
    forget_keys();
}

fn request_json(response_uri: &str, with_nonce: bool) -> String {
    let nonce = if with_nonce { r#""nonce": "n-k0072","# } else { "" };
    format!(
        r#"{{"client_id": "x509_san_dns:verifier.example.org", {nonce} "response_type": "vp_token", "response_mode": "direct_post", "response_uri": "{response_uri}", "state": "st-1",
        "dcql_query": {{"credentials": [{{"id": "pid", "format": "dc+sd-jwt", "claims": [{{"path": ["family_name"]}}]}}]}}}}"#
    )
}

/// P3: a request without a nonce makes no vp_token, and the pane says why.
fn present_refuses_without_nonce() {
    let mut s = open_pane();
    both_keys(&mut s);
    s.update(|e, _, cx| e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx));
    set_area(&mut s, |p| p.request.clone(), &request_json("https://verifier.example.org/post", false));
    s.update(|e, _, cx| e.read_verifiable_credential_request(cx));
    assert_eq!(message(&mut s), crate::shell::i18n::text("xlsx.verifiable-credential.refusal.no-nonce").to_string());
    s.update(|e, _, cx| e.create_verifiable_credential_presentation(cx));
    assert!(panel(&mut s, |p| p.vp_token.is_none()));
    forget_keys();
}

/// A one-connection fake: answers `answer` to the first request and gives back what it read.
fn fake_server(answer: String) -> (u16, std::sync::mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else { return };
        stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).ok();
        let mut got = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let Ok(n) = stream.read(&mut buf) else { break };
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&got).to_string();
            if let Some(head) = text.find("\r\n\r\n") {
                let length = text[..head].lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
                if got.len() >= head + 4 + length {
                    break;
                }
            }
        }
        let _ = stream.write_all(answer.as_bytes());
        let _ = tx.send(String::from_utf8_lossy(&got).to_string());
    });
    (port, rx)
}

fn wait_sent(s: &mut Scenario) {
    for _ in 0..200 {
        if !panel(s, |p| p.sending) {
            return;
        }
        s.wait(50);
    }
    panic!("no answer from the fake verifier");
}

fn presentation_for(s: &mut Scenario, response_uri: &str) {
    s.update(|e, _, cx| e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx));
    set_area(s, |p| p.request.clone(), &request_json(response_uri, true));
    s.update(|e, _, cx| {
        e.read_verifiable_credential_request(cx);
        e.create_verifiable_credential_presentation(cx);
    });
    assert!(panel(s, |p| p.vp_token.is_some()), "{}", message(s));
}

/// P5: direct_post to a fake verifier on this computer: the form body has the vp_token and the state, the answer's redirect_uri is shown; a 400 is an error.
fn direct_post_to_fake_verifier() {
    let mut s = open_pane();
    let forms = both_keys(&mut s);
    let body = r#"{"redirect_uri":"https://verifier.example.org/done"}"#;
    let (port, got) = fake_server(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()));
    presentation_for(&mut s, &format!("http://127.0.0.1:{port}/post"));
    // Only the requested claim is disclosed.
    let disclosed: Vec<String> = s.with(|e, _| extract_sheet_claims(e.presentation(), e.current_slide).unwrap().claims.iter().filter(|c| c.selective && c.disclose).map(|c| c.path_str.clone()).collect());
    assert_eq!(disclosed, ["family_name"]);
    s.update(|e, window, cx| e.send_verifiable_credential_presentation(window, cx));
    wait_sent(&mut s);
    let request = got.recv_timeout(std::time::Duration::from_secs(10)).expect("the fake was reached");
    assert!(request.starts_with("POST /post "), "{}", request.lines().next().unwrap_or(""));
    assert!(request.to_ascii_lowercase().contains("content-type: application/x-www-form-urlencoded"));
    let form = &request[request.find("\r\n\r\n").unwrap() + 4..];
    assert!(form.contains("vp_token=") && form.contains("state=st-1"), "{form}");
    assert_no_private(form, &forms, "the direct_post body");
    let said = message(&mut s);
    assert!(said.contains("200") && said.contains("https://verifier.example.org/done"), "{said}");
    // A 400: an error.
    let (port, _got) = fake_server("HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into());
    presentation_for(&mut s, &format!("http://127.0.0.1:{port}/post"));
    s.update(|e, window, cx| e.send_verifiable_credential_presentation(window, cx));
    wait_sent(&mut s);
    assert!(panel(&mut s, |p| p.is_error) && message(&mut s).contains("400"), "{}", message(&mut s));
    // Nothing listening: an error, not a hang.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = closed.local_addr().unwrap().port();
    drop(closed);
    presentation_for(&mut s, &format!("http://127.0.0.1:{dead}/post"));
    s.update(|e, window, cx| e.send_verifiable_credential_presentation(window, cx));
    wait_sent(&mut s);
    assert!(panel(&mut s, |p| p.is_error), "{}", message(&mut s));
    forget_keys();
}

/// P7: a 302 to another port (a trap) is not followed.
fn direct_post_does_not_follow_redirects() {
    let mut s = open_pane();
    both_keys(&mut s);
    let trap = TcpListener::bind("127.0.0.1:0").unwrap();
    let trap_port = trap.local_addr().unwrap().port();
    trap.set_nonblocking(true).unwrap();
    let (port, _got) = fake_server(format!("HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{trap_port}/trap\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"));
    presentation_for(&mut s, &format!("http://127.0.0.1:{port}/post"));
    s.update(|e, window, cx| e.send_verifiable_credential_presentation(window, cx));
    wait_sent(&mut s);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(trap.accept().is_err(), "the trap was not reached");
    assert!(panel(&mut s, |p| p.is_error), "a 302 is not a success: {}", message(&mut s));
    forget_keys();
}

/// P8: pasting a request and reading it connects to nothing.
fn pasting_a_request_makes_no_connection() {
    let mut s = open_pane();
    both_keys(&mut s);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    s.update(|e, _, cx| e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx));
    let uri = format!("http://127.0.0.1:{port}/post");
    set_area(&mut s, |p| p.request.clone(), &format!("{}", request_json(&uri, true).replace("\"state\"", &format!("\"request_uri\": \"{uri}\", \"state\""))));
    s.update(|e, _, cx| {
        e.read_verifiable_credential_request(cx);
        e.create_verifiable_credential_presentation(cx);
    });
    s.wait(300);
    assert!(listener.accept().is_err(), "nothing connected");
    forget_keys();
}

/// G2: the messages the pane shows are words of the UI language: in English, a refused response_uri has no Japanese.
fn errors_are_translated() {
    use crate::shell::i18n::Language;
    let ids = [
        "xlsx.verifiable-credential.uri.not-encrypted",
        "xlsx.verifiable-credential.uri.bad-host",
        "xlsx.verifiable-credential.error.not-a-private-key",
        "xlsx.verifiable-credential.error.key-seal-lost",
        "xlsx.verifiable-credential.refusal.no-nonce",
        "xlsx.verifiable-credential.net.unreachable",
    ];
    let japanese = |t: &str| t.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c) || ('\u{4e00}'..='\u{9fff}').contains(&c));
    for id in ids {
        let en = crate::shell::i18n::lookup_in(Language::English, id).unwrap_or_else(|| panic!("{id} in English"));
        assert!(!japanese(en), "{id}: {en}");
    }
    let mut s = open_pane();
    both_keys(&mut s);
    let before = crate::shell::i18n::language();
    crate::shell::i18n::show(Language::English);
    presentation_for(&mut s, "http://verifier.example.org/post");
    s.update(|e, window, cx| e.send_verifiable_credential_presentation(window, cx));
    let said = message(&mut s);
    crate::shell::i18n::show(before);
    assert!(!said.is_empty() && !japanese(&said), "{said}");
    assert_eq!(said, crate::shell::i18n::lookup_in(Language::English, "xlsx.verifiable-credential.uri.not-encrypted").unwrap());
    forget_keys();
}

/// N1: the names of D5: the menu id, the settings keys, the crate; the fork's `xlsx.sd-jwt` is gone.
fn names_follow_the_rule() {
    assert_eq!(KeyRole::Issuer.setting(), "xlsx.verifiable-credential.issuer-key-sealed");
    assert_eq!(KeyRole::Holder.setting(), "xlsx.verifiable-credential.holder-key-sealed");
    let root = crate::shell::scenario::repo_root();
    let source = std::fs::read_to_string(root.join("crates/ibis-office-xlsx/src/verifiable_credentials.rs")).unwrap();
    assert!(source.contains("\"xlsx.verifiable-credential.issuer\"") && source.contains("\"xlsx.verifiable-credential.type\""));
    for file in ["crates/ibis-office-xlsx/src/toolbar.rs", "crates/ibis-office-shell/src/menu_layout_data.rs", "crates/ibis-office-xlsx/src/sidebars.rs"] {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        assert!(!text.contains("\"xlsx.sd-jwt"), "{file}");
    }
    assert!(!crate::shell::chrome::is_listed_not_in_the_browser(MENU), "the browser version enables verifiable credentials via WebCrypto (K0072 W2)");
}

/// O2: the fork's AI and MCP tools are not in (#229 first).
fn no_ai_tools_yet() {
    let root = crate::shell::scenario::repo_root();
    let names = ["inspect_vc_bindings", "issue_sd_jwt_vc", "get_vc_public_keys", "tools_wallet"];
    for dir in ["crates/ibis-mcp/src", "crates/ibis-office-shell/src/ai", "crates/ibis-office-xlsx/src"] {
        let mut stack = vec![root.join(dir)];
        while let Some(d) = stack.pop() {
            let Ok(read) = std::fs::read_dir(&d) else { continue };
            for entry in read.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if !path.ends_with("tests") {
                        stack.push(path);
                    }
                } else if path.extension().is_some_and(|x| x == "rs") {
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    for name in names {
                        assert!(!text.contains(name), "{name} in {}", path.display());
                    }
                }
            }
        }
    }
}

/// K0072 C8 M7 (`tasks/doc/test-design/k0072-c8-mdoc-interop.md`):
/// Issuing an mDL from the XLSX panel produces a complete ISO/IEC 18013-5 MSO (`validityInfo`, `deviceKeyInfo` matching the holder key,
/// `x5chain` DS certificate with `C=JP`), verifies and imports cleanly on the Verify tab, and leaks no private key `d`.
fn mdl_panel_issues_complete_mso_and_verifies() {
    let mut s = open_pane();
    let forms = both_keys(&mut s);
    let issuer_key = keys::load(KeyRole::Issuer).unwrap().unwrap();
    let holder_key = keys::load(KeyRole::Holder).unwrap().unwrap();
    let issuer_public = issuer_key.to_public_jwk_json();
    let holder_pub = ibis_vc::sd_jwt_mdoc::P256PublicKey::from_keypair(&holder_key);

    s.update(|e, _, cx| {
        e.apply_verifiable_credential_template(SdJwtTemplateKind::Iso18013Mdl, cx);
        e.set_verifiable_credential_include_holder_key(true, cx);
        e.issue_verifiable_credential(cx);
    });
    let mdoc_b64 = panel(&mut s, |p| p.issued.as_ref().expect("issued").mdoc.clone());
    assert_no_private(&mdoc_b64, &forms, "issued mdoc");

    let dr_bytes = ibis_vc::base64url_decode(&mdoc_b64).expect("base64url DeviceResponse");
    let root = ibis_vc::decode_cbor(&dr_bytes).expect("decode DeviceResponse");
    let doc = &root.map_get("documents").and_then(ibis_vc::CborValue::as_array).expect("documents")[0];
    let is_bytes = ibis_vc::encode_cbor(doc.map_get("issuerSigned").expect("issuerSigned"));
    let inspected = ibis_vc::sd_jwt_mdoc::parse_issuer_signed_mdoc(&is_bytes).expect("parse_issuer_signed_mdoc");
    assert_eq!(inspected.doc_type, "org.iso.18013.5.1.mDL");
    assert!(inspected.signed_at.is_some() && inspected.valid_from.is_some() && inspected.valid_until.is_some(), "validityInfo must be populated");
    assert_eq!(inspected.signed_at, inspected.valid_from, "signed_at should equal valid_from");
    assert!(inspected.valid_from < inspected.valid_until, "valid_from must be strictly before valid_until");
    assert_eq!(inspected.device_key, Some(holder_pub), "MSO.deviceKeyInfo must match panel holder key");
    assert!(!inspected.x5chain.is_empty() && inspected.x5chain[0][0] == 0x30, "x5chain DER DS cert must be present");
    let country_jp_der: &[u8] = &[0x06, 0x03, 0x55, 0x04, 0x06, 0x13, 0x02, b'J', b'P'];
    assert!(inspected.x5chain[0].windows(country_jp_der.len()).any(|w| w == country_jp_der), "DS cert subject must carry OID 2.5.4.6 C=JP matching issuing_country");
    assert_eq!(inspected.digests_verified, inspected.digests_total);
    assert!(inspected.digests_total >= 9, "digests_total={}", inspected.digests_total);

    // Copy to clipboard & save workbook: still no private key leaked.
    s.update(|e, _, cx| e.copy_verifiable_credential_mdoc(cx));
    let clip = s.update(|_, _, cx| cx.read_from_clipboard().and_then(|c| c.text())).unwrap_or_default();
    assert_no_private(&clip, &forms, "mdoc clipboard");
    let saved = s.save_as("k0072-c8-mdl.xlsx");
    let saved_bytes = std::fs::read(&saved).unwrap();
    let saved_lossy = String::from_utf8_lossy(&saved_bytes);
    assert_no_private(&saved_lossy, &forms, "saved xlsx");
    drop(s);

    // Verify tab + import into a fresh sheet.
    let mut t = Scenario::new_document(ibis_formats::Kind::Workbook);
    t.menu(MENU);
    tab(&mut t, Tab::Verify);
    set_area(&mut t, |p| p.credential.clone(), &mdoc_b64);
    set_area(&mut t, |p| p.issuer_public_key.clone(), &issuer_public);
    t.update(|e, _, cx| e.verify_verifiable_credential(cx));
    assert!(panel(&mut t, |p| p.checked.as_ref().is_some_and(|c| c.is_verified())), "verify failed: {}", message(&mut t));
    assert_eq!(message(&mut t), crate::shell::i18n::text("xlsx.verifiable-credential.verified").to_string());
    t.update(|e, _, cx| e.import_verifiable_credential(cx));
    assert!(!t.shown("A1").is_empty(), "imported table must populate A1");
    assert!(!t.shown("B2").is_empty(), "imported docType/value must populate sheet");
    forget_keys();
}

/// U5: a child dialog opened from the pane (key-deletion confirmation, or the host file window) keeps the pane open behind it and returns to it on Escape or OK.
fn child_dialog_returns_to_panel() {
    let mut s = open_pane();
    s.size(1200., 900.);
    both_keys(&mut s);
    tab(&mut s, Tab::Issue);
    set_input(&mut s, |p| p.issuer.clone(), "https://issuer.example.org");
    let _probe = button_probe::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();

    // Pressing the destructive key-delete button opens a confirmation dialog over the pane (the pane stays open behind it).
    button_probe::click(&mut s, "vc-delete-issuer-key");
    s.settle();
    assert!(s.with(|e, _| e.ask_open()), "confirmation dialog opens over the pane");
    assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown && e.sheet_state().is_some_and(|st| st.panels.verifiable_credentials.is_some())), "the pane stays open behind the confirmation");

    // Escape cancels the child dialog and returns to the pane with the key and input intact.
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| !e.ask_open()), "Escape closes the confirmation only");
    assert!(s.with(|e, _| e.sidebar_open && e.right_pane.shown && e.sheet_state().is_some_and(|st| st.panels.verifiable_credentials.is_some())), "pane stays open after Escape");
    assert_eq!(panel(&mut s, |p| p.tab), Tab::Issue as usize);
    assert!(panel(&mut s, |p| p.issuer_thumbprint.is_some()), "cancelled delete keeps the key");
    assert_eq!(s.with(|e, cx| e.sheet_state().unwrap().panels.verifiable_credentials.as_ref().unwrap().issuer.read(cx).value().to_string()), "https://issuer.example.org");

    // Re-open and press OK: key is deleted and the pane remains open.
    button_probe::click(&mut s, "vc-delete-issuer-key");
    s.settle();
    assert!(s.with(|e, _| e.ask_open()));
    button_probe::click(&mut s, "ask-ok");
    s.settle();
    assert!(s.with(|e, _| !e.ask_open() && e.sidebar_open && e.right_pane.shown));
    assert!(panel(&mut s, |p| p.issuer_thumbprint.is_none()), "confirmed delete removes the key");

    // A modal child dialog (the host file dialog) opened while the pane is open also leaves the pane behind it and returns on Escape.
    {
        use crate::shell::host::{self, HostCapabilities, HostOptions, MemoryHost};
        crate::shell::host_file_dialog::forget_last_folder();
        let memory = MemoryHost::new();
        memory.add_folder(None, "Keys", true);
        host::install(std::rc::Rc::new(memory), HostCapabilities::all(), HostOptions::default());
        struct Uninstall;
        impl Drop for Uninstall {
            fn drop(&mut self) {
                host::uninstall();
            }
        }
        let _uninstall = Uninstall;
        s.update(|e, w, cx| e.open_host_file_dialog(crate::shell::host_file_dialog::Mode::Open, None, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some("host_file_dialog") && e.sidebar_open && e.right_pane.shown), "file dialog opens over the pane");
        s.key("escape");
        s.settle();
        assert!(s.with(|e, _| !e.dialog.active && e.sidebar_open && e.right_pane.shown && e.sheet_state().is_some_and(|st| st.panels.verifiable_credentials.is_some())), "Escape returns to the pane");
    }
    forget_keys();
}

fn wcag_luminance(p: [u8; 3]) -> f64 {
    let c = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * c(p[0]) + 0.7152 * c(p[1]) + 0.0722 * c(p[2])
}

fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (wcag_luminance(a), wcag_luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// U6: in both light and dark appearance, the Verified and Not Verified badges and pane text are readable over their background (WCAG contrast >= 3.0).
fn panel_light_dark() {
    let mut s = open_pane();
    s.size(1200., 900.);
    both_keys(&mut s);
    s.update(|e, _, cx| {
        e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx);
        e.issue_verifiable_credential(cx);
    });
    let sd_jwt = panel(&mut s, |p| p.issued.as_ref().unwrap().sd_jwt.clone());
    let good_pub = keys::load(KeyRole::Issuer).unwrap().unwrap().to_public_jwk_json();
    let bad_pub = Es256KeyPair::generate().to_public_jwk_json();
    tab(&mut s, Tab::Verify);
    set_area(&mut s, |p| p.credential.clone(), &sd_jwt);
    let _probe = button_probe::Probe::new();

    for dark in [false, true] {
        let appearance = if dark { gpui_kit::WindowAppearance::Dark } else { gpui_kit::WindowAppearance::Light };
        s.with_app(|app| crate::shell::palette::follow(appearance, None, app));
        for (label, pub_jwk, expected_ok) in [("verified", &good_pub, true), ("not-verified", &bad_pub, false)] {
            set_area(&mut s, |p| p.issuer_public_key.clone(), pub_jwk);
            s.update(|e, _, cx| e.verify_verifiable_credential(cx));
            assert_eq!(panel(&mut s, |p| p.checked.as_ref().map(|c| c.is_verified())), Some(expected_ok));
            button_probe::clear();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let badge = button_probe::bounds("vc-verify-badge").unwrap_or_else(|| panic!("badge drawn ({label}, dark={dark})"));
            let view_w = s.update(|_, w, _| f32::from(w.viewport_size().width));
            let (pw, img) = s.picture();
            let ph = (img.len() / 4) as u32 / pw;
            let scale = pw as f32 / view_w;
            let x0 = ((f32::from(badge.origin.x) * scale).floor() as i32).clamp(0, pw as i32 - 1) as u32;
            let x1 = ((f32::from(badge.right()) * scale).ceil() as i32).clamp(0, pw as i32) as u32;
            let y0 = ((f32::from(badge.origin.y) * scale).floor() as i32).clamp(0, ph as i32 - 1) as u32;
            let y1 = ((f32::from(badge.bottom()) * scale).ceil() as i32).clamp(0, ph as i32) as u32;
            assert!(x1 > x0 && y1 > y0, "badge has visible pixels ({label}, dark={dark}): {badge:?}");
            let mut counts: std::collections::HashMap<[u8; 3], usize> = std::collections::HashMap::new();
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y * pw + x) * 4) as usize;
                    *counts.entry([img[i], img[i + 1], img[i + 2]]).or_insert(0) += 1;
                }
            }
            let bg = counts.iter().max_by_key(|(_, n)| *n).map(|(c, _)| *c).unwrap();
            let (best, fg) = counts.keys().map(|&c| (contrast_ratio(c, bg), c)).fold((0.0, bg), |a, b| if b.0 > a.0 { b } else { a });
            assert!(
                best >= 3.0,
                "K0072 U6 ({label}, dark={dark}): badge text contrast {best:.2}:1 < 3.0 (fg={fg:?}, bg={bg:?}, bounds={badge:?})"
            );
            // In dark mode the panel surface is dark; in light mode it is light.
            if dark {
                assert!(wcag_luminance(bg) < 0.2, "dark mode panel background should be dark: {bg:?}");
            } else {
                assert!(wcag_luminance(bg) > 0.7, "light mode panel background should be light: {bg:?}");
            }
        }
    }
    s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Light, None, app));
    forget_keys();
}

/// U7: in a narrow window (K0061), adaptive `*_row` rows wrap onto two lines when needed and no button extends past the window edge.
fn panel_narrow_window() {
    use crate::shell::scenario::row_probe;
    let mut s = open_pane();
    both_keys(&mut s);
    s.update(|e, _, cx| {
        e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx);
        e.issue_verifiable_credential(cx);
    });
    let _probe = button_probe::Probe::new();

    for width in [260.0f32, 480.0f32, 700.0f32] {
        s.size(width, 720.);
        for t in [Tab::Issue, Tab::Present, Tab::Verify] {
            tab(&mut s, t);
            button_probe::clear();
            row_probe::start();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let rows = row_probe::rows();
            row_probe::stop();
            let vc_rows: Vec<_> = rows.iter().filter(|r| r.site.contains("verifiable_credentials.rs")).collect();
            assert!(!vc_rows.is_empty(), "width={width} tab={t:?}: control_row rows are recorded");
            for r in &vc_rows {
                if let (Some(row_b), Some(ctrl_b)) = (r.row, r.control) {
                    assert!(
                        f32::from(ctrl_b.right()) <= width + 1.0 && f32::from(ctrl_b.origin.x) >= -1.0,
                        "width={width} tab={t:?} row `{}` control outside window: ctrl={ctrl_b:?}, row={row_b:?}",
                        r.label
                    );
                }
            }
            // When the window is narrower than label + gap + field (260 px), adaptive text_field_rows wrap onto two lines.
            if width <= 270.0 && matches!(t, Tab::Issue | Tab::Verify) {
                let stacked = vc_rows.iter().filter(|r| r.one_line() == Some(false)).count();
                assert!(stacked > 0, "width={width} tab={t:?}: expected *_row to wrap onto two lines in a narrow window; rows={vc_rows:?}");
            }
            for id in button_probe::all() {
                if id.starts_with("vc-")
                    && let Some(b) = button_probe::bounds(&id)
                {
                    assert!(
                        f32::from(b.origin.x) >= -1.0 && f32::from(b.right()) <= width + 1.0,
                        "width={width} tab={t:?}: button `{id}` outside window: {b:?}"
                    );
                }
            }
        }
    }
    forget_keys();
}

/// U9: a 512 KiB OpenID4VP request and a 1,000-claim sheet respond within 1 second; inputs over the limit are refused with a clear message.
fn large_request_and_many_claims() {
    use crate::clock::Instant;
    let mut s = open_pane();
    s.size(1200., 800.);
    both_keys(&mut s);
    s.update(|e, _, cx| e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx));
    tab(&mut s, Tab::Present);

    // 1. Over-limit OpenID4VP request (> 512 KiB): refused quickly with `too-long`.
    let over_pad = "a".repeat(crate::verifiable_credentials::MAX_INPUT_BYTES + 64);
    let over_req = format!(r#"{{"client_id":"x509_san_dns:verifier.example.org","nonce":"n1","pad":"{over_pad}"}}"#);
    assert!(over_req.len() > crate::verifiable_credentials::MAX_INPUT_BYTES);
    set_area(&mut s, |p| p.request.clone(), &over_req);
    let t0 = Instant::now();
    s.update(|e, _, cx| e.read_verifiable_credential_request(cx));
    let dt_over = t0.elapsed();
    assert!(dt_over.as_secs_f64() < 1.0, "over-limit refusal took {dt_over:?}");
    assert_eq!(message(&mut s), crate::shell::i18n::text("xlsx.verifiable-credential.too-long").to_string());
    assert!(panel(&mut s, |p| p.read_request.is_none()));

    // Verify tab: over-limit credential and over-limit public key are also refused with `too-long`.
    tab(&mut s, Tab::Verify);
    set_area(&mut s, |p| p.credential.clone(), &over_pad);
    s.update(|e, _, cx| e.verify_verifiable_credential(cx));
    assert_eq!(message(&mut s), crate::shell::i18n::text("xlsx.verifiable-credential.too-long").to_string());
    set_area(&mut s, |p| p.credential.clone(), "a.b.c~");
    set_area(&mut s, |p| p.issuer_public_key.clone(), &over_pad);
    s.update(|e, _, cx| e.verify_verifiable_credential(cx));
    assert_eq!(message(&mut s), crate::shell::i18n::text("xlsx.verifiable-credential.too-long").to_string());

    // 2. Large valid OpenID4VP request right under 512 KiB: parses within 1 second.
    tab(&mut s, Tab::Present);
    let base_req = request_json("https://verifier.example.org/post", true);
    let pad_len = crate::verifiable_credentials::MAX_INPUT_BYTES - base_req.len() - 64;
    let large_req = base_req.replacen('{', &format!(r#"{{"_pad":"{}","#, "x".repeat(pad_len)), 1);
    assert!(large_req.len() <= crate::verifiable_credentials::MAX_INPUT_BYTES && large_req.len() > 500 * 1024);
    set_area(&mut s, |p| p.request.clone(), &large_req);
    let t1 = Instant::now();
    s.update(|e, _, cx| e.read_verifiable_credential_request(cx));
    let dt_large = t1.elapsed();
    assert!(dt_large.as_secs_f64() < 1.0, "512 KiB request read took {dt_large:?}");
    assert!(panel(&mut s, |p| p.read_request.is_some()), "{}", message(&mut s));

    // 3. A sheet with 1,000 selective claims: opening/drawing Present tab and issuing respond within 1 second, and the truncation note appears.
    set_area(&mut s, |p| p.request.clone(), "");
    crate::shell::scenario::forget_drawn_texts();
    s.update(|e, _, cx| {
        let slide_id = e.current_slide;
        let sheet_name = e.presentation().workbook.as_ref().and_then(|wb| wb.sheets.iter().find(|sh| sh.slide == Some(slide_id)).map(|sh| sh.name.clone())).unwrap_or_else(|| "Sheet1".to_string());
        let p = e.document.presentation_mut();
        let sheet_idx = p.workbook.as_ref().and_then(|wb| wb.sheets.iter().position(|sh| sh.slide == Some(slide_id)));
        if let Some(slide) = p.slide_mut(slide_id)
            && let Some(sheet) = slide.shapes.iter_mut().find_map(|sh| match &mut sh.kind {
                ibis_doc_model::ShapeKind::Sheet(sheet) => Some(sheet),
                _ => None,
            })
        {
            let cells: Vec<ibis_doc_model::SheetCell> = (0..1000u32)
                .map(|i| ibis_doc_model::SheetCell {
                    row: i,
                    column: 0,
                    value: ibis_doc_model::CellValue::Text(format!("val_{i}")),
                    text: format!("val_{i}"),
                    kind: ibis_doc_model::CellKind::Text,
                    formula: None,
                    style: 0,
                    phonetic: None,
                    runs: None,
                })
                .collect();
            std::sync::Arc::make_mut(sheet).cells = cells.into();
        }
        if let Some(wb) = p.workbook.as_mut() {
            let wb = std::sync::Arc::make_mut(wb);
            wb.names.clear();
            for i in 0..1000u32 {
                let row1 = i + 1;
                wb.names.push(ibis_doc_model::DefinedName {
                    name: format!("sd.c_{i:04}"),
                    formula: format!("'{sheet_name}'!$A${row1}"),
                    sheet: sheet_idx,
                    hidden: false,
                });
            }
        }
        cx.notify();
    });
    let t2 = Instant::now();
    s.draw_once();
    let dt_draw = t2.elapsed();
    assert!(dt_draw.as_secs_f64() < 1.0, "1,000-claim Present tab draw took {dt_draw:?}");
    let drawn = crate::shell::scenario::drawn_texts().join("\n");
    assert!(drawn.contains("1000"), "truncation notice mentions 1000 claims: {drawn:?}");

    tab(&mut s, Tab::Issue);
    let t3 = Instant::now();
    s.update(|e, _, cx| e.issue_verifiable_credential(cx));
    let dt_issue = t3.elapsed();
    assert!(dt_issue.as_secs_f64() < 1.0, "1,000-claim issue took {dt_issue:?}");
    assert_eq!(panel(&mut s, |p| p.issued.as_ref().map(|i| i.claims)), Some(1000));
    forget_keys();
}

/// G4: in Arabic and Hebrew (RTL UI languages), the pane renders without text cut/overlap and keeps JSON/URL inputs intact.
fn panel_rtl() {
    use crate::shell::i18n::{Language, LanguageSetting};
    let before = crate::shell::i18n::language();
    let _probe = button_probe::Probe::new();
    for lang in [Language::Arabic, Language::Hebrew] {
        let mut s = open_pane();
        s.size(1280., 800.);
        s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(lang), cx));
        both_keys(&mut s);
        s.update(|e, _, cx| e.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx));
        let req = request_json("https://verifier.example.org/post", true);
        set_area(&mut s, |p| p.request.clone(), &req);
        s.update(|e, _, cx| e.read_verifiable_credential_request(cx));
        assert!(panel(&mut s, |p| p.read_request.is_some()), "{lang:?}: JSON/URL request parsed cleanly");
        assert_eq!(
            s.with(|e, cx| e.sheet_state().unwrap().panels.verifiable_credentials.as_ref().unwrap().request.read(cx).value().to_string()),
            req,
            "{lang:?}: JSON/URL text stays intact"
        );
        for t in [Tab::Present, Tab::Issue, Tab::Verify] {
            tab(&mut s, t);
            button_probe::clear();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            let pane_left = s.with(|e, _| e.workspace_bounds.map(|b| f32::from(b.right())).unwrap_or(0.0));
            let findings = s.ui_text_findings_in(&req, false);
            let bad: Vec<_> = findings
                .into_iter()
                .filter(|f| matches!(f.kind, "cut" | "overlap") && f.at.0 >= pane_left - 2.0)
                .collect();
            assert!(bad.is_empty(), "K0072 G4 ({lang:?}, {t:?}): text cut/overlap in pane: {bad:?}");
        }
    }
    crate::shell::i18n::show(before);
    forget_keys();
}
