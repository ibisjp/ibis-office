// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ISO/IEC 18013-5 mDOC (CBOR / COSE_Sign1) credential issuance and selective presentation.

use std::collections::{BTreeMap, BTreeSet};

use ibis_doc_model::model::{Presentation, SlideId};
use crate::sd_jwt::{Es256KeyPair, base64url_decode, base64url_encode, sha256, verify_es256};
use crate::sd_jwt_binding::{ClaimValue, SheetClaimBindings, extract_sheet_claims};
use crate::sd_jwt_import::{
    CborValue, ParsedClaim, cose_is_es256, decode_cbor, encode_cbor, mdoc_items, mso_digests, unwrap_cose_sign1_array,
};

/// CBOR tag number for RFC 9052 `COSE_Encrypt0`.
pub const COSE_ENCRYPT0_TAG: u64 = 16;

/// COSE algorithm identifier for `A256GCM` (RFC 9052 Table 10).
pub const COSE_ALG_A256GCM: i128 = 3;

/// Uncompressed EC P-256 public key coordinates `(x, y)` validated to lie on the curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct P256PublicKey {
    pub x: [u8; 32],
    pub y: [u8; 32],
}

impl P256PublicKey {
    /// Extracts the public key coordinates from an [`Es256KeyPair`].
    pub fn from_keypair(key: &Es256KeyPair) -> Self {
        Self { x: key.x, y: key.y }
    }

    /// Parses and curve-validates an EC P-256 public JWK JSON string (`{"kty":"EC","crv":"P-256","x":"...","y":"..."}`).
    pub fn from_jwk_json(jwk_json: &str) -> Option<Self> {
        let obj = ClaimValue::parse_json(jwk_json).ok()?;
        let map = obj.as_object()?;
        if map.get("kty")?.as_str()? != "EC" || map.get("crv")?.as_str()? != "P-256" {
            return None;
        }
        let x = base64url_decode(map.get("x")?.as_str()?)?;
        let y = base64url_decode(map.get("y")?.as_str()?)?;
        if x.len() != 32 || y.len() != 32 {
            return None;
        }
        let mut sec1 = [0u8; 65];
        sec1[0] = 0x04;
        sec1[1..33].copy_from_slice(&x);
        sec1[33..65].copy_from_slice(&y);
        Self::from_uncompressed_sec1(&sec1).ok()
    }

    /// Exports the public key as a JWK `ClaimValue::Object` (`{"crv":"P-256","kty":"EC","x":"...","y":"..."}`).
    pub fn to_public_jwk(&self) -> ClaimValue {
        let mut map = BTreeMap::new();
        map.insert("crv".into(), ClaimValue::String("P-256".into()));
        map.insert("kty".into(), ClaimValue::String("EC".into()));
        map.insert("x".into(), ClaimValue::String(base64url_encode(&self.x)));
        map.insert("y".into(), ClaimValue::String(base64url_encode(&self.y)));
        ClaimValue::Object(map)
    }

    /// Parses and curve-validates an uncompressed SEC1 P-256 public key (`0x04 || x || y`, 65 bytes),
    /// as returned by Apple Secure Enclave (`SecKeyCopyExternalRepresentation`) and Android Keystore.
    pub fn from_uncompressed_sec1(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() != 65 || bytes[0] != 0x04 {
            return Err("Expected 65-byte uncompressed SEC1 P-256 public key".into());
        }
        p256::ecdsa::VerifyingKey::from_sec1_bytes(bytes)
            .map_err(|_| "Public key point is not on the P-256 curve".to_string())?;
        let mut x = [0u8; 32];
        let mut y = [0u8; 32];
        x.copy_from_slice(&bytes[1..33]);
        y.copy_from_slice(&bytes[33..65]);
        Ok(Self { x, y })
    }

    /// Serializes as uncompressed SEC1 (`0x04 || x || y`).
    pub fn to_uncompressed_sec1(&self) -> [u8; 65] {
        let mut out = [0u8; 65];
        out[0] = 0x04;
        out[1..33].copy_from_slice(&self.x);
        out[33..65].copy_from_slice(&self.y);
        out
    }

    /// Encodes as an RFC 9052 EC2 P-256 `COSE_Key` CBOR map.
    pub fn to_cose_key(&self) -> CborValue {
        CborValue::Map(vec![
            (CborValue::Unsigned(1), CborValue::Unsigned(2)), // kty = EC2
            (CborValue::Negative(-1), CborValue::Unsigned(1)), // crv = P-256
            (CborValue::Negative(-2), CborValue::Bytes(self.x.to_vec())),
            (CborValue::Negative(-3), CborValue::Bytes(self.y.to_vec())),
        ])
    }

    /// Decodes and curve-validates an EC2 P-256 `COSE_Key` CBOR map.
    pub fn from_cose_key(val: &CborValue) -> Result<Self, String> {
        let kty = val.map_get_int(1).and_then(|v| match v {
            CborValue::Unsigned(u) => Some(*u as i128),
            CborValue::Negative(n) => Some(*n),
            _ => None,
        });
        let crv = val.map_get_int(-1).and_then(|v| match v {
            CborValue::Unsigned(u) => Some(*u as i128),
            CborValue::Negative(n) => Some(*n),
            _ => None,
        });
        if kty != Some(2) || crv != Some(1) {
            return Err("Unsupported COSE_Key (expected EC2 P-256)".into());
        }
        let x = val
            .map_get_int(-2)
            .and_then(CborValue::as_bytes)
            .filter(|b| b.len() == 32)
            .ok_or("Missing or invalid P-256 x coordinate in COSE_Key")?;
        let y = val
            .map_get_int(-3)
            .and_then(CborValue::as_bytes)
            .filter(|b| b.len() == 32)
            .ok_or("Missing or invalid P-256 y coordinate in COSE_Key")?;
        let mut sec1 = [0u8; 65];
        sec1[0] = 0x04;
        sec1[1..33].copy_from_slice(x);
        sec1[33..65].copy_from_slice(y);
        Self::from_uncompressed_sec1(&sec1)
    }
}

/// Hardware- or software-backed P-256 device key signer for ISO/IEC 18013-5 mDOC
/// `DeviceAuthentication` (`COSE_Sign1`) without exposing raw private key material.
pub trait DeviceKeySigner {
    /// Returns the P-256 public key corresponding to the hardware/software device key.
    fn public_key(&self) -> Result<P256PublicKey, String>;

    /// Signs `payload` using ES256 (ECDSA P-256 with SHA-256), returning raw 64-byte IEEE P1363 `r || s`.
    fn sign_es256(&self, payload: &[u8]) -> Result<[u8; 64], String>;
}

impl DeviceKeySigner for Es256KeyPair {
    fn public_key(&self) -> Result<P256PublicKey, String> {
        Ok(P256PublicKey::from_keypair(self))
    }

    fn sign_es256(&self, payload: &[u8]) -> Result<[u8; 64], String> {
        Ok(Es256KeyPair::sign_es256(self, payload))
    }
}

/// Converts an ASN.1 DER ECDSA P-256 signature (as returned by Apple Secure Enclave and
/// AndroidKeyStore `SHA256withECDSA`) into a normalized 64-byte IEEE P1363 `r || s` signature.
pub fn der_ecdsa_p256_to_raw(der: &[u8]) -> Result<[u8; 64], String> {
    let sig = p256::ecdsa::Signature::from_der(der)
        .map_err(|_| "Invalid ASN.1 DER ECDSA P-256 signature".to_string())?;
    let normalized = sig.normalize_s().unwrap_or(sig);
    normalized.to_bytes().as_slice().try_into().map_err(|_| "ES256 signature is not 64 bytes".to_string())
}

/// Decoded RFC 9052 `COSE_Encrypt0` container (`A256GCM`) used for encrypted at-rest mDOC storage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoseEncrypt0 {
    pub alg: i128,
    pub kid: Vec<u8>,
    pub iv: [u8; 12],
    pub protected: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

/// Fast prefix check for a CBOR-tagged RFC 9052 `COSE_Encrypt0` (`Tag 16` + 3-element array).
pub fn is_cose_encrypt0(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == 0xD0 && bytes[1] == 0x83
}

/// Canonical CBOR encoding of the protected header `{ 1 (alg): 3 (A256GCM) }`.
pub fn cose_encrypt0_protected_a256gcm() -> Vec<u8> {
    encode_cbor(&CborValue::Map(vec![(
        CborValue::Unsigned(1),
        CborValue::Unsigned(COSE_ALG_A256GCM as u64),
    )]))
}

/// Builds RFC 9052 §5.3 `Enc_structure = ["Encrypt0", bstr(protected), bstr(external_aad)]`.
pub fn cose_encrypt0_aad(protected: &[u8], external_aad: &[u8]) -> Vec<u8> {
    encode_cbor(&CborValue::Array(vec![
        text("Encrypt0"),
        CborValue::Bytes(protected.to_vec()),
        CborValue::Bytes(external_aad.to_vec()),
    ]))
}

