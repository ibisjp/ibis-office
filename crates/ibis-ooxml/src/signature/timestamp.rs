// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! XAdES signature time-stamp verification (RFC 3161 / CMS SignedData RFC 5652, GitHub issue #232).
//!
//! Reads every `SignatureTimeStamp` under `QualifyingProperties/UnsignedProperties/UnsignedSignatureProperties`,
//! checks its `TSTInfo.messageImprint` against the canonical form of `ds:SignatureValue`, verifies the TSA's
//! CMS `SignedData` signature over `TSTInfo`, parses `genTime` (RFC 3339 UTC), and hands the TSA's certificates
//! (the TSA's own first) on for the system trust store to judge.

use super::x509::{self, Hash, PublicKey, Tlv};
use super::{Algorithm, Check, Reason, Status, c14n, canonicalization, check_status};
use crate::xml::{Document, NodeId};

/// Upper bound on a single RFC 3161 time-stamp token in DER bytes (real tokens are a few KiB).
const MAX_TIMESTAMP_TOKEN_BYTES: usize = 1024 * 1024;
/// Maximum number of `SignatureTimeStamp` tokens inspected per signature.
const MAX_TIMESTAMPS_PER_SIGNATURE: usize = 64;

const OID_SIGNED_DATA: &str = "1.2.840.113549.1.7.2";
const OID_TST_INFO: &str = "1.2.840.113549.1.9.16.1.4";
const OID_CONTENT_TYPE: &str = "1.2.840.113549.1.9.3";
const OID_MESSAGE_DIGEST: &str = "1.2.840.113549.1.9.4";

const OID_SHA1: &str = "1.3.14.3.2.26";
const OID_SHA256: &str = "2.16.840.1.101.3.4.2.1";
const OID_SHA384: &str = "2.16.840.1.101.3.4.2.2";
const OID_SHA512: &str = "2.16.840.1.101.3.4.2.3";

const OID_RSA_ENCRYPTION: &str = "1.2.840.113549.1.1.1";
const OID_SHA1_RSA: &str = "1.2.840.113549.1.1.5";
const OID_SHA256_RSA: &str = "1.2.840.113549.1.1.11";
const OID_SHA384_RSA: &str = "1.2.840.113549.1.1.12";
const OID_SHA512_RSA: &str = "1.2.840.113549.1.1.13";

/// Verification report for one XAdES RFC 3161 signature time-stamp (`SignatureTimeStamp`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimestampReport {
    /// Overall status of this time-stamp (`Consistent`, `Mismatch`, `Unsupported`, `Uninspectable`, or `Malformed`).
    pub status: Status,
    /// Comparison of `TSTInfo.messageImprint` against the canonical form of `ds:SignatureValue`.
    pub imprint: Check,
    /// Verification of the TSA's CMS signature over the time-stamp token.
    pub tsa_signature: Check,
    /// The time the TSA stamped (`TSTInfo.genTime`), formatted in RFC 3339 UTC (e.g. `"2026-12-18T09:37:13Z"`).
    pub gen_time: Option<String>,
    /// The DER of every certificate carried in the CMS `SignedData`, with the TSA signer's certificate first.
    pub certificates: Vec<Vec<u8>>,
}

fn malformed() -> TimestampReport {
    TimestampReport {
        status: Status::Malformed,
        imprint: Check::Uninspectable(Reason::BadToken),
        tsa_signature: Check::Uninspectable(Reason::BadToken),
        gen_time: None,
        certificates: Vec::new(),
    }
}

