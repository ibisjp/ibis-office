// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// The cases, once for each way: `tls!` is `std::thread_local!` or the one-key macro (tests/tls.rs includes this file in two modules).
// Each returns what happened, and the test compares the two.

use std::cell::{Cell, LazyCell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use crate::common::*;

type Log = Vec<String>;

pub fn s01() -> Log {
    tls! {
        static C: Cell<u32> = const { Cell::new(3) };
        static R: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    }
    let mut log = vec![C.with(|c| c.get()).to_string(), format!("{:?}", R.with(|r| r.borrow().clone()))];
    C.with(|c| c.set(8));
    R.with(|r| r.borrow_mut().extend([1, 2]));
    log.push(C.with(|c| c.get()).to_string());
    log.push(format!("{:?}", R.with(|r| r.borrow().clone())));
    log
}

pub fn s02() -> Log {
    tls! {
        static MAP: RefCell<HashMap<u32, String>> = RefCell::new(HashMap::new());
        static DEFAULT: RefCell<Option<u8>> = Default::default();
        static PAIR: RefCell<(u32, HashMap<u32, u32>)> = RefCell::new((0, HashMap::new()));
        static ARRAY: RefCell<[Option<u8>; 4]> = RefCell::new([None; 4]);
    }
    let read = || format!("{:?} {:?} {:?} {:?}", MAP.with(|v| v.borrow().clone()), DEFAULT.with(|v| *v.borrow()), PAIR.with(|v| v.borrow().clone()), ARRAY.with(|v| *v.borrow()));
    let first = read();
    MAP.with(|v| v.borrow_mut().insert(1, "a".into()));
    DEFAULT.with(|v| *v.borrow_mut() = Some(2));
    PAIR.with(|v| v.borrow_mut().1.insert(3, 4));
    ARRAY.with(|v| v.borrow_mut()[3] = Some(5));
    vec![first, read()]
}

pub fn s03() -> Log {
    static RECORD: Record = Record::new();
    tls! { static A: Noisy = Noisy::built("a", &RECORD); }
    let touch = |times: usize| (0..times).for_each(|_| A.with(|_| ()));
    let mut log = vec![format!("{:?}", RECORD.take())];
    touch(1);
    log.push(format!("{:?}", RECORD.take()));
    touch(100);
    log.push(format!("{:?}", RECORD.take()));
    on_a_thread(|| A.with(|_| ())).unwrap();
    log.push(format!("{:?}", RECORD.take()));
    on_a_thread(|| ()).unwrap();
    log.push(format!("{:?}", RECORD.take()));
    log
}

pub fn s04() -> Log {
    static RECORD: Record = Record::new();
    tls! {
        static ONCE: OnceCell<String> = const { OnceCell::new() };
        static LAZY: LazyCell<u32> = LazyCell::new(|| { RECORD.add("lazy"); 7 });
        static ARC: Arc<u32> = Arc::new(5);
        static OPTION: Option<u32> = const { Some(6) };
        static OWN: Noisy = Noisy::new("own", &RECORD);
    }
    LAZY.with(|_| ());
    RECORD.add("touched");
    RECORD.add(LAZY.with(|l| **l).to_string());
    RECORD.add(ONCE.with(|o| format!("{:?} {}", o.get(), o.get_or_init(|| "once".into()))));
    RECORD.add(format!("{} {:?} {}", ARC.with(|a| **a), OPTION.with(|o| *o), OWN.with(|o| o.name)));
    RECORD.take()
}

pub fn s05() -> Log {
    trait Say {
        fn say(&self) -> String;
    }
    struct A(u32);
    impl Say for A {
        fn say(&self) -> String {
            format!("a{}", self.0)
        }
    }
    tls! {
        static DYNAMIC: Rc<dyn Say> = Rc::new(A(1));
        static WEAK: RefCell<Weak<u32>> = const { RefCell::new(Weak::new()) };
        static WORD: Cell<&'static str> = const { Cell::new("w") };
    }
    let held = DYNAMIC.with(Rc::clone);
    let strong = Rc::new(9);
    WEAK.with(|w| *w.borrow_mut() = Rc::downgrade(&strong));
    let other = on_a_thread(|| format!("{} {:?}", DYNAMIC.with(|d| Rc::strong_count(d)), WEAK.with(|w| w.borrow().upgrade()))).unwrap();
    vec![held.say(), Rc::strong_count(&held).to_string(), format!("{:?}", WEAK.with(|w| w.borrow().upgrade())), WORD.with(|w| w.get()).into(), other]
}

pub fn s06() -> Log {
    macro_rules! block {
        ($log:ident, $($name:ident)+) => {{
            tls! { $(static $name: Cell<u32> = const { Cell::new(0) };)+ }
            let mut n = 0;
            $(n += 1; $name.with(|c| c.set(n));)+
            let all: Vec<&'static Key<Cell<u32>>> = vec![$(&$name),+];
            for c in &all {
                c.with(|c| c.set(c.get() + 100));
                $log.push(format!("{:?}", all.iter().map(|c| c.with(|c| c.get())).collect::<Vec<_>>()));
            }
        }};
    }
    let mut log = Vec::new();
    block!(log, A);
    block!(log, A B);
    block!(log, A B C);
    block!(log, A B C D);
    block!(log, A B C D E);
    block!(log, A B C D E F G H I);
    log
}

mod inner {
    use super::*;
    tls! {
        pub static OPEN: Cell<u32> = const { Cell::new(1) };
        pub(crate) static CRATE: Cell<u32> = const { Cell::new(2) };
        static CLOSED: Cell<u32> = const { Cell::new(3) };
    }
    pub fn read() -> String {
        format!("{} {} {}", OPEN.with(|c| c.get()), CRATE.with(|c| c.get()), CLOSED.with(|c| c.get()))
    }
}

pub fn s07() -> Log {
    let first = inner::read();
    inner::OPEN.with(|c| c.set(10));
    inner::CRATE.with(|c| c.set(20));
    vec![first, inner::read()]
}

pub fn s08() -> Log {
    tls! {
        /// A doc comment.
        #[allow(dead_code)]
        static NEVER_READ: Cell<u32> = const { Cell::new(1) };
        #[cfg(any())]
        static NOT_THERE: ThisTypeDoesNotExist = nothing();
        #[doc(hidden)]
        #[cfg(all())]
        pub static THERE: Cell<u32> = const { Cell::new(2) };
    }
    #[cfg(any())]
    tls! {
        static NOT_THERE_EITHER: ThisTypeDoesNotExist = nothing();
    }
    vec![THERE.with(|c| c.get()).to_string()]
}

pub fn s09() -> Log {
    fn count() -> u32 {
        tls! { static N: Cell<u32> = const { Cell::new(0) }; }
        N.with(|n| {
            n.set(n.get() + 1);
            n.get()
        })
    }
    fn lifetime<'a>(s: &'a str) -> (&'a str, u32) {
        tls! { static N: Cell<u32> = const { Cell::new(0) }; }
        N.with(|n| n.set(n.get() + 10));
        (s, N.with(|n| n.get()))
    }
    fn generic<T>() -> u32 {
        tls! { static N: Cell<u32> = const { Cell::new(0) }; }
        N.with(|n| n.set(n.get() + 1));
        N.with(|n| n.get())
    }
    let mut log = vec![format!("{} {}", count(), count()), format!("{:?} {:?}", lifetime("a"), lifetime("b")), format!("{} {} {}", generic::<u8>(), generic::<String>(), generic::<u8>())];
    if log.len() == 3 {
        tls! { static IN_A_BLOCK: Cell<u32> = const { Cell::new(4) }; }
        log.push(IN_A_BLOCK.with(|n| n.get()).to_string());
    }
    log
}

