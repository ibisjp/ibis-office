// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! データ > 検証可能な資格情報… (K0072 stage 2): the right pane of the verifiable credentials, on masanork's SD-JWT VC, mdoc and OpenID4VP code
//! (`ibis-vc`; the panel of his fork, `sd_jwt_panel.rs`, made again with the shared parts: every input is in a `*_row`, docs/rule/uiDesignRule.md).
//! Three tabs, one per role: 提示 (read an OpenID4VP request, choose what to disclose, make the vp_token, send it by `direct_post`), 発行 (a template
//! or a range made a claim, then an SD-JWT VC and an mdoc signed with the issuer's key) and 検証 (an SD-JWT or an mdoc checked against the issuer's
//! public key, then read into the sheet).
//!
//! The keys are sealed (`verifiable_credential_keys`); no field, label, message or copy shows a private key: the pane shows a key's thumbprint only,
//! and a key is read from a file, not typed into a field (K0072 K2, K10). There is no sample key (D6-B): without a key, 発行 and 提示 are off and the
//! pane says how to make one. In the browser, keys are non-extractable WebCrypto `CryptoKey`s in IndexedDB (`www/verifiable-credentials.ts`, K0072 D4-B).

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use ibis_doc_model::CellRange;
use ibis_vc::{
    Expectation, MdocOptions, Oid4vpRequest, P256PublicKey, ParsedCredential, ParsedCredentialFormat, PresentRefusal, SdJwtOptions,
    SdJwtTemplateKind, SheetClaimBindings, TemplateWords, VerifyFailure, bind_range_as_sd_claim_commands, build_sd_jwt_template_commands,
    extract_sheet_claims, validate_direct_post_uri, verify_mdoc_text, verify_sd_jwt,
};
#[cfg(not(target_family = "wasm"))]
use ibis_vc::{Es256KeyPair, issue_mdoc, issue_sd_jwt};
#[cfg(target_family = "wasm")]
use ibis_vc::{assemble_kb_jwt_from_raw_sig, build_kb_jwt_signing_input, prepare_mdoc, prepare_sd_jwt};

use super::verifiable_credential_keys::{self as keys, KeyRole};
use crate::ext::*;
use crate::shell::chrome::{
    ActionButtonKind, ActionDefinition, ButtonGroupItem, ShownText, SidebarPanel, action_bar, button_group, checkbox_button, checkbox_row, control_row,
    panel_message, text_area_field, text_field, text_field_row,
};
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::{format as tr, text};

/// The longest text a field of the pane takes (an OpenID4VP request, a credential): longer is refused with a message (K0072 U9).
pub const MAX_INPUT_BYTES: usize = 512 * 1024;
/// How many selective-disclosure checkboxes the Present tab renders directly before showing a summary note (K0072 U9).
pub const MAX_SHOWN_CLAIMS: usize = 100;
/// How long a `direct_post` may take.
const POST_SECONDS: u32 = 20;

/// The tabs, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Present = 0,
    Issue = 1,
    Verify = 2,
}

/// What 発行 made.
#[derive(Clone, Debug)]
pub struct Issued {
    pub sd_jwt: String,
    pub mdoc: String,
    pub claims: usize,
    pub selective: usize,
}

/// What 検証 found.
#[derive(Clone, Debug)]
pub struct Checked {
    pub credential: ParsedCredential,
    /// The ids of the words of what failed (empty: verified).
    pub failures: Vec<String>,
}

impl Checked {
    pub fn is_verified(&self) -> bool {
        self.failures.is_empty()
    }
}

pub struct VerifiableCredentialsPanel {
    pub tab: usize,
    /// 発行: the issuer (`iss`) and type (`vct`) when the sheet does not bind them, and the claim name a selected range gets.
    pub issuer: Entity<InputState>,
    pub credential_type: Entity<InputState>,
    pub claim_name: Entity<InputState>,
    pub include_holder_key: bool,
    /// 提示: the OpenID4VP request.
    pub request: Entity<TextareaState>,
    /// 検証: the credential, the issuer's public JWK, and the audience and nonce a Key Binding JWT must have.
    pub credential: Entity<TextareaState>,
    pub issuer_public_key: Entity<TextareaState>,
    pub audience: Entity<InputState>,
    pub nonce: Entity<InputState>,
    /// 検証できないものも読み込む.
    pub import_unverified: bool,
    pub issued: Option<Issued>,
    pub read_request: Option<Oid4vpRequest>,
    pub vp_token: Option<String>,
    pub checked: Option<Checked>,
    pub sending: bool,
    pub message: String,
    pub is_error: bool,
    /// The thumbprints and public JWKs of the keys (`None`: no key), read when the pane opens and after a key changes. Private keys are never kept here.
    pub issuer_thumbprint: Option<String>,
    pub holder_thumbprint: Option<String>,
    pub issuer_public_jwk: Option<String>,
    pub holder_public_jwk: Option<String>,
}

/// The template words of the sheet in the user's language (K0072 R15: masanork's templates wrote Japanese).
pub struct ScreenWords;

impl TemplateWords for ScreenWords {
    fn word(&self, key: &str) -> String {
        text(&format!("xlsx.verifiable-credential.template.{key}")).to_string()
    }
    fn label(&self, key: &str, path: &str) -> String {
        tr("xlsx.verifiable-credential.template.label", &[("name", &self.word(key)), ("path", &path)])
    }
}

/// The id of the words of a failed check.
pub fn failure_id(failure: VerifyFailure) -> &'static str {
    match failure {
        VerifyFailure::NoIssuerKey => "xlsx.verifiable-credential.failure.no-issuer-key",
        VerifyFailure::IssuerSignature => "xlsx.verifiable-credential.failure.issuer-signature",
        VerifyFailure::HashAlgorithm => "xlsx.verifiable-credential.failure.hash-algorithm",
        VerifyFailure::UnreferencedDisclosure => "xlsx.verifiable-credential.failure.unreferenced-disclosure",
        VerifyFailure::RepeatedDisclosure => "xlsx.verifiable-credential.failure.repeated-disclosure",
        VerifyFailure::Expired => "xlsx.verifiable-credential.failure.expired",
        VerifyFailure::NotYetValid => "xlsx.verifiable-credential.failure.not-yet-valid",
        VerifyFailure::KeyBindingMissing => "xlsx.verifiable-credential.failure.key-binding-missing",
        VerifyFailure::KeyBindingForm => "xlsx.verifiable-credential.failure.key-binding-form",
        VerifyFailure::KeyBindingSignature => "xlsx.verifiable-credential.failure.key-binding-signature",
        VerifyFailure::KeyBindingHash => "xlsx.verifiable-credential.failure.key-binding-hash",
        VerifyFailure::Audience => "xlsx.verifiable-credential.failure.audience",
        VerifyFailure::Nonce => "xlsx.verifiable-credential.failure.nonce",
        VerifyFailure::ValidityForm => "xlsx.verifiable-credential.failure.validity-form",
        VerifyFailure::Digests => "xlsx.verifiable-credential.failure.digests",
        VerifyFailure::DocumentType => "xlsx.verifiable-credential.failure.document-type",
    }
}

