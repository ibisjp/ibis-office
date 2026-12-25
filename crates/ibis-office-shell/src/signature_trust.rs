// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Whether the certificate a digital signature was made with can be trusted (GitHub issue #232, stage 2;
//! `tasks/doc/design/232-stage2-trust.md`). The chain, revocation and validity period are judged by the operating system's own
//! certificate verification and trust store (user decision A): Windows `CertGetCertificateChain`. Other environments say
//! [`Trust::NotChecked`]. Nothing here verifies a chain by itself.

/// What the operating system says of the signer's certificate, the most serious thing when there are several.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Trust {
    /// The chain ends at a root the system trusts; not revoked, within its validity period.
    Trusted,
    /// Revocation could not be looked up (offline, the distribution point does not answer); nothing else is wrong.
    RevocationUnknown,
    /// The certificate is outside its validity period (not yet valid, or expired).
    Expired,
    /// The chain stops before a root (an issuer's certificate is missing).
    PartialChain,
    /// The root is not trusted (a self-signed certificate that is not in the trust store, or one that is distrusted).
    UntrustedRoot,
    /// Revoked.
    Revoked,
    /// This environment cannot verify a chain (the web version, an OS without an implementation, no certificate, unreadable).
    NotChecked,
    /// The call to the system failed, or it reported an error that is none of the above.
    Failed,
}

// `CERT_TRUST_*` error bits (wincrypt.h). Kept here, not taken from the `windows` crate, so that the mapping is tested everywhere.
const IS_NOT_TIME_VALID: u32 = 0x1;
const IS_REVOKED: u32 = 0x4;
const IS_NOT_SIGNATURE_VALID: u32 = 0x8;
const IS_UNTRUSTED_ROOT: u32 = 0x20;
const REVOCATION_STATUS_UNKNOWN: u32 = 0x40;
const IS_PARTIAL_CHAIN: u32 = 0x10000;
const IS_EXPLICIT_DISTRUST: u32 = 0x0400_0000;
const IS_OFFLINE_REVOCATION: u32 = 0x0100_0000;

/// A chain's `TrustStatus.dwErrorStatus` as a [`Trust`]: the most serious of the bits that are set.
pub fn classify(error_status: u32) -> Trust {
    let set = |bits: u32| error_status & bits != 0;
    if set(IS_REVOKED) {
        Trust::Revoked
    } else if set(IS_UNTRUSTED_ROOT | IS_EXPLICIT_DISTRUST) {
        Trust::UntrustedRoot
    } else if set(IS_PARTIAL_CHAIN) {
        Trust::PartialChain
    } else if set(IS_NOT_TIME_VALID) {
        Trust::Expired
    } else if set(IS_NOT_SIGNATURE_VALID) {
        Trust::Failed
    } else if set(REVOCATION_STATUS_UNKNOWN | IS_OFFLINE_REVOCATION) {
        Trust::RevocationUnknown
    } else {
        // Another error (a usage or constraint problem) is not something to call trusted.
        if error_status == 0 { Trust::Trusted } else { Trust::Failed }
    }
}

#[cfg(any(target_os = "linux", all(test, not(target_family = "wasm"))))]
#[path = "signature_trust_linux.rs"]
pub(crate) mod webpki_trust;

/// The signer's certificate (the first of `certificates`, DER) against the system's trust; the rest are the chain's intermediate
/// certificates as the signature carried them. May reach the network (the system fetches revocation lists), at most a few seconds.
pub fn evaluate(certificates: &[Vec<u8>]) -> Trust {
    if certificates.is_empty() {
        return Trust::NotChecked;
    }
    platform::evaluate(certificates)
}

/// Evaluate a Time Stamp Authority (TSA) certificate chain (RFC 3161 / #232 R15).
/// In addition to the operating system's chain, validity and revocation checks, the TSA leaf certificate
/// MUST carry the `id-kp-timeStamping` (`1.3.6.1.5.5.7.3.8`) extended key usage; without it, the
/// certificate is never reported as trusted.
pub fn evaluate_tsa(certificates: &[Vec<u8>]) -> Trust {
    evaluate_tsa_with(certificates, None)
}

/// [`evaluate_tsa`] with explicit trusted roots (for tests).
pub fn evaluate_tsa_with_roots(certificates: &[Vec<u8>], roots: &[Vec<u8>]) -> Trust {
    evaluate_tsa_with(certificates, Some(roots))
}

