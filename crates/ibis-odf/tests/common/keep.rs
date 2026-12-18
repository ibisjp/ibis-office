// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The files of the tests of #249, for Office to open.

/// With `IBIS_ODF_KEEP=<folder>` the file a test reads and the file this crate writes of it stay there, for Office to open (T13 and T24 of the design):
/// `<test>-<number>-read` and `<test>-<number>-written`.
pub fn keep(extension: &str, read: &[u8], written: impl FnOnce() -> Vec<u8>) {
    static NUMBER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let Some(folder) = std::env::var_os("IBIS_ODF_KEEP").map(std::path::PathBuf::from) else { return };
    let number = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let test = std::thread::current().name().unwrap_or("test").to_string();
    std::fs::write(folder.join(format!("{test}-{number:02}-read.{extension}")), read).unwrap();
    std::fs::write(folder.join(format!("{test}-{number:02}-written.{extension}")), written()).unwrap();
}
