// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #232, the rest (`tasks/doc/test-design/issue-232-rest.md`, T01 to T09): on Linux the certificate of a signature is judged, not left
//! "not checked": the chain against the distribution's trust store (or the roots given), the validity period, and revocation from the CRL distribution
//! point (bounded in time, as on Windows). The cases and the expected states are those the Windows chain engine gives for the same files (checked on
//! Windows with this module's `cfg` widened, 2026-12-18), so the three desktop systems say the same thing.
//!
//! Linux only. Until the change they are ignored on Linux (`evaluate` returns `NotChecked` there); run them on a Linux machine with
//! `cargo test --release -p ibis-office-shell --lib issue232_linux -- --include-ignored --test-threads 1`.

use crate::signature_trust::{Trust, evaluate, evaluate_with_roots};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/signature-trust").join(name)).unwrap()
}

fn trust_fixture(name: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/signature/trust").join(name)).unwrap()
}

/// One process at a time serves the CRLs on 127.0.0.1:18232 (the distribution point written in the served and revoked leaves).
static PORT: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Serves `test/fixtures/signature-trust/ca.crl` and `ca-revoked.crl` until dropped.
struct CrlServer(std::sync::Arc<std::sync::atomic::AtomicBool>, std::net::SocketAddr);

impl CrlServer {
    fn start() -> Self {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:18232").expect("port 18232 is free");
        let addr = listener.local_addr().unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        let (plain, revoked) = (fixture("ca.crl"), fixture("ca-revoked.crl"));
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if flag.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                let Ok(mut conn) = conn else { continue };
                let mut request = [0u8; 2048];
                let n = conn.read(&mut request).unwrap_or(0);
                let wanted = String::from_utf8_lossy(&request[..n]);
                let body = if wanted.contains("ca-revoked.crl") { &revoked } else { &plain };
                let _ = conn.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/pkix-crl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                let _ = conn.write_all(body);
            }
        });
        Self(stop, addr)
    }
}

impl Drop for CrlServer {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = std::net::TcpStream::connect(self.1);
    }
}

/// T01 (R01): a leaf under the given root whose CRL is served and does not list it is trusted; one the CRL lists is revoked.
#[test]
#[cfg_attr(target_os = "linux", ignore = "#232: Linux returns NotChecked (実装待ち)")]
fn issue232_t01_linux_a_served_crl_says_trusted_or_revoked() {
    let _port = PORT.lock().unwrap_or_else(|e| e.into_inner());
    let (ca, roots) = (fixture("ca.der"), [fixture("ca.der")]);
    let _server = CrlServer::start();
    assert_eq!(evaluate_with_roots(&[fixture("leaf-served.der"), ca.clone()], &roots), Trust::Trusted, "the CRL does not list the leaf");
    assert_eq!(evaluate_with_roots(&[fixture("leaf-revoked.der"), ca], &roots), Trust::Revoked, "the CRL lists the leaf");
}

/// T02 (R02): revocation that cannot be checked is "revocation unknown": no distribution point, and a refused connection (at once).
#[test]
#[cfg_attr(target_os = "linux", ignore = "#232: Linux returns NotChecked (実装待ち)")]
fn issue232_t02_linux_revocation_that_cannot_be_checked_is_unknown() {
    let (ca, roots) = (fixture("ca.der"), [fixture("ca.der")]);
    assert_eq!(evaluate_with_roots(&[fixture("leaf-nocrl.der"), ca.clone()], &roots), Trust::RevocationUnknown, "no distribution point");
    let started = std::time::Instant::now(); // a native test (clock_rule leaves tests/ out)
    assert_eq!(evaluate_with_roots(&[fixture("leaf-refused.der"), ca], &roots), Trust::RevocationUnknown, "a refused connection");
    assert!(started.elapsed() < std::time::Duration::from_secs(3), "refused at once: {:?}", started.elapsed());
}