/// Inspect all `SignatureTimeStamp` elements of a `ds:Signature`, in document order.
pub(crate) fn inspect_timestamps(doc: &Document, root: NodeId, value_element: NodeId) -> Vec<TimestampReport> {
    let mut reports = Vec::new();
    for node in doc.descendants(root) {
        if !doc.is_element(node) || doc.local_name(node) != "SignatureTimeStamp" {
            continue;
        }
        if reports.len() >= MAX_TIMESTAMPS_PER_SIGNATURE {
            break;
        }
        let c14n_bytes = canonicalize_signature_value(doc, node, value_element);
        let encapsulated: Vec<NodeId> = doc.children_named(node, "EncapsulatedTimeStamp").collect();
        if encapsulated.is_empty() {
            reports.push(malformed());
            continue;
        }
        for enc in encapsulated {
            if reports.len() >= MAX_TIMESTAMPS_PER_SIGNATURE {
                break;
            }
            reports.push(inspect_encapsulated(&doc.text(enc), &c14n_bytes));
        }
    }
    reports
}

/// Canonicalize `ds:SignatureValue` using the `CanonicalizationMethod` of `SignatureTimeStamp`
/// (default: Inclusive C14N 1.0 per XAdES 1.3.2 §7.3).
fn canonicalize_signature_value(doc: &Document, stamp: NodeId, value_element: NodeId) -> Result<Vec<u8>, Check> {
    let Some(method_el) = doc.child(stamp, "CanonicalizationMethod") else {
        return Ok(c14n::canonicalize_subtree(doc, value_element, false));
    };
    let alg = doc.attr(method_el, "Algorithm").unwrap_or("");
    let exclusive = match canonicalization(alg) {
        Ok(Algorithm::Exclusive) => true,
        Ok(Algorithm::Inclusive) => false,
        Err(c) => return Err(c),
    };
    if doc.children_named(method_el, "InclusiveNamespaces").next().is_some() {
        return Err(Check::Unsupported("InclusiveNamespaces".to_string()));
    }
    Ok(c14n::canonicalize_subtree(doc, value_element, exclusive))
}

fn inspect_encapsulated(base64_text: &str, c14n_value: &Result<Vec<u8>, Check>) -> TimestampReport {
    // Reject oversized tokens before decoding base64 to keep memory and CPU bounded (R18 / T19).
    let non_ws = base64_text.bytes().filter(|b| !b.is_ascii_whitespace()).count();
    let max_b64 = MAX_TIMESTAMP_TOKEN_BYTES / 3 * 4 + 4;
    if non_ws == 0 || non_ws > max_b64 {
        return malformed();
    }
    let Some(der) = crate::base64::decode(base64_text) else {
        return malformed();
    };
    if der.is_empty() || der.len() > MAX_TIMESTAMP_TOKEN_BYTES {
        return malformed();
    }
    inspect_token_der(&der, c14n_value).unwrap_or_else(malformed)
}

