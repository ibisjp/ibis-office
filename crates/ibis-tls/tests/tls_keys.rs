// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K01 and K10 (tasks/doc/test-design/android-tls-keys.md): the pthread keys that are left.
//!
//! No test harness: its threads touch the standard library's own values at any time, and on Android each takes a key.

#[cfg(not(unix))]
fn main() {}

#[cfg(unix)]
mod common;

#[cfg(unix)]
#[allow(dead_code)]
mod one_way {
    use ibis_tls::one_key::LocalKey as Key;
    use ibis_tls::one_key_thread_local as tls;
    include!("common/cases.rs");
}

#[cfg(unix)]
fn main() {
    // Whatever printing and the first count touch is touched before.
    println!("test tls_k10_the_limit_of_this_device ... ok ({} keys left in a bare process)", common::keys_left());
    let (none, one, all) = (one_way::keys_after(0), one_way::keys_after(1), one_way::keys_after(300));
    assert_eq!((none - one, one - all), (1, 0), "{none} left, {one} after one static, {all} after 300");
    println!("test tls_k01_keys_do_not_grow_with_statics ... ok ({none} left, {one} after one static, {all} after 300)");
}
