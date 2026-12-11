// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The two keys of the verifiable credentials panel (K0072 D3-A): the issuer's (it signs what the sheet issues) and the holder's (it signs the
//! Key Binding JWT of a presentation and is named in `cnf.jwk`). A private key is never kept in plain text: it is sealed as the AI keys are
//! (`shell::ai::key_seal`: AES-256-GCM, the seal's own key in a file of its own beside the settings file) and the settings file has only the sealed
//! value (`xlsx.verifiable-credential.issuer-key-sealed`, `xlsx.verifiable-credential.holder-key-sealed`). The sealed key is bound to its role (the
//! role's setting key is the associated data), so an issuer's key put under the holder does not open.
//!
//! Masanork's `vc_transport.rs` kept the keys in the macOS keychain, in Secret Service, or in a plain `vc-keys.json` on Windows; none of these is
//! read or written here (K6).

use crate::shell::ai::key_seal;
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
}

/// Why a key could not be used. The screen says it in the user's language (`message_id`); none of them carries the key or the text the user gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyError {
    /// The text is not an EC P-256 private JWK (no `d`, another curve, a point that is not on the curve).
    NotAPrivateKey,
    /// The seal file is gone or changed: the key cannot be opened (make or read it again).
    SealLost,
    /// The settings folder cannot keep it.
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

fn store(role: KeyRole, key: &Es256KeyPair) -> Result<(), KeyError> {
    let jwk = key.to_private_jwk_json();
    let sealed = key_seal::seal(role.setting(), &jwk).map_err(|_| KeyError::Unavailable)?;
    crate::shell::settings::set(role.setting(), &sealed);
    Ok(())
}

/// The key of `role`, if one was made or read (`Ok(None)`: none).
pub fn load(role: KeyRole) -> Result<Option<Es256KeyPair>, KeyError> {
    let Some(sealed) = crate::shell::settings::get(role.setting()).filter(|s| !s.trim().is_empty()) else { return Ok(None) };
    let jwk = zeroize::Zeroizing::new(key_seal::open(role.setting(), &sealed).map_err(|_| KeyError::SealLost)?);
    Es256KeyPair::from_jwk_json(&jwk).map(Some).ok_or(KeyError::SealLost)
}

/// Makes a new key for `role` (from the operating system's random source) and keeps it sealed, in place of the one there was.
pub fn create(role: KeyRole) -> Result<Es256KeyPair, KeyError> {
    let key = Es256KeyPair::generate();
    store(role, &key)?;
    Ok(key)
}

/// Reads a private JWK (an EC P-256 key with `d`) for `role` and keeps it sealed. A public key alone, another curve or a point off the curve is refused.
pub fn import(role: KeyRole, jwk_json: &str) -> Result<Es256KeyPair, KeyError> {
    let key = Es256KeyPair::from_jwk_json(jwk_json).ok_or(KeyError::NotAPrivateKey)?;
    store(role, &key)?;
    Ok(key)
}

/// Forgets the key of `role`.
pub fn delete(role: KeyRole) {
    crate::shell::settings::remove(role.setting());
}