#[rustfmt::skip]
pub fn s10() -> Log {
    tls!(static ROUND: Cell<u32> = const { Cell::new(1) });
    tls! { static NO_SEMICOLON: Cell<u32> = Cell::new(2) }
    tls!{static PACKED:Cell<u32>=const{Cell::new(3)};static PACKED2:Cell<u32>=Cell::new(4)}
    tls! {}
    vec![format!("{} {} {} {}", ROUND.with(|c| c.get()), NO_SEMICOLON.with(|c| c.get()), PACKED.with(|c| c.get()), PACKED2.with(|c| c.get()))]
}

mod caches {
    macro_rules! many {
        ($($module:ident)+) => {
            $(mod $module {
                use super::super::*;
                tls! { pub static CACHE: Cell<u32> = const { Cell::new(0) }; }
            })+
            pub fn all() -> Vec<&'static super::Key<super::Cell<u32>>> {
                vec![$(&$module::CACHE),+]
            }
        };
    }
    many!(c0 c1 c2 c3 c4 c5 c6 c7 c8 c9 c10);
}

pub fn s11() -> Log {
    fn a() -> &'static dyn Fn(Option<u32>) -> u32 {
        tls! { static CACHE: Cell<u32> = const { Cell::new(0) }; }
        &|v| CACHE.with(|c| { if let Some(v) = v { c.set(v); } c.get() })
    }
    fn b() -> &'static dyn Fn(Option<u32>) -> u32 {
        tls! { static CACHE: Cell<u32> = const { Cell::new(0) }; }
        &|v| CACHE.with(|c| { if let Some(v) = v { c.set(v); } c.get() })
    }
    let caches = caches::all();
    for (i, cache) in caches.iter().enumerate() {
        cache.with(|c| c.set(i as u32 + 1));
    }
    a()(Some(50));
    b()(Some(60));
    let mut log: Log = caches.iter().map(|c| c.with(|c| c.get()).to_string()).collect();
    log.push(format!("{} {}", a()(None), b()(None)));
    log
}