fn inspect_token_der(der: &[u8], c14n_value: &Result<Vec<u8>, Check>) -> Option<TimestampReport> {
    // 1. CMS ContentInfo ::= SEQUENCE { contentType OID, content [0] EXPLICIT ANY }
    let (content_info, trailing) = x509::read_ber(der, 0)?;
    if content_info.tag != 0x30 || !trailing.is_empty() {
        return None;
    }
    let ci_items = x509::items_ber(content_info.content, 1)?;
    let ci_type = ci_items.first()?;
    if ci_type.tag != 0x06 || x509::oid(ci_type.content).as_deref() != Some(OID_SIGNED_DATA) {
        return None;
    }
    let ci_content = ci_items.get(1)?;
    if ci_content.tag != 0xA0 {
        return None;
    }

    // 2. SignedData ::= SEQUENCE { version, digestAlgorithms, encapContentInfo, certificates [0] OPTIONAL, crls [1] OPTIONAL, signerInfos }
    let (signed_data, sd_rest) = x509::read_ber(ci_content.content, 2)?;
    if signed_data.tag != 0x30 || !sd_rest.is_empty() {
        return None;
    }
    let sd_items = x509::items_ber(signed_data.content, 3)?;
    let mut iter = sd_items.into_iter();
    let version = iter.next()?;
    if version.tag != 0x02 {
        return None;
    }
    let digest_algs = iter.next()?;
    if digest_algs.tag != 0x31 {
        return None;
    }
    let encap_info = iter.next()?;
    if encap_info.tag != 0x30 {
        return None;
    }

    let mut certificates: Vec<Vec<u8>> = Vec::new();
    let mut signer_infos_tlv: Option<Tlv<'_>> = None;
    for field in iter {
        match field.tag {
            0xA0 => {
                // certificates [0] IMPLICIT CertificateSet
                for cert in x509::items_ber(field.content, 4)? {
                    if cert.tag == 0x30 {
                        certificates.push(cert.raw.to_vec());
                    }
                }
            }
            0xA1 => { /* crls [1] IMPLICIT RevocationInfoChoices: ignored */ }
            0x31 => {
                signer_infos_tlv = Some(field);
                break;
            }
            _ => return None,
        }
    }
    let signer_infos = x509::items_ber(signer_infos_tlv?.content, 4)?;
    let signer_info = signer_infos.first()?;
    if signer_info.tag != 0x30 {
        return None;
    }

    // 3. EncapsulatedContentInfo ::= SEQUENCE { eContentType OID (id-ct-TSTInfo), eContent [0] EXPLICIT OCTET STRING }
    let encap_items = x509::items_ber(encap_info.content, 4)?;
    let e_type = encap_items.first()?;
    if e_type.tag != 0x06 || x509::oid(e_type.content).as_deref() != Some(OID_TST_INFO) {
        return None;
    }
    let e_content_wrap = encap_items.get(1)?;
    if e_content_wrap.tag != 0xA0 {
        return None;
    }
    let tst_info_bytes = read_octet_string(e_content_wrap.content, 5)?;

    // 4. TSTInfo ::= SEQUENCE { version, policy, messageImprint, serialNumber, genTime, ... }
    let (tst_seq, tst_rest) = x509::read_ber(&tst_info_bytes, 6)?;
    if tst_seq.tag != 0x30 || !tst_rest.is_empty() {
        return None;
    }
    let tst_items = x509::items_ber(tst_seq.content, 7)?;
    let tst_ver = tst_items.first()?;
    let tst_policy = tst_items.get(1)?;
    let msg_imprint = tst_items.get(2)?;
    let tst_serial = tst_items.get(3)?;
    let tst_gen_time = tst_items.get(4)?;
    if tst_ver.tag != 0x02 || tst_policy.tag != 0x06 || msg_imprint.tag != 0x30 || tst_serial.tag != 0x02 || tst_gen_time.tag != 0x18 {
        return None;
    }
    let gen_time = format_generalized_time(tst_gen_time.content)?;

    // MessageImprint ::= SEQUENCE { hashAlgorithm AlgorithmIdentifier, hashedMessage OCTET STRING }
    let mi_items = x509::items_ber(msg_imprint.content, 8)?;
    let mi_alg_oid = algorithm_oid(mi_items.first()?, 9)?;
    let mi_hash = mi_items.get(1)?;
    if mi_hash.tag != 0x04 {
        return None;
    }

    let imprint = match c14n_value {
        Err(check) => check.clone(),
        Ok(bytes) => match hash_from_oid(&mi_alg_oid) {
            Some(h) => {
                if h.digest(bytes) == mi_hash.content {
                    Check::Match
                } else {
                    Check::Mismatch
                }
            }
            None => Check::Unsupported(mi_alg_oid),
        },
    };

    // 5. Verify SignerInfo and place the TSA signer's certificate first in `certificates`.
    let tsa_signature = verify_signer_info(signer_info.content, &tst_info_bytes, &mut certificates)?;
    let status = check_status(&imprint).max(check_status(&tsa_signature));
    Some(TimestampReport { status, imprint, tsa_signature, gen_time: Some(gen_time), certificates })
}

/// Read a primitive (`0x04`) or constructed BER (`0x24`) OCTET STRING with bounded nesting.
fn read_octet_string(data: &[u8], depth: usize) -> Option<Vec<u8>> {
    let (tlv, rest) = x509::read_ber(data, depth)?;
    if !rest.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    collect_octet_string(tlv, depth, &mut out)?;
    Some(out)
}