/// Encodes an RFC 9052 `COSE_Encrypt0` (CBOR Tag 16) carrying `A256GCM` ciphertext.
pub fn encode_cose_encrypt0(kid: &[u8], iv: &[u8; 12], ciphertext: &[u8]) -> Vec<u8> {
    let protected = cose_encrypt0_protected_a256gcm();
    let mut unprotected = Vec::with_capacity(2);
    if !kid.is_empty() {
        unprotected.push((CborValue::Unsigned(4), CborValue::Bytes(kid.to_vec())));
    }
    unprotected.push((CborValue::Unsigned(5), CborValue::Bytes(iv.to_vec())));
    encode_cbor(&CborValue::Tag(
        COSE_ENCRYPT0_TAG,
        Box::new(CborValue::Array(vec![
            CborValue::Bytes(protected),
            CborValue::Map(unprotected),
            CborValue::Bytes(ciphertext.to_vec()),
        ])),
    ))
}

/// Decodes and structurally validates an RFC 9052 `COSE_Encrypt0` (`A256GCM`) CBOR blob.
pub fn decode_cose_encrypt0(bytes: &[u8]) -> Result<CoseEncrypt0, String> {
    let root = decode_cbor(bytes)?;
    let CborValue::Tag(tag, inner) = root else {
        return Err("Expected CBOR Tag 16 for COSE_Encrypt0".into());
    };
    if tag != COSE_ENCRYPT0_TAG {
        return Err(format!(
            "Expected CBOR Tag {COSE_ENCRYPT0_TAG} for COSE_Encrypt0, got {tag}"
        ));
    }
    let fields = inner
        .as_array()
        .filter(|arr| arr.len() == 3)
        .ok_or("COSE_Encrypt0 must be a 3-element CBOR array")?;
    let protected = fields[0]
        .as_bytes()
        .ok_or("COSE_Encrypt0 protected header must be a byte string")?
        .to_vec();
    let protected_map = decode_cbor(&protected)?;
    let alg = protected_map
        .map_get_int(1)
        .and_then(|v| match v {
            CborValue::Unsigned(u) => Some(*u as i128),
            CborValue::Negative(n) => Some(*n),
            _ => None,
        })
        .ok_or("COSE_Encrypt0 protected header missing alg")?;
    if alg != COSE_ALG_A256GCM {
        return Err(format!(
            "Unsupported COSE_Encrypt0 algorithm {alg} (expected A256GCM = {COSE_ALG_A256GCM})"
        ));
    }
    let iv_bytes = fields[1]
        .map_get_int(5)
        .and_then(CborValue::as_bytes)
        .filter(|b| b.len() == 12)
        .ok_or("COSE_Encrypt0 missing valid 12-byte IV")?;
    let mut iv = [0u8; 12];
    iv.copy_from_slice(iv_bytes);
    let kid = fields[1]
        .map_get_int(4)
        .and_then(CborValue::as_bytes)
        .map(ToOwned::to_owned)
        .unwrap_or_default();
    let ciphertext = fields[2]
        .as_bytes()
        .filter(|b| b.len() >= 16)
        .ok_or("COSE_Encrypt0 ciphertext missing or truncated")?
        .to_vec();
    Ok(CoseEncrypt0 {
        alg,
        kid,
        iv,
        protected,
        ciphertext,
    })
}

/// Options controlling ISO/IEC 18013-5 mDOC issuance.
#[derive(Clone, Debug)]
pub struct MdocOptions {
    /// Document type (`docType`), e.g. `"org.iso.18013.5.1.mDL"`.
    pub doc_type: String,
    /// Primary namespace for worksheet claims, e.g. `"org.iso.18013.5.1"`.
    pub name_space: String,
    /// Holder device P-256 public key embedded in `MSO.deviceKeyInfo.deviceKey`.
    /// When `None`, `issue_mdoc` falls back to the issuer's public key so `deviceKeyInfo` always
    /// carries a valid EC2 P-256 `COSE_Key`.
    pub holder_public_key: Option<P256PublicKey>,
    /// Optional DER-encoded X.509 document signer certificate chain placed in `issuerAuth`
    /// unprotected header `33` (`x5chain`). When empty, `issue_mdoc` generates a self-signed DER
    /// X.509 v3 document signer certificate for the issuer key.
    pub certificate_chain: Vec<Vec<u8>>,
    /// Optional explicit RFC 3339 UTC `[valid_from_and_signed, valid_until]` timestamps for
    /// `MSO.validityInfo`.
    pub validity: Option<[String; 2]>,
    /// Optional issuance Unix timestamp in seconds (UTC), used to compute `MSO.validityInfo` and
    /// the generated DS certificate's validity window when `validity` is `None`.
    pub issued_at: Option<i64>,
}

impl Default for MdocOptions {
    fn default() -> Self {
        Self {
            doc_type: "org.iso.18013.5.1.mDL".to_string(),
            name_space: "org.iso.18013.5.1".to_string(),
            holder_public_key: None,
            certificate_chain: Vec::new(),
            validity: None,
            issued_at: None,
        }
    }
}

/// Complete ISO/IEC 18013-5 mDOC issuance and selective-presentation artifact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdocOutput {
    pub doc_type: String,
    pub name_space: String,
    pub total_items: usize,
    pub disclosed_items: usize,
    /// Full `DeviceResponse` CBOR bytes containing all `IssuerSignedItem`s.
    pub device_response_all: Vec<u8>,
    /// Selective `DeviceResponse` CBOR bytes containing only disclosed `IssuerSignedItem`s.
    pub device_response_presentation: Vec<u8>,
    /// Base64url-encoded `device_response_all`.
    pub base64url_all: String,
    /// Base64url-encoded `device_response_presentation`.
    pub base64url_presentation: String,
    /// Lowercase hex-encoded `device_response_presentation`.
    pub hex_presentation: String,
}

/// Parsed metadata and digest-checked claims from a stored ISO/IEC 18013-5 `IssuerSigned` CBOR blob.
#[derive(Clone, Debug, PartialEq)]
pub struct ParsedIssuerSignedMdoc {
    pub doc_type: String,
    pub device_key: Option<P256PublicKey>,
    pub signed_at: Option<String>,
    pub valid_from: Option<String>,
    pub valid_until: Option<String>,
    pub x5chain: Vec<Vec<u8>>,
    pub digests_verified: usize,
    pub digests_total: usize,
    pub claims: Vec<ParsedClaim>,
}

// limit-ok: walks a claim whose nest is bounded by what made it: ClaimValue::parse_json and decode_cbor stop at 64 levels, a sheet path is a defined name (255 characters at most)
fn claim_value_to_cbor(val: &ClaimValue) -> CborValue {
    match val {
        ClaimValue::Null => CborValue::Null,
        ClaimValue::Bool(b) => CborValue::Bool(*b),
        ClaimValue::Int(i) => {
            if *i >= 0 {
                CborValue::Unsigned(*i as u64)
            } else {
                CborValue::Negative(*i as i128)
            }
        }
        ClaimValue::Float(f) => CborValue::Float(*f),
        ClaimValue::String(s) => CborValue::Text(s.clone()),
        ClaimValue::Array(items) => {
            CborValue::Array(items.iter().map(claim_value_to_cbor).collect())
        }
        ClaimValue::Object(map) => CborValue::Map(
            map.iter()
                .map(|(k, v)| (CborValue::Text(k.clone()), claim_value_to_cbor(v)))
                .collect(),
        ),
    }
}

fn resolve_doc_type(bindings: &SheetClaimBindings, fallback: &str) -> String {
    bindings
        .claims
        .iter()
        .find(|c| c.path_str == "vct" || c.path_str == "docType")
        .and_then(|c| match &c.value {
            ClaimValue::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            _ => None,
        })
        .unwrap_or_else(|| fallback.to_string())
}

fn map(entries: impl IntoIterator<Item = (&'static str, CborValue)>) -> CborValue {
    CborValue::Map(
        entries
            .into_iter()
            .map(|(key, value)| (text(key), value))
            .collect(),
    )
}

fn text(s: &str) -> CborValue {
    CborValue::Text(s.into())
}

fn tagged_bytes(value: &CborValue) -> CborValue {
    CborValue::Tag(24, Box::new(CborValue::Bytes(encode_cbor(value))))
}

fn sign1_with(
    sign: impl FnOnce(&[u8]) -> Result<[u8; 64], String>,
    payload: Vec<u8>,
    headers: CborValue,
    detached: bool,
) -> Result<CborValue, String> {
    let protected = CborValue::Bytes(vec![0xa1, 0x01, 0x26]); // {1: -7}, ES256
    let structure = CborValue::Array(vec![
        text("Signature1"),
        protected.clone(),
        CborValue::Bytes(Vec::new()),
        CborValue::Bytes(payload.clone()),
    ]);
    let signature = sign(&encode_cbor(&structure))?;
    Ok(CborValue::Array(vec![
        protected,
        headers,
        if detached {
            CborValue::Null
        } else {
            CborValue::Bytes(payload)
        },
        CborValue::Bytes(signature.to_vec()),
    ]))
}

fn issuer_signed(namespace: &str, items: Vec<CborValue>, auth: CborValue) -> CborValue {
    map([
        (
            "nameSpaces",
            CborValue::Map(vec![(text(namespace), CborValue::Array(items))]),
        ),
        ("issuerAuth", auth),
    ])
}

/// Default issuance timestamp (`2026-01-01T00:00:00Z`) used when neither `validity` nor
/// `issued_at` is provided (WASM-safe: avoids `SystemTime::now()` inside `ibis-vc`).
const DEFAULT_ISSUED_AT_UNIX: i64 = 1_767_225_600;
/// Default validity span (1 year) when `issued_at` is provided explicitly.
const ONE_YEAR_SECS: i64 = 365 * 86_400;
/// Fallback validity span (10 years) when neither `validity` nor `issued_at` is provided.
const DEFAULT_VALIDITY_SPAN_SECS: i64 = 3_650 * 86_400;
/// Margin applied to the self-signed DS certificate `[notBefore, notAfter]` around the MSO window.
const CERT_VALIDITY_MARGIN_SECS: i64 = 60;

fn unix_to_utc_ymdhms(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400) as u32;
    let hour = sod / 3_600;
    let minute = (sod % 3_600) / 60;
    let second = sod % 60;
    // Howard Hinnant's civil_from_days algorithm (proleptic Gregorian calendar).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    if month <= 2 {
        year += 1;
    }
    (year, month, day, hour, minute, second)
}

