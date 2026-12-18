// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The allocator of the Quick Look process (K0068 Q6, K0276): a block of `BIG` bytes or more is its own mapping of the system's pages (`mmap`), given back with
//! `munmap` the moment it is freed; every smaller block is the system allocator's.
//!
//! Why: the system allocator keeps the big blocks it was given back (its cache of large blocks and the empty regions of its small blocks) as dirty pages for the
//! next request, and `malloc_zone_pressure_relief` does not return them (macOS 26, measured with vmmap after the relief: `MALLOC_LARGE (empty)` 11–14 MB and
//! `MALLOC_SMALL (empty)` 10–11 MB still dirty). They count in the footprint, which is what an extension's limit is held against, so a drawing with a high
//! transient peak (a Markdown file on one tall page) left its peak behind. A mapping of its own goes back to the system whole.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The bytes the process's blocks hold now, and the most they held since `mark` (every block, big and small).
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

/// What the blocks held at their most since the last `mark`, above what they hold now: the memory a drawing used on its way and has given back. The system allocator
/// kept that in the footprint, and the memory guard (`ibis_ooxml::memory_guard::Meter`) reads what a part took from the footprint after it; with the big blocks given
/// back it is counted here instead, so the guard still sees the part's peak (`left_now`).
pub(crate) fn given_back_since_mark() -> u64 {
    PEAK.load(Ordering::Relaxed).saturating_sub(LIVE.load(Ordering::Relaxed)) as u64
}

/// From now on the peak is counted from what is held now (the guard's `relieve`: what was given back is no longer the process's).
pub(crate) fn mark() {
    PEAK.store(LIVE.load(Ordering::Relaxed), Ordering::Relaxed);
}

fn took(bytes: usize) {
    let now = LIVE.fetch_add(bytes, Ordering::Relaxed) + bytes;
    PEAK.fetch_max(now, Ordering::Relaxed);
}

fn gave(bytes: usize) {
    LIVE.fetch_sub(bytes, Ordering::Relaxed);
}

/// The size from which a block is a mapping of its own: where the system allocator's large blocks begin. libmalloc (magazine_malloc, `LARGE_THRESHOLD_LARGEMEM`
/// = 127 KB on a machine of 1 GB or more) serves a block above that from its large allocator, whose freed blocks are the cache that stayed; the blocks below stay
/// in its tiny and small regions as before. Not a measured number: the allocator's own border, rounded up to the next 1 KB step.
const BIG: usize = 128 * 1024;

pub(crate) struct BigBlocks;

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod pages {
    use std::ffi::c_void;
    unsafe extern "C" {
        fn mmap(addr: *mut c_void, len: usize, prot: i32, flags: i32, fd: i32, offset: i64) -> *mut c_void;
        fn munmap(addr: *mut c_void, len: usize) -> i32;
    }
    // <sys/mman.h> on Darwin.
    const PROT_READ: i32 = 0x01;
    const PROT_WRITE: i32 = 0x02;
    const MAP_PRIVATE: i32 = 0x0002;
    const MAP_ANON: i32 = 0x1000;
    const MAP_FAILED: *mut c_void = !0usize as *mut c_void;

    /// Fresh zeroed pages of at least `len` bytes, or null.
    pub(super) fn map(len: usize) -> *mut u8 {
        let p = unsafe { mmap(std::ptr::null_mut(), len, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0) };
        if p == MAP_FAILED { std::ptr::null_mut() } else { p.cast() }
    }

    pub(super) fn unmap(p: *mut u8, len: usize) {
        unsafe { munmap(p.cast(), len) };
    }

    unsafe extern "C" {
        // <mach/vm_map.h>, <mach/mach_init.h>, <unistd.h>.
        fn vm_copy(target_task: u32, source_address: usize, size: usize, dest_address: usize) -> i32;
        static mach_task_self_: u32;
        fn getpagesize() -> i32;
    }

    /// The first `len` bytes of the mapping at `from` into the mapping at `to` (at least as long), by the virtual memory system: the pages are shared until one
    /// side writes them (copy on write), so a block that grows does not have its old and its new pages in memory at once. libmalloc moves its own large blocks
    /// the same way when they grow (`vm_copy` in its large realloc). False when the system refused: the caller copies the bytes itself.
    pub(super) fn copy(from: *const u8, to: *mut u8, len: usize) -> bool {
        let page = unsafe { getpagesize() } as usize;
        // Whole pages: a mapping is whole pages, so the rounded length is still inside both.
        let whole = len.div_ceil(page) * page;
        unsafe { vm_copy(mach_task_self_, from as usize, whole, to as usize) == 0 }
    }

    /// The alignment a mapping always has (a page: 16 KB on Apple silicon, 4 KB elsewhere; 4 KB is the smaller of the two, enough for any `Layout` up to it).
    pub(super) const ALIGN: usize = 4096;
}

impl BigBlocks {
    fn is_big(layout: Layout) -> bool {
        layout.size() >= BIG && layout.align() <= pages::ALIGN
    }
}

impl BigBlocks {
    unsafe fn take(&self, layout: Layout, zeroed: bool) -> *mut u8 {
        // A mapping's pages are zero already.
        let p = if Self::is_big(layout) {
            pages::map(layout.size())
        } else if zeroed {
            unsafe { System.alloc_zeroed(layout) }
        } else {
            unsafe { System.alloc(layout) }
        };
        if !p.is_null() {
            took(layout.size());
        }
        p
    }
}

