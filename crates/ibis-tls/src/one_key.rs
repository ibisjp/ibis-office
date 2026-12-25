// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Thread-local values that share one pthread key.
//!
//! Each static has a number, given the first time any thread touches it. Each thread has a table under the one key, and the static's value is
//! at its number there. A value is allocated by itself, so its address stays when the table grows.
//!
//! What a static does is what the standard library's does on Android (one key each): a value is built at the thread's first touch and dropped
//! once when the thread ends; while it is dropped, touching it is an error; after that, touching it builds a new one, and the rounds of dropping
//! are repeated up to `PTHREAD_DESTRUCTOR_ITERATIONS` times.
//!
//! # Why the unsafe code is right
//!
//! 1. *One thread.* A [`Table`] is reached only through `pthread_getspecific`, so only its own thread sees it. Nothing in it is locked or atomic.
//!    ([`LocalKey`] and [`Slot`] are shared by all threads and hold no value.)
//! 2. *A number is one type.* A [`Slot<T>`] has one number for good, no other slot gets it ([`NEXT_ID`] only goes up), and only the slot writes the
//!    entry of its number. So the pointer at that number is a `Boxed<T>` of the same `T`, and `drop` beside it is the one for `T`.
//! 3. *A value does not move.* It is in memory of its own. The table grows by copying the pointers, not the values, so a `&T` given to a `with`
//!    stays good while other statics are touched for the first time inside it.
//! 4. *A value outlives its borrows.* `with` lends `&T` to a closure that must be good for any lifetime, so the borrow ends with the call. A value is
//!    dropped in two places only: when its thread ends (no `with` of the thread is running), and in [`Slot::build`] when an initializer has touched
//!    its own static (that inner `with` has ended; the initializer's own code is over).
//! 5. *No reference to the table is alive while a caller's code runs* (an initializer, a `with`, a `Drop`): all of these may touch other statics,
//!    which may make the table grow and free the old entries. The table is only read and written through raw pointers, one step at a time, and is
//!    asked for again after each such call.
//! 6. *A value is dropped once.* Its entry is [`DROPPING`] before its `drop` runs, and null after it; the pointer is not read again. While it is
//!    `DROPPING`, touching it is an error and not a second value.

use std::alloc::{GlobalAlloc, Layout, System, handle_alloc_error};
use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::AccessError;

/// `PTHREAD_DESTRUCTOR_ITERATIONS` of Bionic and of macOS.
const ROUNDS: usize = 4;
/// The table's first size, in entries.
const FIRST_LEN: usize = 32;
/// In an entry: the value is being dropped.
const DROPPING: *mut u8 = ptr::without_provenance_mut(1);

/// The one key, plus one (0: not made yet).
static KEY: AtomicUsize = AtomicUsize::new(0);
/// The number the next static gets. 0 is not given: it means a static has none yet.
static NEXT_ID: AtomicUsize = AtomicUsize::new(1);

#[derive(Clone, Copy)]
struct Entry {
    /// Null: no value. [`DROPPING`]: being dropped. Otherwise a `Boxed<T>`.
    value: *mut u8,
    drop: unsafe fn(*mut u8),
}

unsafe fn drop_nothing(_: *mut u8) {}

/// One thread's values. Only its thread uses it.
struct Table {
    len: usize,
    entries: *mut Entry,
}

/// The value with a byte after it: a type of size 0 is allocated too.
#[repr(C)]
struct Boxed<T> {
    value: T,
    _never_empty: u8,
}

/// Memory from the system: a global allocator may itself use thread-local values.
fn allocate(layout: Layout) -> *mut u8 {
    // SAFETY: every caller's layout has a size (`Boxed`, `Table`, at least one `Entry`).
    let memory = unsafe { System.alloc(layout) };
    if memory.is_null() {
        handle_alloc_error(layout);
    }
    memory
}

fn entries_layout(len: usize) -> Layout {
    Layout::array::<Entry>(len).expect("the table of thread-local values is small")
}