fn utc_ymdhms_to_unix(
    year: i64,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = month as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + (day as u64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe as i64 - 719_468;
    days * 86_400 + (hour as i64) * 3_600 + (minute as i64) * 60 + (second as i64)
}

fn format_rfc3339_utc(secs: i64) -> String {
    let (y, m, d, hh, mm, ss) = unix_to_utc_ymdhms(secs);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// A time read from RFC 3339 text: whole seconds since 1970, and whether a fraction of a second comes after them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rfc3339Time {
    pub seconds: i64,
    pub fraction: bool,
}

/// Reads an RFC 3339 `date-time` (section 5.6), every part in its place and of its width, on a day that is there. ISO/IEC 18013-5 writes UTC (`Z`); another offset is read too, as the same moment.
pub(crate) fn parse_rfc3339(text: &str) -> Option<Rfc3339Time> {
    let bytes = text.as_bytes();
    // `at` and the digits there: digits only, where `str::parse` takes a sign too.
    let number = |at: usize, digits: usize| -> Option<u32> {
        bytes.get(at..at + digits)?.iter().try_fold(0, |n, b| b.is_ascii_digit().then(|| n * 10 + u32::from(b - b'0')))
    };
    let is = |at: usize, mark: &[u8]| bytes.get(at).is_some_and(|b| mark.contains(b));
    if !(is(4, b"-") && is(7, b"-") && is(10, b"Tt") && is(13, b":") && is(16, b":")) {
        return None;
    }
    let (year, month, day) = (i64::from(number(0, 4)?), number(5, 2)?, number(8, 2)?);
    let (hour, minute, second) = (number(11, 2)?, number(14, 2)?, number(17, 2)?);
    // (Second 60 is a leap second.)
    if hour > 23 || minute > 59 || second > 60 || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let seconds = utc_ymdhms_to_unix(year, month, day, hour, minute, second.min(59));
    // A day the month does not have comes back as one of the next month.
    if unix_to_utc_ymdhms(seconds).2 != day {
        return None;
    }
    let mut at = 19;
    let mut fraction = false;
    if is(at, b".") {
        let digits = bytes[at + 1..].iter().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return None;
        }
        fraction = bytes[at + 1..at + 1 + digits].iter().any(|b| *b != b'0');
        at += 1 + digits;
    }
    let offset = if is(at, b"Zz") && bytes.len() == at + 1 {
        0
    } else if is(at, b"+-") && is(at + 3, b":") && bytes.len() == at + 6 {
        let (hours, minutes) = (number(at + 1, 2)?, number(at + 4, 2)?);
        if hours > 23 || minutes > 59 {
            return None;
        }
        let offset = i64::from(hours * 3_600 + minutes * 60);
        if bytes[at] == b'-' { -offset } else { offset }
    } else {
        return None;
    };
    Some(Rfc3339Time { seconds: seconds - offset, fraction })
}

fn resolve_validity_and_cert_bounds(options: &MdocOptions) -> (String, String, i64, i64) {
    if let Some([from, until]) = &options.validity {
        let from_unix = parse_rfc3339(from).map_or(DEFAULT_ISSUED_AT_UNIX, |t| t.seconds);
        let until_unix = parse_rfc3339(until).map_or(from_unix + ONE_YEAR_SECS, |t| t.seconds);
        let cert_from = from_unix.saturating_sub(CERT_VALIDITY_MARGIN_SECS);
        let cert_until = until_unix.max(from_unix).saturating_add(CERT_VALIDITY_MARGIN_SECS);
        return (from.clone(), until.clone(), cert_from, cert_until);
    }
    let (from_unix, until_unix) = match options.issued_at {
        Some(now) => (now, now.saturating_add(ONE_YEAR_SECS)),
        None => (
            DEFAULT_ISSUED_AT_UNIX,
            DEFAULT_ISSUED_AT_UNIX + DEFAULT_VALIDITY_SPAN_SECS,
        ),
    };
    (
        format_rfc3339_utc(from_unix),
        format_rfc3339_utc(until_unix),
        from_unix.saturating_sub(CERT_VALIDITY_MARGIN_SECS),
        until_unix.saturating_add(CERT_VALIDITY_MARGIN_SECS),
    )
}

fn resolve_issuing_country(bindings: &SheetClaimBindings) -> String {
    bindings
        .claims
        .iter()
        .find(|c| c.path_str == "issuing_country")
        .and_then(|c| match &c.value {
            ClaimValue::String(s) => {
                let t = s.trim();
                if t.len() == 2 && t.bytes().all(|b| b.is_ascii_alphabetic()) {
                    Some(t.to_ascii_uppercase())
                } else {
                    None
                }
            }
            _ => None,
        })
        .unwrap_or_else(|| "JP".to_string())
}

// ---------------------------------------------------------------------------
// Minimal ASN.1 DER encoder for self-signed ISO/IEC 18013-5 DS X.509 v3 cert
// ---------------------------------------------------------------------------

fn der_tlv(tag: u8, value: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(tag);
    let len = value.len();
    if len < 0x80 {
        out.push(len as u8);
    } else if len <= 0xFF {
        out.push(0x81);
        out.push(len as u8);
    } else if len <= 0xFFFF {
        out.push(0x82);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        out.push(0x84);
        out.extend_from_slice(&(len as u32).to_be_bytes());
    }
    out.extend_from_slice(value);
    out
}

fn der_concat(items: &[Vec<u8>]) -> Vec<u8> {
    let mut body = Vec::new();
    for item in items {
        body.extend_from_slice(item);
    }
    body
}

fn der_sequence(items: &[Vec<u8>]) -> Vec<u8> {
    der_tlv(0x30, &der_concat(items))
}

fn der_set(items: &[Vec<u8>]) -> Vec<u8> {
    der_tlv(0x31, &der_concat(items))
}

fn der_explicit(ctx_tag: u8, inner: &[u8]) -> Vec<u8> {
    der_tlv(0xA0 | ctx_tag, inner)
}

fn der_integer_unsigned(bytes: &[u8]) -> Vec<u8> {
    let trimmed = bytes
        .iter()
        .position(|&b| b != 0)
        .map_or(&[][..], |idx| &bytes[idx..]);
    let mut body = Vec::new();
    if trimmed.is_empty() {
        body.push(0x00);
    } else {
        if trimmed[0] & 0x80 != 0 {
            body.push(0x00);
        }
        body.extend_from_slice(trimmed);
    }
    der_tlv(0x02, &body)
}

fn der_bit_string(bytes: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.push(0x00); // unused bits = 0
    body.extend_from_slice(bytes);
    der_tlv(0x03, &body)
}

fn der_octet_string(bytes: &[u8]) -> Vec<u8> {
    der_tlv(0x04, bytes)
}

fn der_oid(arcs: &[u32]) -> Vec<u8> {
    let mut body = Vec::new();
    body.push((arcs[0] * 40 + arcs[1]) as u8);
    for &arc in &arcs[2..] {
        if arc < 0x80 {
            body.push(arc as u8);
        } else {
            let mut buf = [0u8; 5];
            let mut n = 0usize;
            let mut v = arc;
            while v > 0 {
                buf[n] = (v & 0x7F) as u8;
                v >>= 7;
                n += 1;
            }
            for i in (0..n).rev() {
                let mut byte = buf[i];
                if i > 0 {
                    byte |= 0x80;
                }
                body.push(byte);
            }
        }
    }
    der_tlv(0x06, &body)
}

fn der_x509_time(unix_secs: i64) -> Vec<u8> {
    let (y, m, d, hh, mm, ss) = unix_to_utc_ymdhms(unix_secs);
    if (1950..=2049).contains(&y) {
        let yy = (y % 100) as u32;
        let s = format!("{yy:02}{m:02}{d:02}{hh:02}{mm:02}{ss:02}Z");
        der_tlv(0x17, s.as_bytes())
    } else {
        let s = format!("{y:04}{m:02}{d:02}{hh:02}{mm:02}{ss:02}Z");
        der_tlv(0x18, s.as_bytes())
    }
}

