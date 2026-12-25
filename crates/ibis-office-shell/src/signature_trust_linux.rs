// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Linux system certificate trust & CRL revocation verification (GitHub issue #232, Option B).
//!
//! Uses only crates already present in `Cargo.lock` (`rustls-webpki`, `rustls-pki-types`, `rustls-pemfile`,
//! `openssl-probe`) so AppImage and distribution packages need no dynamic OpenSSL linkage and zero new
//! external dependencies are added.

use std::collections::HashSet;
use std::io::{BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

use ibis_formats::ibis_ooxml::signature::{ParsedCrl, certificate_crl_urls, certificate_issuer_and_subject, certificate_serial_number, parse_crl};
use rustls_pki_types::{CertificateDer, SignatureVerificationAlgorithm, TrustAnchor, UnixTime};
use webpki::{
    ALL_VERIFICATION_ALGS, CertRevocationList, EndEntityCert, Error as WebpkiError, ExpirationPolicy, ExtendedKeyUsageValidator, KeyPurposeIdIter, OwnedCertRevocationList, RevocationCheckDepth,
    RevocationOptionsBuilder, UnknownStatusPolicy, anchor_from_trusted_cert, ring as webpki_ring,
};

use super::Trust;

/// Upper bound for fetching revocation lists across the whole chain, matching Windows (`URL_RETRIEVAL_TIMEOUT_MS`).
pub const URL_RETRIEVAL_TIMEOUT_MS: u64 = 5000;
const MAX_CRL_BYTES: usize = 4 * 1024 * 1024;
const MAX_CRL_URLS: usize = 8;
const MAX_CRL_REDIRECTS: usize = 3;
const MAX_STORE_FILES: usize = 4096;
const MAX_STORE_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// Permissive EKU validator matching Windows default `RequestedUsage` and macOS `SecPolicyCreateBasicX509`:
/// accepts both document-signing certificates (with or without EKU) and TSA certificates (`id-kp-timeStamping`).
/// TSA-specific EKU enforcement happens in `signature_trust::evaluate_tsa`.
struct AnyEku;

impl ExtendedKeyUsageValidator for AnyEku {
    fn validate(&self, _iter: KeyPurposeIdIter<'_, '_>) -> Result<(), WebpkiError> {
        Ok(())
    }
}

pub fn evaluate(certificates: &[Vec<u8>]) -> Trust {
    evaluate_in(certificates, None)
}

pub fn evaluate_in(certificates: &[Vec<u8>], roots: Option<&[Vec<u8>]>) -> Trust {
    if certificates.is_empty() {
        return Trust::NotChecked;
    }
    let leaf_der = CertificateDer::from(certificates[0].as_slice());
    let Ok(leaf) = EndEntityCert::try_from(&leaf_der) else {
        return Trust::NotChecked;
    };

    let owned_roots;
    let root_ders: &[Vec<u8>] = match roots {
        Some(r) => r,
        None => match load_system_roots() {
            Some(r) => {
                owned_roots = r;
                &owned_roots
            }
            None => return Trust::NotChecked,
        },
    };

    let root_cert_ders: Vec<CertificateDer<'_>> = root_ders.iter().map(|der| CertificateDer::from(der.as_slice())).collect();
    let trust_anchors: Vec<TrustAnchor<'_>> = root_cert_ders.iter().filter_map(|der| anchor_from_trusted_cert(der).ok()).collect();
    // Skip unreadable intermediates (matching Windows and macOS).
    let intermediates: Vec<CertificateDer<'_>> = certificates[1..].iter().filter(|der| EndEntityCert::try_from(&CertificateDer::from(der.as_slice())).is_ok()).map(|d| CertificateDer::from(d.as_slice())).collect();

    let now = UnixTime::since_unix_epoch(Duration::from_millis(crate::clock::unix_millis()));

    // Step 1: verify certificate chain & validity period without touching the network.
    let verified = match leaf.verify_for_usage(ALL_VERIFICATION_ALGS, &trust_anchors, &intermediates, now, AnyEku, None, None) {
        Ok(path) => path,
        Err(WebpkiError::CertExpired { .. } | WebpkiError::CertNotValidYet { .. }) => return Trust::Expired,
        Err(WebpkiError::CertDistrusted) => return Trust::UntrustedRoot,
        Err(WebpkiError::UnknownIssuer) => {
            return if ends_at_self_signed(certificates) { Trust::UntrustedRoot } else { Trust::PartialChain };
        }
        Err(WebpkiError::CaUsedAsEndEntity) => {
            // A self-signed CA certificate used directly as signer: untrusted unless explicitly in the root store.
            return if root_ders.iter().any(|r| r == &certificates[0]) {
                Trust::RevocationUnknown
            } else if ends_at_self_signed(certificates) {
                Trust::UntrustedRoot
            } else {
                Trust::Failed
            };
        }
        Err(_) => return Trust::Failed,
    };

    // Step 2: collect HTTP CRL distribution points from the leaf and ONLY intermediates actually in `verified`
    // (never from unrelated decoy certificates that `KeyInfo` may carry).
    let verified_intermediates: Vec<CertificateDer<'_>> = verified.intermediate_certificates().map(|c| c.der()).collect();
    let mut urls: Vec<String> = Vec::new();
    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut push_urls = |der: &[u8]| {
        for url in certificate_crl_urls(der) {
            if url.starts_with("http://") && seen_urls.insert(url.clone()) && urls.len() < MAX_CRL_URLS {
                urls.push(url);
            }
        }
    };
    push_urls(&certificates[0]);
    for inter in &verified_intermediates {
        push_urls(inter.as_ref());
    }

    // Option A (R02 / Windows parity): a certificate with no CRL distribution point cannot have its revocation checked.
    if urls.is_empty() {
        return Trust::RevocationUnknown;
    }

    // Step 3: fetch HTTP CRLs within the accumulative 5-second timeout budget.
    let started = crate::clock::Instant::now();
    let budget = Duration::from_millis(URL_RETRIEVAL_TIMEOUT_MS);
    let mut raw_crls: Vec<Vec<u8>> = Vec::new();
    let mut webpki_crls: Vec<CertRevocationList<'static>> = Vec::new();
    for url in &urls {
        if started.elapsed() >= budget {
            break;
        }
        if let Some(body) = http_get_bounded(url, started, budget) {
            for crl_der in parse_crl_bytes(&body) {
                if let Ok(owned) = OwnedCertRevocationList::from_der(&crl_der) {
                    webpki_crls.push(CertRevocationList::Owned(owned));
                }
                raw_crls.push(crl_der);
            }
        }
    }
    if raw_crls.is_empty() {
        return Trust::RevocationUnknown;
    }

    // Step 4a: try webpki's built-in CRL engine first (handles full v2 CRLs with extensions/IDP).
    if !webpki_crls.is_empty() {
        let crl_refs: Vec<&CertRevocationList<'_>> = webpki_crls.iter().collect();
        if let Ok(builder) = RevocationOptionsBuilder::new(&crl_refs) {
            let rev_opts = builder.with_depth(RevocationCheckDepth::Chain).with_status_policy(UnknownStatusPolicy::Deny).with_expiration_policy(ExpirationPolicy::Enforce).build();
            match leaf.verify_for_usage(ALL_VERIFICATION_ALGS, &trust_anchors, &intermediates, now, AnyEku, Some(rev_opts), None) {
                Ok(_) => return Trust::Trusted,
                Err(WebpkiError::CertRevoked) => return Trust::Revoked,
                Err(_) => {}
            }
        }
    }

    // Step 4b: RFC 5280 fallback for valid CRLs without optional `[0] crlExtensions` (which webpki rejects).
    let now_secs = crate::clock::unix_millis() / 1000;
    let parsed_crls: Vec<ParsedCrl> = raw_crls
        .iter()
        .filter_map(|der| parse_crl(der))
        .filter(|crl| !crl.unsupported_extension && crl.this_update <= now_secs && crl.next_update.is_none_or(|nu| now_secs < nu))
        .collect();
    if parsed_crls.is_empty() {
        return Trust::RevocationUnknown;
    }
    let mut chain_to_check: Vec<&[u8]> = vec![certificates[0].as_slice()];
    for inter in &verified_intermediates {
        chain_to_check.push(inter.as_ref());
    }
    check_chain_revocation(&chain_to_check, &certificates[1..], root_ders, &parsed_crls)
}

fn check_chain_revocation(chain: &[&[u8]], intermediates: &[Vec<u8>], roots: &[Vec<u8>], crls: &[ParsedCrl]) -> Trust {
    for &cert_der in chain {
        let Some((issuer_der, _)) = certificate_issuer_and_subject(cert_der) else {
            return Trust::RevocationUnknown;
        };
        let Some(serial) = certificate_serial_number(cert_der) else {
            return Trust::RevocationUnknown;
        };
        // Locate all candidate issuer certificates (intermediates and trusted roots) whose subject matches `issuer_der`.
        let issuers: Vec<&[u8]> = intermediates
            .iter()
            .chain(roots.iter())
            .map(Vec::as_slice)
            .filter(|cand| certificate_issuer_and_subject(cand).is_some_and(|(_, subj)| subj == issuer_der))
            .collect();
        let mut checked = false;
        for crl in crls.iter().filter(|c| c.issuer_der == issuer_der) {
            let sig_ok = issuers.iter().any(|issuer| verify_crl_signature(issuer, crl));
            if !sig_ok {
                continue;
            }
            if crl.revoked_serials.iter().any(|s| s == &serial) {
                return Trust::Revoked;
            }
            checked = true;
            break;
        }
        if !checked {
            return Trust::RevocationUnknown;
        }
    }
    Trust::Trusted
}

fn verify_crl_signature(issuer_der: &[u8], crl: &ParsedCrl) -> bool {
    let der = CertificateDer::from(issuer_der);
    let Ok(issuer) = EndEntityCert::try_from(&der) else {
        return false;
    };
    let algs: &[&dyn SignatureVerificationAlgorithm] = match crl.signature_algorithm_oid.as_str() {
        "1.2.840.10045.4.3.2" => &[webpki_ring::ECDSA_P256_SHA256, webpki_ring::ECDSA_P384_SHA256],
        "1.2.840.10045.4.3.3" => &[webpki_ring::ECDSA_P256_SHA384, webpki_ring::ECDSA_P384_SHA384],
        "1.2.840.113549.1.1.11" => &[webpki_ring::RSA_PKCS1_2048_8192_SHA256, webpki_ring::RSA_PKCS1_2048_8192_SHA256_ABSENT_PARAMS],
        "1.2.840.113549.1.1.12" => &[webpki_ring::RSA_PKCS1_2048_8192_SHA384, webpki_ring::RSA_PKCS1_2048_8192_SHA384_ABSENT_PARAMS],
        "1.2.840.113549.1.1.13" => &[webpki_ring::RSA_PKCS1_2048_8192_SHA512, webpki_ring::RSA_PKCS1_2048_8192_SHA512_ABSENT_PARAMS],
        "1.3.101.112" => &[webpki_ring::ED25519],
        _ => return false,
    };
    algs.iter().any(|alg| issuer.verify_signature(*alg, &crl.tbs_der, &crl.signature).is_ok())
}

/// Load trusted root CA certificates (DER) from OpenSSL's configured store:
/// - If `SSL_CERT_FILE` or `SSL_CERT_DIR` is set, read ONLY from the configured path(s) (never silently
///   fall back to system bundles, so a missing explicit store reports `Trust::NotChecked`, R33 / L02).
/// - Otherwise probe distribution bundle files (`/etc/ssl/certs/ca-certificates.crt`, etc.) and hashed
///   directories (`/etc/ssl/certs`) via `openssl-probe`.
fn load_system_roots() -> Option<Vec<Vec<u8>>> {
    let env_file = std::env::var_os("SSL_CERT_FILE");
    let env_dir = std::env::var_os("SSL_CERT_DIR");
    let mut roots: Vec<Vec<u8>> = Vec::new();
    let mut seen: HashSet<Vec<u8>> = HashSet::new();

    if env_file.is_some() || env_dir.is_some() {
        if let Some(file) = env_file
            && !file.is_empty()
        {
            load_pem_file(Path::new(&file), &mut roots, &mut seen);
        }
        if let Some(dirs) = env_dir
            && !dirs.is_empty()
        {
            for dir in std::env::split_paths(&dirs) {
                load_pem_dir(&dir, &mut roots, &mut seen);
            }
        }
    } else {
        let probe = openssl_probe::probe();
        if let Some(file) = probe.cert_file {
            load_pem_file(&file, &mut roots, &mut seen);
        }
        if roots.is_empty() {
            for dir in probe.cert_dir {
                load_pem_dir(&dir, &mut roots, &mut seen);
            }
        }
    }

    (!roots.is_empty()).then_some(roots)
}

fn load_pem_file(path: &Path, out: &mut Vec<Vec<u8>>, seen: &mut HashSet<Vec<u8>>) {
    let Ok(meta) = std::fs::metadata(path) else { return };
    if !meta.is_file() || meta.len() > MAX_STORE_FILE_BYTES {
        return;
    }
    let Ok(file) = std::fs::File::open(path) else { return };
    let mut reader = BufReader::new(file);
    for cert in rustls_pemfile::certs(&mut reader).flatten() {
        let der = cert.to_vec();
        if seen.insert(der.clone()) {
            out.push(der);
        }
    }
}

fn load_pem_dir(dir: &Path, out: &mut Vec<Vec<u8>>, seen: &mut HashSet<Vec<u8>>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.take(MAX_STORE_FILES).flatten() {
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else { continue };
        let is_cert_name = ext.eq_ignore_ascii_case("pem") || ext.eq_ignore_ascii_case("crt") || ext.eq_ignore_ascii_case("cer") || (!ext.is_empty() && ext.bytes().all(|b| b.is_ascii_digit()));
        if is_cert_name {
            load_pem_file(&path, out, seen);
        }
    }
}

/// Walk from `certificates[0]` through `certificates[1..]` following `issuer == subject`,
/// returning whether the final certificate reached is self-signed.
fn ends_at_self_signed(certificates: &[Vec<u8>]) -> bool {
    const MAX_CHAIN_CERTS: usize = 64;
    let slice = &certificates[..certificates.len().min(MAX_CHAIN_CERTS)];
    let parsed: Vec<Option<(Vec<u8>, Vec<u8>)>> = slice.iter().map(|d| certificate_issuer_and_subject(d)).collect();
    let mut current = 0usize;
    let mut visited = [false; MAX_CHAIN_CERTS];
    loop {
        if visited[current] {
            return false;
        }
        visited[current] = true;
        let Some((ref issuer, ref subject)) = parsed[current] else {
            return false;
        };
        if issuer == subject {
            return true;
        }
        let next = parsed.iter().enumerate().find(|&(i, p)| !visited[i] && p.as_ref().is_some_and(|(_, s)| s == issuer)).map(|(i, _)| i);
        match next {
            Some(i) => current = i,
            None => return false,
        }
    }
}

fn parse_crl_bytes(body: &[u8]) -> Vec<Vec<u8>> {
    if body.windows(b"-----BEGIN".len()).any(|w| w == b"-----BEGIN") {
        let mut cursor = std::io::Cursor::new(body);
        let parsed: Vec<Vec<u8>> = rustls_pemfile::crls(&mut cursor).flatten().map(|c| c.to_vec()).collect();
        if !parsed.is_empty() {
            return parsed;
        }
    }
    vec![body.to_vec()]
}

/// Minimal bounded blocking HTTP/1.1 GET for `http://` CRL distribution points with a strict total deadline.
fn http_get_bounded(initial_url: &str, started: crate::clock::Instant, budget: Duration) -> Option<Vec<u8>> {
    let mut current = initial_url.to_string();
    for _ in 0..=MAX_CRL_REDIRECTS {
        let remaining = budget.checked_sub(started.elapsed())?;
        if remaining.is_zero() {
            return None;
        }
        let (host, port, host_header, path) = parse_http_url(&current)?;
        let addrs: Vec<_> = (host.as_str(), port).to_socket_addrs().ok()?.collect();
        let mut stream = None;
        for addr in addrs {
            let rem = budget.checked_sub(started.elapsed())?;
            if rem.is_zero() {
                return None;
            }
            if let Ok(s) = TcpStream::connect_timeout(&addr, rem) {
                stream = Some(s);
                break;
            }
        }
        let mut stream = stream?;
        let rem = budget.checked_sub(started.elapsed())?;
        let _ = stream.set_write_timeout(Some(rem));
        let _ = stream.set_read_timeout(Some(rem));
        let req = format!("GET {path} HTTP/1.1\r\nHost: {host_header}\r\nConnection: close\r\nUser-Agent: ibisOffice\r\n\r\n");
        stream.write_all(req.as_bytes()).ok()?;

        let mut raw = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let rem = budget.checked_sub(started.elapsed())?;
            if rem.is_zero() {
                return None;
            }
            let _ = stream.set_read_timeout(Some(rem));
            match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if raw.len().saturating_add(n) > MAX_CRL_BYTES + 16384 {
                        return None;
                    }
                    raw.extend_from_slice(&buf[..n]);
                }
                Err(_) => return None,
            }
        }
        let header_end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
        let headers = std::str::from_utf8(&raw[..header_end]).ok()?;
        let body = &raw[header_end + 4..];
        let mut lines = headers.lines();
        let status_line = lines.next()?;
        let status_code: u16 = status_line.split_whitespace().nth(1)?.parse().ok()?;
        let mut location: Option<String> = None;
        let mut chunked = false;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                if k.eq_ignore_ascii_case("location") {
                    location = Some(v.trim().to_string());
                } else if k.eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked") {
                    chunked = true;
                }
            }
        }
        if matches!(status_code, 301 | 302 | 303 | 307 | 308) {
            let next = location?;
            if !next.starts_with("http://") {
                return None;
            }
            current = next;
            continue;
        }
        if status_code != 200 {
            return None;
        }
        let payload = if chunked { decode_chunked(body)? } else { body.to_vec() };
        if payload.len() > MAX_CRL_BYTES {
            return None;
        }
        return Some(payload);
    }
    None
}