/// The id of the words of a refused `response_uri`.
pub fn uri_error_id(error: ibis_vc::DirectPostUriError) -> &'static str {
    use ibis_vc::DirectPostUriError as E;
    match error {
        E::Empty => "xlsx.verifiable-credential.uri.empty",
        E::TooLong => "xlsx.verifiable-credential.uri.too-long",
        E::BadCharacter => "xlsx.verifiable-credential.uri.bad-character",
        E::BadHost => "xlsx.verifiable-credential.uri.bad-host",
        E::NotEncrypted => "xlsx.verifiable-credential.uri.not-encrypted",
        E::NotHttp => "xlsx.verifiable-credential.uri.not-http",
    }
}

/// The id of the words of a presentation refused for its request.
pub fn refusal_id(refusal: PresentRefusal) -> &'static str {
    match refusal {
        PresentRefusal::NoAudience => "xlsx.verifiable-credential.refusal.no-audience",
        PresentRefusal::NoNonce => "xlsx.verifiable-credential.refusal.no-nonce",
    }
}

fn post_failure_id(failure: crate::shell::ai::client::PostFailure) -> &'static str {
    use crate::shell::ai::client::PostFailure as F;
    match failure {
        F::Unreachable => "xlsx.verifiable-credential.net.unreachable",
        F::Timeout => "xlsx.verifiable-credential.net.timeout",
        F::Tls => "xlsx.verifiable-credential.net.tls",
        F::Network => "xlsx.verifiable-credential.net.failed",
    }
}

/// Now, in seconds since 1970 (`clock`: K0072 R19).
pub fn now_seconds() -> i64 {
    (ibis_office_base::clock::unix_millis() / 1000) as i64
}

/// Checks `raw` (an SD-JWT, an SD-JWT+KB, or an mdoc as hex or Base64) with the issuer's public JWK, the time and, when given, the audience and nonce its Key
/// Binding must have. `Err`: it cannot be read as a credential.
pub fn check_credential(raw: &str, issuer_jwk: Option<&str>, audience: Option<&str>, nonce: Option<&str>, now: i64) -> Result<Checked, String> {
    let raw = raw.trim();
    let expect = Expectation { issuer_jwk_json: issuer_jwk, audience, nonce, now, require_key_binding: audience.is_some() || nonce.is_some() };
    let verification = if raw.contains('~') || raw.contains('.') { verify_sd_jwt(raw, &expect)? } else { verify_mdoc_text(raw, &expect)? };
    let failures = verification.failures.iter().map(|f| failure_id(*f).to_string()).collect();
    Ok(Checked { credential: verification.credential, failures })
}

fn optional(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty()).then_some(text)
}

#[cfg(not(target_family = "wasm"))]
fn key_summary(role: KeyRole) -> (Option<String>, Option<String>) {
    keys::load(role)
        .ok()
        .flatten()
        .map(|key| (Some(key.thumbprint_short()), Some(key.to_public_jwk_json())))
        .unwrap_or((None, None))
}

#[ibis_office_macros::editor_ext(VerifiableCredentials)]
impl BaseEditor {
    /// データ > 検証可能な資格情報…: open the pane (on 提示 when the sheet has claims, else on 発行).
    pub fn open_verifiable_credentials(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !crate::shell::mobile_os::has_online_features() {
            return;
        }
        self.commit_cell_edit(cx);
        let field = |value: &str, window: &mut Window, cx: &mut Context<Self>| ShownText::name_input(value, window, cx);
        let area = |window: &mut Window, cx: &mut Context<Self>| cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
        let issuer = crate::shell::settings::get("xlsx.verifiable-credential.issuer").unwrap_or_default();
        let credential_type = crate::shell::settings::get("xlsx.verifiable-credential.type").unwrap_or_default();
        let has_claims = extract_sheet_claims(self.presentation(), self.current_slide).is_some_and(|b| !b.claims.is_empty());
        #[cfg(not(target_family = "wasm"))]
        let ((issuer_thumbprint, issuer_public_jwk), (holder_thumbprint, holder_public_jwk)) =
            (key_summary(KeyRole::Issuer), key_summary(KeyRole::Holder));
        #[cfg(target_family = "wasm")]
        let ((issuer_thumbprint, issuer_public_jwk), (holder_thumbprint, holder_public_jwk)) = ((None, None), (None, None));
        let panel = VerifiableCredentialsPanel {
            tab: if has_claims { Tab::Present as usize } else { Tab::Issue as usize },
            issuer: field(&issuer, window, cx),
            credential_type: field(&credential_type, window, cx),
            claim_name: field("", window, cx),
            include_holder_key: true,
            request: area(window, cx),
            credential: area(window, cx),
            issuer_public_key: area(window, cx),
            audience: field("", window, cx),
            nonce: field("", window, cx),
            import_unverified: false,
            issued: None,
            read_request: None,
            vp_token: None,
            checked: None,
            sending: false,
            message: String::new(),
            is_error: false,
            issuer_thumbprint,
            holder_thumbprint,
            issuer_public_jwk,
            holder_public_jwk,
        };
        let state = self.wb_mut();
        state.close_settings();
        state.panels.verifiable_credentials = Some(panel);
        self.sidebar_open = true;
        #[cfg(target_family = "wasm")]
        self.vc_refresh_web_keys(cx);
        cx.notify();
    }

    fn vc_panel(&self) -> Option<&VerifiableCredentialsPanel> {
        self.sheet_state().and_then(|s| s.panels.verifiable_credentials.as_ref())
    }

