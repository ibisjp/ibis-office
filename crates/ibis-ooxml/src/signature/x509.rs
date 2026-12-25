// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The little of an X.509 certificate (RFC 5280) and of RSA (RFC 8017, RSASSA-PKCS1-v1_5) that checking a signature value takes:
//! the subject's name and the public key out of the DER, and the verification. Nothing about the certificate is judged (not its
//! validity period, its chain, its revocation).

use num_bigint::BigUint;

/// Maximum ASN.1 nesting depth accepted by the bounded BER/DER reader.
pub(crate) const MAX_ASN1_DEPTH: usize = 64;
/// Maximum number of elements read in a single constructed ASN.1 container.
const MAX_ASN1_ITEMS: usize = 4096;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Tlv<'a> {
    pub(crate) tag: u8,
    /// Full encoded bytes (tag + length + content, excluding BER end-of-contents marker if indefinite).
    pub(crate) raw: &'a [u8],
    pub(crate) content: &'a [u8],
}

/// One DER element (single-byte tag, definite length) at the start of `data`, and what follows it.
pub(crate) fn read(data: &[u8]) -> Option<(Tlv<'_>, &[u8])> {
    let tag = *data.first()?;
    // Reject high-tag-number form (multi-byte tags are not used in X.509 / CMS / RFC 3161).
    if tag & 0x1f == 0x1f {
        return None;
    }
    let first = *data.get(1)?;
    let (len, header) = if first < 0x80 {
        (first as usize, 2)
    } else {
        let n = (first & 0x7f) as usize;
        if n == 0 || n > 4 {
            return None;
        }
        let mut len = 0usize;
        for i in 0..n {
            len = len << 8 | *data.get(2 + i)? as usize;
        }
        (len, 2 + n)
    };
    let end = header.checked_add(len)?;
    if end > data.len() {
        return None;
    }
    Some((Tlv { tag, raw: &data[..end], content: &data[header..end] }, &data[end..]))
}

/// One BER or DER element at the start of `data` (supports constructed indefinite-length `0x80 .. 0x00 0x00`
/// with explicit nesting bound `depth <= MAX_ASN1_DEPTH` so deeply nested malicious tokens fail immediately).
pub(crate) fn read_ber(data: &[u8], depth: usize) -> Option<(Tlv<'_>, &[u8])> {
    if depth > MAX_ASN1_DEPTH {
        return None;
    }
    let tag = *data.first()?;
    if tag & 0x1f == 0x1f {
        return None;
    }
    let first = *data.get(1)?;
    if first == 0x80 {
        // Indefinite length is only valid for constructed tags (bit 5 = 0x20).
        if tag & 0x20 == 0 {
            return None;
        }
        // Scan children iteratively with explicit depth bound until end-of-contents (0x00, 0x00).
        let mut pos = 2usize;
        let mut count = 0usize;
        while pos + 1 < data.len() {
            if data[pos] == 0x00 && data[pos + 1] == 0x00 {
                let content = &data[2..pos];
                let end = pos + 2;
                return Some((Tlv { tag, raw: &data[..end], content }, &data[end..]));
            }
            count += 1;
            if count > MAX_ASN1_ITEMS {
                return None;
            }
            let (_, rest) = read_ber(&data[pos..], depth + 1)?;
            pos = data.len() - rest.len();
        }
        return None;
    }
    read(data)
}

pub(crate) fn items(mut data: &[u8]) -> Option<Vec<Tlv<'_>>> {
    let mut out = Vec::new();
    while !data.is_empty() {
        if out.len() >= MAX_ASN1_ITEMS {
            return None;
        }
        let (item, rest) = read(data)?;
        out.push(item);
        data = rest;
    }
    Some(out)
}

pub(crate) fn items_ber(mut data: &[u8], depth: usize) -> Option<Vec<Tlv<'_>>> {
    if depth > MAX_ASN1_DEPTH {
        return None;
    }
    let mut out = Vec::new();
    while !data.is_empty() {
        if out.len() >= MAX_ASN1_ITEMS {
            return None;
        }
        let (item, rest) = read_ber(data, depth)?;
        out.push(item);
        data = rest;
    }
    Some(out)
}