fn evaluate_tsa_with(certificates: &[Vec<u8>], roots: Option<&[Vec<u8>]>) -> Trust {
    if certificates.is_empty() {
        return Trust::NotChecked;
    }
    let Some(has_eku) = ibis_formats::ibis_ooxml::signature::certificate_has_time_stamping_eku(&certificates[0]) else {
        return Trust::NotChecked;
    };
    let trust = match roots {
        None => platform::evaluate(certificates),
        Some(r) => platform::evaluate_in(certificates, Some(r)),
    };
    if !has_eku && matches!(trust, Trust::Trusted | Trust::RevocationUnknown) {
        return Trust::Failed;
    }
    trust
}

#[cfg(windows)]
mod platform {
    use super::{Trust, classify};
    use windows::Win32::Security::Cryptography::*;

    /// Upper bound for the system's fetching of revocation lists and issuer certificates for the whole chain, in milliseconds (`CERT_CHAIN_REVOCATION_ACCUMULATIVE_TIMEOUT`:
    /// without it each distribution point of each certificate may take this long). Past it the revocation is "unknown", not an error.
    pub const URL_RETRIEVAL_TIMEOUT_MS: u32 = 5000;

    pub fn evaluate(certificates: &[Vec<u8>]) -> Trust {
        evaluate_in(certificates, None)
    }

    /// `evaluate` where only the certificates `roots` are the trusted roots (a chain engine of its own with an exclusive root store: the tests' CA is trusted without
    /// touching the user's store). `None`: the system's own (the default engine of the current user).
    pub fn evaluate_in(certificates: &[Vec<u8>], roots: Option<&[Vec<u8>]>) -> Trust {
        match status_in(certificates, roots) {
            Status::Bits(bits) => classify(bits),
            Status::NotChecked => Trust::NotChecked,
            Status::Failed => Trust::Failed,
        }
    }

    /// What the system said (`TrustStatus.dwErrorStatus`), before it is mapped to a [`Trust`].
    pub enum Status {
        Bits(u32),
        NotChecked,
        Failed,
    }

    pub fn status_in(certificates: &[Vec<u8>], roots: Option<&[Vec<u8>]>) -> Status {
        unsafe {
            let leaf = CertCreateCertificateContext(X509_ASN_ENCODING, &certificates[0]);
            if leaf.is_null() {
                return Status::NotChecked; // not a certificate
            }
            let store = CertOpenStore(CERT_STORE_PROV_MEMORY, CERT_QUERY_ENCODING_TYPE(0), None, CERT_OPEN_STORE_FLAGS(0), None);
            let result = match &store {
                Ok(store) => {
                    for der in &certificates[1..] {
                        // An intermediate that cannot be read is skipped: the chain is judged without it.
                        let _ = CertAddEncodedCertificateToStore(Some(*store), X509_ASN_ENCODING, der, CERT_STORE_ADD_USE_EXISTING, None);
                    }
                    match roots {
                        None => chain_status(None, leaf, Some(*store)),
                        Some(roots) => with_exclusive_roots(roots, |engine| chain_status(Some(engine), leaf, Some(*store))),
                    }
                }
                Err(_) => Status::Failed,
            };
            if let Ok(store) = store {
                let _ = CertCloseStore(Some(store), 0);
            }
            let _ = CertFreeCertificateContext(Some(leaf));
            result
        }
    }

    unsafe fn with_exclusive_roots(roots: &[Vec<u8>], judge: impl FnOnce(HCERTCHAINENGINE) -> Status) -> Status {
        unsafe {
            let Ok(store) = CertOpenStore(CERT_STORE_PROV_MEMORY, CERT_QUERY_ENCODING_TYPE(0), None, CERT_OPEN_STORE_FLAGS(0), None) else { return Status::Failed };
            for der in roots {
                let _ = CertAddEncodedCertificateToStore(Some(store), X509_ASN_ENCODING, der, CERT_STORE_ADD_USE_EXISTING, None);
            }
            let config = CERT_CHAIN_ENGINE_CONFIG { cbSize: std::mem::size_of::<CERT_CHAIN_ENGINE_CONFIG>() as u32, hExclusiveRoot: store, dwUrlRetrievalTimeout: URL_RETRIEVAL_TIMEOUT_MS, ..Default::default() };
            let mut engine = HCERTCHAINENGINE::default();
            let result = if CertCreateCertificateChainEngine(&config, &mut engine).is_ok() {
                let r = judge(engine);
                CertFreeCertificateChainEngine(Some(engine));
                r
            } else {
                Status::Failed
            };
            let _ = CertCloseStore(Some(store), 0);
            result
        }
    }

