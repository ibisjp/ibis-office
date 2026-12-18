// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Verifying an SD-JWT or SD-JWT+KB the way RFC 9901 section 7 says (K0072 R8): the issuer's signature with a key the user gave, every Disclosure
//! referred to once, `exp`/`nbf`, and for the Key Binding JWT its `typ`, its signature with the key in `cnf.jwk`, `sd_hash`, `aud` and `nonce`. Every
//! check that fails is listed, so the screen shows "could not be verified" with the reasons instead of showing the values as right. An mdoc
//! (ISO/IEC 18013-5 section 9.3.1) is checked here too, against the same expectation and with the same reasons (#444).

use std::cmp::Ordering;

use crate::sd_jwt_binding::ClaimValue;
use crate::sd_jwt_import::{CborValue, ParsedCredential, es256_matches, read_mdoc_text, sd_jwt_credential};
use crate::sd_jwt_mdoc::{Rfc3339Time, parse_rfc3339};
use crate::sd_jwt_read::{json_part, jws_algorithm, jws_segments, read_compact, resolve};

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
    /// `_sd_alg` other than `sha-256`, `digestAlgorithm` of an mdoc other than `SHA-256`.
    HashAlgorithm,
    UnreferencedDisclosure,
    RepeatedDisclosure,
    Expired,
    NotYetValid,
    /// A time of the validity that is no time, or that an mdoc must have and does not: it cannot be compared with now.
    ValidityForm,
    /// No Key Binding though one was asked for (an mdoc: its device signature is not checked here, so none is ever there).
    KeyBindingMissing,
    /// The Key Binding JWT cannot be read, is not `kb+jwt` signed with ES256, or has no `iat`, `aud` or `nonce`.
    KeyBindingForm,
    /// No `cnf.jwk` to check the Key Binding JWT with, or the signature does not match it.
    KeyBindingSignature,
    KeyBindingHash,
    Audience,
    Nonce,
    /// An item of an mdoc does not have its own digest in the Mobile Security Object, or none is shown.
    Digests,
    /// The `docType` of an mdoc is not the signed one.
    DocumentType,
}

/// A read credential (an SD-JWT or an mdoc) and what failed in checking it.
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

/// Where a NumericDate (RFC 7519 section 2: a number of seconds, a fraction allowed) is from `now`. `None`: it is no number, so it cannot be compared.
fn against_now(value: &ClaimValue, now: i64) -> Option<Ordering> {
    match value {
        ClaimValue::Int(seconds) => Some(seconds.cmp(&now)),
        ClaimValue::Float(seconds) if seconds.is_finite() => seconds.partial_cmp(&(now as f64)),
        _ => None,
    }
}

/// Reads `compact` (an SD-JWT, or an SD-JWT+KB) and checks it against `expect`. `Err` only when it cannot be read at all, or is not in the form RFC 9901 wants.
pub fn verify_sd_jwt(compact: &str, expect: &Expectation<'_>) -> Result<SdJwtVerification, String> {
    let compact = read_compact(compact)?;
    let resolved = resolve(&compact.payload, &compact.disclosures)?;
    let (credential, members) = sd_jwt_credential(&compact, resolved, expect.issuer_jwk_json);
    let mut failures = Vec::new();
    match credential.signature_valid {
        None => failures.push(VerifyFailure::NoIssuerKey),
        Some(false) => failures.push(VerifyFailure::IssuerSignature),
        Some(true) => {}
    }
    if compact.payload.get("_sd_alg").is_some_and(|alg| alg.as_str() != Some("sha-256")) {
        failures.push(VerifyFailure::HashAlgorithm);
    }
    if credential.unreferenced_disclosures > 0 {
        failures.push(VerifyFailure::UnreferencedDisclosure);
    }
    if credential.repeated_disclosures > 0 {
        failures.push(VerifyFailure::RepeatedDisclosure);
    }
    let exp = members.get("exp").map(|exp| against_now(exp, expect.now));
    let nbf = members.get("nbf").map(|nbf| against_now(nbf, expect.now));
    if exp == Some(None) || nbf == Some(None) {
        failures.push(VerifyFailure::ValidityForm);
    }
    if matches!(exp, Some(Some(Ordering::Less | Ordering::Equal))) {
        failures.push(VerifyFailure::Expired);
    }
    if nbf == Some(Some(Ordering::Greater)) {
        failures.push(VerifyFailure::NotYetValid);
    }
    match compact.key_binding {
        None if expect.require_key_binding => failures.push(VerifyFailure::KeyBindingMissing),
        None => {}
        Some(kb) => match read_key_binding(kb) {
            None => failures.push(VerifyFailure::KeyBindingForm),
            Some(kb) => {
                let holder_jwk = members.get("cnf").and_then(ClaimValue::as_object).and_then(|cnf| cnf.get("jwk")).map(ClaimValue::to_json);
                if !holder_jwk.is_some_and(|jwk| es256_matches(&jwk, kb.signing_input, kb.signature)) {
                    failures.push(VerifyFailure::KeyBindingSignature);
                }
                if credential.kb_sd_hash_valid != Some(true) {
                    failures.push(VerifyFailure::KeyBindingHash);
                }
                if expect.audience.is_some_and(|aud| kb.audience != aud) {
                    failures.push(VerifyFailure::Audience);
                }
                if expect.nonce.is_some_and(|nonce| kb.nonce != nonce) {
                    failures.push(VerifyFailure::Nonce);
                }
            }
        },
    }
    Ok(SdJwtVerification { credential, failures })
}

