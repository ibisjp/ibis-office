// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! P01: every way of building × type × drop × thread × use, with both macros (tasks/doc/test-design/android-tls-keys.md, 3). All the
//! combinations rather than pairs: they are few. `LocalKey`'s own operations are for `Cell` and `RefCell` only, so a bare value has none.
//!
//! No test harness: one of the threads is the process's first, which a harness does not give.

#[cfg(not(unix))]
fn main() {}

#[cfg(unix)]
mod common;

#[cfg(unix)]
fn main() {
    let std = std_way::all();
    let one = one_way::all();
    // 2 ways of building × (3 types × 2 uses + 2 types × 1 use) × 2 drops × 3 threads.
    assert_eq!(std.len(), 96);
    for (s, o) in std.iter().zip(&one) {
        assert_eq!(s, o);
    }
    println!("test tls_p01_pairs ... ok ({} combinations)", std.len());
}

#[cfg(unix)]
mod std_way {
    use std::thread_local as tls;
    include!("common/pairs.rs");
}

#[cfg(unix)]
mod one_way {
    use ibis_tls::one_key_thread_local as tls;
    include!("common/pairs.rs");
}
