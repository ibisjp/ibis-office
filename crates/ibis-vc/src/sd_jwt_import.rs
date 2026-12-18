// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/226)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Parsers, verifiers, and worksheet importers for existing `.sd-jwt` (RFC 9901)
//! and ISO/IEC 18013-5 `.mdoc` (CBOR / COSE_Sign1) credentials.

use std::collections::{BTreeMap, BTreeSet};

use ibis_doc_model::command::Command;
use ibis_doc_model::model::{Presentation, SlideId};
use crate::sd_jwt::{base64url_decode, base64url_encode, sha256, verify_es256};
use crate::sd_jwt_mdoc::{P256PublicKey, decode_mso_from_issuer_auth};
use crate::sd_jwt_read::{CompactSdJwt, Resolved, json_part, jws_segments, read_compact, resolve};
use crate::sd_jwt_binding::{
    ClaimValue, abs_cell_ref, clear_sd_jwt_bindings_commands, slide_sheet_formula_prefix,
};
use ibis_doc_model::sheet::{CellStyle, CellValue};
use ibis_doc_model::sheet_command::{CellInput, PutCell, SheetCommand};

/// Source credential format.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParsedCredentialFormat {
    SdJwt,
    Mdoc,
}

/// A single claim extracted from an `.sd-jwt` or `.mdoc` credential.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedClaim {
    pub mdoc_element: Option<(String, String)>,
    /// SD-JWT object member names, before joining them for worksheet display.
    pub sd_jwt_path: Option<Vec<String>>,
    pub path: String,
    pub value: ClaimValue,
    pub selective: bool,
    pub disclose: bool,
    pub digest_verified: Option<bool>,
}

/// Unified parsed credential ready for verification inspection and worksheet import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedCredential {
    pub format: ParsedCredentialFormat,
    pub vct_or_doctype: String,
    pub issuer: Option<String>,
    pub signature_valid: Option<bool>,
    pub kb_sd_hash_valid: Option<bool>,
    pub digests_verified: usize,
    pub digests_total: usize,
    /// Disclosures that no digest of the issuer-signed JWT refers to (RFC 9901 7.1: the SD-JWT must then be rejected).
    pub unreferenced_disclosures: usize,
    /// Disclosures given more than once (RFC 9901 7.1: rejected too).
    pub repeated_disclosures: usize,
    pub claims: Vec<ParsedClaim>,
}