    unsafe fn chain_status(engine: Option<HCERTCHAINENGINE>, leaf: *const CERT_CONTEXT, extra: Option<HCERTSTORE>) -> Status {
        let para = CERT_CHAIN_PARA { cbSize: std::mem::size_of::<CERT_CHAIN_PARA>() as u32, dwUrlRetrievalTimeout: URL_RETRIEVAL_TIMEOUT_MS, ..Default::default() };
        let mut chain: *mut CERT_CHAIN_CONTEXT = std::ptr::null_mut();
        // Time: now (none). The default engine of the current user unless one is given, so the user's and the machine's trust stores and policies apply.
        let flags = CERT_CHAIN_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT | CERT_CHAIN_REVOCATION_ACCUMULATIVE_TIMEOUT;
        let ok = unsafe { CertGetCertificateChain(engine, leaf, None, extra, &para, flags, None, &mut chain) };
        if ok.is_err() || chain.is_null() {
            return Status::Failed;
        }
        let status = unsafe { (*chain).TrustStatus.dwErrorStatus };
        unsafe { CertFreeCertificateChain(chain) };
        Status::Bits(status)
    }
}

/// `OSStatus` codes `SecTrustEvaluateWithError` reports (SecBase.h), as a [`Trust`]. `NotTrusted` alone does not say whether the chain ended
/// at an untrusted root or stopped short, so `ends_at_self_signed` (the last certificate the system built is its own issuer) decides.
pub fn classify_sec_error(code: i64, ends_at_self_signed: bool) -> Trust {
    const ERR_CERTIFICATE_EXPIRED: i64 = -67818;
    const ERR_CERTIFICATE_NOT_VALID_YET: i64 = -67819;
    const ERR_CERTIFICATE_REVOKED: i64 = -67820;
    const ERR_INCOMPLETE_REVOCATION_CHECK: i64 = -67635;
    const ERR_NOT_TRUSTED: i64 = -67843;
    // Seen on macOS 26 when no issuer of the certificate can be found (neither given nor in the store): a chain that stops short.
    const ERR_ISSUER_NOT_FOUND: i64 = -25318;
    match code {
        ERR_CERTIFICATE_EXPIRED | ERR_CERTIFICATE_NOT_VALID_YET => Trust::Expired,
        ERR_CERTIFICATE_REVOKED => Trust::Revoked,
        ERR_INCOMPLETE_REVOCATION_CHECK => Trust::RevocationUnknown,
        ERR_NOT_TRUSTED if ends_at_self_signed => Trust::UntrustedRoot,
        ERR_NOT_TRUSTED | ERR_ISSUER_NOT_FOUND => Trust::PartialChain,
        _ => Trust::Failed,
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{Trust, classify_sec_error};
    use core_foundation::array::{CFArray, CFArrayRef};
    use core_foundation::base::{CFIndex, CFRelease, CFType, CFTypeRef, TCFType};
    use core_foundation::data::{CFData, CFDataRef};
    use core_foundation::error::{CFError, CFErrorRef};
    use std::ffi::c_void;

    type SecCertificateRef = *const c_void;
    type SecPolicyRef = *const c_void;
    type SecTrustRef = *const c_void;

    /// `kSecRevocationUseAnyAvailableMethod` (SecPolicy.h): OCSP, then CRL. A lookup that cannot be answered is not an error by itself.
    const REVOCATION_USE_ANY_AVAILABLE_METHOD: u64 = 3;

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecCertificateCreateWithData(allocator: *const c_void, data: CFDataRef) -> SecCertificateRef;
        fn SecCertificateCopyNormalizedIssuerSequence(certificate: SecCertificateRef) -> CFDataRef;
        fn SecCertificateCopyNormalizedSubjectSequence(certificate: SecCertificateRef) -> CFDataRef;
        fn SecPolicyCreateBasicX509() -> SecPolicyRef;
        fn SecPolicyCreateRevocation(flags: u64) -> SecPolicyRef;
        fn SecTrustCreateWithCertificates(certificates: CFTypeRef, policies: CFTypeRef, trust: *mut SecTrustRef) -> i32;
        fn SecTrustSetAnchorCertificates(trust: SecTrustRef, anchors: CFArrayRef) -> i32;
        fn SecTrustSetAnchorCertificatesOnly(trust: SecTrustRef, only: u8) -> i32;
        fn SecTrustEvaluateWithError(trust: SecTrustRef, error: *mut CFErrorRef) -> bool;
        fn SecTrustGetCertificateCount(trust: SecTrustRef) -> CFIndex;
        fn SecTrustGetCertificateAtIndex(trust: SecTrustRef, index: CFIndex) -> SecCertificateRef;
    }

    /// An owned Core Foundation object that is released on drop (a certificate, a policy or a trust).
    struct Owned(CFTypeRef);
    impl Drop for Owned {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }

    fn certificate(der: &[u8]) -> Option<Owned> {
        let data = CFData::from_buffer(der);
        let cert = unsafe { SecCertificateCreateWithData(std::ptr::null(), data.as_concrete_TypeRef()) };
        (!cert.is_null()).then(|| Owned(cert))
    }

    fn array_of(items: &[Owned]) -> CFArray<CFType> {
        let items: Vec<CFType> = items.iter().map(|o| unsafe { CFType::wrap_under_get_rule(o.0) }).collect();
        CFArray::from_CFTypes(&items)
    }

    pub fn evaluate(certificates: &[Vec<u8>]) -> Trust {
        evaluate_in(certificates, None)
    }

    /// `anchors`: `None` is the system's trust store (and revocation is looked up); `Some` is those certificates only, no lookups.
    pub fn evaluate_in(certificates: &[Vec<u8>], anchors: Option<&[Vec<u8>]>) -> Trust {
        // The signer's certificate must be one; an intermediate that cannot be read is skipped.
        let Some(leaf) = certificate(&certificates[0]) else { return Trust::NotChecked };
        let mut chain = vec![leaf];
        chain.extend(certificates[1..].iter().filter_map(|der| certificate(der)));

        let mut policies = vec![Owned(unsafe { SecPolicyCreateBasicX509() })];
        if anchors.is_none() {
            policies.push(Owned(unsafe { SecPolicyCreateRevocation(REVOCATION_USE_ANY_AVAILABLE_METHOD) }));
        }
        let (chain_array, policy_array) = (array_of(&chain), array_of(&policies));
        let mut trust: SecTrustRef = std::ptr::null();
        let status = unsafe { SecTrustCreateWithCertificates(chain_array.as_CFTypeRef(), policy_array.as_CFTypeRef(), &mut trust) };
        if status != 0 || trust.is_null() {
            return Trust::Failed;
        }
        let trust = Owned(trust);
        if let Some(anchors) = anchors {
            let anchors: Vec<Owned> = anchors.iter().filter_map(|der| certificate(der)).collect();
            let anchor_array = array_of(&anchors);
            unsafe {
                SecTrustSetAnchorCertificates(trust.0, anchor_array.as_concrete_TypeRef());
                SecTrustSetAnchorCertificatesOnly(trust.0, 1);
            }
        }
        let mut error: CFErrorRef = std::ptr::null_mut();
        if unsafe { SecTrustEvaluateWithError(trust.0, &mut error) } {
            return Trust::Trusted;
        }
        if error.is_null() {
            return Trust::Failed;
        }
        let code = unsafe { CFError::wrap_under_create_rule(error) }.code() as i64;
        classify_sec_error(code, ends_at_self_signed(trust.0))
    }

    /// Whether the chain the system built stops at a certificate that is its own issuer.
    fn ends_at_self_signed(trust: SecTrustRef) -> bool {
        unsafe {
            let count = SecTrustGetCertificateCount(trust);
            if count <= 0 {
                return false;
            }
            let last = SecTrustGetCertificateAtIndex(trust, count - 1); // not owned
            let (issuer, subject) = (SecCertificateCopyNormalizedIssuerSequence(last), SecCertificateCopyNormalizedSubjectSequence(last));
            let same = !issuer.is_null() && !subject.is_null() && CFData::wrap_under_get_rule(issuer).bytes() == CFData::wrap_under_get_rule(subject).bytes();
            for data in [issuer, subject] {
                if !data.is_null() {
                    CFRelease(data as CFTypeRef);
                }
            }
            same
        }
    }
}