pub fn s12() -> Log {
    #[repr(align(16))]
    struct A16(#[allow(dead_code)] u8);
    #[repr(align(64))]
    struct A64(#[allow(dead_code)] u8);
    #[repr(align(128))]
    struct A128(#[allow(dead_code)] u8);
    #[repr(align(128))]
    struct Empty128;
    struct Empty;
    tls! {
        static BIG: RefCell<[u8; 1 << 20]> = const { RefCell::new([7; 1 << 20]) };
        static NOTHING: Empty = const { Empty };
        static NOTHING128: Empty128 = const { Empty128 };
        static ONE: A16 = const { A16(1) };
        static TWO: A64 = const { A64(1) };
        static THREE: A128 = const { A128(1) };
    }
    fn at<T>(v: &T) -> usize {
        v as *const T as usize % align_of::<T>()
    }
    BIG.with(|b| b.borrow_mut()[(1 << 20) - 1] = 9);
    let sum: usize = BIG.with(|b| b.borrow().iter().map(|b| *b as usize).sum());
    vec![sum.to_string(), format!("{} {} {} {} {}", NOTHING.with(at), NOTHING128.with(at), ONE.with(at), TWO.with(at), THREE.with(at))]
}

pub fn s13() -> Log {
    static RECORD: Record = Record::new();
    macro_rules! chain {
        ($name:ident) => { tls! { static $name: u32 = { RECORD.add(stringify!($name)); 1 }; } };
        ($name:ident $next:ident $($rest:ident)*) => {
            chain!($next $($rest)*);
            tls! { static $name: u32 = { RECORD.add(stringify!($name)); $next.with(|n| *n) + 1 }; }
        };
    }
    chain!(A1 A2);
    chain!(B1 B2 B3 B4);
    chain!(C1 C2 C3 C4 C5 C6 C7 C8 C9 C10 C11);
    RECORD.add(A1.with(|v| *v).to_string());
    B3.with(|_| ());
    RECORD.add(B1.with(|v| *v).to_string());
    RECORD.add(C1.with(|v| *v).to_string());
    RECORD.add(C6.with(|v| *v).to_string());
    // An initializer that touches its own static: the outer value stays.
    tls! { static DEPTH: Cell<u32> = const { Cell::new(0) }; }
    tls! {
        static SELF: Noisy = {
            let depth = DEPTH.with(|d| { d.set(d.get() + 1); d.get() });
            if depth == 1 { SELF.with(|s| RECORD.add(format!("inside {}", s.name))); Noisy::built("outer", &RECORD) } else { Noisy::built("inner", &RECORD) }
        };
    }
    SELF.with(|s| RECORD.add(s.name));
    RECORD.take()
}

pub fn u01() -> Log {
    tls! { static R: RefCell<u32> = const { RefCell::new(1) }; }
    let mut log = Vec::new();
    R.with(|r| {
        let held = r.borrow_mut();
        log.push(format!("{} {}", r.try_borrow_mut().is_err(), r.try_borrow().is_err()));
        log.push(message(std::panic::catch_unwind(|| R.with(|r| *r.borrow_mut() = 2)).unwrap_err()));
        drop(held);
        let shared = (r.borrow(), r.borrow());
        log.push(format!("{} {}", *shared.0 + *shared.1, r.try_borrow_mut().is_err()));
    });
    log
}

pub fn u02() -> Log {
    tls! { static C: Cell<u32> = const { Cell::new(1) }; }
    C.with(|c| {
        c.set(2);
        let got = c.get();
        let taken = c.take();
        let replaced = c.replace(5);
        c.update(|v| v + 1);
        vec![format!("{got} {taken} {replaced} {}", c.get())]
    })
}

pub fn u03() -> Log {
    tls! {
        static RC: Rc<u32> = Rc::new(4);
        static C: Cell<u32> = const { Cell::new(6) };
    }
    fn question() -> Option<u32> {
        let v = C.with(|c| {
            if c.get() == 6 {
                return Some(c.get() + 1);
            }
            None
        })?;
        Some(v + 1)
    }
    vec![format!("{} {:?} {:?}", RC.with(Clone::clone), C.try_with(Cell::get), question())]
}

pub fn u04() -> Log {
    tls! { static C: Cell<u32> = const { Cell::new(6) }; }
    fn typed() -> Result<u32, std::thread::AccessError> {
        Ok(C.try_with(Cell::get)? + 1)
    }
    vec![format!("{:?}", typed())]
}

pub fn u05() -> Log {
    static RECORD: Record = Record::new();
    tls! {
        static CELL_SET: Cell<u32> = { RECORD.add("init"); Cell::new(1) };
        static CELL_GET: Cell<u32> = { RECORD.add("init get"); Cell::new(2) };
        static REF_SET: RefCell<u32> = { RECORD.add("init ref"); RefCell::new(3) };
        static REF: RefCell<Vec<u32>> = { RECORD.add("init borrow"); RefCell::new(vec![4]) };
    }
    CELL_SET.set(10);
    RECORD.add(CELL_SET.get().to_string());
    CELL_SET.set(11);
    RECORD.add(format!("{} {} {}", CELL_SET.replace(12), CELL_SET.take(), CELL_SET.get()));
    RECORD.add(CELL_GET.get().to_string());
    REF_SET.set(30);
    RECORD.add(REF_SET.with_borrow(|v| v.to_string()));
    REF_SET.set(31);
    RECORD.add(format!("{} {}", REF_SET.replace(32), REF_SET.take()));
    REF.with_borrow_mut(|v| v.push(5));
    RECORD.add(format!("{:?} {:?}", REF.take(), REF.with_borrow(Vec::len)));
    // `set` while it is borrowed panics as `borrow_mut` does.
    RECORD.add(message(REF.with(|r| { let _held = r.borrow(); std::panic::catch_unwind(|| REF.set(Vec::new())).unwrap_err() })));
    RECORD.take()
}

pub fn u06() -> Log {
    tls! { static C: Cell<u32> = const { Cell::new(0) }; }
    vec![C.with(|a| C.with(|b| C.with(|c| { c.set(3); b.set(b.get() + 1); a.get() }))).to_string()]
}

pub fn u07() -> Log {
    tls! {
        static A: RefCell<u32> = const { RefCell::new(1) };
        static B: RefCell<u32> = RefCell::new(2);
        static C: RefCell<u32> = RefCell::new(3);
    }
    A.with(|a| {
        let first = B.with(|b| {
            *b.borrow_mut() += A.with(|a| *a.borrow());
            *b.borrow()
        });
        let mut held = a.borrow_mut();
        *held += C.with(|c| { *c.borrow_mut() += 1; *c.borrow() });
        vec![format!("{first} {}", *held)]
    })
}

/// `$many!` with 300 names' worth of statics, as an array of them.
macro_rules! three_hundred {
    ($t:ty = $init:expr) => {{
        macro_rules! ten { () => { [one!(), one!(), one!(), one!(), one!(), one!(), one!(), one!(), one!(), one!()] }; }
        macro_rules! one { () => {{ tls! { static V: $t = $init; } let v: &'static Key<$t> = &V; v }}; }
        [ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!(),
         ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!(),
         ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!(), ten!()].concat()
    }};
}

fn counters() -> Vec<&'static Key<Cell<u32>>> {
    three_hundred!(Cell<u32> = Cell::new(0))
}

/// The keys left after `n` of the statics are touched. (Not run for the standard library's: more than a process has on Android.)
#[allow(dead_code)]
pub fn keys_after(n: usize) -> usize {
    for c in &counters()[..n] {
        c.with(|c| c.set(1));
    }
    keys_left()
}

/// The time of one touch of one of `n` statics, touched before.
pub fn time_of_a_touch(n: usize) -> f64 {
    let all = counters();
    let touch = |rounds: usize| (0..rounds).for_each(|_| all[..n].iter().for_each(|c| std::hint::black_box(c).with(|c| c.set(c.get().wrapping_add(1)))));
    touch(1);
    let rounds = 6_000_000 / n;
    let start = std::time::Instant::now();
    touch(rounds);
    start.elapsed().as_nanos() as f64 / (rounds * n) as f64
}

pub fn time_of_a_borrow() -> f64 {
    tls! { static MAP: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) }; }
    MAP.with(|m| m.borrow_mut().push(1));
    let start = std::time::Instant::now();
    for _ in 0..6_000_000 {
        MAP.with(|m| m.borrow_mut()[0] += 1);
    }
    start.elapsed().as_nanos() as f64 / 6e6
}

/// The first touch of 300 statics on a new thread, each.
pub fn time_of_a_first_touch() -> f64 {
    on_a_thread(|| {
        let all = counters();
        let start = std::time::Instant::now();
        all.iter().for_each(|c| c.with(|c| c.set(1)));
        start.elapsed().as_nanos() as f64 / 300.0
    })
    .unwrap()
}

#[cfg_attr(target_os = "android", allow(dead_code))] // (The standard library's side is not run there: more statics than keys.)
pub fn u08() -> Log {
    tls! { static A: RefCell<Vec<u32>> = RefCell::new(vec![1, 2, 3]); }
    let all = counters();
    A.with(|a| {
        let at = a as *const RefCell<Vec<u32>>;
        let held = a.borrow();
        for (i, c) in all.iter().enumerate() {
            c.with(|c| c.set(i as u32));
        }
        let kept = std::ptr::eq(at, A.with(|a| a as *const _));
        // SAFETY: the thread is alive, so the value is.
        let through = unsafe { (*at).borrow().clone() };
        vec![format!("{kept} {:?} {through:?}", *held), all.iter().map(|c| c.with(|c| c.get())).sum::<u32>().to_string()]
    })
}

/// A value whose drop runs a function and records what it says.
struct OnDrop(fn() -> String, &'static Record);
impl Drop for OnDrop {
    fn drop(&mut self) {
        self.1.add((self.0)());
    }
}

pub fn t01() -> Log {
    static RECORD: Record = Record::new();
    tls! { static A: OnDrop = const { OnDrop(|| format!("own: {:?}", A.try_with(|_| ())), &RECORD) }; }
    on_a_thread(|| A.with(|_| ())).unwrap();
    RECORD.take()
}

/// Ends the process: `with` of its own value in a drop.
pub fn t01_with() {
    static RECORD: Record = Record::new();
    tls! { static A: OnDrop = const { OnDrop(|| A.with(|_| "touched".into()), &RECORD) }; }
    let _ = on_a_thread(|| A.with(|_| ()));
}

pub fn t02() -> Log {
    static RECORD: Record = Record::new();
    tls! {
        static LATE1: RefCell<String> = const { RefCell::new(String::new()) };
        static A: OnDrop = const { OnDrop(|| format!("{:?} {:?}", LATE1.try_with(|v| v.borrow().clone()), LATE2.try_with(|v| v.borrow().clone())), &RECORD) };
        static LATE2: RefCell<String> = const { RefCell::new(String::new()) };
    }
    on_a_thread(|| {
        LATE1.with(|v| v.borrow_mut().push_str("one"));
        A.with(|_| ());
        LATE2.with(|v| v.borrow_mut().push_str("two"));
    })
    .unwrap();
    RECORD.take()
}

pub fn t03() -> Log {
    static RECORD: Record = Record::new();
    tls! {
        static A: OnDrop = const { OnDrop(|| { let b = B.try_with(|_| ()); format!("a sees b: {b:?}") }, &RECORD) };
        static B: OnDrop = const { OnDrop(|| { let a = A.try_with(|_| ()); format!("b sees a: {a:?}") }, &RECORD) };
    }
    let mut log = Vec::new();
    on_a_thread(|| { A.with(|_| ()); B.with(|_| ()); }).unwrap();
    log.extend(RECORD.take());
    log.push("-".into());
    on_a_thread(|| { B.with(|_| ()); A.with(|_| ()); }).unwrap();
    log.extend(RECORD.take());
    log
}

pub fn t04() -> Log {
    static RECORD: Record = Record::new();
    tls! {
        static A: OnDrop = const { OnDrop(|| format!("new: {:?}", NEW.try_with(|n| n.name)), &RECORD) };
        static NEW: Noisy = Noisy::built("new", &RECORD);
    }
    on_a_thread(|| A.with(|_| ())).unwrap();
    RECORD.take()
}

pub fn t05() -> Log {
    static RECORD: Record = Record::new();
    tls! {
        static A: OnDrop = OnDrop(|| format!("a {}", B.try_with(|_| ()).is_ok()), &RECORD);
        static B: OnDrop = OnDrop(|| format!("b {}", A.try_with(|_| ()).is_ok()), &RECORD);
    }
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        on_a_thread(|| A.with(|_| ())).unwrap();
        done.send(()).unwrap();
    });
    wait.recv_timeout(std::time::Duration::from_secs(10)).expect("the thread does not end");
    RECORD.take()
}

static TEARDOWN: Record = Record::new();
tls! {
    static TOUCHED1: Noisy = Noisy::built("1", &TEARDOWN);
    static TOUCHED2: Noisy = const { Noisy::new("2", &TEARDOWN) };
    static TOUCHED3: RefCell<Vec<Noisy>> = const { RefCell::new(Vec::new()) };
    static NOT_TOUCHED: Noisy = Noisy::built("never", &TEARDOWN);
}
fn touch_three() {
    if std::hint::black_box(false) {
        NOT_TOUCHED.with(|_| ());
    }
    TOUCHED1.with(|_| ());
    TOUCHED2.with(|_| ());
    TOUCHED3.with(|v| v.borrow_mut().extend([Noisy::new("3a", &TEARDOWN), Noisy::new("3b", &TEARDOWN)]));
}

/// T06, T07 and P3 (one after the other: they share the statics).
pub fn t06_t07_p3() -> Log {
    on_a_thread(touch_three).unwrap();
    let mut log = TEARDOWN.take_sorted();
    log.push("foreign".into());
    on_a_foreign_thread(touch_three);
    log.extend(TEARDOWN.take_sorted());
    log.push("panic".into());
    assert!(on_a_thread(|| { touch_three(); panic!("the thread ends with this") }).is_err());
    log.extend(TEARDOWN.take_sorted());
    log
}

pub fn t08() -> Log {
    static RECORD: Record = Record::new();
    struct Slow;
    impl Drop for Slow {
        fn drop(&mut self) {
            std::thread::sleep(std::time::Duration::from_millis(100));
            RECORD.add("dropped");
        }
    }
    tls! { static A: Slow = const { Slow }; }
    let mut log = Vec::new();
    std::thread::spawn(|| A.with(|_| ())).join().unwrap();
    log.push(format!("join {:?}", RECORD.take()));
    std::thread::scope(|s| s.spawn(|| A.with(|_| ())).join().unwrap());
    log.push(format!("join in a scope {:?}", RECORD.take()));
    // The end of a scope does not wait for the drops (the standard library's documentation); they come.
    std::thread::scope(|s| { s.spawn(|| A.with(|_| ())); });
    let start = std::time::Instant::now();
    let mut seen = RECORD.take();
    while seen.is_empty() && start.elapsed().as_secs() < 10 {
        std::thread::sleep(std::time::Duration::from_millis(5));
        seen = RECORD.take();
    }
    log.push(format!("scope {seen:?}"));
    log
}

/// `rounds` rounds of 32 threads touching the same and different statics for the first time at once. (A static is touched for the first
/// time by any thread only in the first round; each thread's own first touch is in every round.)
#[cfg_attr(target_os = "android", allow(dead_code))] // (The standard library's side is not run there: more statics than keys.)
pub fn t09(rounds: usize) -> Log {
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static BUILT: AtomicUsize = AtomicUsize::new(0);
    tls! { static SHARED: Cell<usize> = { BUILT.fetch_add(1, Ordering::Relaxed); Cell::new(0) }; }
    let mut wrong = 0;
    for _ in 0..rounds {
        BUILT.store(0, Ordering::Relaxed);
        let gate = Arc::new(Barrier::new(32));
        let threads: Vec<_> = (0..32usize)
            .map(|t| {
                let gate = gate.clone();
                std::thread::spawn(move || {
                    let all = three_hundred!(Cell<u32> = Cell::new(0));
                    gate.wait();
                    SHARED.with(|c| c.set(t));
                    for i in 0..300 {
                        let c = all[(i + t * 9) % 300];
                        c.with(|c| c.set(c.get() + (t * 1000 + (i + t * 9) % 300) as u32));
                    }
                    (0..300).filter(|i| all[*i].with(|c| c.get()) != (t * 1000 + i) as u32).count() + usize::from(SHARED.with(|c| c.get()) != t)
                })
            })
            .collect();
        wrong += threads.into_iter().map(|t| t.join().unwrap()).sum::<usize>();
        wrong += usize::from(BUILT.load(Ordering::Relaxed) != 32);
    }
    vec![format!("wrong {wrong}")]
}

/// In a process of its own: 10000 threads one after another, each with a value of 64KB.
pub fn t10() {
    use std::sync::atomic::{AtomicIsize, Ordering};
    static ALIVE: AtomicIsize = AtomicIsize::new(0);
    struct Counted(Vec<u8>);
    impl Drop for Counted {
        fn drop(&mut self) {
            ALIVE.fetch_sub(1, Ordering::Relaxed);
        }
    }
    tls! {
        static A: Counted = { ALIVE.fetch_add(1, Ordering::Relaxed); Counted(vec![1; 65536]) };
    }
    let most = || {
        // SAFETY: `getrusage` fills what it is given.
        let used = unsafe {
            let mut used: libc::rusage = std::mem::zeroed();
            libc::getrusage(libc::RUSAGE_SELF, &mut used);
            used.ru_maxrss as usize
        };
        if cfg!(target_vendor = "apple") { used / 1024 } else { used }
    };
    let run = |n: usize| (0..n).for_each(|_| assert_eq!(on_a_thread(|| A.with(|a| a.0.len())).unwrap(), 65536));
    run(1000);
    let early = most();
    run(9000);
    let late = most();
    assert_eq!(ALIVE.load(Ordering::Relaxed), 0);
    // What is left behind by each thread would be 64KB x 9000 = 576MB; the table alone, 512 bytes x 9000 = 4.5MB.
    println!("most memory after 1000 threads {early}KB, after 10000 {late}KB");
    assert!(late < early + 3000, "{early}KB -> {late}KB");
}

pub fn p1() -> Log {
    static RECORD: Record = Record::new();
    tls! {
        static TRIES: Cell<u32> = const { Cell::new(0) };
        static A: Noisy = {
            TRIES.with(|t| t.set(t.get() + 1));
            if TRIES.with(|t| t.get()) == 1 { panic!("the first time fails") }
            Noisy::built("a", &RECORD)
        };
    }
    RECORD.add(message(std::panic::catch_unwind(|| A.with(|_| ())).unwrap_err()));
    RECORD.add(A.with(|a| a.name));
    RECORD.add(TRIES.with(|t| t.get()).to_string());
    RECORD.take()
}

pub fn p2() -> Log {
    tls! { static R: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) }; }
    let panic = std::panic::catch_unwind(|| R.with(|r| { let mut r = r.borrow_mut(); r.push(1); panic!("inside") })).unwrap_err();
    R.with(|r| r.borrow_mut().push(2));
    vec![message(panic), format!("{:?}", R.with(|r| r.borrow().clone()))]
}

/// Ends the process: a panic in a drop.
pub fn p4() {
    struct Bad;
    impl Drop for Bad {
        fn drop(&mut self) {
            panic!("in a drop");
        }
    }
    tls! { static A: Bad = const { Bad }; }
    let _ = on_a_thread(|| A.with(|_| ()));
}
