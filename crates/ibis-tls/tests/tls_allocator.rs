// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! U09: a global allocator that counts with a thread-local value (as the tests of ibis-formats do). In a program of its own: there is one
//! global allocator.
#![cfg(unix)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

ibis_tls::one_key_thread_local! {
    static HELD: Cell<usize> = Cell::new(0);
    static TIMES: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: hands everything to the system's.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = HELD.try_with(|h| h.set(h.get() + layout.size()));
        let _ = TIMES.try_with(|t| t.set(t.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        let _ = HELD.try_with(|h| h.set(h.get().wrapping_sub(layout.size())));
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn tls_u09_from_the_allocator() {
    std::thread::spawn(|| {
        let before = (HELD.with(Cell::get), TIMES.with(Cell::get));
        let v = std::hint::black_box(vec![0u8; 12345]);
        assert_eq!((HELD.with(Cell::get) - before.0, TIMES.with(Cell::get) - before.1), (12345, 1));
        drop(v);
        assert_eq!(HELD.with(Cell::get), before.0);
    })
    .join()
    .unwrap();
}