/// The raw `TrustStatus.dwErrorStatus` of the same call, for the tests (`None` where there is none).
#[cfg(windows)]
pub fn status_with_roots(certificates: &[Vec<u8>], roots: &[Vec<u8>]) -> Option<u32> {
    match platform::status_in(certificates, Some(roots)) {
        platform::Status::Bits(b) => Some(b),
        _ => None,
    }
}

/// `evaluate` with `roots` (DER) as the only trusted roots, for the tests (Windows and macOS; elsewhere [`Trust::NotChecked`]).
pub fn evaluate_with_roots(certificates: &[Vec<u8>], roots: &[Vec<u8>]) -> Trust {
    if certificates.is_empty() {
        return Trust::NotChecked;
    }
    platform::evaluate_in(certificates, Some(roots))
}


#[cfg(target_os = "linux")]
mod platform {
    pub use super::webpki_trust::{evaluate, evaluate_in};
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod platform {
    use super::Trust;

    // Web, Android and iOS: no desktop system trust store integration here.
    pub fn evaluate(_certificates: &[Vec<u8>]) -> Trust {
        Trust::NotChecked
    }

    pub fn evaluate_in(_certificates: &[Vec<u8>], _roots: Option<&[Vec<u8>]>) -> Trust {
        Trust::NotChecked
    }
}

#[cfg(test)]
pub(crate) static CRL_PORT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_picks_the_most_serious_bit() {
        assert_eq!(classify(0), Trust::Trusted);
        assert_eq!(classify(IS_REVOKED), Trust::Revoked);
        assert_eq!(classify(IS_UNTRUSTED_ROOT), Trust::UntrustedRoot);
        assert_eq!(classify(IS_EXPLICIT_DISTRUST), Trust::UntrustedRoot);
        assert_eq!(classify(IS_PARTIAL_CHAIN), Trust::PartialChain);
        assert_eq!(classify(IS_NOT_TIME_VALID), Trust::Expired);
        assert_eq!(classify(REVOCATION_STATUS_UNKNOWN), Trust::RevocationUnknown);
        assert_eq!(classify(IS_OFFLINE_REVOCATION | REVOCATION_STATUS_UNKNOWN), Trust::RevocationUnknown);
        assert_eq!(classify(IS_NOT_SIGNATURE_VALID), Trust::Failed);
        assert_eq!(classify(0x10), Trust::Failed, "IS_NOT_VALID_FOR_USAGE is not called trusted");
        assert_eq!(classify(IS_REVOKED | IS_UNTRUSTED_ROOT | IS_NOT_TIME_VALID), Trust::Revoked);
        assert_eq!(classify(IS_UNTRUSTED_ROOT | IS_NOT_TIME_VALID | REVOCATION_STATUS_UNKNOWN), Trust::UntrustedRoot);
        assert_eq!(classify(IS_NOT_TIME_VALID | REVOCATION_STATUS_UNKNOWN), Trust::Expired);
    }

