// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Per-user trust store for macro-enabled Excel workbooks (`app_data/ibisOffice/vba-trust-v1/`,
//! GitHub issue #252 decision D5, test T19).
//!
//! A workbook is trusted only when BOTH its exact absolute path (SHA-256 filename) AND the exact
//! SHA-256 digest of the opened OOXML package (`Source::source_sha256()`) match a stored record.
//! Any 1-byte modification, copy to another path, relative path, or manual revocation invalidates
//! trust immediately.

use std::path::{Path, PathBuf};

use ibis_formats::Source;
use sha2::{Digest, Sha256};

/// Compute the 64-character lowercase hex SHA-256 digest of a [`Source`]'s raw package bytes.
pub fn source_digest_hex(source: &Source) -> String {
    digest_hex(&source.source_sha256())
}

/// Format a 32-byte SHA-256 digest as 64 lowercase hex characters.
pub fn digest_hex(bytes: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Directory storing per-workbook trust records (`<app_data>/ibisOffice/vba-trust-v1`).
pub fn trust_store_dir() -> Option<PathBuf> {
    #[cfg(not(target_family = "wasm"))]
    {
        Some(
            ibis_office_base::app_data::base()?
                .join("ibisOffice")
                .join("vba-trust-v1"),
        )
    }
    #[cfg(target_family = "wasm")]
    {
        None
    }
}

/// Map an absolute workbook path to its trust record filename inside `directory`.
/// Returns `None` for any relative path (T19: relative paths are never trusted).
pub fn record_path(directory: &Path, path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let hashed = Sha256::digest(path.as_os_str().as_encoded_bytes());
    let mut name = String::with_capacity(64);
    for b in hashed {
        use std::fmt::Write;
        let _ = write!(&mut name, "{b:02x}");
    }
    Some(directory.join(name))
}

/// Return true if `(path, source)` matches a valid trust record in the user's trust store.
pub fn recognizes(path: &Path, source: &Source) -> bool {
    let Some(dir) = trust_store_dir() else {
        return false;
    };
    recognizes_in(&dir, path, &source_digest_hex(source))
}

/// Check whether a filename inside `vba-trust-v1/` is a 64-char lowercase hex SHA-256 record name.
#[cfg(not(target_family = "wasm"))]
fn is_valid_record_name(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// Check trust in an explicit directory (also used by T19 unit tests).
pub fn recognizes_in(directory: &Path, path: &Path, expected_digest_hex: &str) -> bool {
    if expected_digest_hex.len() != 64 {
        return false;
    }
    let Some(record) = record_path(directory, path) else {
        return false;
    };
    #[cfg(not(target_family = "wasm"))]
    {
        // Reject symlinks/reparse points so a symlink in the trust store cannot read arbitrary files, and anything that is not as long as a digest without reading it.
        if !std::fs::symlink_metadata(&record).is_ok_and(|m| m.is_file() && !m.file_type().is_symlink() && m.len() == 64) {
            return false;
        }
        // What the disk has now and nothing else: a record that cannot be read, or is not the digest to the byte, is no trust. (`kept_file::read`, unlike `read_text`, never answers with
        // what was read before.)
        matches!(ibis_office_base::kept_file::read(&record), Ok(Some(stored)) if stored == expected_digest_hex.as_bytes())
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = record;
        false
    }
}

/// Persist trust for `(path, source)` in the user's trust store.
pub fn remember(path: &Path, source: &Source) -> bool {
    let Some(dir) = trust_store_dir() else {
        return false;
    };
    remember_in(&dir, path, &source_digest_hex(source)).is_ok()
}

/// Persist trust in an explicit directory atomically.
pub fn remember_in(directory: &Path, path: &Path, digest: &str) -> std::io::Result<()> {
    if digest.len() != 64 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "digest must be 64 hex characters",
        ));
    }
    let record = record_path(directory, path).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "trusted workbook path must be absolute",
        )
    })?;
    #[cfg(not(target_family = "wasm"))]
    {
        // (A link put in the record's place would have the digest written to the file it leads to.)
        if std::fs::symlink_metadata(&record).is_ok_and(|m| m.file_type().is_symlink()) {
            std::fs::remove_file(&record)?;
        }
        // Whole or not at all; a record that cannot be written is an error now, not a trust that comes later (`kept_file::change` would wait).
        ibis_office_base::kept_file::write(&record, digest.as_bytes())
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = record;
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "trust store unavailable on wasm",
        ))
    }
}

/// Revoke trust for a single workbook path in the user's trust store.
pub fn forget(path: &Path) -> bool {
    let Some(dir) = trust_store_dir() else {
        return false;
    };
    forget_in(&dir, path)
}

/// Revoke trust for a single workbook path in an explicit directory.
pub fn forget_in(directory: &Path, path: &Path) -> bool {
    let Some(record) = record_path(directory, path) else {
        return false;
    };
    #[cfg(not(target_family = "wasm"))]
    {
        match std::fs::remove_file(record) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(_) => false,
        }
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = record;
        false
    }
}

/// Revoke ALL trusted macro workbook records (Settings > Trust Center, decision D5).
/// Returns the number of removed trust records.
pub fn forget_all() -> usize {
    let Some(dir) = trust_store_dir() else {
        return 0;
    };
    forget_all_in(&dir)
}

/// Revoke all trust records inside an explicit directory.
pub fn forget_all_in(directory: &Path) -> usize {
    #[cfg(not(target_family = "wasm"))]
    {
        let Ok(entries) = std::fs::read_dir(directory) else {
            return 0;
        };
        let mut removed = 0usize;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        removed
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = directory;
        0
    }
}

/// Count currently stored trusted macro workbook records.
pub fn trusted_count() -> usize {
    let Some(dir) = trust_store_dir() else {
        return 0;
    };
    #[cfg(not(target_family = "wasm"))]
    {
        std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| {
                        let p = e.path();
                        is_valid_record_name(&e.file_name())
                            && std::fs::symlink_metadata(&p)
                                .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
                    })
                    .count()
            })
            .unwrap_or(0)
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = dir;
        0
    }
}