fn der_extension(oid: &[u32], critical: bool, value: &[u8]) -> Vec<u8> {
    let mut parts = vec![der_oid(oid)];
    if critical {
        parts.push(der_tlv(0x01, &[0xFF]));
    }
    parts.push(der_octet_string(value));
    der_sequence(&parts)
}

/// Builds the TBSCertificate and AlgorithmIdentifier of a self-signed X.509 v3 Document Signer (DS)
/// certificate for `issuer_public_key` without touching a private key (shared by native and WebCrypto signing).
fn build_self_signed_ds_cert_tbs(
    issuer_public_key: &P256PublicKey,
    country: &str,
    not_before_unix: i64,
    not_after_unix: i64,
) -> (Vec<u8>, Vec<u8>) {
    let pub_sec1 = issuer_public_key.to_uncompressed_sec1();
    let ski_hash = sha256(&pub_sec1);
    let ski = &ski_hash[..20];
    let mut serial = [0u8; 16];
    serial.copy_from_slice(&ski_hash[..16]);
    serial[0] = (serial[0] & 0x7F) | 0x01; // positive non-zero 128-bit serial

    // AlgorithmIdentifier: ecdsa-with-SHA256 (1.2.840.10045.4.3.2), parameters absent (RFC 5758).
    let sig_alg = der_sequence(&[der_oid(&[1, 2, 840, 10045, 4, 3, 2])]);

    // Subject & Issuer Name: C=<country>, CN=ibisOffice Document Signer
    let rdn_country = der_set(&[der_sequence(&[
        der_oid(&[2, 5, 4, 6]),
        der_tlv(0x13, country.as_bytes()), // PrintableString
    ])]);
    let rdn_cn = der_set(&[der_sequence(&[
        der_oid(&[2, 5, 4, 3]),
        der_tlv(0x0C, b"ibisOffice Document Signer"), // UTF8String
    ])]);
    let name = der_sequence(&[rdn_country, rdn_cn]);

    let validity = der_sequence(&[
        der_x509_time(not_before_unix),
        der_x509_time(not_after_unix),
    ]);

    // SubjectPublicKeyInfo: id-ecPublicKey (1.2.840.10045.2.1) + prime256v1 (1.2.840.10045.3.1.7)
    let spki = der_sequence(&[
        der_sequence(&[
            der_oid(&[1, 2, 840, 10045, 2, 1]),
            der_oid(&[1, 2, 840, 10045, 3, 1, 7]),
        ]),
        der_bit_string(&pub_sec1),
    ]);

    // X.509 v3 extensions: BasicConstraints(cA=TRUE, pathLen=0 for self-signed trust anchor),
    // SKI, AKI, KeyUsage(digitalSignature | keyCertSign), ExtKeyUsage(mdlDS).
    let ext_bc = der_extension(
        &[2, 5, 29, 19],
        true,
        &der_sequence(&[der_tlv(0x01, &[0xFF]), der_integer_unsigned(&[0])]),
    );
    let ext_ski = der_extension(&[2, 5, 29, 14], false, &der_octet_string(ski));
    let ext_aki = der_extension(
        &[2, 5, 29, 35],
        false,
        &der_sequence(&[der_tlv(0x80, ski)]),
    );
    // KeyUsage BIT STRING: digitalSignature (bit 0 = 0x80) | keyCertSign (bit 5 = 0x04), 2 unused trailing bits.
    let ext_ku = der_extension(&[2, 5, 29, 15], true, &der_tlv(0x03, &[0x02, 0x84]));
    // ExtKeyUsage: ISO/IEC 18013-5 mDL Document Signer (1.0.18013.5.1.2).
    let ext_eku = der_extension(
        &[2, 5, 29, 37],
        false,
        &der_sequence(&[der_oid(&[1, 0, 18013, 5, 1, 2])]),
    );
    let extensions = der_explicit(
        3,
        &der_sequence(&[ext_bc, ext_ski, ext_aki, ext_ku, ext_eku]),
    );

    let tbs = der_sequence(&[
        der_explicit(0, &der_integer_unsigned(&[2])), // v3
        der_integer_unsigned(&serial),
        sig_alg.clone(),
        name.clone(),
        validity,
        name,
        spki,
        extensions,
    ]);
    (tbs, sig_alg)
}

/// Completes a self-signed DER DS certificate from the 64-byte IEEE P1363 ES256 signature `r || s`
/// (encoded as RFC 3279 `Ecdsa-Sig-Value ::= SEQUENCE { r INTEGER, s INTEGER }`).
fn finish_self_signed_ds_cert_der(tbs: Vec<u8>, sig_alg: Vec<u8>, sig_r_s: &[u8; 64]) -> Vec<u8> {
    let sig_der = der_sequence(&[
        der_integer_unsigned(&sig_r_s[..32]),
        der_integer_unsigned(&sig_r_s[32..]),
    ]);
    der_sequence(&[tbs, sig_alg, der_bit_string(&sig_der)])
}

/// Builds a self-signed DER-encoded X.509 v3 Document Signer (DS) certificate for `issuer`.
fn build_self_signed_ds_cert_der(
    issuer: &Es256KeyPair,
    country: &str,
    not_before_unix: i64,
    not_after_unix: i64,
) -> Vec<u8> {
    let (tbs, sig_alg) = build_self_signed_ds_cert_tbs(
        &P256PublicKey::from_keypair(issuer),
        country,
        not_before_unix,
        not_after_unix,
    );
    let sig_der = issuer.sign_es256_der(&tbs);
    der_sequence(&[tbs, sig_alg, der_bit_string(&sig_der)])
}

/// Prepared MSO payload and COSE_Sign1 `Sig_structure` waiting for an ES256 signature.
#[derive(Clone, Debug)]
struct PreparedIssuerAuth {
    mso_bytes: Vec<u8>,
    sig_structure: Vec<u8>,
}

impl PreparedIssuerAuth {
    fn finish(self, signature_r_s: &[u8; 64], certificate_chain: &[Vec<u8>]) -> CborValue {
        let protected = CborValue::Bytes(vec![0xa1, 0x01, 0x26]); // {1: -7}, ES256
        let x5chain = match certificate_chain {
            [certificate] => CborValue::Bytes(certificate.clone()),
            chain => CborValue::Array(chain.iter().cloned().map(CborValue::Bytes).collect()),
        };
        CborValue::Array(vec![
            protected,
            CborValue::Map(vec![(CborValue::Unsigned(33), x5chain)]),
            CborValue::Bytes(self.mso_bytes),
            CborValue::Bytes(signature_r_s.to_vec()),
        ])
    }
}

/// Builds the ISO/IEC 18013-5 Mobile Security Object (`MSO`) and COSE_Sign1 `Sig_structure`
/// (`COSE_Sign1` with ES256 protected header and unprotected header `33: x5chain` applied on `finish`).
/// `issue_holder_bound_mdoc_with_public_key`, `issue_mdoc`, and `prepare_mdoc` all route through this single helper.
fn build_mso_and_issuer_auth(
    doc_type: &str,
    name_space: &str,
    digests: Vec<(CborValue, CborValue)>,
    holder_public_key: &P256PublicKey,
    validity: [&str; 2],
) -> PreparedIssuerAuth {
    let [issued, expires] = validity;
    let key = holder_public_key.to_cose_key();
    let date = |value: &str| CborValue::Tag(0, Box::new(text(value)));
    let mso = tagged_bytes(&map([
        ("version", text("1.0")),
        ("digestAlgorithm", text("SHA-256")),
        (
            "valueDigests",
            CborValue::Map(vec![(text(name_space), CborValue::Map(digests))]),
        ),
        ("deviceKeyInfo", map([("deviceKey", key)])),
        ("docType", text(doc_type)),
        (
            "validityInfo",
            map([
                ("signed", date(issued)),
                ("validFrom", date(issued)),
                ("validUntil", date(expires)),
            ]),
        ),
    ]));
    let mso_bytes = encode_cbor(&mso);
    let protected = CborValue::Bytes(vec![0xa1, 0x01, 0x26]); // {1: -7}, ES256
    let structure = CborValue::Array(vec![
        text("Signature1"),
        protected,
        CborValue::Bytes(Vec::new()),
        CborValue::Bytes(mso_bytes.clone()),
    ]);
    PreparedIssuerAuth {
        mso_bytes,
        sig_structure: encode_cbor(&structure),
    }
}

