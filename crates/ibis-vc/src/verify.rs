// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Verifying an SD-JWT or SD-JWT+KB the way RFC 9901 section 7 says (K0072 R8): the issuer's signature with a key the user gave, every Disclosure
//! referred to once, `exp`/`nbf`, and for the Key Binding JWT its `typ`, its signature with the key in `cnf.jwk`, `sd_hash`, `aud` and `nonce`. Every
//! check that fails is listed, so the screen shows "could not be verified" with the reasons instead of showing the values as right.

use crate::sd_jwt::{base64url_decode, verify_es256};
use crate::sd_jwt_binding::ClaimValue;
use crate::sd_jwt_import::{ParsedCredential, parse_p256_public_coords_from_jwk, parse_sd_jwt};

/// What the verifier expects.
#[derive(Clone, Debug, Default)]
pub struct Expectation<'a> {
    /// The issuer's public JWK. Without it nothing can be verified ([`VerifyFailure::NoIssuerKey`]).
    pub issuer_jwk_json: Option<&'a str>,
    /// The `aud` the Key Binding JWT must have (the verifier's `client_id`).
    pub audience: Option<&'a str>,
    /// The `nonce` the Key Binding JWT must have.
    pub nonce: Option<&'a str>,
    /// Now, in seconds since 1970 (the caller's `clock`: K0072 R19).
    pub now: i64,
    /// Whether a Key Binding JWT must be there.
    pub require_key_binding: bool,
}

/// One check that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifyFailure {
    NoIssuerKey,
    IssuerSignature,
    /// `_sd_alg` other than `sha-256`.
    HashAlgorithm,
    UnreferencedDisclosure,
    RepeatedDisclosure,
    Expired,
    NotYetValid,
    KeyBindingMissing,
    /// The Key Binding JWT's `typ` is not `kb+jwt`, or it cannot be read.
    KeyBindingForm,
    /// No `cnf.jwk` to check the Key Binding JWT with, or the signature does not match it.
    KeyBindingSignature,
    KeyBindingHash,
    Audience,
    Nonce,
}

/// A read SD-JWT and what failed in checking it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SdJwtVerification {
    pub credential: ParsedCredential,
    pub failures: Vec<VerifyFailure>,
}

impl SdJwtVerification {
    /// Whether every check passed.
    pub fn is_verified(&self) -> bool {
        self.failures.is_empty()
    }
}

fn decode_json(segment: &str) -> Option<ClaimValue> {
    let bytes = base64url_decode(segment)?;
    ClaimValue::parse_json(std::str::from_utf8(&bytes).ok()?).ok()
}

fn es256_matches(jwk_json: &str, signing_input: &str, signature_b64: &str) -> bool {
    let (Some((x, y)), Some(sig)) = (parse_p256_public_coords_from_jwk(jwk_json), base64url_decode(signature_b64)) else {
        return false;
    };
    let Ok(sig) = <[u8; 64]>::try_from(sig.as_slice()) else {
        return false;
    };
    verify_es256(&x, &y, signing_input.as_bytes(), &sig)
}

/// Reads `compact` (an SD-JWT, or an SD-JWT+KB) and checks it against `expect`. `Err` only when it cannot be read at all.
pub fn verify_sd_jwt(compact: &str, expect: &Expectation<'_>) -> Result<SdJwtVerification, String> {
    let credential = parse_sd_jwt(compact, expect.issuer_jwk_json)?;
    let mut failures = Vec::new();
    let trimmed = compact.trim();
    let parts: Vec<&str> = trimmed.split('~').collect();
    let issuer_segments: Vec<&str> = parts[0].split('.').collect();
    let payload = decode_json(issuer_segments[1]).ok_or_else(|| "JWT payload is not JSON".to_string())?;
    let payload = payload.as_object().ok_or_else(|| "JWT payload must be a JSON object".to_string())?;

    match credential.signature_valid {
        None => failures.push(VerifyFailure::NoIssuerKey),
        Some(false) => failures.push(VerifyFailure::IssuerSignature),
        Some(true) => {}
    }
    if payload.get("_sd_alg").is_some_and(|alg| alg.as_str() != Some("sha-256")) {
        failures.push(VerifyFailure::HashAlgorithm);
    }
    if credential.unreferenced_disclosures > 0 {
        failures.push(VerifyFailure::UnreferencedDisclosure);
    }
    if credential.repeated_disclosures > 0 {
        failures.push(VerifyFailure::RepeatedDisclosure);
    }
    if payload.get("exp").and_then(ClaimValue::as_i64).is_some_and(|exp| expect.now >= exp) {
        failures.push(VerifyFailure::Expired);
    }
    if payload.get("nbf").and_then(ClaimValue::as_i64).is_some_and(|nbf| expect.now < nbf) {
        failures.push(VerifyFailure::NotYetValid);
    }

    // The Key Binding JWT is the part after the last `~` (empty when there is none).
    let key_binding = parts.last().filter(|last| parts.len() > 1 && !last.is_empty());
    match key_binding {
        None => {
            if expect.require_key_binding {
                failures.push(VerifyFailure::KeyBindingMissing);
            }
        }
        Some(kb) => {
            let segments: Vec<&str> = kb.split('.').collect();
            let header = segments.first().and_then(|h| decode_json(h));
            let kb_payload = segments.get(1).and_then(|p| decode_json(p));
            let typ = header.as_ref().and_then(|h| h.as_object()).and_then(|h| h.get("typ")).and_then(ClaimValue::as_str);
            match (segments.len(), typ, kb_payload) {
                (3, Some("kb+jwt"), Some(kb_payload)) => {
                    let holder_jwk = payload
                        .get("cnf")
                        .and_then(ClaimValue::as_object)
                        .and_then(|cnf| cnf.get("jwk"))
                        .map(ClaimValue::to_json);
                    let signing_input = format!("{}.{}", segments[0], segments[1]);
                    if !holder_jwk.is_some_and(|jwk| es256_matches(&jwk, &signing_input, segments[2])) {
                        failures.push(VerifyFailure::KeyBindingSignature);
                    }
                    if credential.kb_sd_hash_valid != Some(true) {
                        failures.push(VerifyFailure::KeyBindingHash);
                    }
                    let field = |name: &str| kb_payload.as_object().and_then(|m| m.get(name)).and_then(ClaimValue::as_str).map(str::to_string);
                    if expect.audience.is_some_and(|aud| field("aud").as_deref() != Some(aud)) {
                        failures.push(VerifyFailure::Audience);
                    }
                    if expect.nonce.is_some_and(|nonce| field("nonce").as_deref() != Some(nonce)) {
                        failures.push(VerifyFailure::Nonce);
                    }
                }
                _ => failures.push(VerifyFailure::KeyBindingForm),
            }
        }
    }
    Ok(SdJwtVerification { credential, failures })
}