    #[test]
    fn no_certificate_is_not_checked() {
        assert_eq!(evaluate(&[]), Trust::NotChecked);
        assert_eq!(evaluate(&[b"not a certificate".to_vec()]), Trust::NotChecked);
    }

    /// The fixtures are signed with a self-signed certificate that is in nobody's trust store.
    #[cfg(windows)]
    #[test]
    fn a_self_signed_fixture_is_not_trusted() {
        use ibis_formats::ibis_ooxml::Package;
        use ibis_formats::ibis_ooxml::signature::{Inspection, inspect};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for name in ["signed-docx-paste-source.docx", "signed-xlsx-sales.xlsx", "signed-text-outline-glow.pptx"] {
            let bytes = std::fs::read(root.join("test/signature").join(name)).unwrap();
            let Inspection::Signed(reports) = inspect(&Package::open(bytes).unwrap()) else { panic!("{name}: signed") };
            let trust = evaluate(&reports[0].certificates);
            assert!(matches!(trust, Trust::UntrustedRoot | Trust::Expired), "{name}: {trust:?}");
        }
    }

    #[test]
    fn sec_error_codes_map_to_states() {
        assert_eq!(classify_sec_error(-67818, false), Trust::Expired, "errSecCertificateExpired");
        assert_eq!(classify_sec_error(-67819, false), Trust::Expired, "errSecCertificateNotValidYet");
        assert_eq!(classify_sec_error(-67820, false), Trust::Revoked, "errSecCertificateRevoked");
        assert_eq!(classify_sec_error(-67635, false), Trust::RevocationUnknown, "errSecIncompleteCertRevocationCheck");
        assert_eq!(classify_sec_error(-67843, true), Trust::UntrustedRoot, "errSecNotTrusted, self-signed end");
        assert_eq!(classify_sec_error(-67843, false), Trust::PartialChain, "errSecNotTrusted, chain stops short");
        assert_eq!(classify_sec_error(-25318, false), Trust::PartialChain, "the issuer cannot be found");
        assert_eq!(classify_sec_error(-1, true), Trust::Failed, "anything else");
    }