impl ParsedCredential {
    /// Generates undoable worksheet commands to display and edit this credential on `slide_id`.
    /// Scaffolds `claim.vct`, `claim.iss` (when present), `sd.*` / `claim.*`, and `disclose.*` checkboxes.
    pub fn build_sheet_commands(
        &self,
        presentation: &Presentation,
        slide_id: SlideId,
    ) -> Vec<Command> {
        let date1904 = presentation.workbook.as_ref().is_some_and(|w| w.date1904);
        let sheet_prefix = slide_sheet_formula_prefix(presentation, slide_id);

        let mut header_style = CellStyle::default();
        header_style.bold = true;

        let mut date_style = CellStyle::default();
        date_style.number_format = "yyyy-mm-dd".to_string();

        let mut text_style = CellStyle::default();
        text_style.number_format = "@".to_string();

        let mut checkbox_style = CellStyle::default();
        checkbox_style.checkbox = true;

        let mut cells: Vec<PutCell> = Vec::new();
        let mut name_cmds = clear_sd_jwt_bindings_commands(presentation, slide_id);

        let put_text = |cells: &mut Vec<PutCell>, r: u32, c: u32, s: &str, style: Option<CellStyle>| {
            cells.push(PutCell {
                row: r,
                column: c,
                input: CellInput::Value(CellValue::Text(s.to_string())),
                style,
            });
        };

        let format_tag = match self.format {
            ParsedCredentialFormat::SdJwt => "SD-JWT",
            ParsedCredentialFormat::Mdoc => "mDOC (ISO 18013-5)",
        };
        put_text(
            &mut cells,
            0,
            0,
            &format!("Claim ({format_tag})"),
            Some(header_style.clone()),
        );
        put_text(&mut cells, 0, 1, "Value", Some(header_style.clone()));
        put_text(&mut cells, 0, 2, "Disclose", Some(header_style.clone()));
        put_text(&mut cells, 0, 3, "Verification", Some(header_style.clone()));

        let mut row: u32 = 1;

        // vct / docType
        put_text(&mut cells, row, 0, "vct", None);
        put_text(
            &mut cells,
            row,
            1,
            &self.vct_or_doctype,
            Some(text_style.clone()),
        );
        put_text(&mut cells, row, 2, "Always (claim.vct)", None);
        let sig_status = match self.signature_valid {
            Some(true) => "Signature OK",
            Some(false) => "Signature INVALID",
            None => "Signature unchecked",
        };
        put_text(&mut cells, row, 3, sig_status, None);
        name_cmds.push(Command::Sheet(SheetCommand::SetName {
            name: "claim.vct".into(),
            sheet: None,
            formula: Some(format!("{sheet_prefix}{}", abs_cell_ref(1, row))),
        }));
        row += 1;

        if let Some(iss) = &self.issuer {
            put_text(&mut cells, row, 0, "iss", None);
            put_text(&mut cells, row, 1, iss, Some(text_style.clone()));
            put_text(&mut cells, row, 2, "Always (claim.iss)", None);
            put_text(&mut cells, row, 3, "Issuer", None);
            name_cmds.push(Command::Sheet(SheetCommand::SetName {
                name: "claim.iss".into(),
                sheet: None,
                formula: Some(format!("{sheet_prefix}{}", abs_cell_ref(1, row))),
            }));
            row += 1;
        }

        for claim in &self.claims {
            if claim.path == "vct" || claim.path == "iss" {
                continue;
            }
            let verify_text = match claim.digest_verified {
                Some(true) => "Digest OK",
                Some(false) => "Digest MISMATCH",
                None => "Plain claim",
            };
            let prefix = if claim.selective { "sd" } else { "claim" };

            match &claim.value {
                ClaimValue::Array(items) if items.iter().all(|v| v.as_object().is_some()) && !items.is_empty() => {
                    // 2D object table
                    let mut col_keys: Vec<String> = Vec::new();
                    for item in items {
                        if let Some(obj) = item.as_object() {
                            for k in obj.keys() {
                                if !col_keys.contains(k) {
                                    col_keys.push(k.clone());
                                }
                            }
                        }
                    }
                    put_text(&mut cells, row, 0, &claim.path, Some(header_style.clone()));
                    if claim.selective {
                        cells.push(PutCell {
                            row,
                            column: 1,
                            input: CellInput::Value(CellValue::Bool(claim.disclose)),
                            style: Some(checkbox_style.clone()),
                        });
                        name_cmds.push(Command::Sheet(SheetCommand::SetName {
                            name: format!("disclose.{}", claim.path),
                            sheet: None,
                            formula: Some(format!("{sheet_prefix}{}", abs_cell_ref(1, row))),
                        }));
                    } else {
                        put_text(&mut cells, row, 1, "Always", None);
                    }
                    put_text(&mut cells, row, 2, verify_text, None);
                    let header_row = row + 1;
                    for (ci, key) in col_keys.iter().enumerate() {
                        put_text(
                            &mut cells,
                            header_row,
                            ci as u32,
                            key,
                            Some(header_style.clone()),
                        );
                    }
                    let mut data_row = header_row + 1;
                    for item in items {
                        if let Some(obj) = item.as_object() {
                            for (ci, key) in col_keys.iter().enumerate() {
                                if let Some(val) = obj.get(key) {
                                    let (ci_val, st) =
                                        claim_to_cell_input(val, date1904, &date_style, &text_style);
                                    cells.push(PutCell {
                                        row: data_row,
                                        column: ci as u32,
                                        input: ci_val,
                                        style: st,
                                    });
                                }
                            }
                            data_row += 1;
                        }
                    }
                    let last_col = (col_keys.len().saturating_sub(1)) as u32;
                    let last_row = data_row.saturating_sub(1);
                    name_cmds.push(Command::Sheet(SheetCommand::SetName {
                        name: format!("{prefix}.{}", claim.path),
                        sheet: None,
                        formula: Some(format!(
                            "{sheet_prefix}{}:{}",
                            abs_cell_ref(0, header_row),
                            abs_cell_ref(last_col, last_row)
                        )),
                    }));
                    row = data_row;
                }
                ClaimValue::Array(items) if !items.is_empty() => {
                    // 1D primitive array
                    put_text(&mut cells, row, 0, &claim.path, None);
                    for (i, item) in items.iter().enumerate() {
                        let (ci_val, st) =
                            claim_to_cell_input(item, date1904, &date_style, &text_style);
                        cells.push(PutCell {
                            row,
                            column: 1 + i as u32,
                            input: ci_val,
                            style: st,
                        });
                    }
                    let last_col = 1 + (items.len().saturating_sub(1)) as u32;
                    name_cmds.push(Command::Sheet(SheetCommand::SetName {
                        name: format!("{prefix}.{}", claim.path),
                        sheet: None,
                        formula: Some(format!(
                            "{sheet_prefix}{}:{}",
                            abs_cell_ref(1, row),
                            abs_cell_ref(last_col, row)
                        )),
                    }));
                    if claim.selective {
                        let chk_col = last_col + 1;
                        cells.push(PutCell {
                            row,
                            column: chk_col,
                            input: CellInput::Value(CellValue::Bool(claim.disclose)),
                            style: Some(checkbox_style.clone()),
                        });
                        name_cmds.push(Command::Sheet(SheetCommand::SetName {
                            name: format!("disclose.{}", claim.path),
                            sheet: None,
                            formula: Some(format!("{sheet_prefix}{}", abs_cell_ref(chk_col, row))),
                        }));
                        put_text(&mut cells, row, chk_col + 1, verify_text, None);
                    } else {
                        put_text(&mut cells, row, last_col + 1, verify_text, None);
                    }
                    row += 1;
                }
                _ => {
                    put_text(&mut cells, row, 0, &claim.path, None);
                    let (ci_val, st) =
                        claim_to_cell_input(&claim.value, date1904, &date_style, &text_style);
                    cells.push(PutCell {
                        row,
                        column: 1,
                        input: ci_val,
                        style: st,
                    });
                    name_cmds.push(Command::Sheet(SheetCommand::SetName {
                        name: format!("{prefix}.{}", claim.path),
                        sheet: None,
                        formula: Some(format!("{sheet_prefix}{}", abs_cell_ref(1, row))),
                    }));
                    if claim.selective {
                        cells.push(PutCell {
                            row,
                            column: 2,
                            input: CellInput::Value(CellValue::Bool(claim.disclose)),
                            style: Some(checkbox_style.clone()),
                        });
                        name_cmds.push(Command::Sheet(SheetCommand::SetName {
                            name: format!("disclose.{}", claim.path),
                            sheet: None,
                            formula: Some(format!("{sheet_prefix}{}", abs_cell_ref(2, row))),
                        }));
                    } else {
                        put_text(&mut cells, row, 2, &format!("Always (claim.{})", claim.path), None);
                    }
                    put_text(&mut cells, row, 3, verify_text, None);
                    row += 1;
                }
            }
        }

        let mut cmds = vec![Command::Sheet(SheetCommand::PasteCells {
            sheet: slide_id,
            cells,
        })];
        cmds.extend(name_cmds);
        cmds
    }
}