// limit-ok: bounded by `x509::MAX_ASN1_DEPTH` (64)
fn collect_octet_string(tlv: Tlv<'_>, depth: usize, out: &mut Vec<u8>) -> Option<()> {
    if depth > x509::MAX_ASN1_DEPTH {
        return None;
    }
    match tlv.tag {
        0x04 => {
            if out.len().saturating_add(tlv.content.len()) > MAX_TIMESTAMP_TOKEN_BYTES {
                return None;
            }
            out.extend_from_slice(tlv.content);
            Some(())
        }
        0x24 => {
            for child in x509::items_ber(tlv.content, depth + 1)? {
                collect_octet_string(child, depth + 1, out)?;
            }
            Some(())
        }
        _ => None,
    }
}

fn algorithm_oid(tlv: &Tlv<'_>, depth: usize) -> Option<String> {
    if tlv.tag != 0x30 {
        return None;
    }
    let parts = x509::items_ber(tlv.content, depth)?;
    let oid_tlv = parts.first()?;
    if oid_tlv.tag != 0x06 {
        return None;
    }
    x509::oid(oid_tlv.content)
}

fn hash_from_oid(oid: &str) -> Option<Hash> {
    Some(match oid {
        OID_SHA1 => Hash::Sha1,
        OID_SHA256 => Hash::Sha256,
        OID_SHA384 => Hash::Sha384,
        OID_SHA512 => Hash::Sha512,
        _ => return None,
    })
}

/// Parse RFC 3161 `GeneralizedTime` (`YYYYMMDDHHMMSS[.frac]Z`) into RFC 3339 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
fn format_generalized_time(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    let body = text.strip_suffix('Z')?;
    let (whole, frac) = match body.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (body, None),
    };
    if whole.len() != 14 || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some(f) = frac
        && (f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let year: u32 = whole[0..4].parse().ok()?;
    let month: u32 = whole[4..6].parse().ok()?;
    let day: u32 = whole[6..8].parse().ok()?;
    let hour: u32 = whole[8..10].parse().ok()?;
    let minute: u32 = whole[10..12].parse().ok()?;
    let second: u32 = whole[12..14].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"))
}

enum SignerId<'a> {
    IssuerAndSerial { issuer_der: &'a [u8], serial: Vec<u8> },
    SubjectKeyId(&'a [u8]),
}

fn parse_signer_id<'a>(tlv: &Tlv<'a>, depth: usize) -> Option<SignerId<'a>> {
    match tlv.tag {
        0x30 => {
            let parts = x509::items_ber(tlv.content, depth)?;
            let issuer = parts.first()?;
            let serial = parts.get(1)?;
            if issuer.tag != 0x30 || serial.tag != 0x02 {
                return None;
            }
            Some(SignerId::IssuerAndSerial { issuer_der: issuer.raw, serial: x509::strip_zeros(serial.content) })
        }
        0x80 => Some(SignerId::SubjectKeyId(tlv.content)),
        _ => None,
    }
}

