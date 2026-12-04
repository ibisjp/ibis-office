// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A thin layer over the operating system's vault for secrets such as the API keys of the AI connections (#229).
//!
//! * Windows: Credential Manager (`CredWriteW`, `CredReadW`, `CredDeleteW`; a generic credential).
//! * macOS and iOS: the Keychain (a generic password; on iOS the item is for this device, not synced: see `os`).
//! * Linux: the Secret Service (GNOME Keyring, KWallet) over D-Bus (K0127): `OpenSession` (plain), the default collection, `CreateItem`/`SearchItems`/`GetSecret`/`Delete`, the items
//!   carrying the attributes `service=ibisOffice` and `account=<account>`. Every call runs in a thread with a limit of [`linux::LIMIT`] seconds and answers `Unavailable` when
//!   there is no session bus, no service, a locked collection (no unlock dialog is asked for: the caller keeps the secret in memory) or no answer in time.
//! * Android: the Keystore through `SecretVault.java` over JNI (K0127; not yet run on a device or an emulator).
//! * Elsewhere (the browser): no vault is used; every call fails with [`SecretError::Unavailable`] and the caller keeps the
//!   secret in memory for the session only. A secret is never written to a plain file.
//!
//! The `keyring` crate is deliberately not used (the user's decision of 2026-11-25): the three calls below are all that is needed.

use std::collections::BTreeMap;
use std::sync::Mutex;

/// The service name every secret of the app is kept under.
pub const SERVICE: &str = "ibisOffice";

/// Why a secret could not be read, written or deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretError {
    /// There is no vault on this system (or it is locked, or refused): the caller keeps the secret for the session only.
    Unavailable(String),
    /// The vault takes no secret this long (the Windows Credential Manager: 2560 bytes of the UTF-16 text, `CRED_MAX_CREDENTIAL_BLOB_SIZE`): nothing was written; the caller keeps the
    /// secret for the session. The number is the length in bytes the vault would have to take.
    TooLong(usize),
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(why) => write!(f, "the vault is not available: {why}"),
            Self::TooLong(bytes) => write!(f, "the secret is too long for the vault ({bytes} bytes)"),
        }
    }
}

impl std::error::Error for SecretError {}

/// A place that keeps secrets by an account name (under [`SERVICE`]).
pub trait SecretStore: Send + Sync {
    /// Keep `secret` under `account`, replacing what was there.
    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError>;
    /// The secret under `account`: `Ok(None)` when there is none.
    fn get(&self, account: &str) -> Result<Option<String>, SecretError>;
    /// Forget the secret under `account` (no error when there was none).
    fn delete(&self, account: &str) -> Result<(), SecretError>;
}

/// The operating system's vault.
pub struct OsStore;

/// A vault in memory (the tests).
#[derive(Default)]
pub struct MemoryStore {
    entries: Mutex<BTreeMap<String, String>>,
    /// Every call fails as `Unavailable` (a locked keychain, a system with no Secret Service).
    unavailable: bool,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// A vault that cannot be used.
    pub fn unavailable() -> Self {
        Self { entries: Mutex::default(), unavailable: true }
    }

    /// The accounts that hold a secret, sorted.
    pub fn accounts(&self) -> Vec<String> {
        self.entries.lock().map(|e| e.keys().cloned().collect()).unwrap_or_default()
    }

    fn check(&self) -> Result<(), SecretError> {
        if self.unavailable { Err(SecretError::Unavailable("memory store marked unavailable".into())) } else { Ok(()) }
    }
}

impl SecretStore for MemoryStore {
    fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
        self.check()?;
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(account.to_string(), secret.to_string());
        }
        Ok(())
    }

    fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
        self.check()?;
        Ok(self.entries.lock().ok().and_then(|e| e.get(account).cloned()))
    }

    fn delete(&self, account: &str) -> Result<(), SecretError> {
        self.check()?;
        if let Ok(mut entries) = self.entries.lock() {
            entries.remove(account);
        }
        Ok(())
    }
}

#[cfg(windows)]
mod os {
    use super::{SERVICE, SecretError, SecretStore};
    use windows::Win32::Foundation::ERROR_NOT_FOUND;
    use windows::Win32::Security::Credentials::{CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW};
    use windows::core::{PCWSTR, PWSTR};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The target name of the credential (`ibisOffice/<account>`).
    fn target(account: &str) -> Vec<u16> {
        wide(&format!("{SERVICE}/{account}"))
    }

