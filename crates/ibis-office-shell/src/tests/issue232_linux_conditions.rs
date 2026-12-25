// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #232 (design: `tasks/doc/test-design/issue-232-linux-ts.md`, L01-L04): the conditions of a real Linux machine (lan-linux: Ubuntu 24.04,
//! OpenSSL 3.0, the distribution's bundle `/etc/ssl/certs/ca-certificates.crt` and the hashed folder `/etc/ssl/certs`) that the earlier tests
//! (`issue232_linux_trust.rs`, T01-T07) do not cover: the folder form of the store (`SSL_CERT_DIR`, OpenSSL's `<hash>.0` names), a store that
//! cannot be read (not checked, not "untrusted"), and the time stamp authority's certificate of an RFC 3161 time stamp judged by the same store.
//!
//! Per the R02 / Windows-parity ruling (2026-12-21): a certificate without a CRL distribution point (`leaf-nocrl.der`, `tsa.der`) chains to the
//! trusted root and reports `Trust::RevocationUnknown` (revocation could not be checked), while a leaf with a served CRL reports `Trust::Trusted`.
//! Run them on Linux with: `cargo test --release -p ibis-office-shell --lib issue232_l -- --test-threads 1`.

use crate::signature_trust::{Trust, evaluate};
use std::path::{Path, PathBuf};

fn read(path: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test").join(path)).unwrap()
}