fn verify_signer_info(content: &[u8], tst_info_bytes: &[u8], certificates: &mut Vec<Vec<u8>>) -> Option<Check> {
    let items = x509::items_ber(content, 5)?;
    let mut iter = items.into_iter();
    let version = iter.next()?;
    if version.tag != 0x02 {
        return None;
    }
    let sid_tlv = iter.next()?;
    let sid = parse_signer_id(&sid_tlv, 6)?;
    let digest_alg_oid = algorithm_oid(&iter.next()?, 6)?;

    let mut next = iter.next()?;
    let signed_attrs = if next.tag == 0xA0 {
        let sa = next;
        next = iter.next()?;
        Some(sa)
    } else {
        None
    };
    let sig_alg_oid = algorithm_oid(&next, 6)?;
    let sig_tlv = iter.next()?;
    if sig_tlv.tag != 0x04 {
        return None;
    }
    let sig_bytes = sig_tlv.content;

    // Locate the TSA certificate matching SignerIdentifier and move it to index 0.
    let parsed: Vec<Option<x509::Certificate>> = certificates.iter().map(|der| x509::parse_certificate(der)).collect();
    let matched_idx = parsed.iter().position(|c| {
        let Some(c) = c else { return false };
        match &sid {
            SignerId::IssuerAndSerial { issuer_der, serial } => c.issuer_der.as_slice() == *issuer_der && c.serial_number == *serial,
            SignerId::SubjectKeyId(ski) => c.subject_key_id.as_deref() == Some(*ski),
        }
    });
    let Some(idx) = matched_idx else {
        return Some(Check::Uninspectable(if certificates.is_empty() { Reason::NoKey } else { Reason::BadKey }));
    };
    if idx > 0 {
        let tsa_der = certificates.remove(idx);
        certificates.insert(0, tsa_der);
    }
    let tsa_cert = parsed[idx].as_ref()?;

    let Some(digest_hash) = hash_from_oid(&digest_alg_oid) else {
        return Some(Check::Unsupported(digest_alg_oid));
    };

    // Build signed payload; when signedAttrs is present, validate contentType & messageDigest per RFC 5652 §5.4.
    let signed_bytes = if let Some(sa) = signed_attrs {
        let attrs = x509::items_ber(sa.content, 6)?;
        let mut saw_content_type = false;
        let mut saw_message_digest = false;
        for attr in attrs {
            if attr.tag != 0x30 {
                return None;
            }
            let parts = x509::items_ber(attr.content, 7)?;
            let attr_oid_tlv = parts.first()?;
            let attr_vals_tlv = parts.get(1)?;
            if attr_oid_tlv.tag != 0x06 || attr_vals_tlv.tag != 0x31 {
                return None;
            }
            let attr_oid = x509::oid(attr_oid_tlv.content)?;
            let vals = x509::items_ber(attr_vals_tlv.content, 8)?;
            let val = vals.first()?;
            match attr_oid.as_str() {
                OID_CONTENT_TYPE => {
                    if val.tag != 0x06 || x509::oid(val.content).as_deref() != Some(OID_TST_INFO) {
                        return Some(Check::Mismatch);
                    }
                    saw_content_type = true;
                }
                OID_MESSAGE_DIGEST => {
                    if val.tag != 0x04 {
                        return None;
                    }
                    if val.content != digest_hash.digest(tst_info_bytes).as_slice() {
                        return Some(Check::Mismatch);
                    }
                    saw_message_digest = true;
                }
                _ => {}
            }
        }
        if !saw_content_type || !saw_message_digest {
            return None;
        }
        // RFC 5652 §5.4: replace the IMPLICIT [0] tag (0xA0) with the EXPLICIT SET OF tag (0x31).
        x509::encode_der(0x31, sa.content)
    } else {
        tst_info_bytes.to_vec()
    };

    // Determine signature hash and algorithm. Non-RSA algorithms (e.g. ECDSA, RSASSA-PSS) are reported as Unsupported, never Mismatch.
    let rsa_hash = match sig_alg_oid.as_str() {
        OID_RSA_ENCRYPTION => Some(digest_hash),
        OID_SHA1_RSA => Some(Hash::Sha1),
        OID_SHA256_RSA => Some(Hash::Sha256),
        OID_SHA384_RSA => Some(Hash::Sha384),
        OID_SHA512_RSA => Some(Hash::Sha512),
        _ => None,
    };
    let Some(sig_hash) = rsa_hash else {
        return Some(Check::Unsupported(sig_alg_oid));
    };
    match &tsa_cert.key {
        PublicKey::Rsa { modulus, exponent } => {
            if x509::rsa_pkcs1_v15_verify(modulus, exponent, sig_hash, &signed_bytes, sig_bytes) {
                Some(Check::Match)
            } else {
                Some(Check::Mismatch)
            }
        }
        PublicKey::Other(key_oid) => Some(Check::Unsupported(key_oid.clone())),
    }
}