    #[cfg(target_os = "macos")] // Only the keychain tests (below) read it.
    fn trust_fixture(name: &str) -> Vec<u8> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        std::fs::read(root.join("test/signature/trust").join(name)).unwrap()
    }

    // Procedure for the keychain version of these (the real system store): `tasks/doc/design/232-mac-keychain-test.md`.
    #[cfg(target_os = "macos")]
    mod mac {
        use super::*;
        #[test]
        fn the_leaf_of_a_given_root_is_trusted() {
            let (leaf, root) = (trust_fixture("valid.der"), trust_fixture("root.der"));
            assert_eq!(evaluate_with_roots(&[leaf, root.clone()], &[root]), Trust::Trusted);
        }
        #[test]
        fn the_intermediate_certificates_are_not_needed_when_the_anchor_is_given() {
            let (leaf, root) = (trust_fixture("valid.der"), trust_fixture("root.der"));
            assert_eq!(evaluate_with_roots(&[leaf], &[root]), Trust::Trusted);
        }
        #[test]
        fn a_self_signed_certificate_not_in_the_anchors_is_not_trusted() {
            let (own, root) = (trust_fixture("self-signed.der"), trust_fixture("root.der"));
            assert_eq!(evaluate_with_roots(&[own], &[root]), Trust::UntrustedRoot);
        }
        #[test]
        fn a_self_signed_certificate_given_as_the_anchor_is_trusted() {
            let own = trust_fixture("self-signed.der");
            assert_eq!(evaluate_with_roots(&[own.clone()], &[own]), Trust::Trusted);
        }
        #[test]
        fn an_expired_leaf_is_expired() {
            let (leaf, root) = (trust_fixture("expired.der"), trust_fixture("root.der"));
            assert_eq!(evaluate_with_roots(&[leaf], &[root]), Trust::Expired);
        }
        #[test]
        fn a_leaf_whose_issuer_is_not_anchored_is_not_trusted() {
            let leaf = trust_fixture("valid.der");
            let other = trust_fixture("self-signed.der");
            assert_eq!(evaluate_with_roots(&[leaf], &[other]), Trust::PartialChain);
        }
        #[test]
        fn the_system_store_does_not_trust_the_test_root() {
            let (leaf, root) = (trust_fixture("valid.der"), trust_fixture("root.der"));
            assert_eq!(evaluate(&[leaf, root]), Trust::UntrustedRoot);
        }
    }

    #[cfg(windows)]
    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/signature-trust").join(name)).unwrap()
    }

    /// Serves the fixtures' CRLs on 127.0.0.1:18232 until dropped (the CRL distribution point of the served and revoked leaves).
    #[cfg(windows)]
    struct CrlServer(std::sync::Arc<std::sync::atomic::AtomicBool>, std::net::SocketAddr);
    #[cfg(windows)]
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
    #[cfg(windows)]
    impl Drop for CrlServer {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
            let _ = std::net::TcpStream::connect(self.1);
        }
    }

    /// Offline revocation (#232 stage 2): a chain that ends at a trusted root and whose CRL cannot be had is "revocation unknown", not trusted and not an error: the
    /// distribution point refuses the connection (at once) or does not answer at all (a timeout, bounded as a whole by `URL_RETRIEVAL_TIMEOUT_MS`); the leaf that names
    /// no distribution point is just as unknown; a CRL that is served says trusted, or revoked when it lists the leaf. Windows only (the system's `CertGetCertificateChain`; the
    /// tests' CA is the only trusted root of a chain engine of its own).
    #[cfg(windows)]
    #[test]
    fn revocation_that_cannot_be_checked_is_unknown_and_bounded_in_time() {
        let _port = CRL_PORT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (ca, roots) = (fixture("ca.der"), [fixture("ca.der")]);
        let judge = |leaf: &str| {
            let started = crate::clock::Instant::now();
            let trust = evaluate_with_roots(&[fixture(leaf), ca.clone()], &roots);
            (trust, started.elapsed())
        };
        // A certificate that names no distribution point has nothing to look up: the system's status is "revocation unknown" without the offline bit; one whose
        // distribution point cannot be reached has the offline bit too. Both are [`Trust::RevocationUnknown`] (the chain is otherwise trusted).
        let bits = |leaf: &str| status_with_roots(&[fixture(leaf), ca.clone()], &roots).unwrap();
        assert_eq!(bits("leaf-nocrl.der"), REVOCATION_STATUS_UNKNOWN, "no distribution point");
        assert_eq!(bits("leaf-refused.der"), REVOCATION_STATUS_UNKNOWN | IS_OFFLINE_REVOCATION, "a refused connection");
        assert_eq!(judge("leaf-nocrl.der").0, Trust::RevocationUnknown);
        let (trust, took) = judge("leaf-refused.der");
        assert_eq!(trust, Trust::RevocationUnknown, "a refused connection");
        assert!(took < std::time::Duration::from_secs(3), "refused at once: {took:?}");
        let (trust, took) = judge("leaf-blackhole.der");
        eprintln!("blackhole took {took:?}");
        assert_eq!(trust, Trust::RevocationUnknown, "no answer (took {took:?})");
        // The retrieval timeout bounds the whole chain's lookups, with room for the system's own steps.
        assert!(took < std::time::Duration::from_secs(u64::from(platform::URL_RETRIEVAL_TIMEOUT_MS / 1000) + 3), "a timeout is bounded: {took:?}");
        let _server = CrlServer::start();
        assert_eq!(judge("leaf-revoked.der").0, Trust::Revoked, "the CRL lists the leaf");
        assert_eq!(judge("leaf-served.der").0, Trust::Trusted, "the CRL is served and does not list the leaf");
    }

    /// R15: TSA certificates require the `id-kp-timeStamping` EKU (`1.3.6.1.5.5.7.3.8`);
    /// a regular leaf certificate without that EKU is never called trusted as a TSA.
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    #[test]
    fn evaluate_tsa_requires_time_stamping_eku() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let ts_root = std::fs::read(root.join("test/signature/timestamp/root.der")).unwrap();
        let tsa = std::fs::read(root.join("test/signature/timestamp/tsa.der")).unwrap();
        let tsa_self = std::fs::read(root.join("test/signature/timestamp/tsa-self.der")).unwrap();
        let trust_tsa = evaluate_tsa_with_roots(&[tsa], std::slice::from_ref(&ts_root));
        assert!(matches!(trust_tsa, Trust::Trusted | Trust::RevocationUnknown), "real TSA cert chains to root: {trust_tsa:?}");
        assert_eq!(evaluate_tsa_with_roots(&[tsa_self], &[ts_root]), Trust::UntrustedRoot, "self-issued TSA is untrusted");

        // Regular leaf certificate under a trusted root WITHOUT id-kp-timeStamping EKU must NOT be trusted as a TSA.
        let ca = std::fs::read(root.join("test/fixtures/signature-trust/ca.der")).unwrap();
        let non_tsa = std::fs::read(root.join("test/fixtures/signature-trust/leaf-nocrl.der")).unwrap();
        assert_eq!(evaluate_tsa_with_roots(&[non_tsa, ca.clone()], &[ca]), Trust::Failed, "missing id-kp-timeStamping EKU");
        assert_eq!(evaluate_tsa(&[]), Trust::NotChecked);
        assert_eq!(evaluate_tsa(&[b"not a cert".to_vec()]), Trust::NotChecked);
    }

    /// Cross-platform verification of the Linux `webpki_trust` implementation (T01-T07, L01-L03).
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn webpki_trust_verifies_chain_crl_and_openssl_stores() {
        let _port = CRL_PORT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let read_fx = |p: &str| std::fs::read(root_dir.join("test").join(p)).unwrap();
        let ca = read_fx("fixtures/signature-trust/ca.der");
        let roots = [ca.clone()];

        // T02: no CDP & refused CDP -> RevocationUnknown
        assert_eq!(webpki_trust::evaluate_in(&[read_fx("fixtures/signature-trust/leaf-nocrl.der"), ca.clone()], Some(&roots)), Trust::RevocationUnknown);
        let started = crate::clock::Instant::now();
        assert_eq!(webpki_trust::evaluate_in(&[read_fx("fixtures/signature-trust/leaf-refused.der"), ca.clone()], Some(&roots)), Trust::RevocationUnknown);
        assert!(started.elapsed() < std::time::Duration::from_secs(3));

        // T04: expired, self-signed untrusted root, partial chain
        let t_root = read_fx("signature/trust/root.der");
        assert_eq!(webpki_trust::evaluate_in(&[read_fx("signature/trust/expired.der"), t_root.clone()], Some(std::slice::from_ref(&t_root))), Trust::Expired);
        assert_eq!(webpki_trust::evaluate_in(&[read_fx("signature/trust/self-signed.der")], Some(std::slice::from_ref(&t_root))), Trust::UntrustedRoot);
        assert_eq!(webpki_trust::evaluate_in(&[read_fx("signature/trust/valid.der")], Some(&[read_fx("signature/trust/self-signed.der")])), Trust::PartialChain);

        // T07: empty / malformed DER -> NotChecked
        assert_eq!(webpki_trust::evaluate_in(&[], Some(&roots)), Trust::NotChecked);
        assert_eq!(webpki_trust::evaluate_in(&[b"not a cert".to_vec()], Some(&roots)), Trust::NotChecked);

        // T01: served CRL -> Trusted, revoked CRL -> Revoked
        let _server = {
            use std::io::{Read, Write};
            let listener = std::net::TcpListener::bind("127.0.0.1:18232").expect("port 18232 is free");
            let addr = listener.local_addr().unwrap();
            let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let flag = stop.clone();
            let (plain, revoked) = (read_fx("fixtures/signature-trust/ca.crl"), read_fx("fixtures/signature-trust/ca-revoked.crl"));
            std::thread::spawn(move || {
                for conn in listener.incoming() {
                    if flag.load(std::sync::atomic::Ordering::SeqCst) {
                        break;
                    }
                    let Ok(mut conn) = conn else { continue };
                    let mut req = [0u8; 2048];
                    let n = conn.read(&mut req).unwrap_or(0);
                    let wanted = String::from_utf8_lossy(&req[..n]);
                    let body = if wanted.contains("ca-revoked.crl") { &revoked } else { &plain };
                    let _ = conn.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/pkix-crl\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).as_bytes());
                    let _ = conn.write_all(body);
                }
            });
            struct Guard(std::sync::Arc<std::sync::atomic::AtomicBool>, std::net::SocketAddr);
            impl Drop for Guard {
                fn drop(&mut self) {
                    self.0.store(true, std::sync::atomic::Ordering::SeqCst);
                    let _ = std::net::TcpStream::connect(self.1);
                }
            }
            Guard(stop, addr)
        };
        assert_eq!(webpki_trust::evaluate_in(&[read_fx("fixtures/signature-trust/leaf-served.der"), ca.clone()], Some(&roots)), Trust::Trusted);
        assert_eq!(webpki_trust::evaluate_in(&[read_fx("fixtures/signature-trust/leaf-revoked.der"), ca.clone()], Some(&roots)), Trust::Revoked);

        // L01 / L02 / L03 via SSL_CERT_FILE & SSL_CERT_DIR
        let tmp = root_dir.join("target/tmp-issue232-webpki");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let pem = |der: &[u8]| {
            let enc = ibis_formats::ibis_ooxml::base64::encode(der);
            let mut s = String::from("-----BEGIN CERTIFICATE-----\n");
            for line in enc.as_bytes().chunks(64) {
                s.push_str(std::str::from_utf8(line).unwrap());
                s.push('\n');
            }
            s + "-----END CERTIFICATE-----\n"
        };
        let before = (std::env::var_os("SSL_CERT_FILE"), std::env::var_os("SSL_CERT_DIR"));
        // L02: missing explicit store -> NotChecked
        unsafe {
            std::env::set_var("SSL_CERT_FILE", tmp.join("missing.pem"));
            std::env::set_var("SSL_CERT_DIR", tmp.join("missing-dir"));
        }
        assert_eq!(webpki_trust::evaluate(&[read_fx("fixtures/signature-trust/leaf-nocrl.der"), ca.clone()]), Trust::NotChecked);
        // L01: hashed <hash>.0 directory via SSL_CERT_DIR
        let hashed_dir = tmp.join("hashed");
        std::fs::create_dir_all(&hashed_dir).unwrap();
        std::fs::write(hashed_dir.join("1234abcd.0"), pem(&ca)).unwrap();
        unsafe {
            std::env::set_var("SSL_CERT_FILE", tmp.join("missing.pem"));
            std::env::set_var("SSL_CERT_DIR", &hashed_dir);
        }
        assert_eq!(webpki_trust::evaluate(&[read_fx("fixtures/signature-trust/leaf-nocrl.der"), ca.clone()]), Trust::RevocationUnknown);
        assert_eq!(webpki_trust::evaluate(&[read_fx("fixtures/signature-trust/leaf-served.der"), ca.clone()]), Trust::Trusted);
        // L03: TSA certificate against bundle file
        let tsa_bundle = tmp.join("tsa-root.pem");
        std::fs::write(&tsa_bundle, pem(&read_fx("signature/timestamp/root.der"))).unwrap();
        unsafe {
            std::env::set_var("SSL_CERT_FILE", &tsa_bundle);
            std::env::remove_var("SSL_CERT_DIR");
        }
        assert_eq!(webpki_trust::evaluate(&[read_fx("signature/timestamp/tsa.der")]), Trust::RevocationUnknown);
        assert_eq!(webpki_trust::evaluate(&[read_fx("signature/timestamp/tsa-self.der")]), Trust::UntrustedRoot);
        for (k, v) in [("SSL_CERT_FILE", before.0), ("SSL_CERT_DIR", before.1)] {
            match v {
                Some(val) => unsafe { std::env::set_var(k, val) },
                None => unsafe { std::env::remove_var(k) },
            }
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