#[cold]
fn make_key() -> libc::pthread_key_t {
    let mut key: libc::pthread_key_t = 0;
    // SAFETY: `key` is a place for the key; `drop_table` takes what is stored under it.
    let made = unsafe { libc::pthread_key_create(&mut key, Some(drop_table)) };
    if made != 0 {
        eprintln!("ibis-tls: no pthread key is left (error {made})");
        std::process::abort();
    }
    match KEY.compare_exchange(0, (key as usize).wrapping_add(1), Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => key,
        Err(first) => {
            // SAFETY: made above, and nothing was stored under it.
            unsafe { libc::pthread_key_delete(key) };
            first.wrapping_sub(1) as libc::pthread_key_t
        }
    }
}

#[inline]
fn key() -> libc::pthread_key_t {
    match KEY.load(Ordering::Acquire) {
        0 => make_key(),
        made => made.wrapping_sub(1) as libc::pthread_key_t,
    }
}

/// This thread's table; null when it has none.
#[inline]
fn table() -> *mut Table {
    // SAFETY: the key is made (never deleted), and only `store_table` stores under it: a `Table` or null.
    unsafe { libc::pthread_getspecific(key()) }.cast()
}

fn store_table(table: *mut Table) {
    // SAFETY: the key is made, and its destructor (`drop_table`) takes a table; the system does not call it for null.
    let stored = unsafe { libc::pthread_setspecific(key(), table.cast_const().cast()) };
    if stored != 0 {
        eprintln!("ibis-tls: a thread's values cannot be kept (error {stored})");
        std::process::abort();
    }
}

/// This thread's table with room for the number `id`.
fn table_for(id: usize) -> *mut Table {
    let mut table = table();
    if table.is_null() {
        table = allocate(Layout::new::<Table>()).cast();
        // SAFETY: just allocated for a `Table`.
        unsafe { table.write(Table { len: 0, entries: ptr::null_mut() }) };
        store_table(table);
    }
    // SAFETY: the table is this thread's (1) and no reference into it is alive (5). The new entries are all written before the table points to
    // them; the old ones are read below their length, and freed with the layout they were allocated with. The values stay where they are (3).
    unsafe {
        let (old_len, old) = ((*table).len, (*table).entries);
        if id >= old_len {
            let len = (id + 1).next_power_of_two().max(FIRST_LEN);
            let entries: *mut Entry = allocate(entries_layout(len)).cast();
            for i in 0..len {
                entries.add(i).write(if i < old_len { old.add(i).read() } else { Entry { value: ptr::null_mut(), drop: drop_nothing } });
            }
            (*table).entries = entries;
            (*table).len = len;
            if old_len > 0 {
                System.dealloc(old.cast(), entries_layout(old_len));
            }
        }
    }
    table
}

/// The thread ends: its values are dropped, then its table.
unsafe extern "C" fn drop_table(table: *mut libc::c_void) {
    let table: *mut Table = table.cast();
    // The system took the table from under the key. What is dropped may touch other values: they are still here.
    store_table(table);
    for _ in 0..ROUNDS {
        let mut dropped = false;
        let mut i = 0;
        // SAFETY (this loop): the table is this thread's, and `table` stays where it is (only its entries move). `i` is below its length, which never
        // goes down; the entries' pointer is read anew each time, as a drop may have made them move (5). `entry.drop` is the one of the value's
        // type (2), and the value is dropped once (6).
        while i < unsafe { (*table).len } {
            let entry = unsafe { (*table).entries.add(i).read() };
            if entry.value.addr() > DROPPING.addr() {
                dropped = true;
                unsafe { (*(*table).entries.add(i)).value = DROPPING };
                if catch_unwind(AssertUnwindSafe(|| unsafe { (entry.drop)(entry.value) })).is_err() {
                    // As the standard library: nothing above this could take the panic.
                    eprintln!("fatal runtime error: thread local panicked on drop, aborting");
                    std::process::abort();
                }
                unsafe { (*(*table).entries.add(i)).value = ptr::null_mut() };
            }
            i += 1;
        }
        if !dropped {
            break;
        }
    }
    // A value built after this (by another key's destructor) gets a new table, and the system calls this again for it.
    store_table(ptr::null_mut());
    // SAFETY: nothing points to the table any more (the key has null), and it was allocated in `table_for` with these layouts. Values built in
    // the last round are left where they are, as the standard library leaves them.
    unsafe {
        if (*table).len > 0 {
            System.dealloc((*table).entries.cast(), entries_layout((*table).len));
        }
        System.dealloc(table.cast(), Layout::new::<Table>());
    }
}

