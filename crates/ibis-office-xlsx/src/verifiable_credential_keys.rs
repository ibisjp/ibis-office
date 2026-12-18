// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The two keys of the verifiable credentials panel (K0072 D3-A, D4-B): the issuer's (it signs what the sheet issues) and the holder's (it signs the
//! Key Binding JWT of a presentation and is named in `cnf.jwk`).
//!
//! - On desktop, a private key is never kept in plain text: it is sealed as the AI keys are (`shell::ai::key_seal`: AES-256-GCM, the seal's own key
//!   in a file of its own beside the settings file) and the settings file has only the sealed value (`xlsx.verifiable-credential.issuer-key-sealed`,
//!   `xlsx.verifiable-credential.holder-key-sealed`), bound to its role as AAD. Masanork's `vc_transport.rs` places (`vc-keys.json`, macOS keychain,
//!   Secret Service) are neither read nor written (K6).
//! - In the browser (`wasm`), every private key is a non-extractable WebCrypto `CryptoKey` (`extractable: false`) stored in IndexedDB
//!   (`ibisoffice-verifiable-credentials`); neither JS nor WebAssembly can read the private scalar `d` (K11, W4).

#[cfg(not(target_family = "wasm"))]
use crate::shell::ai::key_seal;
#[cfg(not(target_family = "wasm"))]
use ibis_vc::Es256KeyPair;

/// Whose key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyRole {
    Issuer,
    Holder,
}

impl KeyRole {
    /// The settings key of the sealed private key (also the associated data of its seal).
    pub fn setting(self) -> &'static str {
        match self {
            KeyRole::Issuer => "xlsx.verifiable-credential.issuer-key-sealed",
            KeyRole::Holder => "xlsx.verifiable-credential.holder-key-sealed",
        }
    }

    /// The role key used in the browser WebCrypto IndexedDB store.
    #[cfg(target_family = "wasm")]
    pub fn web_name(self) -> &'static str {
        match self {
            KeyRole::Issuer => "issuer",
            KeyRole::Holder => "holder",
        }
    }
}

/// Why a key could not be used. The screen says it in the user's language (`message_id`); none of them carries the key or the text the user gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyError {
    /// The text is not an EC P-256 private JWK (no `d`, another curve, a point that is not on the curve).
    NotAPrivateKey,
    /// The seal file is gone or changed: the key cannot be opened (make or read it again).
    SealLost,
    /// The settings folder or browser WebCrypto/IndexedDB store cannot keep it.
    Unavailable,
}

impl KeyError {
    pub fn message_id(self) -> &'static str {
        match self {
            KeyError::NotAPrivateKey => "xlsx.verifiable-credential.error.not-a-private-key",
            KeyError::SealLost => "xlsx.verifiable-credential.error.key-seal-lost",
            KeyError::Unavailable => "xlsx.verifiable-credential.error.key-unavailable",
        }
    }
}

#[cfg(not(target_family = "wasm"))]
fn store(role: KeyRole, key: &Es256KeyPair) -> Result<(), KeyError> {
    let jwk = key.to_private_jwk_json();
    let sealed = key_seal::seal(role.setting(), &jwk).map_err(|_| KeyError::Unavailable)?;
    crate::shell::settings::set(role.setting(), &sealed);
    Ok(())
}

/// The key of `role`, if one was made or read (`Ok(None)`: none).
#[cfg(not(target_family = "wasm"))]
pub fn load(role: KeyRole) -> Result<Option<Es256KeyPair>, KeyError> {
    let Some(sealed) = crate::shell::settings::get(role.setting()).filter(|s| !s.trim().is_empty()) else { return Ok(None) };
    let jwk = zeroize::Zeroizing::new(key_seal::open(role.setting(), &sealed).map_err(|_| KeyError::SealLost)?);
    Es256KeyPair::from_jwk_json(&jwk).map(Some).ok_or(KeyError::SealLost)
}

/// Makes a new key for `role` (from the operating system's random source) and keeps it sealed, in place of the one there was.
#[cfg(not(target_family = "wasm"))]
pub fn create(role: KeyRole) -> Result<Es256KeyPair, KeyError> {
    let key = Es256KeyPair::generate();
    store(role, &key)?;
    Ok(key)
}

/// Reads a private JWK (an EC P-256 key with `d`) for `role` and keeps it sealed. A public key alone, another curve or a point off the curve is refused.
#[cfg(not(target_family = "wasm"))]
pub fn import(role: KeyRole, jwk_json: &str) -> Result<Es256KeyPair, KeyError> {
    let key = Es256KeyPair::from_jwk_json(jwk_json).ok_or(KeyError::NotAPrivateKey)?;
    store(role, &key)?;
    Ok(key)
}

/// Forgets the key of `role`.
#[cfg(not(target_family = "wasm"))]
pub fn delete(role: KeyRole) {
    crate::shell::settings::remove(role.setting());
}

/// Public metadata of a browser WebCrypto key (the private key stays non-extractable inside IndexedDB/WebCrypto).
#[cfg(target_family = "wasm")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebKeyInfo {
    pub thumbprint: String,
    pub public_jwk: String,
}

#[cfg(target_family = "wasm")]
mod web_bridge {
    use js_sys::{Promise, Reflect, Uint8Array};
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::JsFuture;