    fn vc_say(&mut self, message: String, is_error: bool, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            p.message = message;
            p.is_error = is_error;
        }
        cx.notify();
    }

    fn vc_bindings(&self) -> SheetClaimBindings {
        let slide = self.current_slide;
        extract_sheet_claims(self.presentation(), slide).unwrap_or(SheetClaimBindings { slide, claims: Vec::new(), disclosures: Default::default() })
    }

    pub fn set_verifiable_credentials_tab(&mut self, tab: usize, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            p.tab = tab;
            p.message.clear();
        }
        cx.notify();
    }

    #[cfg(not(target_family = "wasm"))]
    fn vc_refresh_keys(&mut self) {
        let ((issuer, issuer_jwk), (holder, holder_jwk)) = (key_summary(KeyRole::Issuer), key_summary(KeyRole::Holder));
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            p.issuer_thumbprint = issuer;
            p.issuer_public_jwk = issuer_jwk;
            p.holder_thumbprint = holder;
            p.holder_public_jwk = holder_jwk;
        }
    }

    #[cfg(target_family = "wasm")]
    fn vc_set_key_info(&mut self, role: KeyRole, info: Option<keys::WebKeyInfo>) {
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            let (thumb, jwk) = match info {
                Some(info) => (Some(info.thumbprint), Some(info.public_jwk)),
                None => (None, None),
            };
            match role {
                KeyRole::Issuer => {
                    p.issuer_thumbprint = thumb;
                    p.issuer_public_jwk = jwk;
                }
                KeyRole::Holder => {
                    p.holder_thumbprint = thumb;
                    p.holder_public_jwk = jwk;
                }
            }
        }
    }

    #[cfg(target_family = "wasm")]
    fn vc_refresh_web_keys(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let issuer = keys::web_info(KeyRole::Issuer).await.ok().flatten();
            let holder = keys::web_info(KeyRole::Holder).await.ok().flatten();
            this.update(cx, |editor, cx| {
                editor.vc_set_key_info(KeyRole::Issuer, issuer);
                editor.vc_set_key_info(KeyRole::Holder, holder);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 鍵を作る.
    pub fn create_verifiable_credential_key(&mut self, role: KeyRole, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        {
            let said = match keys::create(role) {
                Ok(_) => (text("xlsx.verifiable-credential.key-created").to_string(), false),
                Err(error) => (text(error.message_id()).to_string(), true),
            };
            self.vc_refresh_keys();
            self.vc_say(said.0, said.1, cx);
        }
        #[cfg(target_family = "wasm")]
        {
            cx.spawn(async move |this, cx| {
                let created = keys::web_create(role).await;
                this.update(cx, |editor, cx| match created {
                    Ok(info) => {
                        editor.vc_set_key_info(role, Some(info));
                        editor.vc_say(text("xlsx.verifiable-credential.key-created").to_string(), false, cx);
                    }
                    Err(error) => editor.vc_say(text(error.message_id()).to_string(), true, cx),
                })
                .ok();
            })
            .detach();
        }
    }

    /// 鍵を読み込む…: a private JWK from a file (it is not typed into a field, so the pane never shows it).
    pub fn pick_verifiable_credential_key(&mut self, role: KeyRole, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        {
            let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, filters: Vec::new(), multiple: false, prompt: None });
            cx.spawn_in(window, async move |this, cx| {
                let Ok(Ok(Some(paths))) = picked.await else { return };
                let Some(path) = paths.into_iter().next() else { return };
                this.update(cx, |this, cx| this.import_verifiable_credential_key_file(role, &path, cx)).ok();
            })
            .detach();
        }
        #[cfg(target_family = "wasm")]
        {
            let _ = window;
            cx.spawn(async move |this, cx| {
                let Some(picked) = keys::web_pick_key_file().await else { return };
                let Ok(bytes) = picked else {
                    this.update(cx, |editor, cx| editor.vc_say(text("xlsx.verifiable-credential.file-unreadable").to_string(), true, cx)).ok();
                    return;
                };
                let Ok(jwk) = String::from_utf8(bytes).map(zeroize::Zeroizing::new) else {
                    this.update(cx, |editor, cx| editor.vc_say(text("xlsx.verifiable-credential.file-unreadable").to_string(), true, cx)).ok();
                    return;
                };
                let imported = keys::web_import(role, &jwk).await;
                this.update(cx, |editor, cx| match imported {
                    Ok(info) => {
                        editor.vc_set_key_info(role, Some(info));
                        editor.vc_say(text("xlsx.verifiable-credential.key-imported").to_string(), false, cx);
                    }
                    Err(error) => editor.vc_say(text(error.message_id()).to_string(), true, cx),
                })
                .ok();
            })
            .detach();
        }
    }

    /// Reads the private JWK of `path` as the key of `role`.
    #[cfg(not(target_family = "wasm"))]
    pub fn import_verifiable_credential_key_file(&mut self, role: KeyRole, path: &std::path::Path, cx: &mut Context<Self>) {
        let read = std::fs::metadata(path).ok().filter(|m| m.len() as usize <= MAX_INPUT_BYTES).and_then(|_| std::fs::read_to_string(path).ok());
        let Some(jwk) = read.map(zeroize::Zeroizing::new) else {
            return self.vc_say(text("xlsx.verifiable-credential.file-unreadable").to_string(), true, cx);
        };
        let said = match keys::import(role, &jwk) {
            Ok(_) => (text("xlsx.verifiable-credential.key-imported").to_string(), false),
            Err(error) => (text(error.message_id()).to_string(), true),
        };
        self.vc_refresh_keys();
        self.vc_say(said.0, said.1, cx);
    }

    /// 鍵を削除（確認ダイアログの後に実行。K0072 U5: パネルの上に子の確認ダイアログを出し、閉じるとパネルに戻る）.
    pub fn confirm_delete_verifiable_credential_key(&mut self, role: KeyRole, cx: &mut Context<Self>) {
        self.ask(
            text("xlsx.verifiable-credential.delete-key"),
            text("xlsx.verifiable-credential.delete-key-confirm"),
            std::rc::Rc::new(move |this, cx| this.delete_verifiable_credential_key(role, cx)),
            cx,
        );
    }

    /// 鍵を削除.
    pub fn delete_verifiable_credential_key(&mut self, role: KeyRole, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        {
            keys::delete(role);
            self.vc_refresh_keys();
            self.vc_say(text("xlsx.verifiable-credential.key-deleted").to_string(), false, cx);
        }
        #[cfg(target_family = "wasm")]
        {
            cx.spawn(async move |this, cx| {
                let res = keys::web_delete(role).await;
                this.update(cx, |editor, cx| match res {
                    Ok(()) => {
                        editor.vc_set_key_info(role, None);
                        editor.vc_say(text("xlsx.verifiable-credential.key-deleted").to_string(), false, cx);
                    }
                    Err(error) => editor.vc_say(text(error.message_id()).to_string(), true, cx),
                })
                .ok();
            })
            .detach();
        }
    }

    /// 公開鍵をコピー: the public JWK only.
    pub fn copy_verifiable_credential_public_key(&mut self, role: KeyRole, cx: &mut Context<Self>) {
        #[cfg(not(target_family = "wasm"))]
        {
            match keys::load(role) {
                Ok(Some(key)) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(key.to_public_jwk_json()));
                    self.vc_say(text("xlsx.verifiable-credential.copied").to_string(), false, cx);
                }
                Ok(None) => {}
                Err(error) => self.vc_say(text(error.message_id()).to_string(), true, cx),
            }
        }
        #[cfg(target_family = "wasm")]
        {
            let jwk = self.vc_panel().and_then(|p| match role {
                KeyRole::Issuer => p.issuer_public_jwk.clone(),
                KeyRole::Holder => p.holder_public_jwk.clone(),
            });
            if let Some(jwk) = jwk {
                self.vc_copy(jwk, cx);
            }
        }
    }

    fn vc_copy(&mut self, value: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(value));
        self.vc_say(text("xlsx.verifiable-credential.copied").to_string(), false, cx);
    }

    /// 発行 > ひな形: fill the sheet with a template (one undo step).
    pub fn apply_verifiable_credential_template(&mut self, kind: SdJwtTemplateKind, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let commands = build_sd_jwt_template_commands(self.presentation(), self.current_slide, kind, &ScreenWords);
        self.run_sheet(commands, cx);
        self.vc_say(text("xlsx.verifiable-credential.template-applied").to_string(), false, cx);
    }

    /// 発行 > 選択的に開示 / 常に開示: name the selected range `sd.<name>` (with a `disclose.<name>` check beside it) or `claim.<name>` (one undo step).
    pub fn bind_verifiable_credential_claim(&mut self, selective: bool, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let Some(p) = self.vc_panel() else { return };
        let mut name = p.claim_name.read(cx).value().trim().to_string();
        let range = self.selected_range().or_else(|| self.current_cell().map(|(c, r)| CellRange { first_row: r, first_column: c, last_row: r, last_column: c }));
        let Some(range) = range else { return self.vc_say(text("xlsx.verifiable-credential.bind-error").to_string(), true, cx) };
        // No name typed: the label in the cell on the left (its words in parentheses when it has them, as the templates write).
        if name.is_empty() && range.first_column > 0
            && let Some((_, sheet)) = self.current_sheet()
            && let Some(left) = sheet.cell(range.first_row, range.first_column - 1)
        {
            let t = left.text.trim();
            name = match (t.rfind('('), t.rfind(')')) {
                (Some(open), Some(close)) if open + 1 < close => t[open + 1..close].trim().to_string(),
                _ => t.to_string(),
            };
        }
        let Some((full, commands)) = bind_range_as_sd_claim_commands(self.presentation(), self.current_slide, range, &name, selective) else {
            return self.vc_say(text("xlsx.verifiable-credential.bind-error").to_string(), true, cx);
        };
        self.run_sheet(commands, cx);
        self.vc_say(tr("xlsx.verifiable-credential.bound", &[("name", &full)]), false, cx);
    }

    pub fn set_verifiable_credential_include_holder_key(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            p.include_holder_key = on;
        }
        cx.notify();
    }

    /// Builds the shared SD-JWT and mdoc issuance options from the sheet and panel fields (unified between desktop and WebCrypto).
    fn vc_prepare_issue_options(&mut self, holder_public_key: Option<P256PublicKey>, cx: &mut Context<Self>) -> Option<(SheetClaimBindings, SdJwtOptions, MdocOptions)> {
        let bindings = self.vc_bindings();
        if bindings.claims.is_empty() {
            self.vc_say(text("xlsx.verifiable-credential.no-claims").to_string(), true, cx);
            return None;
        }
        let p = self.vc_panel()?;
        let (iss, vct) = (p.issuer.read(cx).value().trim().to_string(), p.credential_type.read(cx).value().trim().to_string());
        // The issuer and type typed are kept for the next time (K0072 D5).
        for (key, value) in [("xlsx.verifiable-credential.issuer", &iss), ("xlsx.verifiable-credential.type", &vct)] {
            if value.is_empty() {
                crate::shell::settings::remove(key);
            } else {
                crate::shell::settings::set(key, value);
            }
        }
        let now = now_seconds();
        let options = SdJwtOptions {
            default_iss: Some(if iss.is_empty() { ibis_vc::TEMPLATE_ISSUER.to_string() } else { iss }),
            default_vct: (!vct.is_empty()).then(|| vct.clone()),
            default_iat: Some(now),
            holder_public_jwk: holder_public_key.map(|key| key.to_public_jwk()),
            ..SdJwtOptions::default()
        };
        let mdoc_options = MdocOptions {
            doc_type: if vct.is_empty() { MdocOptions::default().doc_type } else { vct },
            holder_public_key,
            issued_at: Some(now),
            ..MdocOptions::default()
        };
        Some((bindings, options, mdoc_options))
    }

    fn vc_record_issued(&mut self, sd_jwt: ibis_vc::SdJwtOutput, mdoc: ibis_vc::MdocOutput, claims: usize, selective: usize, cx: &mut Context<Self>) {
        let issued = Issued {
            sd_jwt: sd_jwt.sd_jwt_all,
            mdoc: mdoc.base64url_all,
            claims,
            selective,
        };
        let message = crate::shell::i18n::plural(
            "xlsx.verifiable-credential.issued",
            Some(issued.claims as u64),
            &[("count", &issued.claims.to_string()), ("selective", &issued.selective.to_string())],
        );
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            p.issued = Some(issued);
        }
        self.vc_say(message, false, cx);
    }

    fn vc_record_presentation(&mut self, vp_token: String, disclosed: usize, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            p.vp_token = Some(vp_token);
        }
        self.vc_say(
            crate::shell::i18n::plural("xlsx.verifiable-credential.presented", Some(disclosed as u64), &[("count", &disclosed.to_string())]),
            false,
            cx,
        );
    }

    /// The SD-JWT VC and the mdoc of the sheet, signed with the issuer's key (the holder's public key in `cnf` when `with_holder`).
    #[cfg(not(target_family = "wasm"))]
    fn vc_issue_now(&mut self, holder: Option<&Es256KeyPair>, cx: &mut Context<Self>) -> Option<(SheetClaimBindings, ibis_vc::SdJwtOutput, ibis_vc::MdocOutput)> {
        let issuer_key = match keys::load(KeyRole::Issuer) {
            Ok(Some(key)) => key,
            Ok(None) => {
                self.vc_say(text("xlsx.verifiable-credential.no-issuer-key-guide").to_string(), true, cx);
                return None;
            }
            Err(error) => {
                self.vc_say(text(error.message_id()).to_string(), true, cx);
                return None;
            }
        };
        let holder_pub = holder.map(P256PublicKey::from_keypair);
        let (bindings, options, mdoc_options) = self.vc_prepare_issue_options(holder_pub, cx)?;
        let sd_jwt = issue_sd_jwt(&bindings, &options, &issuer_key);
        let mdoc = issue_mdoc(&bindings, &mdoc_options, &issuer_key);
        Some((bindings, sd_jwt, mdoc))
    }

    /// 発行.
    pub fn issue_verifiable_credential(&mut self, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        #[cfg(not(target_family = "wasm"))]
        {
            let Some(p) = self.vc_panel() else { return };
            let holder = if p.include_holder_key {
                match keys::load(KeyRole::Holder) {
                    Ok(Some(key)) => Some(key),
                    Ok(None) => return self.vc_say(text("xlsx.verifiable-credential.no-holder-key-guide").to_string(), true, cx),
                    Err(error) => return self.vc_say(text(error.message_id()).to_string(), true, cx),
                }
            } else {
                None
            };
            let Some((bindings, sd_jwt, mdoc)) = self.vc_issue_now(holder.as_ref(), cx) else { return };
            let claims = bindings.claims.len();
            let selective = bindings.claims.iter().filter(|c| c.selective).count();
            self.vc_record_issued(sd_jwt, mdoc, claims, selective, cx);
        }
        #[cfg(target_family = "wasm")]
        {
            let Some(p) = self.vc_panel() else { return };
            let Some(issuer_pub) = p.issuer_public_jwk.as_deref().and_then(P256PublicKey::from_jwk_json) else {
                return self.vc_say(text("xlsx.verifiable-credential.no-issuer-key-guide").to_string(), true, cx);
            };
            let holder_pub = if p.include_holder_key {
                match p.holder_public_jwk.as_deref().and_then(P256PublicKey::from_jwk_json) {
                    Some(pub_key) => Some(pub_key),
                    None => return self.vc_say(text("xlsx.verifiable-credential.no-holder-key-guide").to_string(), true, cx),
                }
            } else {
                None
            };
            let Some((bindings, options, mdoc_options)) = self.vc_prepare_issue_options(holder_pub, cx) else { return };
            let claims = bindings.claims.len();
            let selective = bindings.claims.iter().filter(|c| c.selective).count();
            let prepared_sd = prepare_sd_jwt(&bindings, &options);
            let prepared_mdoc = prepare_mdoc(&bindings, &mdoc_options, &issuer_pub);
            cx.spawn(async move |this, cx| {
                let sd_sig = keys::web_sign(KeyRole::Issuer, prepared_sd.signing_input().as_bytes()).await;
                let ds_sig = match prepared_mdoc.ds_cert_tbs() {
                    Some(tbs) => Some(keys::web_sign(KeyRole::Issuer, tbs).await),
                    None => None,
                };
                let mso_sig = keys::web_sign(KeyRole::Issuer, prepared_mdoc.mso_signing_input()).await;
                this.update(cx, |editor, cx| {
                    let sd_sig = match sd_sig {
                        Ok(s) => s,
                        Err(e) => return editor.vc_say(text(e.message_id()).to_string(), true, cx),
                    };
                    let ds_sig = match ds_sig {
                        Some(Ok(s)) => Some(s),
                        Some(Err(e)) => return editor.vc_say(text(e.message_id()).to_string(), true, cx),
                        None => None,
                    };
                    let mso_sig = match mso_sig {
                        Ok(s) => s,
                        Err(e) => return editor.vc_say(text(e.message_id()).to_string(), true, cx),
                    };
                    let sd_jwt = prepared_sd.finish(&sd_sig);
                    let mdoc = prepared_mdoc.finish(ds_sig.as_ref(), &mso_sig);
                    editor.vc_record_issued(sd_jwt, mdoc, claims, selective, cx);
                })
                .ok();
            })
            .detach();
        }
    }

    pub fn copy_verifiable_credential_sd_jwt(&mut self, cx: &mut Context<Self>) {
        if let Some(value) = self.vc_panel().and_then(|p| p.issued.as_ref()).map(|i| i.sd_jwt.clone()) {
            self.vc_copy(value, cx);
        }
    }

    pub fn copy_verifiable_credential_mdoc(&mut self, cx: &mut Context<Self>) {
        if let Some(value) = self.vc_panel().and_then(|p| p.issued.as_ref()).map(|i| i.mdoc.clone()) {
            self.vc_copy(value, cx);
        }
    }

    /// 提示 > 要求を読む: the request's claims become the ones to disclose (the `disclose.*` checks of the sheet: one undo step). Pasting a request
    /// connects to nothing (K0072 P8).
    pub fn read_verifiable_credential_request(&mut self, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let Some(p) = self.vc_panel() else { return };
        let raw = p.request.read(cx).value().to_string();
        if raw.len() > MAX_INPUT_BYTES {
            return self.vc_say(text("xlsx.verifiable-credential.too-long").to_string(), true, cx);
        }
        let Some(request) = Oid4vpRequest::parse(&raw) else {
            return self.vc_say(text("xlsx.verifiable-credential.request-invalid").to_string(), true, cx);
        };
        let bindings = self.vc_bindings();
        if !request.requested_claims.is_empty() {
            let requested: Vec<&str> = request.requested_claims.iter().map(String::as_str).collect();
            let commands = bindings.set_disclose_commands(self.presentation(), &requested, true);
            if !commands.is_empty() {
                self.run_sheet(commands, cx);
            }
        }
        let message = match request.presentation_target() {
            Ok((verifier, _)) => (crate::shell::i18n::plural("xlsx.verifiable-credential.request-read", Some(request.requested_claims.len() as u64), &[("verifier", &verifier), ("count", &request.requested_claims.len().to_string())]), false),
            Err(refusal) => (text(refusal_id(refusal)).to_string(), true),
        };
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            p.read_request = Some(request);
            p.vp_token = None;
        }
        self.vc_say(message.0, message.1, cx);
    }

    /// 提示 > a claim's check: disclose it or not (one undo step).
    pub fn toggle_verifiable_credential_disclosure(&mut self, path: &str, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let bindings = self.vc_bindings();
        let commands = bindings.toggle_claim_disclose_commands(self.presentation(), path);
        if !commands.is_empty() {
            self.run_sheet(commands, cx);
        }
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            p.vp_token = None;
        }
        cx.notify();
    }

    /// 提示を作る: the SD-JWT VC of the sheet bound to the holder's key, with the disclosures chosen and a Key Binding JWT for the request's verifier
    /// and nonce. A request without a real verifier or a nonce makes nothing (K0072 P3).
    pub fn create_verifiable_credential_presentation(&mut self, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let Some(request) = self.vc_panel().and_then(|p| p.read_request.clone()) else {
            return self.vc_say(text("xlsx.verifiable-credential.request-invalid").to_string(), true, cx);
        };
        let (audience, nonce) = match request.presentation_target() {
            Ok((a, n)) => (a.to_string(), n.to_string()),
            Err(refusal) => return self.vc_say(text(refusal_id(refusal)).to_string(), true, cx),
        };
        #[cfg(not(target_family = "wasm"))]
        {
            let holder = match keys::load(KeyRole::Holder) {
                Ok(Some(key)) => key,
                Ok(None) => return self.vc_say(text("xlsx.verifiable-credential.no-holder-key-guide").to_string(), true, cx),
                Err(error) => return self.vc_say(text(error.message_id()).to_string(), true, cx),
            };
            let Some((bindings, sd_jwt, _)) = self.vc_issue_now(Some(&holder), cx) else { return };
            let kb = sd_jwt.attach_key_binding(&audience, &nonce, now_seconds(), &holder);
            let disclosed = bindings.claims.iter().filter(|c| c.disclose).count();
            self.vc_record_presentation(kb.vp_token, disclosed, cx);
        }
        #[cfg(target_family = "wasm")]
        {
            let Some(p) = self.vc_panel() else { return };
            let Some(holder_pub) = p.holder_public_jwk.as_deref().and_then(P256PublicKey::from_jwk_json) else {
                return self.vc_say(text("xlsx.verifiable-credential.no-holder-key-guide").to_string(), true, cx);
            };
            if p.issuer_public_jwk.is_none() {
                return self.vc_say(text("xlsx.verifiable-credential.no-issuer-key-guide").to_string(), true, cx);
            }
            let Some((bindings, options, _)) = self.vc_prepare_issue_options(Some(holder_pub), cx) else { return };
            let disclosed = bindings.claims.iter().filter(|c| c.disclose).count();
            let prepared_sd = prepare_sd_jwt(&bindings, &options);
            let now = now_seconds();
            cx.spawn(async move |this, cx| {
                let issuer_sig = match keys::web_sign(KeyRole::Issuer, prepared_sd.signing_input().as_bytes()).await {
                    Ok(sig) => sig,
                    Err(e) => {
                        this.update(cx, |editor, cx| editor.vc_say(text(e.message_id()).to_string(), true, cx)).ok();
                        return;
                    }
                };
                let sd_jwt = prepared_sd.finish(&issuer_sig);
                let (normalized, sd_hash, kb_input) = build_kb_jwt_signing_input(&sd_jwt.sd_jwt_presentation, &audience, &nonce, now);
                let holder_sig = match keys::web_sign(KeyRole::Holder, kb_input.as_bytes()).await {
                    Ok(sig) => sig,
                    Err(e) => {
                        this.update(cx, |editor, cx| editor.vc_say(text(e.message_id()).to_string(), true, cx)).ok();
                        return;
                    }
                };
                let kb = assemble_kb_jwt_from_raw_sig(&normalized, sd_hash, &kb_input, &holder_sig);
                this.update(cx, |editor, cx| editor.vc_record_presentation(kb.vp_token, disclosed, cx)).ok();
            })
            .detach();
        }
    }

    pub fn copy_verifiable_credential_vp_token(&mut self, cx: &mut Context<Self>) {
        if let Some(value) = self.vc_panel().and_then(|p| p.vp_token.clone()) {
            self.vc_copy(value, cx);
        }
    }

    /// 送信: the vp_token to the request's `response_uri` by `direct_post` (`https://`, or `http://` to this computer; no redirect is followed). The
    /// pane's fields stay as they are whatever the answer.
    pub fn send_verifiable_credential_presentation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.vc_panel() else { return };
        if p.sending {
            return;
        }
        let (Some(request), Some(vp_token)) = (p.read_request.clone(), p.vp_token.clone()) else { return };
        let Some(uri) = request.response_uri.clone() else {
            return self.vc_say(text("xlsx.verifiable-credential.no-response-uri").to_string(), true, cx);
        };
        let uri = match validate_direct_post_uri(&uri) {
            Ok(valid) => valid.uri,
            Err(error) => return self.vc_say(text(uri_error_id(error)).to_string(), true, cx),
        };
        let body = request.build_direct_post_body(&vp_token);
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            p.sending = true;
        }
        self.vc_say(text("xlsx.verifiable-credential.sending").to_string(), false, cx);
        cx.spawn_in(window, async move |this, cx| {
            #[cfg(not(target_family = "wasm"))]
            let answer = cx.background_executor().spawn(async move { crate::shell::ai::client::post_form(&uri, &body, POST_SECONDS) }).await;
            #[cfg(target_family = "wasm")]
            let answer = keys::web_direct_post(&uri, &body, POST_SECONDS * 1000).await;
            this.update(cx, |editor, cx| editor.verifiable_credential_sent(answer, cx)).ok();
        })
        .detach();
    }

    /// The verifier's answer to 送信.
    pub fn verifiable_credential_sent(&mut self, answer: Result<(u32, String), crate::shell::ai::client::PostFailure>, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            p.sending = false;
        }
        let said = match answer {
            Ok((status, body)) if (200..300).contains(&status) => {
                let next = redirect_of(&body);
                match next {
                    Some(uri) => (tr("xlsx.verifiable-credential.sent-redirect", &[("status", &status.to_string()), ("uri", &uri)]), false),
                    None => (tr("xlsx.verifiable-credential.sent", &[("status", &status.to_string())]), false),
                }
            }
            Ok((status, _)) => (tr("xlsx.verifiable-credential.send-refused", &[("status", &status.to_string())]), true),
            Err(failure) => (text(post_failure_id(failure)).to_string(), true),
        };
        self.vc_say(said.0, said.1, cx);
    }

    /// 検証.
    pub fn verify_verifiable_credential(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.vc_panel() else { return };
        let raw = p.credential.read(cx).value().to_string();
        if raw.len() > MAX_INPUT_BYTES {
            return self.vc_say(text("xlsx.verifiable-credential.too-long").to_string(), true, cx);
        }
        let key = p.issuer_public_key.read(cx).value().to_string();
        if key.len() > MAX_INPUT_BYTES {
            return self.vc_say(text("xlsx.verifiable-credential.too-long").to_string(), true, cx);
        }
        let (audience, nonce) = (p.audience.read(cx).value().to_string(), p.nonce.read(cx).value().to_string());
        match check_credential(&raw, optional(&key), optional(&audience), optional(&nonce), now_seconds()) {
            Ok(checked) => {
                let said = if checked.is_verified() { ("xlsx.verifiable-credential.verified", false) } else { ("xlsx.verifiable-credential.not-verified", true) };
                if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
                    p.checked = Some(checked);
                }
                self.vc_say(text(said.0).to_string(), said.1, cx);
            }
            Err(_) => {
                if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
                    p.checked = None;
                }
                self.vc_say(text("xlsx.verifiable-credential.read-failed").to_string(), true, cx);
            }
        }
    }

    pub fn set_verifiable_credential_import_unverified(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(p) = self.wb_mut().panels.verifiable_credentials.as_mut() {
            p.import_unverified = on;
        }
        cx.notify();
    }

    /// シートに読み込む: the checked credential's claims into the sheet (one undo step). A credential that could not be verified is read only when
    /// 検証できないものも読み込む is checked (K0072 S4).
    pub fn import_verifiable_credential(&mut self, cx: &mut Context<Self>) {
        self.commit_cell_edit(cx);
        let Some(p) = self.vc_panel() else { return };
        let Some(checked) = p.checked.clone() else { return };
        if !checked.is_verified() && !p.import_unverified {
            return self.vc_say(text("xlsx.verifiable-credential.not-verified").to_string(), true, cx);
        }
        let commands = checked.credential.build_sheet_commands(self.presentation(), self.current_slide);
        self.run_sheet(commands, cx);
        self.vc_say(text("xlsx.verifiable-credential.imported").to_string(), false, cx);
    }

    /// The pane (the right pane's chain, `edit_panels.rs`).
    pub fn verifiable_credentials_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.vc_panel()?;
        let tab = p.tab;
        let issuer_key = p.issuer_thumbprint.clone();
        let holder_key = p.holder_thumbprint.clone();
        let muted = cx.theme().muted_foreground;
        let key_row = |role: KeyRole, thumb: Option<String>, cx: &mut Context<Self>| {
            let (label, id) = match role {
                KeyRole::Issuer => ("xlsx.verifiable-credential.issuer-key", "issuer"),
                KeyRole::Holder => ("xlsx.verifiable-credential.holder-key", "holder"),
            };
            let has = thumb.is_some();
            let shown = thumb.unwrap_or_else(|| text("xlsx.verifiable-credential.no-key").to_string());
            v_flex()
                .gap_1()
                .child(control_row(text(label), div().text_sm().child(SharedString::from(shown))))
                .child(button_group([
                    ButtonGroupItem::new(format!("vc-create-{id}-key"), text("xlsx.verifiable-credential.create-key"))
                        .on_click(cx.listener(move |this, _, _, cx| this.create_verifiable_credential_key(role, cx))),
                    ButtonGroupItem::new(format!("vc-import-{id}-key"), text("xlsx.verifiable-credential.import-key"))
                        .on_click(cx.listener(move |this, _, window, cx| this.pick_verifiable_credential_key(role, window, cx))),
                    ButtonGroupItem::new(format!("vc-copy-{id}-public-key"), text("xlsx.verifiable-credential.copy-public-key"))
                        .disabled(!has)
                        .on_click(cx.listener(move |this, _, _, cx| this.copy_verifiable_credential_public_key(role, cx))),
                    ButtonGroupItem::new(format!("vc-delete-{id}-key"), text("xlsx.verifiable-credential.delete-key"))
                        .kind(ActionButtonKind::Destructive)
                        .disabled(!has)
                        .on_click(cx.listener(move |this, _, _, cx| this.confirm_delete_verifiable_credential_key(role, cx))),
                ]))
        };
        let message = p.message.clone();
        let is_error = p.is_error;
        let (body, footer) = match tab {
            t if t == Tab::Issue as usize => {
                let include = p.include_holder_key;
                let issued = p.issued.clone();
                let (iss, vct, name) = (p.issuer.clone(), p.credential_type.clone(), p.claim_name.clone());
                // Without a key, what to do comes first (K0072 K8).
                let body = v_flex()
                    .gap_3()
                    .when(issuer_key.is_none(), |b| b.child(div().text_sm().text_color(muted).child(text("xlsx.verifiable-credential.no-issuer-key-guide"))))
                    .child(control_row(
                        text("xlsx.verifiable-credential.template"),
                        button_group([
                            ButtonGroupItem::new("vc-template-pid", text("xlsx.verifiable-credential.template-pid"))
                                .on_click(cx.listener(|this, _, _, cx| this.apply_verifiable_credential_template(SdJwtTemplateKind::Pid, cx))),
                            ButtonGroupItem::new("vc-template-mdl", text("xlsx.verifiable-credential.template-mdl"))
                                .on_click(cx.listener(|this, _, _, cx| this.apply_verifiable_credential_template(SdJwtTemplateKind::Iso18013Mdl, cx))),
                        ])
                        .stacked(),
                    ))
                    .child(text_field_row(text("xlsx.verifiable-credential.claim-name"), text_field(&name).full_width()))
                    .child(button_group([
                        ButtonGroupItem::new("vc-bind-selective", text("xlsx.verifiable-credential.bind-selective"))
                            .on_click(cx.listener(|this, _, _, cx| this.bind_verifiable_credential_claim(true, cx))),
                        ButtonGroupItem::new("vc-bind-always", text("xlsx.verifiable-credential.bind-always"))
                            .on_click(cx.listener(|this, _, _, cx| this.bind_verifiable_credential_claim(false, cx))),
                    ]))
                    .child(text_field_row(text("xlsx.verifiable-credential.issuer"), text_field(&iss).full_width()))
                    .child(text_field_row(text("xlsx.verifiable-credential.type"), text_field(&vct).full_width()))
                    .child(checkbox_row(
                        "",
                        [checkbox_button(
                            "vc-include-holder-key",
                            text("xlsx.verifiable-credential.include-holder-key"),
                            include,
                            false,
                            cx.listener(move |this, _, _, cx| this.set_verifiable_credential_include_holder_key(!include, cx)),
                        )],
                    ))
                    .child(key_row(KeyRole::Issuer, issuer_key.clone(), cx))
                    .when(include, |b| b.child(key_row(KeyRole::Holder, holder_key.clone(), cx)))
                    .when_some(issued.as_ref(), |b, _| {
                        b.child(button_group([
                            ButtonGroupItem::new("vc-copy-sd-jwt", text("xlsx.verifiable-credential.copy-sd-jwt"))
                                .on_click(cx.listener(|this, _, _, cx| this.copy_verifiable_credential_sd_jwt(cx))),
                            ButtonGroupItem::new("vc-copy-mdoc", text("xlsx.verifiable-credential.copy-mdoc"))
                                .on_click(cx.listener(|this, _, _, cx| this.copy_verifiable_credential_mdoc(cx))),
                        ]))
                    });
                let can_issue = issuer_key.is_some() && (!include || holder_key.is_some());
                let footer = ActionDefinition::new("vc-issue", text("xlsx.verifiable-credential.issue-credential"), ActionButtonKind::Primary)
                    .disabled(!can_issue)
                    .on_click(cx.listener(|this, _, _, cx| this.issue_verifiable_credential(cx)));
                (body.into_any_element(), footer)
            }
            t if t == Tab::Verify as usize => {
                let checked = p.checked.clone();
                let import_unverified = p.import_unverified;
                let (credential, key, audience, nonce) = (p.credential.clone(), p.issuer_public_key.clone(), p.audience.clone(), p.nonce.clone());
                let verified = checked.as_ref().is_some_and(Checked::is_verified);
                let result = checked.as_ref().map(|c| {
                    let (words, color) = if c.is_verified() {
                        (text("xlsx.verifiable-credential.verified"), cx.theme().success)
                    } else {
                        (text("xlsx.verifiable-credential.not-verified"), cx.theme().danger)
                    };
                    let format = match c.credential.format {
                        ParsedCredentialFormat::SdJwt => "SD-JWT",
                        ParsedCredentialFormat::Mdoc => "mdoc",
                    };
                    let badge = div().relative().text_sm().font_weight(FontWeight::SEMIBOLD).text_color(color).child(words);
                    #[cfg(feature = "scenarios")]
                    let badge = badge.child(
                        canvas(|_, _, _| (), |b, _, _, _| crate::shell::scenario::button_probe::record_bounds("vc-verify-badge", b))
                            .absolute()
                            .inset_0(),
                    );
                    v_flex()
                        .gap_1()
                        .child(badge)
                        .child(div().text_sm().child(SharedString::from(format!("{format} · {}", c.credential.vct_or_doctype)))) // i18n-ok（規格の名前と資格情報の種類）
                        .children(c.failures.iter().map(|id| div().text_sm().text_color(cx.theme().danger).child(text(id))))
                });
                let body = v_flex()
                    .gap_3()
                    .child(control_row(text("xlsx.verifiable-credential.credential"), text_area_field(&credential)).stacked())
                    .child(control_row(text("xlsx.verifiable-credential.issuer-public-key"), text_area_field(&key)).stacked())
                    .child(text_field_row(text("xlsx.verifiable-credential.expected-audience"), text_field(&audience).full_width()))
                    .child(text_field_row(text("xlsx.verifiable-credential.expected-nonce"), text_field(&nonce).full_width()))
                    .children(result)
                    .when(checked.is_some(), |b| {
                        b.child(checkbox_row(
                            "",
                            [checkbox_button(
                                "vc-import-unverified",
                                text("xlsx.verifiable-credential.import-unverified"),
                                import_unverified,
                                verified,
                                cx.listener(move |this, _, _, cx| this.set_verifiable_credential_import_unverified(!import_unverified, cx)),
                            )],
                        ))
                        .child(button_group([ButtonGroupItem::new("vc-import", text("xlsx.verifiable-credential.import"))
                            .disabled(!verified && !import_unverified)
                            .on_click(cx.listener(|this, _, _, cx| this.import_verifiable_credential(cx)))]))
                    });
                let footer = ActionDefinition::new("vc-verify", text("xlsx.verifiable-credential.verify-credential"), ActionButtonKind::Primary)
                    .on_click(cx.listener(|this, _, _, cx| this.verify_verifiable_credential(cx)));
                (body.into_any_element(), footer)
            }
            _ => {
                let request = p.request.clone();
                let can_send = p.vp_token.is_some() && p.read_request.as_ref().is_some_and(|r| r.response_uri.is_some()) && !p.sending;
                let has_vp = p.vp_token.is_some();
                let has_request = p.read_request.is_some();
                let bindings = self.vc_bindings();
                let mut claims = bindings.claims.iter().filter(|c| c.selective).map(|c| (c.path_str.clone(), c.value.to_json(), c.disclose)).collect::<Vec<_>>();
                let total_claims = claims.len();
                if total_claims > MAX_SHOWN_CLAIMS {
                    claims.truncate(MAX_SHOWN_CLAIMS);
                }
                let shown_claims = claims.len();
                let body = v_flex()
                    .gap_3()
                    .when(holder_key.is_none(), |b| b.child(div().text_sm().text_color(muted).child(text("xlsx.verifiable-credential.no-holder-key-guide"))))
                    .when(issuer_key.is_none(), |b| b.child(div().text_sm().text_color(muted).child(text("xlsx.verifiable-credential.no-issuer-key-guide"))))
                    .child(control_row(text("xlsx.verifiable-credential.request"), text_area_field(&request)).stacked())
                    .child(button_group([ButtonGroupItem::new("vc-read-request", text("xlsx.verifiable-credential.read-request"))
                        .on_click(cx.listener(|this, _, _, cx| this.read_verifiable_credential_request(cx)))]))
                    .when(total_claims > shown_claims, |b| {
                        b.child(div().text_sm().text_color(muted).child(tr(
                            "xlsx.verifiable-credential.claims-truncated",
                            &[("shown", &shown_claims.to_string()), ("total", &total_claims.to_string())],
                        )))
                    })
                    .when(!claims.is_empty(), |b| {
                        b.child(checkbox_row(
                            text("xlsx.verifiable-credential.claims"),
                            claims.into_iter().enumerate().map(|(i, (path, value, disclose))| {
                                let shown = format!("{path} = {value}"); // i18n-ok（クレームの名前と値はシートのもの）
                                checkbox_button(("vc-disclose", i), shown, disclose, false, cx.listener(move |this, _, _, cx| this.toggle_verifiable_credential_disclosure(&path, cx)))
                            }),
                        )
                        .stacked())
                    })
                    .child(key_row(KeyRole::Holder, holder_key.clone(), cx))
                    .when(has_vp, |b| {
                        b.child(button_group([
                            ButtonGroupItem::new("vc-copy-vp-token", text("xlsx.verifiable-credential.copy-vp-token"))
                                .on_click(cx.listener(|this, _, _, cx| this.copy_verifiable_credential_vp_token(cx))),
                            ButtonGroupItem::new("vc-send", text("xlsx.verifiable-credential.send"))
                                .kind(ActionButtonKind::Primary)
                                .disabled(!can_send)
                                .on_click(cx.listener(|this, _, window, cx| this.send_verifiable_credential_presentation(window, cx))),
                        ]))
                    });
                let footer = ActionDefinition::new("vc-present", text("xlsx.verifiable-credential.create-presentation"), ActionButtonKind::Primary)
                    .disabled(!has_request || holder_key.is_none() || issuer_key.is_none())
                    .on_click(cx.listener(|this, _, _, cx| this.create_verifiable_credential_presentation(cx)));
                (body.into_any_element(), footer)
            }
        };
        let body = v_flex()
            .gap_3()
            .child(body)
            .when(!message.is_empty(), |b| {
                b.child(div().text_color(if is_error { cx.theme().danger } else { cx.theme().foreground }).children(panel_message(&message)))
            })
            .into_any_element();
        let labels = [text("xlsx.verifiable-credential.tab-present"), text("xlsx.verifiable-credential.tab-issue"), text("xlsx.verifiable-credential.tab-verify")];
        Some(
            SidebarPanel::with_footer(text("xlsx.verifiable-credential.title"), body, action_bar().action(footer))
                .header_tabs("vc-tabs", labels, tab, |e, i, cx| e.set_verifiable_credentials_tab(i, cx), cx),
        )
    }
}

/// The `redirect_uri` of a verifier's JSON answer to `direct_post` (OpenID4VP 1.0 section 8.2), if it gives one.
fn redirect_of(body: &str) -> Option<String> {
    let value = ibis_vc::ClaimValue::parse_json(body.trim()).ok()?;
    value.as_object()?.get("redirect_uri")?.as_str().map(str::to_string)
}