/// A Key Binding JWT that is whole.
struct KeyBinding<'a> {
    signing_input: &'a str,
    signature: &'a str,
    audience: String,
    nonce: String,
}

/// Reads a Key Binding JWT (RFC 9901 section 4.3): `typ` is `kb+jwt`, `alg` the one that is checked with no `crit`, and `iat` (a number), `aud` and `nonce` (strings) are there, whether they are asked for
/// or not. (How old `iat` may be is not said there; the nonce is what keeps it from being used again.)
fn read_key_binding(kb: &str) -> Option<KeyBinding<'_>> {
    let [header, payload, signature] = jws_segments(kb)?;
    let (header, payload) = (json_part(header).ok()?, json_part(payload).ok()?);
    let (header, payload) = (header.as_object()?, payload.as_object()?);
    let string = |members: &std::collections::BTreeMap<String, ClaimValue>, name: &str| members.get(name).and_then(ClaimValue::as_str).map(str::to_string);
    if string(header, "typ")? != "kb+jwt" || jws_algorithm(header)? != "ES256" || !payload.get("iat")?.as_f64()?.is_finite() {
        return None;
    }
    Some(KeyBinding { signing_input: &kb[..kb.len() - signature.len() - 1], signature, audience: string(payload, "aud")?, nonce: string(payload, "nonce")? })
}

/// Reads `input` (an mdoc as hex or Base64) and checks it against `expect` (ISO/IEC 18013-5 section 9.3.1): the issuer's signature, the digest of every item shown, `digestAlgorithm`, `docType`
/// and the validity. An audience or a nonce asked for is a Key Binding that is missing: the device's signature is not checked here. `Err` only when it cannot be read.
pub fn verify_mdoc_text(input: &str, expect: &Expectation<'_>) -> Result<SdJwtVerification, String> {
    let mdoc = read_mdoc_text(input, expect.issuer_jwk_json)?;
    let mut failures = Vec::new();
    if expect.issuer_jwk_json.is_none() {
        failures.push(VerifyFailure::NoIssuerKey);
    } else if mdoc.credential.signature_valid != Some(true) {
        failures.push(VerifyFailure::IssuerSignature);
    }
    if mdoc.credential.digests_total == 0 || mdoc.credential.digests_verified != mdoc.credential.digests_total {
        failures.push(VerifyFailure::Digests);
    }
    // (With no MSO there is nothing signed: the two above say so.)
    if let Some(mso) = &mdoc.mso {
        let string = |name: &str| mso.map_get(name).and_then(CborValue::as_text);
        if string("digestAlgorithm") != Some("SHA-256") {
            failures.push(VerifyFailure::HashAlgorithm);
        }
        if mdoc.doc_type.is_none() || mdoc.doc_type.as_deref() != string("docType") {
            failures.push(VerifyFailure::DocumentType);
        }
        failures.extend(mdoc_validity_failure(mso, expect.now));
    }
    if expect.require_key_binding || expect.audience.is_some() || expect.nonce.is_some() {
        failures.push(VerifyFailure::KeyBindingMissing);
    }
    Ok(SdJwtVerification { credential: mdoc.credential, failures })
}

/// Checks `validityInfo` at `now`. `validFrom` and `validUntil` are both in the validity: the moment written in `validUntil` is taken as still valid, which is how 9.3.1 is understood here (the text of
/// the standard was not at hand when this was written).
fn mdoc_validity_failure(mso: &CborValue, now: i64) -> Option<VerifyFailure> {
    // `tdate` (RFC 8610 appendix D): a date-time text in tag 0.
    let time = |name: &str| -> Option<Rfc3339Time> {
        let CborValue::Tag(0, text) = mso.map_get("validityInfo")?.map_get(name)? else { return None };
        parse_rfc3339(text.as_text()?)
    };
    let (Some(from), Some(until)) = (time("validFrom"), time("validUntil")) else {
        return Some(VerifyFailure::ValidityForm);
    };
    if now > until.seconds {
        Some(VerifyFailure::Expired)
    } else if now < from.seconds || (now == from.seconds && from.fraction) {
        Some(VerifyFailure::NotYetValid)
    } else {
        None
    }
}
