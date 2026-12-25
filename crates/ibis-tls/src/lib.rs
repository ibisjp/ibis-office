// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! `thread_local!` for ibisOffice. Write `ibis_tls::thread_local! { … }`; it is used as the standard library's is.
//!
//! On Android the standard library takes one pthread key for each static the first time it is touched and never gives it back
//! (`library/std/src/sys/thread_local/os.rs`), and a process has 128 of them (`PTHREAD_KEYS_MAX`). ibisOffice has more statics than that,
//! so the app ended with "out of TLS keys" after a few minutes of use. There, all the statics written with this macro share one key
//! ([`one_key`]). On the other systems this is `std::thread_local!` itself.

#[cfg(unix)]
pub mod one_key;

#[cfg(any(target_os = "android", all(unix, feature = "one-key")))]
pub use crate::one_key_thread_local as thread_local;

#[cfg(not(any(target_os = "android", all(unix, feature = "one-key"))))]
pub use std::thread_local;