    use super::{KeyError, KeyRole, WebKeyInfo};
    use crate::shell::ai::client::PostFailure;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = window, js_name = ibisOfficePickVcKeyFile)]
        fn js_pick_vc_key_file() -> Promise;
        #[wasm_bindgen(js_namespace = window, js_name = ibisOfficeVcKeyCreate)]
        fn js_vc_key_create(role: &str) -> Promise;
        #[wasm_bindgen(js_namespace = window, js_name = ibisOfficeVcKeyImport)]
        fn js_vc_key_import(role: &str, jwk_json: &str) -> Promise;
        #[wasm_bindgen(js_namespace = window, js_name = ibisOfficeVcKeyInfo)]
        fn js_vc_key_info(role: &str) -> Promise;
        #[wasm_bindgen(js_namespace = window, js_name = ibisOfficeVcKeyDelete)]
        fn js_vc_key_delete(role: &str) -> Promise;
        #[wasm_bindgen(js_namespace = window, js_name = ibisOfficeVcSign)]
        fn js_vc_sign(role: &str, message: &[u8]) -> Promise;
        #[wasm_bindgen(js_namespace = window, js_name = ibisOfficeVcDirectPost)]
        fn js_vc_direct_post(uri: &str, body: &str, timeout_ms: u32) -> Promise;
    }

    fn parse_key_info(value: &JsValue) -> Option<WebKeyInfo> {
        if value.is_null() || value.is_undefined() {
            return None;
        }
        let thumbprint = Reflect::get(value, &JsValue::from_str("thumbprint")).ok()?.as_string()?;
        let public_jwk = Reflect::get(value, &JsValue::from_str("publicJwk")).ok()?.as_string()?;
        Some(WebKeyInfo { thumbprint, public_jwk })
    }

    fn map_js_key_error(err: JsValue) -> KeyError {
        let msg = Reflect::get(&err, &JsValue::from_str("message"))
            .ok()
            .and_then(|v| v.as_string())
            .or_else(|| err.as_string())
            .unwrap_or_default();
        if msg.contains("not-a-private-key") {
            KeyError::NotAPrivateKey
        } else {
            KeyError::Unavailable
        }
    }

    pub async fn info(role: KeyRole) -> Result<Option<WebKeyInfo>, KeyError> {
        let val = JsFuture::from(js_vc_key_info(role.web_name())).await.map_err(map_js_key_error)?;
        Ok(parse_key_info(&val))
    }

    pub async fn create(role: KeyRole) -> Result<WebKeyInfo, KeyError> {
        let val = JsFuture::from(js_vc_key_create(role.web_name())).await.map_err(map_js_key_error)?;
        parse_key_info(&val).ok_or(KeyError::Unavailable)
    }

    pub async fn import(role: KeyRole, jwk_json: &str) -> Result<WebKeyInfo, KeyError> {
        let val = JsFuture::from(js_vc_key_import(role.web_name(), jwk_json)).await.map_err(map_js_key_error)?;
        parse_key_info(&val).ok_or(KeyError::NotAPrivateKey)
    }

    pub async fn delete(role: KeyRole) -> Result<(), KeyError> {
        JsFuture::from(js_vc_key_delete(role.web_name())).await.map_err(map_js_key_error)?;
        Ok(())
    }

    pub async fn sign(role: KeyRole, message: &[u8]) -> Result<[u8; 64], KeyError> {
        let val = JsFuture::from(js_vc_sign(role.web_name(), message)).await.map_err(map_js_key_error)?;
        let arr = Uint8Array::new(&val);
        if arr.length() != 64 {
            return Err(KeyError::Unavailable);
        }
        let mut out = [0u8; 64];
        // save-entry-ok: js_sys::Uint8Array::copy_to copies WebCrypto signature bytes into memory, not saving a document file.
        arr.copy_to(&mut out);
        Ok(out)
    }

    pub async fn pick_key_file() -> Option<Result<Vec<u8>, ()>> {
        let val = JsFuture::from(js_pick_vc_key_file()).await.ok()?;
        if val.is_null() || val.is_undefined() {
            return None;
        }
        let bytes = Reflect::get(&val, &JsValue::from_str("bytes")).ok()?;
        let arr = Uint8Array::new(&bytes);
        let len = arr.length() as usize;
        if len > super::super::verifiable_credentials::MAX_INPUT_BYTES {
            return Some(Err(()));
        }
        let mut out = vec![0u8; len];
        // save-entry-ok: js_sys::Uint8Array::copy_to copies picked key bytes into memory, not saving a document file.
        arr.copy_to(&mut out);
        Some(Ok(out))
    }

    pub async fn direct_post(uri: &str, body: &str, timeout_ms: u32) -> Result<(u32, String), PostFailure> {
        let val = JsFuture::from(js_vc_direct_post(uri, body, timeout_ms)).await.map_err(|_| PostFailure::Network)?;
        if let Some(failure) = Reflect::get(&val, &JsValue::from_str("failure")).ok().and_then(|v| v.as_string()) {
            return Err(match failure.as_str() {
                "unreachable" => PostFailure::Unreachable,
                "timeout" => PostFailure::Timeout,
                "tls" => PostFailure::Tls,
                _ => PostFailure::Network,
            });
        }
        let status = Reflect::get(&val, &JsValue::from_str("status")).ok().and_then(|v| v.as_f64()).map(|n| n as u32).ok_or(PostFailure::Network)?;
        let body = Reflect::get(&val, &JsValue::from_str("body")).ok().and_then(|v| v.as_string()).unwrap_or_default();
        Ok((status, body))
    }
}

#[cfg(target_family = "wasm")]
pub use web_bridge::{
    create as web_create, delete as web_delete, direct_post as web_direct_post, import as web_import,
    info as web_info, pick_key_file as web_pick_key_file, sign as web_sign,
};