fn parse_http_url(url: &str) -> Option<(String, u16, String, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') || path.contains(['\r', '\n']) {
        return None;
    }
    let (host, port) = if let Some(after_bracket) = authority.strip_prefix('[') {
        let end = after_bracket.find(']')?;
        let host = &after_bracket[..end];
        let tail = &after_bracket[end + 1..];
        let port = if let Some(p) = tail.strip_prefix(':') { p.parse().ok()? } else { 80 };
        (host.to_string(), port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        (h.to_string(), p.parse().ok()?)
    } else {
        (authority.to_string(), 80)
    };
    if host.is_empty() || host.contains(['\r', '\n', ' ']) {
        return None;
    }
    Some((host, port, authority.to_string(), path.to_string()))
}

fn decode_chunked(mut data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let crlf = data.windows(2).position(|w| w == b"\r\n")?;
        let size_line = std::str::from_utf8(&data[..crlf]).ok()?.split(';').next()?.trim();
        let size = usize::from_str_radix(size_line, 16).ok()?;
        data = &data[crlf + 2..];
        if size == 0 {
            return Some(out);
        }
        if size > data.len() || out.len().saturating_add(size) > MAX_CRL_BYTES {
            return None;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if !data.starts_with(b"\r\n") {
            return None;
        }
        data = &data[2..];
    }
}