fn claim_to_cell_input(
    value: &ClaimValue,
    date1904: bool,
    date_style: &CellStyle,
    text_style: &CellStyle,
) -> (CellInput, Option<CellStyle>) {
    match value {
        ClaimValue::Bool(b) => (CellInput::Value(CellValue::Bool(*b)), None),
        ClaimValue::Int(n) => (CellInput::Value(CellValue::Number(*n as f64)), None),
        ClaimValue::Float(f) => (CellInput::Value(CellValue::Number(*f)), None),
        ClaimValue::String(s) => {
            if s.len() == 10
                && let Some((y, m, d)) = parse_ymd(s)
            {
                let serial = ibis_calc::eval::convert::serial_from_date(y, m, d, date1904) as f64;
                return (
                    CellInput::Value(CellValue::Number(serial)),
                    Some(date_style.clone()),
                );
            }
            (
                CellInput::Value(CellValue::Text(s.clone())),
                Some(text_style.clone()),
            )
        }
        ClaimValue::Null => (CellInput::Value(CellValue::Empty), None),
        other => (
            CellInput::Value(CellValue::Text(other.to_json())),
            Some(text_style.clone()),
        ),
    }
}

fn parse_ymd(s: &str) -> Option<(i64, i64, i64)> {
    let mut parts = s.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y, m, d))
}

// ============================================================================
// RFC 9901 SD-JWT Parser & Verifier
// ============================================================================

/// Parses and verifies an RFC 9901 SD-JWT compact serialization (`<jwt>~<disc1>~...~[kb-jwt]`).
pub fn parse_sd_jwt(
    compact: &str,
    issuer_jwk_json: Option<&str>,
) -> Result<ParsedCredential, String> {
    let compact = read_compact(compact)?;
    let resolved = resolve(&compact.payload, &compact.disclosures)?;
    Ok(sd_jwt_credential(&compact, resolved, issuer_jwk_json).0)
}

/// The credential of an SD-JWT that was read, its signature and the Key Binding's `sd_hash` checked; and the members at the top of the JWT (`exp`, `nbf`, `cnf`…).
pub(crate) fn sd_jwt_credential(
    compact: &CompactSdJwt<'_>,
    resolved: Resolved,
    issuer_jwk_json: Option<&str>,
) -> (ParsedCredential, BTreeMap<String, ClaimValue>) {
    // Only a key the user gave: a key the JWT carries in its own header proves nothing about who signed it (K0072 R8), and only ES256 is checked, so the header
    // must say it (RFC 8725 section 3.1). No key given: the signature is not checked (K0072 D6-B). A key that cannot be read checks nothing: it fails.
    let signature_valid = issuer_jwk_json.map(|jwk| compact.alg.as_deref() == Some("ES256") && es256_matches(jwk, compact.signing_input, compact.signature));
    let kb_sd_hash_valid = compact
        .key_binding
        .and_then(jws_segments)
        .and_then(|[_, payload, _]| json_part(payload).ok())
        .and_then(|payload| payload.as_object()?.get("sd_hash")?.as_str().map(str::to_string))
        .map(|sd_hash| sd_hash == base64url_encode(&sha256(compact.without_key_binding.as_bytes())));
    let member = |name: &str| compact.payload.get(name).and_then(ClaimValue::as_str).map(str::to_string);
    let credential = ParsedCredential {
        format: ParsedCredentialFormat::SdJwt,
        vct_or_doctype: member("vct").unwrap_or_else(|| "urn:example:sd-jwt:1".to_string()),
        issuer: member("iss"),
        signature_valid,
        kb_sd_hash_valid,
        digests_verified: resolved.digests_verified,
        digests_total: resolved.digests_total,
        unreferenced_disclosures: resolved.unreferenced,
        repeated_disclosures: resolved.repeated,
        claims: resolved.claims,
    };
    (credential, resolved.members)
}