/// Issues `IssuerSigned` bound to a caller-supplied holder P-256 public key (e.g., from Secure
/// Enclave or AndroidKeyStore) and a provisioned document signer certificate chain.
/// Timestamps are RFC 3339 UTC date-times. Each salt is generated by the caller's OS CSPRNG.
pub fn issue_holder_bound_mdoc_with_public_key(
    bindings: &SheetClaimBindings,
    options: &MdocOptions,
    issuer: &Es256KeyPair,
    holder_public_key: &P256PublicKey,
    certificate_chain: &[Vec<u8>],
    validity: [&str; 2],
    salts: &[[u8; 16]],
) -> Result<Vec<u8>, String> {
    if certificate_chain.is_empty() || salts.len() != bindings.claims.len() {
        return Err(
            "mdoc issuance requires a signer certificate chain and a salt for each claim".into(),
        );
    }
    let mut items = Vec::new();
    let mut digests = Vec::new();
    let mut names = BTreeSet::new();
    for (index, (claim, salt)) in bindings.claims.iter().zip(salts).enumerate() {
        if !names.insert(&claim.path_str) {
            return Err("Duplicate mdoc element identifier".into());
        }
        let id = CborValue::Unsigned(index as u64);
        let item = tagged_bytes(&map([
            ("digestID", id.clone()),
            ("random", CborValue::Bytes(salt.to_vec())),
            ("elementIdentifier", text(&claim.path_str)),
            ("elementValue", claim_value_to_cbor(&claim.value)),
        ]));
        digests.push((id, CborValue::Bytes(sha256(&encode_cbor(&item)).to_vec())));
        items.push(item);
    }
    let prepared_auth = build_mso_and_issuer_auth(
        &options.doc_type,
        &options.name_space,
        digests,
        holder_public_key,
        validity,
    );
    let sig = issuer.sign_es256(&prepared_auth.sig_structure);
    let auth = prepared_auth.finish(&sig, certificate_chain);
    Ok(encode_cbor(&issuer_signed(
        &options.name_space,
        items,
        auth,
    )))
}

/// Issues `IssuerSigned` with a holder device keypair and a caller-provisioned document signer chain.
/// Timestamps are RFC 3339 UTC date-times. Each salt is generated by the caller's OS CSPRNG.
pub fn issue_holder_bound_mdoc(
    bindings: &SheetClaimBindings,
    options: &MdocOptions,
    issuer: &Es256KeyPair,
    holder: &Es256KeyPair,
    certificate_chain: &[Vec<u8>],
    validity: [&str; 2],
    salts: &[[u8; 16]],
) -> Result<Vec<u8>, String> {
    issue_holder_bound_mdoc_with_public_key(
        bindings,
        options,
        issuer,
        &P256PublicKey::from_keypair(holder),
        certificate_chain,
        validity,
        salts,
    )
}

pub(crate) fn decode_mso_from_issuer_auth(auth: &CborValue) -> Result<CborValue, String> {
    let payload = unwrap_cose_sign1_array(auth)
        .and_then(|fields| fields.get(2))
        .and_then(CborValue::as_bytes)
        .ok_or("Missing Mobile Security Object")?;
    let CborValue::Tag(24, embedded) = decode_cbor(payload)? else {
        return Err("Invalid Mobile Security Object bytes".into());
    };
    decode_cbor(
        embedded
            .as_bytes()
            .ok_or("Invalid Mobile Security Object bytes")?,
    )
}

fn openid4vp_handover_transcript(client_id: &str, nonce: &str, response_uri: &str) -> CborValue {
    let handover_info = CborValue::Array(vec![
        text(client_id),
        text(nonce),
        CborValue::Null,
        text(response_uri),
    ]);
    let handover = CborValue::Array(vec![
        text("OpenID4VPHandover"),
        CborValue::Bytes(sha256(&encode_cbor(&handover_info)).to_vec()),
    ]);
    CborValue::Array(vec![CborValue::Null, CborValue::Null, handover])
}

/// Builds an ISO `DeviceResponse` bound to an OpenID4VP 1.0 unencrypted redirect handover using an
/// external [`DeviceKeySigner`] (such as Secure Enclave or AndroidKeyStore) so the holder private
/// key never leaves hardware protection.
pub fn present_holder_bound_mdoc_with_signer(
    encoded_issuer_signed: &[u8],
    options: &MdocOptions,
    selected: &BTreeSet<String>,
    client_id: &str,
    nonce: &str,
    response_uri: &str,
    signer: &dyn DeviceKeySigner,
) -> Result<Vec<u8>, String> {
    let stored = decode_cbor(encoded_issuer_signed)?;
    let auth = stored.map_get("issuerAuth").ok_or("Missing issuerAuth")?;
    let mso = decode_mso_from_issuer_auth(auth)?;
    let key = mso
        .map_get("deviceKeyInfo")
        .and_then(|info| info.map_get("deviceKey"))
        .ok_or("Missing mdoc holder key")?;
    let expected_holder = signer.public_key()?;
    if mso.map_get("docType").and_then(CborValue::as_text) != Some(options.doc_type.as_str())
        || key.map_get_int(-2).and_then(CborValue::as_bytes) != Some(expected_holder.x.as_slice())
        || key.map_get_int(-3).and_then(CborValue::as_bytes) != Some(expected_holder.y.as_slice())
    {
        return Err("The mdoc profile or holder key does not match the issued credential".into());
    }
    let items = stored
        .map_get("nameSpaces")
        .and_then(|value| value.map_get(&options.name_space))
        .and_then(CborValue::as_array)
        .ok_or("Missing issuer namespace")?;
    let mut unmatched = selected.clone();
    let mut disclosed = Vec::new();
    for item in items {
        let CborValue::Tag(24, embedded) = item else {
            return Err("Invalid IssuerSignedItemBytes".into());
        };
        let decoded = decode_cbor(embedded.as_bytes().ok_or("Invalid IssuerSignedItemBytes")?)?;
        let name = decoded
            .map_get("elementIdentifier")
            .and_then(CborValue::as_text)
            .ok_or("Missing mdoc element identifier")?;
        if unmatched.remove(name) {
            disclosed.push(item.clone());
        }
    }
    if !unmatched.is_empty() {
        return Err("A selected mdoc element is unavailable".into());
    }
    let transcript = openid4vp_handover_transcript(client_id, nonce, response_uri);
    let namespaces = tagged_bytes(&CborValue::Map(Vec::new()));
    let authentication = tagged_bytes(&CborValue::Array(vec![
        text("DeviceAuthentication"),
        transcript,
        text(&options.doc_type),
        namespaces.clone(),
    ]));
    let signature = sign1_with(
        |msg| signer.sign_es256(msg),
        encode_cbor(&authentication),
        CborValue::Map(Vec::new()),
        true,
    )?;
    let document = map([
        ("docType", text(&options.doc_type)),
        (
            "issuerSigned",
            issuer_signed(&options.name_space, disclosed, auth.clone()),
        ),
        (
            "deviceSigned",
            map([
                ("nameSpaces", namespaces),
                ("deviceAuth", map([("deviceSignature", signature)])),
            ]),
        ),
    ]);
    Ok(encode_cbor(&map([
        ("version", text("1.0")),
        ("documents", CborValue::Array(vec![document])),
        ("status", CborValue::Unsigned(0)),
    ])))
}

/// Builds an ISO `DeviceResponse` bound to an OpenID4VP 1.0 unencrypted redirect handover.
pub fn present_holder_bound_mdoc(
    encoded_issuer_signed: &[u8],
    options: &MdocOptions,
    selected: &BTreeSet<String>,
    client_id: &str,
    nonce: &str,
    response_uri: &str,
    holder: &Es256KeyPair,
) -> Result<Vec<u8>, String> {
    present_holder_bound_mdoc_with_signer(
        encoded_issuer_signed,
        options,
        selected,
        client_id,
        nonce,
        response_uri,
        holder,
    )
}

/// Verifies `deviceSigned.deviceAuth.deviceSignature` inside a single-document `DeviceResponse`
/// against the holder `deviceKey` embedded in `MSO.deviceKeyInfo` and the OpenID4VP 1.0 handover.
/// Returns the verified holder [`P256PublicKey`] on success.
pub fn verify_mdoc_device_signature(
    device_response_bytes: &[u8],
    client_id: &str,
    nonce: &str,
    response_uri: &str,
) -> Result<P256PublicKey, String> {
    let root = decode_cbor(device_response_bytes)?;
    let docs = root
        .map_get("documents")
        .and_then(CborValue::as_array)
        .filter(|docs| docs.len() == 1)
        .ok_or("Expected a DeviceResponse with exactly one document")?;
    let doc = &docs[0];
    let doc_type = doc
        .map_get("docType")
        .and_then(CborValue::as_text)
        .ok_or("Missing docType in DeviceResponse document")?;
    let issuer_signed = doc
        .map_get("issuerSigned")
        .ok_or("Missing issuerSigned in DeviceResponse document")?;
    let auth = issuer_signed
        .map_get("issuerAuth")
        .ok_or("Missing issuerAuth in issuerSigned")?;
    let mso = decode_mso_from_issuer_auth(auth)?;
    if mso.map_get("docType").and_then(CborValue::as_text) != Some(doc_type) {
        return Err("MSO docType does not match document docType".into());
    }
    let device_key = P256PublicKey::from_cose_key(
        mso.map_get("deviceKeyInfo")
            .and_then(|info| info.map_get("deviceKey"))
            .ok_or("Missing deviceKey in MSO")?,
    )?;
    let device_signed = doc
        .map_get("deviceSigned")
        .ok_or("Missing deviceSigned in DeviceResponse document")?;
    let namespaces = device_signed
        .map_get("nameSpaces")
        .ok_or("Missing deviceSigned.nameSpaces")?;
    let cose_sig = device_signed
        .map_get("deviceAuth")
        .and_then(|da| da.map_get("deviceSignature"))
        .and_then(unwrap_cose_sign1_array)
        .ok_or("Missing COSE_Sign1 deviceSignature")?;
    let protected = cose_sig[0]
        .as_bytes()
        .ok_or("deviceSignature protected header must be bytes")?;
    if !cose_is_es256(protected, &cose_sig[1]) {
        return Err("Unsupported deviceSignature algorithm (expected ES256 = -7, with no crit)".into());
    }
    if cose_sig[2] != CborValue::Null {
        return Err("deviceSignature must use a detached (null) payload".into());
    }
    let sig_bytes = cose_sig[3]
        .as_bytes()
        .filter(|b| b.len() == 64)
        .ok_or("deviceSignature must be a 64-byte ES256 signature")?;
    let mut sig = [0u8; 64];
    sig.copy_from_slice(sig_bytes);

    let transcript = openid4vp_handover_transcript(client_id, nonce, response_uri);
    let authentication = tagged_bytes(&CborValue::Array(vec![
        text("DeviceAuthentication"),
        transcript,
        text(doc_type),
        namespaces.clone(),
    ]));
    let sig_structure = CborValue::Array(vec![
        text("Signature1"),
        CborValue::Bytes(protected.to_vec()),
        CborValue::Bytes(Vec::new()),
        CborValue::Bytes(encode_cbor(&authentication)),
    ]);
    if !verify_es256(
        &device_key.x,
        &device_key.y,
        &encode_cbor(&sig_structure),
        &sig,
    ) {
        return Err("mDOC deviceSignature verification failed".into());
    }
    Ok(device_key)
}