/// Encode `content` as a definite-length DER TLV with `tag`.
pub(crate) fn encode_der(tag: u8, content: &[u8]) -> Vec<u8> {
    let len = content.len();
    // limit-ok: `content` is already in memory (bounded by MAX_TIMESTAMP_TOKEN_BYTES)
    let mut out = Vec::with_capacity(6 + len);
    out.push(tag);
    if len < 0x80 {
        out.push(len as u8);
    } else if len <= 0xff {
        out.push(0x81);
        out.push(len as u8);
    } else if len <= 0xffff {
        out.push(0x82);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else if len <= 0xff_ffff {
        out.push(0x83);
        let b = (len as u32).to_be_bytes();
        out.extend_from_slice(&b[1..]);
    } else {
        out.push(0x84);
        out.extend_from_slice(&(len as u32).to_be_bytes());
    }
    out.extend_from_slice(content);
    out
}

pub(crate) fn oid(content: &[u8]) -> Option<String> {
    if content.is_empty() || (*content.last()? & 0x80) != 0 {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    let mut value = 0u64;
    for &b in content {
        value = value.checked_shl(7)? | (b & 0x7f) as u64;
        if b & 0x80 == 0 {
            if parts.is_empty() {
                let (first, second) = if value < 40 { (0, value) } else if value < 80 { (1, value - 40) } else { (2, value - 80) };
                parts.push(first.to_string());
                parts.push(second.to_string());
            } else {
                parts.push(value.to_string());
            }
            value = 0;
        }
    }
    Some(parts.join("."))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PublicKey {
    Rsa { modulus: Vec<u8>, exponent: Vec<u8> },
    /// Another kind of key: the algorithm's OID (`1.2.840.10045.2.1` for an elliptic-curve key).
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Certificate {
    /// The subject's common name (or, failing that, organization), as written in the certificate.
    pub subject: Option<String>,
    pub key: PublicKey,
    /// Raw DER of `TBSCertificate.issuer` (for CMS SignerIdentifier and chain walking).
    pub issuer_der: Vec<u8>,
    /// Raw DER of `TBSCertificate.subject` (for chain walking and self-signed detection).
    pub subject_der: Vec<u8>,
    /// Leading-zero-stripped bytes of `TBSCertificate.serialNumber`.
    pub serial_number: Vec<u8>,
    /// Subject Key Identifier (`2.5.29.14`), if present.
    pub subject_key_id: Option<Vec<u8>>,
    /// Whether Extended Key Usage (`2.5.29.37`) includes `id-kp-timeStamping` (`1.3.6.1.5.5.7.3.8`).
    pub has_time_stamping_eku: bool,
    /// URIs from `cRLDistributionPoints` (`2.5.29.31`).
    pub crl_distribution_points: Vec<String>,
}

const OID_RSA: &str = "1.2.840.113549.1.1.1";
const OID_EXT_SKI: &str = "2.5.29.14";
const OID_EXT_CDP: &str = "2.5.29.31";
const OID_EXT_EKU: &str = "2.5.29.37";
const OID_EKU_TIME_STAMPING: &str = "1.3.6.1.5.5.7.3.8";

pub fn parse_certificate(der: &[u8]) -> Option<Certificate> {
    let (cert, trailing) = read(der)?;
    if cert.tag != 0x30 || !trailing.is_empty() {
        return None;
    }
    let (tbs, _) = read(cert.content)?;
    if tbs.tag != 0x30 {
        return None;
    }
    let mut fields = items(tbs.content)?.into_iter();
    let mut next = fields.next()?;
    if next.tag == 0xA0 {
        next = fields.next()?; // the version
    }
    if next.tag != 0x02 {
        return None;
    }
    let serial_number = strip_zeros(next.content);
    let _sig_alg = fields.next()?;
    let issuer = fields.next()?;
    let _validity = fields.next()?;
    let subject = fields.next()?;
    let spki = fields.next()?;
    if issuer.tag != 0x30 || subject.tag != 0x30 || spki.tag != 0x30 {
        return None;
    }
    let spki_items = items(spki.content)?;
    let algorithm = items(spki_items.first()?.content)?;
    let algorithm_oid = oid(algorithm.first()?.content)?;
    let bits = spki_items.get(1)?;
    let key = if algorithm_oid == OID_RSA && bits.tag == 0x03 {
        let (rsa, _) = read(bits.content.get(1..)?)?;
        let parts = items(rsa.content)?;
        PublicKey::Rsa { modulus: strip_zeros(parts.first()?.content), exponent: strip_zeros(parts.get(1)?.content) }
    } else {
        PublicKey::Other(algorithm_oid)
    };
    let mut subject_key_id = None;
    let mut has_time_stamping_eku = false;
    let mut crl_distribution_points = Vec::new();
    for field in fields {
        if field.tag == 0xA3
            && let Some((ext_seq, _)) = read(field.content)
            && ext_seq.tag == 0x30
            && let Some(exts) = items(ext_seq.content)
        {
            for ext in exts {
                if ext.tag != 0x30 {
                    continue;
                }
                let Some(ext_parts) = items(ext.content) else { continue };
                let Some(ext_oid_tlv) = ext_parts.first() else { continue };
                if ext_oid_tlv.tag != 0x06 {
                    continue;
                }
                let Some(ext_oid) = oid(ext_oid_tlv.content) else { continue };
                // Optional `critical BOOLEAN` (0x01) may sit between extnID and extnValue (0x04).
                let value_tlv = match (ext_parts.get(1), ext_parts.get(2)) {
                    (Some(v), None) if v.tag == 0x04 => v,
                    (Some(c), Some(v)) if c.tag == 0x01 && v.tag == 0x04 => v,
                    _ => continue,
                };
                match ext_oid.as_str() {
                    OID_EXT_SKI => {
                        if let Some((oct, _)) = read(value_tlv.content)
                            && oct.tag == 0x04
                        {
                            subject_key_id = Some(oct.content.to_vec());
                        }
                    }
                    OID_EXT_EKU => {
                        if let Some((eku_seq, _)) = read(value_tlv.content)
                            && eku_seq.tag == 0x30
                            && let Some(oids) = items(eku_seq.content)
                        {
                            has_time_stamping_eku = oids.iter().any(|o| o.tag == 0x06 && oid(o.content).as_deref() == Some(OID_EKU_TIME_STAMPING));
                        }
                    }
                    OID_EXT_CDP => {
                        parse_crl_distribution_points(value_tlv.content, &mut crl_distribution_points);
                    }
                    _ => {}
                }
            }
        }
    }
    Some(Certificate {
        subject: name(subject.content),
        key,
        issuer_der: issuer.raw.to_vec(),
        subject_der: subject.raw.to_vec(),
        serial_number,
        subject_key_id,
        has_time_stamping_eku,
        crl_distribution_points,
    })
}

fn parse_crl_distribution_points(ext_value: &[u8], out: &mut Vec<String>) {
    let Some((seq, _)) = read(ext_value) else { return };
    if seq.tag != 0x30 {
        return;
    }
    let Some(points) = items(seq.content) else { return };
    for dp in points {
        if dp.tag != 0x30 {
            continue;
        }
        let Some(dp_fields) = items(dp.content) else { continue };
        for field in dp_fields {
            // distributionPoint [0] DistributionPointName
            if field.tag != 0xA0 {
                continue;
            }
            let Some(dpn_fields) = items(field.content) else { continue };
            for dpn in dpn_fields {
                // fullName [0] GeneralNames
                if dpn.tag != 0xA0 {
                    continue;
                }
                let Some(names) = items(dpn.content) else { continue };
                for gn in names {
                    // uniformResourceIdentifier [6] IA5String
                    if gn.tag == 0x86
                        && let Ok(uri) = std::str::from_utf8(gn.content)
                    {
                        out.push(uri.to_string());
                    }
                }
            }
        }
    }
}

pub(crate) fn strip_zeros(bytes: &[u8]) -> Vec<u8> {
    let start = bytes.iter().position(|&b| b != 0).unwrap_or(bytes.len());
    bytes[start..].to_vec()
}

/// The common name (2.5.4.3) of a Name, else the organization (2.5.4.10).
fn name(content: &[u8]) -> Option<String> {
    let mut common = None;
    let mut organization = None;
    for set in items(content)? {
        for pair in items(set.content)? {
            let parts = items(pair.content)?;
            let (Some(key), Some(value)) = (parts.first(), parts.get(1)) else { continue };
            let text = match value.tag {
                0x1e => {
                    let units: Vec<u16> = value.content.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                    String::from_utf16_lossy(&units)
                }
                _ => String::from_utf8_lossy(value.content).into_owned(),
            };
            match oid(key.content).as_deref() {
                Some("2.5.4.3") => common = common.or(Some(text)),
                Some("2.5.4.10") => organization = organization.or(Some(text)),
                _ => {}
            }
        }
    }
    common.or(organization)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hash {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    pub fn digest(self, data: &[u8]) -> Vec<u8> {
        use sha2::Digest;
        match self {
            Hash::Sha1 => sha1::Sha1::digest(data).to_vec(),
            Hash::Sha256 => sha2::Sha256::digest(data).to_vec(),
            Hash::Sha384 => sha2::Sha384::digest(data).to_vec(),
            Hash::Sha512 => sha2::Sha512::digest(data).to_vec(),
        }
    }

    /// The DER of the DigestInfo up to the hash value (RFC 8017, section 9.2 note 1).
    fn digest_info_prefix(self) -> &'static [u8] {
        match self {
            Hash::Sha1 => &[0x30, 0x21, 0x30, 0x09, 0x06, 0x05, 0x2b, 0x0e, 0x03, 0x02, 0x1a, 0x05, 0x00, 0x04, 0x14],
            Hash::Sha256 => &[0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01, 0x05, 0x00, 0x04, 0x20],
            Hash::Sha384 => &[0x30, 0x41, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02, 0x05, 0x00, 0x04, 0x30],
            Hash::Sha512 => &[0x30, 0x51, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03, 0x05, 0x00, 0x04, 0x40],
        }
    }
}

/// RSASSA-PKCS1-v1_5 verification (RFC 8017, section 8.2.2) of `signature` over `message`.
pub fn rsa_pkcs1_v15_verify(modulus: &[u8], exponent: &[u8], hash: Hash, message: &[u8], signature: &[u8]) -> bool {
    let n = BigUint::from_bytes_be(modulus);
    let e = BigUint::from_bytes_be(exponent);
    let k = modulus.len();
    // A key too small to hold the encoded message, or an even or tiny modulus, is no RSA key to trust a result from.
    if k < 11 || signature.len() != k || n.bit_count_is_even_or_small() || e < BigUint::from(3u8) {
        return false;
    }
    let s = BigUint::from_bytes_be(signature);
    if s >= n {
        return false;
    }
    let m = s.modpow(&e, &n).to_bytes_be();
    // limit-ok: `k` is the length of the modulus of a certificate that is in memory
    let mut em = vec![0u8; k - m.len().min(k)];
    em.extend_from_slice(&m);
    let prefix = hash.digest_info_prefix();
    let digest = hash.digest(message);
    let t_len = prefix.len() + digest.len();
    if k < t_len + 11 {
        return false;
    }
    // limit-ok: `k` is the length of the modulus of a certificate that is in memory
    let mut expected = Vec::with_capacity(k);
    expected.extend_from_slice(&[0x00, 0x01]);
    // limit-ok: `k` is the length of the modulus of a certificate that is in memory
    expected.resize(k - t_len - 1, 0xff);
    expected.push(0x00);
    expected.extend_from_slice(prefix);
    expected.extend_from_slice(&digest);
    em == expected
}

trait ModulusCheck {
    fn bit_count_is_even_or_small(&self) -> bool;
}

impl ModulusCheck for BigUint {
    fn bit_count_is_even_or_small(&self) -> bool {
        self.bits() < 512 || !self.bit(0)
    }
}

/// Parsed RFC 5280 Certificate Revocation List (`CertificateList`) for signature verification and serial lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedCrl {
    /// Raw DER bytes of `tbsCertList` (the message signed by the CRL issuer).
    pub tbs_der: Vec<u8>,
    /// OID of the CRL signature algorithm (e.g. `1.2.840.10045.4.3.2` for ecdsa-with-SHA256).
    pub signature_algorithm_oid: String,
    /// Raw signature bytes (with the BIT STRING unused-bits byte stripped).
    pub signature: Vec<u8>,
    /// Raw DER of `tbsCertList.issuer`.
    pub issuer_der: Vec<u8>,
    /// `thisUpdate` in Unix seconds (UTC).
    pub this_update: u64,
    /// `nextUpdate` in Unix seconds (UTC), if present.
    pub next_update: Option<u64>,
    /// Leading-zero-stripped serial numbers of revoked certificates.
    pub revoked_serials: Vec<Vec<u8>>,
    /// True if the CRL carries a Delta CRL Indicator (`2.5.29.27`) or unsupported indirect CRL extension.
    pub unsupported_extension: bool,
}

const MAX_CRL_REVOKED_ENTRIES: usize = 200_000;
const OID_DELTA_CRL_INDICATOR: &str = "2.5.29.27";

pub fn parse_crl(der: &[u8]) -> Option<ParsedCrl> {
    let (seq, trailing) = read(der)?;
    if seq.tag != 0x30 || !trailing.is_empty() {
        return None;
    }
    let parts = items(seq.content)?;
    let tbs = parts.first()?;
    let outer_alg = parts.get(1)?;
    let sig_bits = parts.get(2)?;
    if tbs.tag != 0x30 || outer_alg.tag != 0x30 || sig_bits.tag != 0x03 || sig_bits.content.first() != Some(&0) {
        return None;
    }
    let outer_alg_oid = oid(items(outer_alg.content)?.first()?.content)?;
    let signature = sig_bits.content[1..].to_vec();

    let mut fields = items(tbs.content)?.into_iter();
    let mut next = fields.next()?;
    if next.tag == 0x02 {
        // Optional version (v2 = 1)
        next = fields.next()?;
    }
    if next.tag != 0x30 {
        return None;
    }
    let inner_alg_oid = oid(items(next.content)?.first()?.content)?;
    if inner_alg_oid != outer_alg_oid {
        return None;
    }
    let issuer = fields.next()?;
    if issuer.tag != 0x30 {
        return None;
    }
    let this_update_tlv = fields.next()?;
    let this_update = parse_x509_time(this_update_tlv)?;

    let mut next_update = None;
    let mut revoked_serials = Vec::new();
    let mut unsupported_extension = false;
    for field in fields {
        match field.tag {
            0x17 | 0x18 if next_update.is_none() => {
                next_update = Some(parse_x509_time(field)?);
            }
            0x30 => {
                // revokedCertificates SEQUENCE OF SEQUENCE { userCertificate INTEGER, revocationDate Time, ... }
                let mut rest = field.content;
                while !rest.is_empty() {
                    if revoked_serials.len() >= MAX_CRL_REVOKED_ENTRIES {
                        return None;
                    }
                    let (entry, tail) = read(rest)?;
                    rest = tail;
                    if entry.tag != 0x30 {
                        return None;
                    }
                    let (serial, _) = read(entry.content)?;
                    if serial.tag != 0x02 {
                        return None;
                    }
                    revoked_serials.push(strip_zeros(serial.content));
                }
            }
            0xA0 => {
                // crlExtensions [0] EXPLICIT SEQUENCE OF Extension
                if let Some((ext_seq, _)) = read(field.content)
                    && ext_seq.tag == 0x30
                    && let Some(exts) = items(ext_seq.content)
                {
                    for ext in exts {
                        if let Some(ext_parts) = items(ext.content)
                            && let Some(ext_oid_tlv) = ext_parts.first()
                            && ext_oid_tlv.tag == 0x06
                            && oid(ext_oid_tlv.content).as_deref() == Some(OID_DELTA_CRL_INDICATOR)
                        {
                            unsupported_extension = true;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    Some(ParsedCrl {
        tbs_der: tbs.raw.to_vec(),
        signature_algorithm_oid: outer_alg_oid,
        signature,
        issuer_der: issuer.raw.to_vec(),
        this_update,
        next_update,
        revoked_serials,
        unsupported_extension,
    })
}

fn parse_x509_time(tlv: Tlv<'_>) -> Option<u64> {
    let text = std::str::from_utf8(tlv.content).ok()?.strip_suffix('Z')?;
    let (year, rest) = match tlv.tag {
        0x17 => {
            // UTCTime: YYMMDDHHMMSSZ (RFC 5280 §4.1.2.5.1)
            if text.len() != 12 || !text.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let yy: i64 = text[0..2].parse().ok()?;
            (if yy >= 50 { 1900 + yy } else { 2000 + yy }, &text[2..])
        }
        0x18 => {
            // GeneralizedTime: YYYYMMDDHHMMSSZ
            if text.len() != 14 || !text.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            (text[0..4].parse().ok()?, &text[4..])
        }
        _ => return None,
    };
    let month: u32 = rest[0..2].parse().ok()?;
    let day: u32 = rest[2..4].parse().ok()?;
    let hour: u32 = rest[4..6].parse().ok()?;
    let min: u32 = rest[6..8].parse().ok()?;
    let sec: u32 = rest[8..10].parse().ok()?;
    unix_secs_from_utc(year, month, day, hour, min, sec)
}

fn unix_secs_from_utc(year: i64, month: u32, day: u32, hour: u32, min: u32, sec: u32) -> Option<u64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 60 {
        return None;
    }
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400) as u64;
    let m = u64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + u64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe as i64 - 719_468;
    if days < 0 {
        return None;
    }
    Some((days as u64) * 86_400 + u64::from(hour) * 3600 + u64::from(min) * 60 + u64::from(sec))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oid_dotted() {
        assert_eq!(oid(&[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01]).as_deref(), Some(OID_RSA));
        assert_eq!(oid(&[0x55, 0x04, 0x03]).as_deref(), Some("2.5.4.3"));
        assert_eq!(oid(&[]), None);
        assert_eq!(oid(&[0x80]), None);
    }
}