    fn unavailable(error: windows::core::Error) -> SecretError {
        SecretError::Unavailable(format!("Credential Manager: 0x{:08x}", error.code().0 as u32))
    }

    impl SecretStore for super::OsStore {
        fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
            let mut target = target(account);
            let mut user = wide(SERVICE);
            // The secret goes in as UTF-16 bytes (what the Credential Manager's own tools show as the password).
            let blob: Vec<u8> = secret.encode_utf16().flat_map(|unit| unit.to_le_bytes()).collect();
            // `CRED_MAX_CREDENTIAL_BLOB_SIZE` (5 * 512): more is refused with an RPC error that says nothing; say what it is.
            if blob.len() > 2560 {
                return Err(SecretError::TooLong(blob.len()));
            }
            let credential = CREDENTIALW {
                Flags: CRED_FLAGS(0),
                Type: CRED_TYPE_GENERIC,
                TargetName: PWSTR(target.as_mut_ptr()),
                CredentialBlobSize: blob.len() as u32,
                CredentialBlob: blob.as_ptr() as *mut u8,
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                UserName: PWSTR(user.as_mut_ptr()),
                ..Default::default()
            };
            // SAFETY: `credential` points at buffers that live through the call; the API copies what it keeps.
            unsafe { CredWriteW(&credential, 0) }.map_err(unavailable)
        }

        fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
            let target = target(account);
            let mut found: *mut CREDENTIALW = std::ptr::null_mut();
            // SAFETY: `found` receives a credential the API allocates; it is freed with `CredFree` below.
            let read = unsafe { CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut found) };
            match read {
                Ok(()) => {
                    // SAFETY: on success `found` points at a valid credential whose blob is `CredentialBlobSize` bytes.
                    let secret = unsafe {
                        let credential = &*found;
                        let bytes: &[u8] = if credential.CredentialBlob.is_null() { &[] } else { std::slice::from_raw_parts(credential.CredentialBlob, credential.CredentialBlobSize as usize) };
                        let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
                        String::from_utf16_lossy(&units)
                    };
                    // SAFETY: allocated by `CredReadW`.
                    unsafe { CredFree(found as *const _) };
                    Ok(Some(secret))
                }
                Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => Ok(None),
                Err(error) => Err(unavailable(error)),
            }
        }

        fn delete(&self, account: &str) -> Result<(), SecretError> {
            let target = target(account);
            // SAFETY: `target` is a NUL-terminated wide string that lives through the call.
            match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
                Ok(()) => Ok(()),
                Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
                Err(error) => Err(unavailable(error)),
            }
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod os {
    use super::{SERVICE, SecretError, SecretStore};
    use security_framework::passwords::{delete_generic_password, get_generic_password, set_generic_password};

    /// `errSecItemNotFound`.
    const NOT_FOUND: i32 = -25300;

    fn unavailable(error: security_framework::base::Error) -> SecretError {
        SecretError::Unavailable(format!("Keychain: {}", error.code()))
    }

    impl SecretStore for super::OsStore {
        fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
            set_generic_password(SERVICE, account, secret.as_bytes()).map_err(unavailable)
        }

        fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
            match get_generic_password(SERVICE, account) {
                Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
                Err(error) if error.code() == NOT_FOUND => Ok(None),
                Err(error) => Err(unavailable(error)),
            }
        }

        fn delete(&self, account: &str) -> Result<(), SecretError> {
            match delete_generic_password(SERVICE, account) {
                Ok(()) => Ok(()),
                Err(error) if error.code() == NOT_FOUND => Ok(()),
                Err(error) => Err(unavailable(error)),
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "linux")]
mod os {
    use super::{SecretError, SecretStore};

    impl SecretStore for super::OsStore {
        fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
            super::linux::set(account, secret)
        }
        fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
            super::linux::get(account)
        }
        fn delete(&self, account: &str) -> Result<(), SecretError> {
            super::linux::delete(account)
        }
    }
}

#[cfg(target_os = "android")]
pub mod android;

#[cfg(target_os = "android")]
mod os {
    use super::{SecretError, SecretStore};