/// # Safety
/// `value` is a `Boxed<T>` allocated by [`allocate`], taken out of the table; it is not used again.
unsafe fn drop_boxed<T>(value: *mut u8) {
    struct Free(*mut u8, Layout);
    impl Drop for Free {
        fn drop(&mut self) {
            // SAFETY: allocated by `allocate` with this layout. (Freed even when the value's drop panics.)
            unsafe { System.dealloc(self.0, self.1) };
        }
    }
    let _free = Free(value, Layout::new::<Boxed<T>>());
    // SAFETY: the caller's promise.
    unsafe { ptr::drop_in_place(value.cast::<Boxed<T>>()) };
}

/// The number of one static (what the macro writes behind its [`LocalKey`]).
#[doc(hidden)]
pub struct Slot<T> {
    id: AtomicUsize,
    marker: PhantomData<fn() -> T>,
}

impl<T: 'static> Slot<T> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Slot { id: AtomicUsize::new(0), marker: PhantomData }
    }

    #[cold]
    fn number(&self) -> usize {
        let new = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        // (Another thread was first: its number is used and `new` stays unused.)
        self.id.compare_exchange(0, new, Ordering::Relaxed, Ordering::Relaxed).map_or_else(|first| first, |_| new)
    }

    /// This thread's value, built when there is none; null while it is dropped.
    #[inline]
    pub fn get(&'static self, given: Option<&mut Option<T>>, build: fn() -> T) -> *const T {
        let id = self.id.load(Ordering::Relaxed);
        let table = table();
        // SAFETY: the table is this thread's (1) and `id` is below its length. (The number 0, of a static not touched yet, never has a value.)
        if !table.is_null() && id < unsafe { (*table).len } {
            let value = unsafe { (*(*table).entries.add(id)).value };
            if value.addr() > DROPPING.addr() {
                // A `Boxed<T>` (2), which begins with the value (`repr(C)`).
                return value.cast_const().cast();
            }
        }
        self.build(given, build)
    }

    #[cold]
    fn build(&'static self, given: Option<&mut Option<T>>, build: fn() -> T) -> *const T {
        let id = match self.id.load(Ordering::Relaxed) {
            0 => self.number(),
            id => id,
        };
        let table = table_for(id);
        // SAFETY: the table is this thread's and has room for `id`.
        if unsafe { (*(*table).entries.add(id)).value } == DROPPING {
            return ptr::null();
        }
        // This runs the caller's code, which may touch other statics and make the table grow.
        let value = given.and_then(Option::take).unwrap_or_else(build);
        let boxed: *mut Boxed<T> = allocate(Layout::new::<Boxed<T>>()).cast();
        // SAFETY: just allocated for it, with its alignment.
        unsafe { boxed.write(Boxed { value, _never_empty: 0 }) };
        let table = table_for(id);
        // SAFETY: as above. The table is asked for again: the initializer may have made it, or made it grow (5).
        let old = unsafe {
            let entry = (*table).entries.add(id);
            let old = (*entry).value;
            entry.write(Entry { value: boxed.cast(), drop: drop_boxed::<T> });
            old
        };
        if old.addr() > DROPPING.addr() {
            // The initializer touched its own static, as the standard library allows: the first value goes.
            // SAFETY: a value of this slot (2), out of the table now; the `with` on it ended inside the initializer (4).
            unsafe { drop_boxed::<T>(old) };
        }
        boxed.cast_const().cast()
    }
}

/// What [`one_key_thread_local!`](crate::one_key_thread_local) declares; used as `std::thread::LocalKey`.
pub struct LocalKey<T: 'static> {
    value: fn(Option<&mut Option<T>>) -> *const T,
}