/// Whether `signature_b64` is the ES256 signature of `signing_input` by the key of `jwk_json`.
pub(crate) fn es256_matches(jwk_json: &str, signing_input: &str, signature_b64: &str) -> bool {
    let (Some(key), Some(signature)) = (P256PublicKey::from_jwk_json(jwk_json), base64url_decode(signature_b64)) else {
        return false;
    };
    <[u8; 64]>::try_from(signature.as_slice()).is_ok_and(|signature| verify_es256(&key.x, &key.y, signing_input.as_bytes(), &signature))
}

// ============================================================================
// RFC 8949 CBOR Codec + ISO/IEC 18013-5 mDOC Parser & Verifier
// ============================================================================

/// Minimal RFC 8949 CBOR value representation.
#[derive(Clone, Debug, PartialEq)]
pub enum CborValue {
    Unsigned(u64),
    Negative(i128),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<CborValue>),
    Map(Vec<(CborValue, CborValue)>),
    Tag(u64, Box<CborValue>),
    Bool(bool),
    Null,
    Float(f64),
}

impl CborValue {
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(s) => Some(s.as_str()),
            Self::Tag(_, inner) => inner.as_text(),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Bytes(b) => Some(b.as_slice()),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[CborValue]> {
        match self {
            Self::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub fn map_get(&self, key: &str) -> Option<&CborValue> {
        let Self::Map(entries) = self else {
            return None;
        };
        entries
            .iter()
            .find(|(k, _)| matches!(k, Self::Text(name) if name == key))
            .map(|(_, v)| v)
    }

    pub fn map_get_int(&self, key: i128) -> Option<&CborValue> {
        let Self::Map(entries) = self else {
            return None;
        };
        entries
            .iter()
            .find(|(k, _)| match k {
                Self::Unsigned(u) => *u as i128 == key,
                Self::Negative(n) => *n == key,
                _ => false,
            })
            .map(|(_, v)| v)
    }

    pub fn to_claim_value(&self) -> ClaimValue {
        match self {
            Self::Unsigned(u) => {
                if let Ok(i) = i64::try_from(*u) {
                    ClaimValue::Int(i)
                } else {
                    ClaimValue::Float(*u as f64)
                }
            }
            Self::Negative(n) => {
                if let Ok(i) = i64::try_from(*n) {
                    ClaimValue::Int(i)
                } else {
                    ClaimValue::Float(*n as f64)
                }
            }
            Self::Bytes(b) => ClaimValue::String(base64url_encode(b)),
            Self::Text(s) => ClaimValue::String(s.clone()),
            Self::Array(items) => {
                ClaimValue::Array(items.iter().map(CborValue::to_claim_value).collect())
            }
            Self::Map(entries) => {
                let mut map = BTreeMap::new();
                for (k, v) in entries {
                    let key_str = match k {
                        CborValue::Text(s) => s.clone(),
                        CborValue::Unsigned(u) => u.to_string(),
                        CborValue::Negative(n) => n.to_string(),
                        other => format!("{other:?}"),
                    };
                    map.insert(key_str, v.to_claim_value());
                }
                ClaimValue::Object(map)
            }
            Self::Tag(_, inner) => inner.to_claim_value(),
            Self::Bool(b) => ClaimValue::Bool(*b),
            Self::Null => ClaimValue::Null,
            Self::Float(f) => ClaimValue::Float(*f),
        }
    }
}

/// Decodes the one RFC 8949 CBOR item that `bytes` is. Refused: bytes after it, and a map that has a key twice (RFC 8949 section 5.6; #444): the one entrance for every CBOR of a
/// credential, so its readers need not look.
pub fn decode_cbor(bytes: &[u8]) -> Result<CborValue, String> {
    let mut pos = 0usize;
    let value = decode_cbor_at(bytes, &mut pos, 0)?;
    if pos != bytes.len() {
        return Err(format!("{} bytes after the CBOR item", bytes.len() - pos));
    }
    Ok(value)
}

fn read_cbor_arg(bytes: &[u8], pos: &mut usize, ai: u8) -> Result<u64, String> {
    match ai {
        0..=23 => Ok(ai as u64),
        24 => {
            let b = *bytes
                .get(*pos)
                .ok_or_else(|| "unexpected EOF reading 1-byte CBOR arg".to_string())?;
            *pos += 1;
            Ok(b as u64)
        }
        25 => {
            let slice = bytes
                .get(*pos..*pos + 2)
                .ok_or_else(|| "unexpected EOF reading 2-byte CBOR arg".to_string())?;
            *pos += 2;
            Ok(u16::from_be_bytes(slice.try_into().unwrap()) as u64)
        }
        26 => {
            let slice = bytes
                .get(*pos..*pos + 4)
                .ok_or_else(|| "unexpected EOF reading 4-byte CBOR arg".to_string())?;
            *pos += 4;
            Ok(u32::from_be_bytes(slice.try_into().unwrap()) as u64)
        }
        27 => {
            let slice = bytes
                .get(*pos..*pos + 8)
                .ok_or_else(|| "unexpected EOF reading 8-byte CBOR arg".to_string())?;
            *pos += 8;
            Ok(u64::from_be_bytes(slice.try_into().unwrap()))
        }
        _ => Err(format!("unsupported CBOR additional info {ai}")),
    }
}

fn decode_cbor_at(bytes: &[u8], pos: &mut usize, depth: usize) -> Result<CborValue, String> {
    if depth >= 64 {
        return Err("CBOR nesting limit exceeded".into());
    }
    let initial = *bytes
        .get(*pos)
        .ok_or_else(|| "unexpected end of CBOR input".to_string())?;
    *pos += 1;
    let major = initial >> 5;
    let ai = initial & 0x1F;

    match major {
        0 => Ok(CborValue::Unsigned(read_cbor_arg(bytes, pos, ai)?)),
        1 => {
            let arg = read_cbor_arg(bytes, pos, ai)?;
            Ok(CborValue::Negative(-1 - (arg as i128)))
        }
        2 => {
            let len = usize::try_from(read_cbor_arg(bytes, pos, ai)?)
                .map_err(|_| "CBOR length exceeds address space".to_string())?;
            let slice = bytes
                .get(*pos..).and_then(|tail| tail.get(..len))
                .ok_or_else(|| "CBOR byte string exceeds input".to_string())?;
            *pos += len;
            Ok(CborValue::Bytes(slice.to_vec()))
        }
        3 => {
            let len = usize::try_from(read_cbor_arg(bytes, pos, ai)?)
                .map_err(|_| "CBOR length exceeds address space".to_string())?;
            let slice = bytes
                .get(*pos..).and_then(|tail| tail.get(..len))
                .ok_or_else(|| "CBOR text string exceeds input".to_string())?;
            *pos += len;
            let s = std::str::from_utf8(slice)
                .map_err(|_| "invalid UTF-8 in CBOR text string".to_string())?;
            Ok(CborValue::Text(s.to_string()))
        }
        4 => {
            let len = usize::try_from(read_cbor_arg(bytes, pos, ai)?)
                .map_err(|_| "CBOR length exceeds address space".to_string())?;
            let mut items = Vec::with_capacity(len.min(1024));
            for _ in 0..len {
                items.push(decode_cbor_at(bytes, pos, depth + 1)?);
            }
            Ok(CborValue::Array(items))
        }
        5 => {
            let len = usize::try_from(read_cbor_arg(bytes, pos, ai)?)
                .map_err(|_| "CBOR length exceeds address space".to_string())?;
            let mut entries = Vec::with_capacity(len.min(1024));
            let mut keys = BTreeSet::new();
            for _ in 0..len {
                let k = decode_cbor_at(bytes, pos, depth + 1)?;
                // (Written again: one key can be encoded in more than one way.)
                if !keys.insert(encode_cbor(&k)) {
                    return Err("a key is twice in a CBOR map".into());
                }
                let v = decode_cbor_at(bytes, pos, depth + 1)?;
                entries.push((k, v));
            }
            Ok(CborValue::Map(entries))
        }
        6 => {
            let tag = read_cbor_arg(bytes, pos, ai)?;
            let inner = decode_cbor_at(bytes, pos, depth + 1)?;
            Ok(CborValue::Tag(tag, Box::new(inner)))
        }
        7 => match ai {
            20 => Ok(CborValue::Bool(false)),
            21 => Ok(CborValue::Bool(true)),
            22 | 23 => Ok(CborValue::Null),
            27 => {
                let slice = bytes
                    .get(*pos..*pos + 8)
                    .ok_or_else(|| "unexpected EOF reading CBOR f64".to_string())?;
                *pos += 8;
                let f = f64::from_be_bytes(slice.try_into().unwrap());
                Ok(CborValue::Float(f))
            }
            _ => Err(format!("unsupported CBOR simple/float value ai={ai}")),
        },
        _ => unreachable!(),
    }
}

/// Encodes a `CborValue` into canonical RFC 8949 CBOR bytes.
pub fn encode_cbor(val: &CborValue) -> Vec<u8> {
    let mut out = Vec::new();
    encode_cbor_into(val, &mut out);
    out
}

fn write_cbor_head(out: &mut Vec<u8>, major: u8, arg: u64) {
    let m = major << 5;
    if arg <= 23 {
        out.push(m | (arg as u8));
    } else if arg <= u8::MAX as u64 {
        out.push(m | 24);
        out.push(arg as u8);
    } else if arg <= u16::MAX as u64 {
        out.push(m | 25);
        out.extend_from_slice(&(arg as u16).to_be_bytes());
    } else if arg <= u32::MAX as u64 {
        out.push(m | 26);
        out.extend_from_slice(&(arg as u32).to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend_from_slice(&arg.to_be_bytes());
    }
}

// limit-ok: walks a claim whose nest is bounded by what made it: ClaimValue::parse_json and decode_cbor stop at 64 levels, a sheet path is a defined name (255 characters at most)
fn encode_cbor_into(val: &CborValue, out: &mut Vec<u8>) {
    match val {
        CborValue::Unsigned(u) => write_cbor_head(out, 0, *u),
        CborValue::Negative(n) => {
            let arg = (-1 - *n) as u64;
            write_cbor_head(out, 1, arg);
        }
        CborValue::Bytes(b) => {
            write_cbor_head(out, 2, b.len() as u64);
            out.extend_from_slice(b);
        }
        CborValue::Text(s) => {
            write_cbor_head(out, 3, s.len() as u64);
            out.extend_from_slice(s.as_bytes());
        }
        CborValue::Array(items) => {
            write_cbor_head(out, 4, items.len() as u64);
            for item in items {
                encode_cbor_into(item, out);
            }
        }
        CborValue::Map(entries) => {
            write_cbor_head(out, 5, entries.len() as u64);
            for (k, v) in entries {
                encode_cbor_into(k, out);
                encode_cbor_into(v, out);
            }
        }
        CborValue::Tag(tag, inner) => {
            write_cbor_head(out, 6, *tag);
            encode_cbor_into(inner, out);
        }
        CborValue::Bool(false) => out.push(0xF4),
        CborValue::Bool(true) => out.push(0xF5),
        CborValue::Null => out.push(0xF6),
        CborValue::Float(f) => {
            out.push(0xFB);
            out.extend_from_slice(&f.to_be_bytes());
        }
    }
}

/// Parses an ISO/IEC 18013-5 `.mdoc` credential from hex or base64/base64url text.
pub fn parse_mdoc_text(
    input: &str,
    issuer_jwk_json: Option<&str>,
) -> Result<ParsedCredential, String> {
    Ok(read_mdoc_text(input, issuer_jwk_json)?.credential)
}

/// [`parse_mdoc_text`], with what the verifier looks at.
pub(crate) fn read_mdoc_text(input: &str, issuer_jwk_json: Option<&str>) -> Result<ReadMdoc, String> {
    parse_mdoc_document(&decode_cbor(&decode_mdoc_text(input)?)?, issuer_jwk_json)
}

/// Reads a single mdoc or single-document DeviceResponse for diagnostic comparisons.
pub fn parse_single_mdoc_text(
    input: &str,
    issuer_jwk_json: Option<&str>,
) -> Result<ParsedCredential, String> {
    parse_single_mdoc_bytes(&decode_mdoc_text(input)?, issuer_jwk_json)
}

/// Reads one binary mdoc without silently ignoring further presented documents.
pub fn parse_single_mdoc_bytes(
    bytes: &[u8],
    issuer_jwk_json: Option<&str>,
) -> Result<ParsedCredential, String> {
    let mdoc = parse_mdoc_document(&decode_cbor(bytes)?, issuer_jwk_json)?;
    if mdoc.doc_type.is_none() {
        return Err("missing mDOC docType".into());
    }
    Ok(mdoc.credential)
}

fn decode_mdoc_text(input: &str) -> Result<Vec<u8>, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("empty mDOC input".to_string());
    }
    if trimmed.bytes().all(|b| b.is_ascii_hexdigit() || b.is_ascii_whitespace()) {
        let hex_clean: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
        decode_hex(&hex_clean).ok_or_else(|| "invalid hex in mDOC input".to_string())
    } else {
        base64url_decode(trimmed)
            .or_else(|| base64_std_decode(trimmed))
            .ok_or_else(|| "mDOC input must be hex or base64/base64url".to_string())
    }
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    let bytes = s.as_bytes();
    // limit-ok: sized from data already in memory (the string or bytes given), not from a number read from a file
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = (pair[0] as char).to_digit(16)? as u8;
        let lo = (pair[1] as char).to_digit(16)? as u8;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn base64_std_decode(input: &str) -> Option<Vec<u8>> {
    let normalized = input
        .trim()
        .replace('+', "-")
        .replace('/', "_")
        .trim_end_matches('=')
        .to_string();
    base64url_decode(&normalized)
}

/// Parses and verifies an ISO/IEC 18013-5 `.mdoc` (`DeviceResponse` or `Document`) from raw CBOR bytes.
/// The bytes a COSE_Sign1 signs: the `Sig_structure` `["Signature1", protected, external_aad, payload]` (RFC 9052 section 4.4).
pub fn cose_sign1_to_be_signed(protected: &[u8], external_aad: &[u8], payload: &[u8]) -> Vec<u8> {
    encode_cbor(&CborValue::Array(vec![
        CborValue::Text("Signature1".into()),
        CborValue::Bytes(protected.to_vec()),
        CborValue::Bytes(external_aad.to_vec()),
        CborValue::Bytes(payload.to_vec()),
    ]))
}

/// Unwraps a COSE_Sign1 CBOR value — either CBOR Tag 18 (`COSE_Sign1_Tagged`) or a bare
/// 4-element array — into its `[protected, unprotected, payload, signature]` slice.
pub fn unwrap_cose_sign1_array(cose: &CborValue) -> Option<&[CborValue]> {
    let inner = match cose {
        CborValue::Tag(18, inner) => inner.as_ref(),
        other => other,
    };
    inner.as_array().filter(|arr| arr.len() == 4)
}

/// Whether the headers of a COSE_Sign1 say ES256 (`alg` -7, protected) and nothing more must be understood: `crit` (label 2) names what must be (RFC 9052 section 3.1), and no extension is
/// understood here, so any `crit` is refused, one that is not protected too (#444).
pub(crate) fn cose_is_es256(protected: &[u8], unprotected: &CborValue) -> bool {
    let is_crit = |header: &CborValue| header.map_get_int(2).is_some();
    decode_cbor(protected).is_ok_and(|protected| protected.map_get_int(1) == Some(&CborValue::Negative(-7)) && !is_crit(&protected)) && !is_crit(unprotected)
}

/// Checks a COSE_Sign1 (tag 18 or bare) against a P-256 public JWK: `Some(true)` when it is ES256 ([`cose_is_es256`]) and the
/// signature matches, `Some(false)` when it does not match, `None` when it is not an ES256 COSE_Sign1 with an attached payload.
pub fn verify_cose_sign1(cose: &CborValue, external_aad: &[u8], jwk_json: &str) -> Option<bool> {
    let [protected, unprotected, payload, signature] = unwrap_cose_sign1_array(cose)? else {
        return None;
    };
    let protected = protected.as_bytes()?;
    if !cose_is_es256(protected, unprotected) {
        return None;
    }
    let (payload, signature) = (payload.as_bytes()?, signature.as_bytes()?);
    let Ok(signature) = <[u8; 64]>::try_from(signature) else {
        return Some(false);
    };
    let key = P256PublicKey::from_jwk_json(jwk_json)?;
    Some(verify_es256(&key.x, &key.y, &cose_sign1_to_be_signed(protected, external_aad, payload), &signature))
}

pub fn parse_mdoc_bytes(
    cbor_bytes: &[u8],
    issuer_jwk_json: Option<&str>,
) -> Result<ParsedCredential, String> {
    Ok(parse_mdoc_document(&decode_cbor(cbor_bytes)?, issuer_jwk_json)?.credential)
}

/// An mdoc that was read, and the parts of it the verifier looks at (`verify_mdoc_text`).
pub(crate) struct ReadMdoc {
    pub credential: ParsedCredential,
    /// The document's own `docType` (outside of what is signed).
    pub doc_type: Option<String>,
    /// The Mobile Security Object, when there is an `issuerAuth`.
    pub mso: Option<CborValue>,
}

/// The digests of the MSO, by name space and `digestID`. `Err`: not in the form of ISO/IEC 18013-5 9.1.2.4 (`DigestID` an unsigned number, the digest bytes).
pub(crate) fn mso_digests(mso: &CborValue) -> Result<BTreeMap<String, BTreeMap<u64, Vec<u8>>>, String> {
    let Some(CborValue::Map(spaces)) = mso.map_get("valueDigests") else {
        return Err("the MSO has no valueDigests".into());
    };
    let mut out = BTreeMap::new();
    for (space, digests) in spaces {
        let (CborValue::Text(space), CborValue::Map(digests)) = (space, digests) else {
            return Err("valueDigests is not in its form".into());
        };
        let mut by_id = BTreeMap::new();
        for entry in digests {
            let (CborValue::Unsigned(id), CborValue::Bytes(digest)) = entry else {
                return Err("valueDigests is not in its form".into());
            };
            by_id.insert(*id, digest.clone());
        }
        out.insert(space.clone(), by_id);
    }
    Ok(out)
}

/// The items of an `IssuerSigned`, each checked against its own digest.
pub(crate) struct MdocItems {
    pub claims: Vec<ParsedClaim>,
    pub digests_verified: usize,
    /// Every item that is shown: one with no digest in the MSO is counted too, and is not verified (#444).
    pub digests_total: usize,
}

/// Reads the items of `issuer_signed` and checks each against `digests` (`None`: there is no MSO to check them with).
pub(crate) fn mdoc_items(issuer_signed: &CborValue, digests: Option<&BTreeMap<String, BTreeMap<u64, Vec<u8>>>>) -> Result<MdocItems, String> {
    let CborValue::Map(ns_entries) = issuer_signed
        .map_get("nameSpaces")
        .ok_or_else(|| "missing nameSpaces in mDOC issuerSigned".to_string())?
    else {
        return Err("mDOC nameSpaces must be a CBOR map".to_string());
    };
    let mut claims = Vec::new();
    let mut digests_verified = 0usize;
    let mut seen_ids: BTreeSet<String> = BTreeSet::new();
    for (ns_key, items_val) in ns_entries {
        let (CborValue::Text(ns_name), CborValue::Array(items)) = (ns_key, items_val) else {
            return Err("a mDOC name space must be a list of items under its name".into());
        };
        // A digest stands for one item: an item that comes again with the same `digestID` has none of its own.
        let mut used = BTreeSet::new();
        for tagged_item in items {
            let CborValue::Tag(24, embedded) = tagged_item else {
                return Err("an IssuerSignedItem must be in tag 24".into());
            };
            let item = decode_cbor(embedded.as_bytes().ok_or("Tag(24) IssuerSignedItem must wrap bytes")?)?;
            let elem_id = item
                .map_get("elementIdentifier")
                .and_then(CborValue::as_text)
                .ok_or_else(|| "IssuerSignedItem missing elementIdentifier".to_string())?;
            let elem_val = item
                .map_get("elementValue")
                .ok_or_else(|| "IssuerSignedItem missing elementValue".to_string())?;
            let digest_verified = digests.map(|digests| {
                let expected = match item.map_get("digestID") {
                    Some(CborValue::Unsigned(id)) if used.insert(*id) => digests.get(ns_name).and_then(|space| space.get(id)),
                    _ => None,
                };
                expected.is_some_and(|expected| expected.as_slice() == sha256(&encode_cbor(tagged_item)))
            });
            digests_verified += usize::from(digest_verified == Some(true));
            // Use clean elementIdentifier when unique across namespaces; prefix namespace if collision occurs
            let path = if seen_ids.insert(elem_id.to_string()) {
                elem_id.to_string()
            } else {
                format!("{ns_name}.{elem_id}")
            };
            claims.push(ParsedClaim {
                mdoc_element: Some((ns_name.to_string(), elem_id.to_string())),
                sd_jwt_path: None,
                path,
                value: elem_val.to_claim_value(),
                selective: true,
                disclose: true,
                digest_verified,
            });
        }
    }
    Ok(MdocItems { digests_total: claims.len(), claims, digests_verified })
}

/// Reads a document, or the DeviceResponse of one: one with more is refused, as the others would be left out without a word (#444).
fn parse_mdoc_document(
    root: &CborValue,
    issuer_jwk_json: Option<&str>,
) -> Result<ReadMdoc, String> {
    let doc = match root.map_get("documents") {
        None => root,
        Some(CborValue::Array(documents)) if documents.len() == 1 => &documents[0],
        Some(_) => return Err("expected exactly one mDOC document".into()),
    };
    let doc_type = doc.map_get("docType").and_then(CborValue::as_text).map(str::to_string);
    let issuer_signed = doc
        .map_get("issuerSigned")
        .ok_or_else(|| "missing issuerSigned in mDOC document".to_string())?;
    let mut mso = None;
    let mut signature_valid: Option<bool> = None;
    if let Some(issuer_auth) = issuer_signed.map_get("issuerAuth")
        && unwrap_cose_sign1_array(issuer_auth).is_some_and(|parts| parts[2].as_bytes().is_some())
    {
        mso = Some(decode_mso_from_issuer_auth(issuer_auth)?);
        // No issuer key given: the signature is not checked (K0072 D6-B).
        signature_valid = issuer_jwk_json.map(|jwk| verify_cose_sign1(issuer_auth, &[], jwk) == Some(true));
    }
    let digests = mso.as_ref().map(mso_digests).transpose()?;
    let items = mdoc_items(issuer_signed, digests.as_ref())?;
    Ok(ReadMdoc {
        credential: ParsedCredential {
            format: ParsedCredentialFormat::Mdoc,
            vct_or_doctype: doc_type.clone().unwrap_or_else(|| "org.iso.18013.5.1.mDL".to_string()),
            issuer: None,
            signature_valid,
            kb_sd_hash_valid: None,
            digests_verified: items.digests_verified,
            digests_total: items.digests_total,
            unreferenced_disclosures: 0,
            repeated_disclosures: 0,
            claims: items.claims,
        },
        doc_type,
        mso,
    })
}