fn pem(der: &[u8]) -> String {
    let encoded = ibis_formats::ibis_ooxml::base64::encode(der);
    let mut out = String::from("-----BEGIN CERTIFICATE-----\n");
    for line in encoded.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(line).unwrap());
        out.push('\n');
    }
    out + "-----END CERTIFICATE-----\n"
}

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-issue232-linux").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Serves `test/fixtures/signature-trust/ca.crl` on 127.0.0.1:18232 until dropped.
struct CrlServer(std::sync::Arc<std::sync::atomic::AtomicBool>, std::net::SocketAddr);
impl CrlServer {
    fn start() -> Self {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:18232").expect("port 18232 is free");
        let addr = listener.local_addr().unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        let plain = read("fixtures/signature-trust/ca.crl");
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if flag.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                let Ok(mut conn) = conn else { continue };
                let mut request = [0u8; 2048];
                let _ = conn.read(&mut request);
                let _ = conn.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/pkix-crl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", plain.len()).as_bytes());
                let _ = conn.write_all(&plain);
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

/// Runs `judge` with SSL_CERT_FILE and SSL_CERT_DIR set as given (None: removed), then puts them back.
fn with_store<T>(file: Option<&Path>, dir: Option<&Path>, judge: impl FnOnce() -> T) -> T {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let before = (std::env::var_os("SSL_CERT_FILE"), std::env::var_os("SSL_CERT_DIR"));
    let set = |key: &str, value: Option<&Path>| match value {
        // SAFETY: the tests that read the store run one at a time (--test-threads 1, and this lock among these).
        Some(v) => unsafe { std::env::set_var(key, v) },
        None => unsafe { std::env::remove_var(key) },
    };
    set("SSL_CERT_FILE", file);
    set("SSL_CERT_DIR", dir);
    let result = judge();
    for (key, value) in [("SSL_CERT_FILE", before.0), ("SSL_CERT_DIR", before.1)] {
        match value {
            Some(v) => unsafe { std::env::set_var(key, v) },
            None => unsafe { std::env::remove_var(key) },
        }
    }
    result
}

/// L01: the store as a folder of `<subject hash>.0` files (what `update-ca-certificates` makes in /etc/ssl/certs; the name is OpenSSL's
/// `x509 -hash`): the test CA put there is trusted; a leaf without a CRL distribution point chains with `RevocationUnknown` (no network, <1s),
/// and a leaf with a served CRL reports `Trusted`.
#[test]
fn issue232_l01_a_hashed_folder_is_a_store() {
    let _port = crate::signature_trust::CRL_PORT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = folder("l01");
    let ca = read("fixtures/signature-trust/ca.der");
    let ca_pem = dir.join("ca.pem");
    std::fs::write(&ca_pem, pem(&ca)).unwrap();
    let hash = std::process::Command::new("openssl").args(["x509", "-hash", "-noout", "-in"]).arg(&ca_pem).output().expect("openssl (in every distribution's base)");
    let hash = String::from_utf8(hash.stdout).unwrap().trim().to_string();
    std::fs::rename(&ca_pem, dir.join(format!("{hash}.0"))).unwrap();
    let empty = folder("l01-empty-file");
    let started = crate::clock::Instant::now();
    let nocrl = with_store(Some(&empty.join("none.pem")), Some(&dir), || evaluate(&[read("fixtures/signature-trust/leaf-nocrl.der"), ca.clone()]));
    assert_eq!(nocrl, Trust::RevocationUnknown, "no CDP: chain trusted, revocation unknown");
    assert!(started.elapsed() < std::time::Duration::from_secs(1), "no network: {:?}", started.elapsed());
    let _server = CrlServer::start();
    let served = with_store(Some(&empty.join("none.pem")), Some(&dir), || evaluate(&[read("fixtures/signature-trust/leaf-served.der"), ca.clone()]));
    assert_eq!(served, Trust::Trusted, "served CRL under hashed folder store");
}

/// L02: no store that can be read (the file and the folder are not there): "not checked", not "untrusted" (the certificate was not judged).
#[test]
fn issue232_l02_no_readable_store_is_not_checked() {
    let dir = folder("l02");
    let trust = with_store(Some(&dir.join("missing.pem")), Some(&dir.join("missing")), || evaluate(&[read("fixtures/signature-trust/leaf-nocrl.der"), read("fixtures/signature-trust/ca.der")]));
    assert_eq!(trust, Trust::NotChecked);
    // And the same leaf with a store that has its CA is judged (chain succeeds, revocation unknown without CDP).
    let bundle = dir.join("bundle.pem");
    std::fs::write(&bundle, pem(&read("fixtures/signature-trust/ca.der"))).unwrap();
    let judged = with_store(Some(&bundle), None, || evaluate(&[read("fixtures/signature-trust/leaf-nocrl.der"), read("fixtures/signature-trust/ca.der")]));
    assert_eq!(judged, Trust::RevocationUnknown);
}

/// L03: the time stamp authority's certificate of the time stamp tests (`test/signature/timestamp/tsa.der`, EKU timeStamping, issued by their
/// root, no CDP) chains to that root (`RevocationUnknown`); the self-issued one is `UntrustedRoot`.
#[test]
fn issue232_l03_the_time_stamp_authority_is_judged_by_the_same_store() {
    let dir = folder("l03");
    let bundle = dir.join("bundle.pem");
    std::fs::write(&bundle, pem(&read("signature/timestamp/root.der"))).unwrap();
    let (good, own) = with_store(Some(&bundle), Some(&dir.join("none")), || {
        (evaluate(&[read("signature/timestamp/tsa.der")]), evaluate(&[read("signature/timestamp/tsa-self.der")]))
    });
    assert_eq!(good, Trust::RevocationUnknown, "tsa.der (no CDP: chain trusted, revocation unknown)");
    assert_eq!(own, Trust::UntrustedRoot, "tsa-self.der");
}

/// L04: the distribution's own store as it is on the machine (no variable set): the test roots are not in it, so a leaf of the test CA is
/// "untrusted root", and the answer comes without a network (no distribution point) in under a second.
#[test]
fn issue232_l04_the_machines_own_store_does_not_know_the_test_root() {
    assert!(Path::new("/etc/ssl/certs/ca-certificates.crt").exists() || Path::new("/etc/pki/tls/certs/ca-bundle.crt").exists(), "a distribution bundle");
    let started = crate::clock::Instant::now();
    let trust = with_store(None, None, || evaluate(&[read("fixtures/signature-trust/leaf-nocrl.der"), read("fixtures/signature-trust/ca.der")]));
    assert_eq!(trust, Trust::UntrustedRoot);
    assert!(started.elapsed() < std::time::Duration::from_secs(1), "{:?}", started.elapsed());
}