/// The standard library's error, which has no public constructor.
fn access_error() -> AccessError {
    // SAFETY: `AccessError` holds nothing (`transmute` does not compile when it has a size), so there is no value that would be wrong.
    unsafe { std::mem::transmute::<(), AccessError>(()) }
}

const GONE: &str = "cannot access a Thread Local Storage value during or after destruction";

impl<T: 'static> LocalKey<T> {
    #[doc(hidden)]
    pub const fn new(value: fn(Option<&mut Option<T>>) -> *const T) -> Self {
        LocalKey { value }
    }

    #[inline]
    pub fn with<R>(&'static self, f: impl FnOnce(&T) -> R) -> R {
        self.try_with(f).expect(GONE)
    }

    #[inline]
    pub fn try_with<R>(&'static self, f: impl FnOnce(&T) -> R) -> Result<R, AccessError> {
        // SAFETY: null (it is being dropped), or a value that stays where it is (3) for longer than `f` runs (4).
        let value = unsafe { (self.value)(None).as_ref() }.ok_or_else(access_error)?;
        Ok(f(value))
    }

    /// Runs `f` with `first` when the value is there already; otherwise `first` becomes the value (the initializer is not run).
    fn start_with(&'static self, first: T, f: impl FnOnce(T, &T)) {
        let mut first = Some(first);
        // SAFETY: as in `try_with`.
        let value = unsafe { (self.value)(Some(&mut first)).as_ref() }.ok_or_else(access_error).expect(GONE);
        if let Some(first) = first {
            f(first, value);
        }
    }
}

impl<T: 'static> LocalKey<Cell<T>> {
    /// The initializer is not run when this is the first touch.
    pub fn set(&'static self, value: T) {
        self.start_with(Cell::new(value), |value, cell| cell.set(value.into_inner()));
    }

    pub fn get(&'static self) -> T
    where
        T: Copy,
    {
        self.with(Cell::get)
    }

    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(Cell::take)
    }

    pub fn replace(&'static self, value: T) -> T {
        self.with(|cell| cell.replace(value))
    }
}

impl<T: 'static> LocalKey<RefCell<T>> {
    pub fn with_borrow<R>(&'static self, f: impl FnOnce(&T) -> R) -> R {
        self.with(|cell| f(&cell.borrow()))
    }

    pub fn with_borrow_mut<R>(&'static self, f: impl FnOnce(&mut T) -> R) -> R {
        self.with(|cell| f(&mut cell.borrow_mut()))
    }

    /// The initializer is not run when this is the first touch.
    pub fn set(&'static self, value: T) {
        self.start_with(RefCell::new(value), |value, cell| *cell.borrow_mut() = value.into_inner());
    }

    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(RefCell::take)
    }

    pub fn replace(&'static self, value: T) -> T {
        self.with(|cell| cell.replace(value))
    }
}

/// `thread_local!` whose statics share one pthread key. Used through `ibis_tls::thread_local!`, which is this on Android.
#[macro_export]
macro_rules! one_key_thread_local {
    () => {};
    (@declare [$(#[$attr:meta])*] [$vis:vis] $name:ident, $t:ty, $($init:tt)+) => {
        $(#[$attr])*
        $vis const $name: $crate::one_key::LocalKey<$t> = {
            fn __ibis_tls_build() -> $t { $($init)+ }
            $crate::one_key::LocalKey::new(|given| {
                static __IBIS_TLS_SLOT: $crate::one_key::Slot<$t> = $crate::one_key::Slot::new();
                __IBIS_TLS_SLOT.get(given, __ibis_tls_build)
            })
        };
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident : $t:ty = const $init:block $(; $($rest:tt)*)?) => {
        $crate::one_key_thread_local!(@declare [$(#[$attr])*] [$vis] $name, $t, const $init);
        $($crate::one_key_thread_local!($($rest)*);)?
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident : $t:ty = $init:expr $(; $($rest:tt)*)?) => {
        $crate::one_key_thread_local!(@declare [$(#[$attr])*] [$vis] $name, $t, $init);
        $($crate::one_key_thread_local!($($rest)*);)?
    };
}