/// Parses a stored `IssuerSigned` CBOR blob directly (without requiring a `DeviceResponse` wrapper
/// or a parallel SD-JWT copy), validating every `IssuerSignedItem` digest against the MSO.
pub fn parse_issuer_signed_mdoc(
    encoded_issuer_signed: &[u8],
) -> Result<ParsedIssuerSignedMdoc, String> {
    let root = decode_cbor(encoded_issuer_signed)?;
    let auth = root.map_get("issuerAuth").ok_or("Missing issuerAuth")?;
    let auth_arr = unwrap_cose_sign1_array(auth)
        .ok_or("issuerAuth must be a 4-element COSE_Sign1 array")?;
    let x5chain = match auth_arr[1].map_get_int(33) {
        Some(CborValue::Bytes(cert)) => vec![cert.clone()],
        Some(CborValue::Array(certs)) => certs
            .iter()
            .map(|c| {
                c.as_bytes()
                    .map(ToOwned::to_owned)
                    .ok_or_else(|| "Invalid certificate entry in x5chain".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => Vec::new(),
    };

    let mso = decode_mso_from_issuer_auth(auth)?;
    let doc_type = mso
        .map_get("docType")
        .and_then(CborValue::as_text)
        .ok_or("MSO missing docType")?
        .to_string();
    let device_key = mso
        .map_get("deviceKeyInfo")
        .and_then(|info| info.map_get("deviceKey"))
        .map(P256PublicKey::from_cose_key)
        .transpose()?;
    let validity = mso.map_get("validityInfo");
    let signed_at = validity
        .and_then(|v| v.map_get("signed"))
        .and_then(CborValue::as_text)
        .map(ToOwned::to_owned);
    let valid_from = validity
        .and_then(|v| v.map_get("validFrom"))
        .and_then(CborValue::as_text)
        .map(ToOwned::to_owned);
    let valid_until = validity
        .and_then(|v| v.map_get("validUntil"))
        .and_then(CborValue::as_text)
        .map(ToOwned::to_owned);

    let items = mdoc_items(&root, Some(&mso_digests(&mso)?))?;

    Ok(ParsedIssuerSignedMdoc {
        doc_type,
        device_key,
        signed_at,
        valid_from,
        valid_until,
        x5chain,
        digests_verified: items.digests_verified,
        digests_total: items.digests_total,
        claims: items.claims,
    })
}

fn build_device_response(
    doc_type: &str,
    name_space: &str,
    items: Vec<CborValue>,
    issuer_auth: &CborValue,
) -> Vec<u8> {
    let ns_map = CborValue::Map(vec![(
        CborValue::Text(name_space.to_string()),
        CborValue::Array(items),
    )]);
    let issuer_signed = CborValue::Map(vec![
        (CborValue::Text("nameSpaces".to_string()), ns_map),
        (
            CborValue::Text("issuerAuth".to_string()),
            issuer_auth.clone(),
        ),
    ]);
    let document = CborValue::Map(vec![
        (
            CborValue::Text("docType".to_string()),
            CborValue::Text(doc_type.to_string()),
        ),
        (CborValue::Text("issuerSigned".to_string()), issuer_signed),
    ]);
    let response = CborValue::Map(vec![
        (
            CborValue::Text("version".to_string()),
            CborValue::Text("1.0".to_string()),
        ),
        (
            CborValue::Text("documents".to_string()),
            CborValue::Array(vec![document]),
        ),
        (
            CborValue::Text("status".to_string()),
            CborValue::Unsigned(0),
        ),
    ]);
    encode_cbor(&response)
}

fn to_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    // limit-ok: sized from data already in memory (the string or bytes given), not from a number read from a file
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

struct PreparedMdocItems {
    doc_type: String,
    name_space: String,
    all_items: Vec<CborValue>,
    disclosed_items: Vec<CborValue>,
    digest_entries: Vec<(CborValue, CborValue)>,
}

fn prepare_mdoc_items(bindings: &SheetClaimBindings, options: &MdocOptions) -> PreparedMdocItems {
    let doc_type = resolve_doc_type(bindings, &options.doc_type);
    let name_space = if options.name_space.trim().is_empty() {
        "org.iso.18013.5.1".to_string()
    } else {
        options.name_space.clone()
    };

    let mut all_items: Vec<CborValue> = Vec::new();
    let mut disclosed_items: Vec<CborValue> = Vec::new();
    let mut digest_entries: Vec<(CborValue, CborValue)> = Vec::new();

    for (idx, claim) in bindings.claims.iter().enumerate() {
        if matches!(claim.path_str.as_str(), "vct" | "iss" | "docType") {
            continue;
        }
        let digest_id = idx as u64;
        let item_map = CborValue::Map(vec![
            (
                CborValue::Text("digestID".to_string()),
                CborValue::Unsigned(digest_id),
            ),
            (
                CborValue::Text("random".to_string()),
                CborValue::Bytes(crate::sd_jwt::random_bytes::<16>().to_vec()),
            ),
            (
                CborValue::Text("elementIdentifier".to_string()),
                CborValue::Text(claim.path_str.clone()),
            ),
            (
                CborValue::Text("elementValue".to_string()),
                claim_value_to_cbor(&claim.value),
            ),
        ]);
        let item_bytes = encode_cbor(&item_map);
        let tagged = CborValue::Tag(24, Box::new(CborValue::Bytes(item_bytes)));
        let digest = sha256(&encode_cbor(&tagged));
        digest_entries.push((
            CborValue::Unsigned(digest_id),
            CborValue::Bytes(digest.to_vec()),
        ));

        if !claim.selective || claim.disclose {
            disclosed_items.push(tagged.clone());
        }
        all_items.push(tagged);
    }

    PreparedMdocItems {
        doc_type,
        name_space,
        all_items,
        disclosed_items,
        digest_entries,
    }
}

fn finish_mdoc_output(items: PreparedMdocItems, issuer_auth: CborValue) -> MdocOutput {
    let total_items = items.all_items.len();
    let disclosed_items = items.disclosed_items.len();
    let device_response_all =
        build_device_response(&items.doc_type, &items.name_space, items.all_items, &issuer_auth);
    let device_response_presentation =
        build_device_response(&items.doc_type, &items.name_space, items.disclosed_items, &issuer_auth);

    let base64url_all = base64url_encode(&device_response_all);
    let base64url_presentation = base64url_encode(&device_response_presentation);
    let hex_presentation = to_hex_lower(&device_response_presentation);

    MdocOutput {
        doc_type: items.doc_type,
        name_space: items.name_space,
        total_items,
        disclosed_items,
        device_response_all,
        device_response_presentation,
        base64url_all,
        base64url_presentation,
        hex_presentation,
    }
}

/// An ISO/IEC 18013-5 mDOC prepared for external ES256 signing (e.g., WebCrypto non-extractable `CryptoKey`, K0072 D4-B).
#[derive(Clone, Debug)]
pub struct PreparedMdoc {
    doc_type: String,
    name_space: String,
    all_items: Vec<CborValue>,
    disclosed_items: Vec<CborValue>,
    prepared_auth: PreparedIssuerAuth,
    certificate_chain: Vec<Vec<u8>>,
    ds_cert_tbs: Option<(Vec<u8>, Vec<u8>)>,
}

impl PreparedMdoc {
    /// DER TBSCertificate bytes of the self-signed DS certificate to be signed with ES256, if no `certificate_chain` was provided.
    pub fn ds_cert_tbs(&self) -> Option<&[u8]> {
        self.ds_cert_tbs.as_ref().map(|(tbs, _)| tbs.as_slice())
    }

    /// CBOR `Sig_structure` bytes of the MSO `COSE_Sign1` to be signed with ES256.
    pub fn mso_signing_input(&self) -> &[u8] {
        &self.prepared_auth.sig_structure
    }

    /// Completes the mDOC `DeviceResponse` from the 64-byte IEEE P1363 ES256 signatures (`ds_cert_sig_r_s` when `ds_cert_tbs()` is `Some`, and `mso_sig_r_s`).
    pub fn finish(self, ds_cert_sig_r_s: Option<&[u8; 64]>, mso_sig_r_s: &[u8; 64]) -> MdocOutput {
        let cert_chain = match (self.ds_cert_tbs, ds_cert_sig_r_s) {
            (Some((tbs, sig_alg)), Some(sig)) => vec![finish_self_signed_ds_cert_der(tbs, sig_alg, sig)],
            _ => self.certificate_chain,
        };
        let issuer_auth = self.prepared_auth.finish(mso_sig_r_s, &cert_chain);
        finish_mdoc_output(
            PreparedMdocItems {
                doc_type: self.doc_type,
                name_space: self.name_space,
                all_items: self.all_items,
                disclosed_items: self.disclosed_items,
                digest_entries: Vec::new(),
            },
            issuer_auth,
        )
    }
}

/// Prepares an ISO/IEC 18013-5 mDOC `DeviceResponse` for external ES256 signing without touching a private key (routes through `build_mso_and_issuer_auth`).
pub fn prepare_mdoc(
    bindings: &SheetClaimBindings,
    options: &MdocOptions,
    issuer_public_key: &P256PublicKey,
) -> PreparedMdoc {
    let items = prepare_mdoc_items(bindings, options);
    let holder_key = options.holder_public_key.unwrap_or(*issuer_public_key);
    let (valid_from_str, valid_until_str, cert_not_before, cert_not_after) =
        resolve_validity_and_cert_bounds(options);
    let (certificate_chain, ds_cert_tbs) = if !options.certificate_chain.is_empty() {
        (options.certificate_chain.clone(), None)
    } else {
        let country = resolve_issuing_country(bindings);
        (
            Vec::new(),
            Some(build_self_signed_ds_cert_tbs(
                issuer_public_key,
                &country,
                cert_not_before,
                cert_not_after,
            )),
        )
    };
    let prepared_auth = build_mso_and_issuer_auth(
        &items.doc_type,
        &items.name_space,
        items.digest_entries,
        &holder_key,
        [&valid_from_str, &valid_until_str],
    );
    PreparedMdoc {
        doc_type: items.doc_type,
        name_space: items.name_space,
        all_items: items.all_items,
        disclosed_items: items.disclosed_items,
        prepared_auth,
        certificate_chain,
        ds_cert_tbs,
    }
}

/// Issues an ISO/IEC 18013-5 mDOC `DeviceResponse` (and selective presentation) from `bindings`.
pub fn issue_mdoc(
    bindings: &SheetClaimBindings,
    options: &MdocOptions,
    issuer_key: &Es256KeyPair,
) -> MdocOutput {
    let mut items = prepare_mdoc_items(bindings, options);
    let holder_key = options
        .holder_public_key
        .unwrap_or_else(|| P256PublicKey::from_keypair(issuer_key));
    let (valid_from_str, valid_until_str, cert_not_before, cert_not_after) =
        resolve_validity_and_cert_bounds(options);
    let cert_chain = if !options.certificate_chain.is_empty() {
        options.certificate_chain.clone()
    } else {
        let country = resolve_issuing_country(bindings);
        vec![build_self_signed_ds_cert_der(
            issuer_key,
            &country,
            cert_not_before,
            cert_not_after,
        )]
    };
    let digest_entries = std::mem::take(&mut items.digest_entries);
    let prepared_auth = build_mso_and_issuer_auth(
        &items.doc_type,
        &items.name_space,
        digest_entries,
        &holder_key,
        [&valid_from_str, &valid_until_str],
    );
    let sig = issuer_key.sign_es256(&prepared_auth.sig_structure);
    let issuer_auth = prepared_auth.finish(&sig, &cert_chain);
    finish_mdoc_output(items, issuer_auth)
}

/// Extracts convention-based bindings from `slide_id` and issues an ISO/IEC 18013-5 mDOC.
pub fn issue_sheet_mdoc(
    presentation: &Presentation,
    slide_id: SlideId,
    options: &MdocOptions,
    issuer_key: &Es256KeyPair,
) -> Option<MdocOutput> {
    let bindings = extract_sheet_claims(presentation, slide_id)?;
    Some(issue_mdoc(&bindings, options, issuer_key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sd_jwt_binding::{BindingSource, BoundClaim};
    use crate::sd_jwt_import::{ParsedCredentialFormat, parse_mdoc_bytes};
    use std::collections::BTreeMap;

    #[test]
    fn issue_and_parse_mdoc_roundtrip() {
        let bindings = SheetClaimBindings {
            slide: SlideId(1),
            claims: vec![
                BoundClaim {
                    path: vec!["vct".into()],
                    path_str: "vct".into(),
                    selective: false,
                    value: ClaimValue::String("org.iso.18013.5.1.mDL".into()),
                    disclose: true,
                    source: BindingSource::Cell { row: 0, column: 1 },
                },
                BoundClaim {
                    path: vec!["family_name".into()],
                    path_str: "family_name".into(),
                    selective: true,
                    value: ClaimValue::String("Yamada".into()),
                    disclose: true,
                    source: BindingSource::Cell { row: 1, column: 1 },
                },
                BoundClaim {
                    path: vec!["birth_date".into()],
                    path_str: "birth_date".into(),
                    selective: true,
                    value: ClaimValue::String("1990-01-01".into()),
                    disclose: false,
                    source: BindingSource::Cell { row: 2, column: 1 },
                },
            ],
            disclosures: BTreeMap::new(),
        };

        let issuer = crate::test_keys::issuer();
        let out = issue_mdoc(&bindings, &MdocOptions::default(), &issuer);
        assert_eq!(out.total_items, 2);
        assert_eq!(out.disclosed_items, 1);

        let parsed = parse_mdoc_bytes(&out.device_response_presentation, Some(&issuer.to_public_jwk_json())).unwrap();
        assert_eq!(parsed.format, ParsedCredentialFormat::Mdoc);
        assert_eq!(parsed.vct_or_doctype, "org.iso.18013.5.1.mDL");
        assert_eq!(parsed.signature_valid, Some(true));
        assert_eq!(parsed.digests_verified, 1);
        assert_eq!(parsed.digests_total, 1);
        assert_eq!(parsed.claims.len(), 1);
        assert_eq!(parsed.claims[0].path, "family_name");
    }

    struct MockHardwareDerSigner {
        key: Es256KeyPair,
    }

    impl DeviceKeySigner for MockHardwareDerSigner {
        fn public_key(&self) -> Result<P256PublicKey, String> {
            let sec1 = P256PublicKey::from_keypair(&self.key).to_uncompressed_sec1();
            P256PublicKey::from_uncompressed_sec1(&sec1)
        }

        fn sign_es256(&self, payload: &[u8]) -> Result<[u8; 64], String> {
            use p256::ecdsa::{DerSignature, signature::Signer};

            let der: DerSignature = self.key.signing_key().sign(payload);
            der_ecdsa_p256_to_raw(der.as_bytes())
        }
    }

    #[test]
    fn p256_public_key_roundtrips_sec1_and_cose_key_and_rejects_off_curve() {
        let kp = crate::test_keys::holder();
        let pk = P256PublicKey::from_keypair(&kp);
        let sec1 = pk.to_uncompressed_sec1();
        assert_eq!(P256PublicKey::from_uncompressed_sec1(&sec1).unwrap(), pk);

        let cose = pk.to_cose_key();
        assert_eq!(P256PublicKey::from_cose_key(&cose).unwrap(), pk);

        let mut bad_sec1 = sec1;
        bad_sec1[64] ^= 0x01;
        assert!(P256PublicKey::from_uncompressed_sec1(&bad_sec1).is_err());
        assert!(P256PublicKey::from_uncompressed_sec1(&[0x04; 64]).is_err());
        assert!(der_ecdsa_p256_to_raw(&[0x30, 0x00]).is_err());
    }

    #[test]
    fn hardware_signer_issues_parses_presents_and_verifies_mdoc() {
        let issuer = crate::test_keys::issuer();
        let hardware = MockHardwareDerSigner {
            key: crate::test_keys::holder(),
        };
        let holder_pub = hardware.public_key().unwrap();
        let bindings = SheetClaimBindings {
            slide: SlideId(0),
            claims: vec![
                BoundClaim {
                    path: vec!["name".into()],
                    path_str: "name".into(),
                    selective: true,
                    value: ClaimValue::String("山田 太郎".into()),
                    disclose: true,
                    source: BindingSource::Cell { row: 0, column: 0 },
                },
                BoundClaim {
                    path: vec!["birth_date".into()],
                    path_str: "birth_date".into(),
                    selective: true,
                    value: ClaimValue::String("19900101".into()),
                    disclose: true,
                    source: BindingSource::Cell { row: 1, column: 0 },
                },
                BoundClaim {
                    path: vec!["my_number".into()],
                    path_str: "my_number".into(),
                    selective: true,
                    value: ClaimValue::String("123456789012".into()),
                    disclose: false,
                    source: BindingSource::Cell { row: 2, column: 0 },
                },
            ],
            disclosures: BTreeMap::new(),
        };
        let opts = MdocOptions {
            doc_type: "org.example.card-evidence.1".into(),
            name_space: "org.example.card-evidence.1".into(),
            ..MdocOptions::default()
        };
        let salts = [[0x11u8; 16], [0x22u8; 16], [0x33u8; 16]];
        let cert = vec![0x30, 0x82, 0x01, 0x00];

        let issuer_signed = issue_holder_bound_mdoc_with_public_key(
            &bindings,
            &opts,
            &issuer,
            &holder_pub,
            &[cert.clone()],
            ["2026-12-02T00:00:00Z", "2027-12-02T00:00:00Z"],
            &salts,
        )
        .unwrap();

        let inspected = parse_issuer_signed_mdoc(&issuer_signed).unwrap();
        assert_eq!(inspected.doc_type, opts.doc_type);
        assert_eq!(inspected.device_key, Some(holder_pub));
        assert_eq!(inspected.signed_at.as_deref(), Some("2026-12-02T00:00:00Z"));
        assert_eq!(
            inspected.valid_until.as_deref(),
            Some("2027-12-02T00:00:00Z")
        );
        assert_eq!(inspected.x5chain, vec![cert]);
        assert_eq!(inspected.digests_total, 3);
        assert_eq!(inspected.digests_verified, 3);
        assert_eq!(inspected.claims.len(), 3);

        let selected = BTreeSet::from(["name".to_string(), "birth_date".to_string()]);
        let client_id = "x509_san_dns:verifier.example";
        let nonce = "n-hardware-test-123";
        let response_uri = "https://verifier.example/direct_post";

        let device_response = present_holder_bound_mdoc_with_signer(
            &issuer_signed,
            &opts,
            &selected,
            client_id,
            nonce,
            response_uri,
            &hardware,
        )
        .unwrap();

        // Issuer signature and selective disclosure digests verify (my_number omitted).
        let parsed = parse_mdoc_bytes(&device_response, Some(&issuer.to_public_jwk_json())).unwrap();
        assert_eq!(parsed.vct_or_doctype, opts.doc_type);
        assert_eq!(parsed.signature_valid, Some(true));
        assert_eq!(parsed.digests_total, 2);
        assert_eq!(parsed.digests_verified, 2);
        assert_eq!(parsed.claims.len(), 2);
        assert!(parsed.claims.iter().all(|c| c.path != "my_number"));

        // Hardware DeviceAuthentication signature verifies for exact handover, fails on tampering.
        let verified_key =
            verify_mdoc_device_signature(&device_response, client_id, nonce, response_uri).unwrap();
        assert_eq!(verified_key, holder_pub);
        assert!(
            verify_mdoc_device_signature(&device_response, client_id, "wrong-nonce", response_uri)
                .is_err()
        );
        assert!(
            verify_mdoc_device_signature(
                &device_response,
                "x509_san_dns:evil.example",
                nonce,
                response_uri,
            )
            .is_err()
        );

        // Wrong hardware key cannot present a credential bound to a different device key.
        let wrong_signer = MockHardwareDerSigner {
            key: Es256KeyPair::from_secret_bytes([7u8; 32]).unwrap(),
        };
        assert!(
            present_holder_bound_mdoc_with_signer(
                &issuer_signed,
                &opts,
                &selected,
                client_id,
                nonce,
                response_uri,
                &wrong_signer,
            )
            .is_err()
        );
    }

    #[test]
    fn cose_encrypt0_cbor_roundtrip_and_validation() {
        let kid = b"device-storage-key-1";
        let iv = [0xA5u8; 12];
        let fake_ct = vec![0x42u8; 48];
        let encoded = encode_cose_encrypt0(kid, &iv, &fake_ct);
        assert!(is_cose_encrypt0(&encoded));

        let decoded = decode_cose_encrypt0(&encoded).unwrap();
        assert_eq!(decoded.alg, COSE_ALG_A256GCM);
        assert_eq!(decoded.kid, kid);
        assert_eq!(decoded.iv, iv);
        assert_eq!(decoded.protected, cose_encrypt0_protected_a256gcm());
        assert_eq!(decoded.ciphertext, fake_ct);

        let aad = cose_encrypt0_aad(&decoded.protected, b"ibis-office:mdoc-store:v1");
        let aad_cbor = decode_cbor(&aad).unwrap();
        let arr = aad_cbor.as_array().unwrap();
        assert_eq!(arr.len(), 3);
        assert_eq!(arr[0].as_text(), Some("Encrypt0"));
        assert_eq!(arr[1].as_bytes(), Some(decoded.protected.as_slice()));
        assert_eq!(arr[2].as_bytes(), Some(b"ibis-office:mdoc-store:v1".as_slice()));

        // Reject truncated ciphertext (< 16-byte GCM tag).
        let short = encode_cose_encrypt0(kid, &iv, &[1u8; 8]);
        assert!(decode_cose_encrypt0(&short).is_err());

        // Reject non-Tag-16 CBOR.
        let untagged = encode_cbor(&CborValue::Array(vec![]));
        assert!(!is_cose_encrypt0(&untagged));
        assert!(decode_cose_encrypt0(&untagged).is_err());
    }

    #[test]
    fn prepare_sd_jwt_and_prepare_mdoc_external_signing_roundtrip() {
        let issuer = crate::test_keys::issuer();
        let holder = crate::test_keys::holder();
        let issuer_jwk_json = issuer.to_public_jwk_json();
        let holder_jwk_json = holder.to_public_jwk_json();

        let issuer_pk = P256PublicKey::from_jwk_json(&issuer_jwk_json).unwrap();
        let holder_pk = P256PublicKey::from_jwk_json(&holder_jwk_json).unwrap();
        assert_eq!(issuer_pk, P256PublicKey::from_keypair(&issuer));
        assert_eq!(issuer_pk.to_public_jwk().to_json(), issuer_jwk_json);
        assert!(P256PublicKey::from_jwk_json("{\"kty\":\"RSA\"}").is_none());

        let bindings = SheetClaimBindings {
            slide: SlideId(1),
            claims: vec![
                BoundClaim {
                    path: vec!["vct".into()],
                    path_str: "vct".into(),
                    selective: false,
                    value: ClaimValue::String("org.iso.18013.5.1.mDL".into()),
                    disclose: true,
                    source: BindingSource::Cell { row: 0, column: 1 },
                },
                BoundClaim {
                    path: vec!["family_name".into()],
                    path_str: "family_name".into(),
                    selective: true,
                    value: ClaimValue::String("Yamada".into()),
                    disclose: true,
                    source: BindingSource::Cell { row: 1, column: 1 },
                },
                BoundClaim {
                    path: vec!["birth_date".into()],
                    path_str: "birth_date".into(),
                    selective: true,
                    value: ClaimValue::String("1990-01-01".into()),
                    disclose: false,
                    source: BindingSource::Cell { row: 2, column: 1 },
                },
            ],
            disclosures: BTreeMap::new(),
        };

        let mut sd_opts = crate::sd_jwt::SdJwtOptions::default();
        sd_opts.holder_public_jwk = Some(holder_pk.to_public_jwk());
        let prepared_sd = crate::sd_jwt::prepare_sd_jwt(&bindings, &sd_opts);
        let sd_sig = issuer.sign_es256(prepared_sd.signing_input().as_bytes());
        let sd_out = prepared_sd.finish(&sd_sig);
        let verified_sd = crate::verify::verify_sd_jwt(
            &sd_out.sd_jwt_presentation,
            &crate::verify::Expectation {
                issuer_jwk_json: Some(&issuer_jwk_json),
                audience: None,
                nonce: None,
                now: 1_700_000_100,
                require_key_binding: false,
            },
        )
        .unwrap();
        assert_eq!(verified_sd.failures, Vec::<crate::verify::VerifyFailure>::new());
        assert!(verified_sd.credential.claims.iter().any(|c| c.path == "family_name"));
        assert!(!verified_sd.credential.claims.iter().any(|c| c.path == "birth_date"));

        let mut mdoc_opts = MdocOptions::default();
        mdoc_opts.holder_public_key = Some(holder_pk);
        let prepared_mdoc = prepare_mdoc(&bindings, &mdoc_opts, &issuer_pk);
        let ds_sig = prepared_mdoc.ds_cert_tbs().map(|tbs| issuer.sign_es256(tbs));
        let mso_sig = issuer.sign_es256(prepared_mdoc.mso_signing_input());
        let mdoc_out = prepared_mdoc.finish(ds_sig.as_ref(), &mso_sig);
        let parsed = parse_mdoc_bytes(&mdoc_out.device_response_presentation, Some(&issuer_jwk_json)).unwrap();
        assert_eq!(parsed.format, ParsedCredentialFormat::Mdoc);
        assert_eq!(parsed.signature_valid, Some(true));
        assert_eq!(parsed.digests_verified, 1);
        assert_eq!(parsed.claims.len(), 1);
        assert_eq!(parsed.claims[0].path, "family_name");
    }
}