unsafe impl GlobalAlloc for BigBlocks {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        unsafe { self.take(layout, false) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        unsafe { self.take(layout, true) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if Self::is_big(layout) { pages::unmap(ptr, layout.size()) } else { unsafe { System.dealloc(ptr, layout) } }
        gave(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_layout = unsafe { Layout::from_size_align_unchecked(new_size, layout.align()) };
        let (was_big, is_big) = (Self::is_big(layout), Self::is_big(new_layout));
        if !was_big && !is_big {
            let p = unsafe { System.realloc(ptr, layout, new_size) };
            if !p.is_null() {
                took(new_size);
                gave(layout.size());
            }
            return p;
        }
        // Into or out of a mapping, or from one mapping to another: a new block, the bytes copied, the old one given back. From one mapping to another the pages
        // are moved by the virtual memory system (`pages::copy`), not written twice.
        let new = unsafe { self.alloc(new_layout) };
        if !new.is_null() {
            let len = layout.size().min(new_size);
            unsafe {
                if !(was_big && is_big && pages::copy(ptr, new, len)) {
                    std::ptr::copy_nonoverlapping(ptr, new, len);
                }
                self.dealloc(ptr, layout);
            }
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(p: *mut u8, n: usize) {
        for i in 0..n {
            unsafe { *p.add(i) = (i % 251) as u8 };
        }
    }

    fn kept(p: *mut u8, n: usize) -> bool {
        (0..n).all(|i| unsafe { *p.add(i) } == (i % 251) as u8)
    }

    /// realloc across the border keeps the bytes both ways (small to big, big to bigger, big to small), and a big block is a mapping of its own.
    #[test]
    fn the_bytes_move_with_the_block_across_the_border() {
        let a = BigBlocks;
        unsafe {
            let small = Layout::from_size_align(1000, 8).unwrap();
            let p = a.alloc(small);
            fill(p, 1000);
            let p = a.realloc(p, small, 3 * BIG);
            assert!(!p.is_null() && kept(p, 1000));
            assert_eq!(p as usize % pages::ALIGN, 0, "a big block starts a page");
            let big = Layout::from_size_align(3 * BIG, 8).unwrap();
            fill(p, 3 * BIG);
            let p = a.realloc(p, big, 5 * BIG);
            assert!(!p.is_null() && kept(p, 3 * BIG));
            let bigger = Layout::from_size_align(5 * BIG, 8).unwrap();
            let p = a.realloc(p, bigger, 500);
            assert!(!p.is_null() && kept(p, 500));
            a.dealloc(p, Layout::from_size_align(500, 8).unwrap());
            // Just under and at the border.
            for n in [BIG - 1, BIG] {
                let l = Layout::from_size_align(n, 1).unwrap();
                let p = a.alloc(l);
                fill(p, n);
                assert!(kept(p, n));
                a.dealloc(p, l);
            }
        }
    }

    /// A big zeroed block is zero; so is one taken again after a big block was written and freed (fresh pages, not the old ones).
    #[test]
    fn zeroed_blocks_are_zero() {
        let a = BigBlocks;
        let big = Layout::from_size_align(2 * BIG, 16).unwrap();
        unsafe {
            let p = a.alloc(big);
            fill(p, 2 * BIG);
            a.dealloc(p, big);
            let z = a.alloc_zeroed(big);
            assert!((0..2 * BIG).all(|i| *z.add(i) == 0));
            a.dealloc(z, big);
            let small = Layout::from_size_align(64, 8).unwrap();
            let z = a.alloc_zeroed(small);
            assert!((0..64).all(|i| *z.add(i) == 0));
            a.dealloc(z, small);
        }
    }

    /// The smallest sizes go to the system allocator and work as before.
    #[test]
    fn the_smallest_blocks() {
        let a = BigBlocks;
        unsafe {
            for n in [1, 2, 7, 8, 16] {
                let l = Layout::from_size_align(n, 1).unwrap();
                let p = a.alloc(l);
                assert!(!p.is_null());
                fill(p, n);
                let p = a.realloc(p, l, n + 1);
                assert!(kept(p, n));
                a.dealloc(p, Layout::from_size_align(n + 1, 1).unwrap());
            }
        }
    }

    /// An alignment above a page's is not what a mapping promises: such a block, big or not, is the system allocator's, and aligned as asked.
    #[test]
    fn an_alignment_above_a_page() {
        let a = BigBlocks;
        for align in [8192usize, 65536] {
            for size in [100, 3 * BIG] {
                let l = Layout::from_size_align(size, align).unwrap();
                assert!(!BigBlocks::is_big(l));
                unsafe {
                    let p = a.alloc(l);
                    assert!(!p.is_null());
                    assert_eq!(p as usize % align, 0, "size {size}, align {align}");
                    fill(p, size);
                    let p = a.realloc(p, l, size + BIG);
                    assert_eq!(p as usize % align, 0);
                    assert!(kept(p, size));
                    a.dealloc(p, Layout::from_size_align(size + BIG, align).unwrap());
                }
            }
        }
    }

    /// When the system has no pages to give, the allocator says so with null (Rust's `handle_alloc_error` then decides), and realloc leaves the old block as it was.
    #[test]
    fn no_pages_is_null() {
        let a = BigBlocks;
        let huge = Layout::from_size_align(isize::MAX as usize - pages::ALIGN, 8).unwrap();
        unsafe {
            assert!(a.alloc(huge).is_null());
            assert!(a.alloc_zeroed(huge).is_null());
            let l = Layout::from_size_align(2 * BIG, 8).unwrap();
            let p = a.alloc(l);
            fill(p, 2 * BIG);
            assert!(a.realloc(p, l, huge.size()).is_null());
            assert!(kept(p, 2 * BIG), "the old block is untouched");
            a.dealloc(p, l);
        }
    }
}