/// T03 (R02): a distribution point that does not answer is "revocation unknown" within the same bound as Windows (5 seconds and the system's steps).
#[test]
#[cfg_attr(target_os = "linux", ignore = "#232: Linux returns NotChecked (実装待ち)")]
fn issue232_t03_linux_an_unanswered_distribution_point_is_bounded() {
    let (ca, roots) = (fixture("ca.der"), [fixture("ca.der")]);
    let started = std::time::Instant::now(); // a native test
    assert_eq!(evaluate_with_roots(&[fixture("leaf-blackhole.der"), ca], &roots), Trust::RevocationUnknown);
    assert!(started.elapsed() < std::time::Duration::from_secs(8), "bounded: {:?}", started.elapsed());
}

/// T04 (R03): the chain's states without revocation: expired, a self-signed certificate not among the roots, an issuer that cannot be found.
#[test]
#[cfg_attr(target_os = "linux", ignore = "#232: Linux returns NotChecked (実装待ち)")]
fn issue232_t04_linux_the_chain_states() {
    let root = trust_fixture("root.der");
    assert_eq!(evaluate_with_roots(&[trust_fixture("expired.der"), root.clone()], std::slice::from_ref(&root)), Trust::Expired, "expired in 2020");
    assert_eq!(evaluate_with_roots(&[trust_fixture("self-signed.der")], std::slice::from_ref(&root)), Trust::UntrustedRoot, "self-signed, not a root");
    assert_eq!(evaluate_with_roots(&[trust_fixture("valid.der")], &[trust_fixture("self-signed.der")]), Trust::PartialChain, "the issuer is not given");
}

/// T05 (R04): the distribution's trust store does not trust the tests' roots (the real store is read, not an empty one that would say the same of
/// everything: see T06).
#[test]
#[cfg_attr(target_os = "linux", ignore = "#232: Linux returns NotChecked (実装待ち)")]
fn issue232_t05_linux_the_system_store_does_not_trust_the_test_root() {
    assert_eq!(evaluate(&[fixture("leaf-nocrl.der"), fixture("ca.der")]), Trust::UntrustedRoot);
    assert_eq!(evaluate(&[trust_fixture("valid.der"), trust_fixture("root.der")]), Trust::UntrustedRoot);
}

/// T06 (R04, R05): the system store is the one OpenSSL and the distribution use: `SSL_CERT_FILE` names the bundle, so a bundle holding the tests' CA
/// makes its leaf trusted through `evaluate` (not `evaluate_with_roots`). The variable is set for this process only, and put back.
#[test]
#[cfg(target_os = "linux")]
#[ignore = "#232: Linux returns NotChecked (実装待ち)"]
fn issue232_t06_linux_the_store_is_the_distributions_bundle() {
    let _port = PORT.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-issue232");
    std::fs::create_dir_all(&dir).unwrap();
    let bundle = dir.join("bundle.pem");
    let ca = fixture("ca.der");
    let mut pem = String::from("-----BEGIN CERTIFICATE-----\n");
    for line in base64(&ca).as_bytes().chunks(64) {
        pem.push_str(std::str::from_utf8(line).unwrap());
        pem.push('\n');
    }
    pem.push_str("-----END CERTIFICATE-----\n");
    std::fs::write(&bundle, pem).unwrap();
    let before = std::env::var_os("SSL_CERT_FILE");
    // SAFETY: the tests of this module that read the store hold `PORT`; nothing else in the crate reads SSL_CERT_FILE.
    unsafe { std::env::set_var("SSL_CERT_FILE", &bundle) };
    let server = CrlServer::start();
    let trust = evaluate(&[fixture("leaf-served.der"), ca]);
    drop(server);
    match before {
        Some(value) => unsafe { std::env::set_var("SSL_CERT_FILE", value) },
        None => unsafe { std::env::remove_var("SSL_CERT_FILE") },
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(trust, Trust::Trusted);
}

/// T07 (R06): what is not a certificate is still "not checked" (the same as every system).
#[test]
fn issue232_t07_linux_no_certificate_is_not_checked() {
    assert_eq!(evaluate(&[]), Trust::NotChecked);
    assert_eq!(evaluate(&[b"not a certificate".to_vec()]), Trust::NotChecked);
}

/// Standard base64 with padding.
#[cfg(target_os = "linux")]
fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            out.push(if i <= chunk.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}