    impl SecretStore for super::OsStore {
        fn set(&self, account: &str, secret: &str) -> Result<(), SecretError> {
            super::android::set(account, secret)
        }
        fn get(&self, account: &str) -> Result<Option<String>, SecretError> {
            super::android::get(account)
        }
        fn delete(&self, account: &str) -> Result<(), SecretError> {
            super::android::delete(account)
        }
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "ios", target_os = "linux", target_os = "android")))]
mod os {
    use super::{SecretError, SecretStore};

    impl SecretStore for super::OsStore {
        fn set(&self, _account: &str, _secret: &str) -> Result<(), SecretError> {
            Err(SecretError::Unavailable("no vault on this system".into()))
        }
        fn get(&self, _account: &str) -> Result<Option<String>, SecretError> {
            Err(SecretError::Unavailable("no vault on this system".into()))
        }
        fn delete(&self, _account: &str) -> Result<(), SecretError> {
            Err(SecretError::Unavailable("no vault on this system".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_store_keeps_replaces_and_forgets() {
        let store = MemoryStore::new();
        assert_eq!(store.get("a"), Ok(None));
        store.set("a", "one").unwrap();
        store.set("a", "two").unwrap();
        assert_eq!(store.get("a"), Ok(Some("two".to_string())));
        store.delete("a").unwrap();
        store.delete("a").unwrap();
        assert_eq!(store.get("a"), Ok(None));
    }

    #[test]
    fn an_unavailable_store_fails_every_call() {
        let store = MemoryStore::unavailable();
        assert!(store.set("a", "x").is_err());
        assert!(store.get("a").is_err());
        assert!(store.delete("a").is_err());
    }

    /// The real vault, with an account of its own (removed at the end). Only on the systems that have one.
    #[test]
    #[cfg(any(windows, target_os = "macos", target_os = "linux", target_os = "ios", target_os = "android"))]
    fn the_os_vault_round_trips_a_secret() {
        let account = format!("test-{}-{}", std::process::id(), line!());
        let secret = "sk-test-日本語-0123456789";
        let store = OsStore;
        // A system with no vault running (a Linux with no Secret Service, a CI machine) is skipped, not failed.
        if let Err(SecretError::Unavailable(why)) = store.set(&account, secret) {
            eprintln!("no vault here, skipped: {why}");
            return;
        }
        assert_eq!(store.get(&account).unwrap().as_deref(), Some(secret));
        store.set(&account, "second").unwrap();
        assert_eq!(store.get(&account).unwrap().as_deref(), Some("second"));
        store.delete(&account).unwrap();
        assert_eq!(store.get(&account).unwrap(), None);
        store.delete(&account).unwrap();
    }

    /// K0127 S5 S8: awkward values (Japanese, emoji, line breaks, quotes, one character, 4 KB, 64 KB) come back as they went, and another account is not touched. Skipped without a vault.
    #[test]
    #[cfg(any(windows, target_os = "macos", target_os = "linux", target_os = "ios", target_os = "android"))]
    fn the_os_vault_round_trips_awkward_secrets() {
        let store = OsStore;
        let account = format!("test-awkward-{}", std::process::id());
        let other = format!("test-other-{}", std::process::id());
        if let Err(SecretError::Unavailable(why)) = store.set(&other, "keep") {
            eprintln!("no vault here, skipped: {why}");
            return;
        }
        for secret in ["日本語のキー", "sk-🙂-key", "line1
line2	tab \"quoted\" 'single'", "x"] {
            store.set(&account, secret).unwrap();
            assert_eq!(store.get(&account).unwrap().as_deref(), Some(secret), "{} bytes", secret.len());
        }
        // Long ones (4 KB, 64 KB): a vault that takes them gives them back whole; one with a limit (Windows) says `TooLong` and writes nothing.
        let (long4, long64) = ("k".repeat(4096), "日".repeat(64 * 1024 / 3));
        for secret in [long4.as_str(), long64.as_str()] {
            match store.set(&account, secret) {
                Ok(()) => assert_eq!(store.get(&account).unwrap().as_deref(), Some(secret), "{} bytes", secret.len()),
                Err(SecretError::TooLong(_)) => assert_eq!(store.get(&account).unwrap().as_deref(), Some("x"), "nothing was written"),
                Err(other) => panic!("{other}"),
            }
        }
        store.delete(&account).unwrap();
        assert_eq!(store.get(&other).unwrap().as_deref(), Some("keep"), "the other account is not touched");
        store.delete(&other).unwrap();
    }
}
