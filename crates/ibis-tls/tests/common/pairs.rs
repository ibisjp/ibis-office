// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
// The combinations of tests/tls_pairs.rs, once for each way: `tls!` is `std::thread_local!` or the one-key macro.

use crate::common::*;
use std::cell::{Cell, RefCell};

static RECORD: Record = Record::new();

/// The value: a number, with or without a drop.
trait Value: 'static {
    fn number(&self) -> u32;
    fn new(n: u32) -> Self;
}
impl Value for u32 {
    fn number(&self) -> u32 { *self }
    fn new(n: u32) -> Self { n }
}
struct Dropped(u32);
impl Drop for Dropped {
    fn drop(&mut self) { RECORD.add(format!("drop {}", self.0)); }
}
impl Value for Dropped {
    fn number(&self) -> u32 { self.0 }
    fn new(n: u32) -> Self { Dropped(n) }
}

macro_rules! combinations {
    ($runs:ident, $kind:literal, $value:ty, $first:expr) => {
        combinations!(@ $runs, $kind, "built", $value, { std::hint::black_box($first) });
        combinations!(@ $runs, $kind, "const", $value, const { $first });
    };
    (@ $runs:ident, $kind:literal, $init:literal, $value:ty, $($first:tt)+) => {{
        tls! {
            static CELL: Cell<Option<$value>> = { let first: Option<$value> = $($first)+; Cell::new(first) };
            static REF: RefCell<Option<$value>> = { let first: Option<$value> = $($first)+; RefCell::new(first) };
            static BARE: Option<$value> = $($first)+;
        }
        fn show(v: &Option<$value>) -> String { format!("{:?}", v.as_ref().map(Value::number)) }
        let name = |ty: &str, how: &str| format!("{} {} {ty} {how}", $init, $kind);
        $runs.push((name("Cell", "with"), || CELL.with(|c| { let old = c.replace(Some(Value::new(2))); let s = show(&old); let now = c.take(); let t = show(&now); c.set(now); s + &t })));
        $runs.push((name("Cell", "try_with"), || CELL.try_with(|c| { let old = c.replace(Some(Value::new(2))); show(&old) }).unwrap()));
        $runs.push((name("Cell", "direct"), || { CELL.set(Some(Value::new(3))); let old = CELL.replace(Some(Value::new(4))); show(&old) + &show(&CELL.take()) }));
        $runs.push((name("RefCell", "with"), || REF.with(|r| { let s = show(&r.borrow()); *r.borrow_mut() = Some(Value::new(2)); s + &show(&r.borrow()) })));
        $runs.push((name("RefCell", "try_with"), || REF.try_with(|r| { *r.borrow_mut() = Some(Value::new(2)); show(&r.borrow()) }).unwrap()));
        $runs.push((name("RefCell", "direct"), || { REF.set(Some(Value::new(3))); REF.with_borrow_mut(|r| *r = Some(Value::new(4))); REF.with_borrow(show) + &show(&REF.take()) }));
        $runs.push((name("bare", "with"), || BARE.with(show)));
        $runs.push((name("bare", "try_with"), || BARE.try_with(show).unwrap()));
    }};
}

pub fn all() -> Vec<String> {
    let mut runs: Vec<(String, fn() -> String)> = Vec::new();
    combinations!(runs, "u32", u32, Some(1));
    combinations!(runs, "Dropped", Dropped, Some(Dropped(1)));
    let mut out = Vec::new();
    for (name, run) in runs {
        // The first thread's values are not dropped at a time that is promised, so only what happens in the run is in the record.
        let said = run();
        out.push(format!("{name}, first thread: {said} {:?}", RECORD.take()));
        let said = on_a_thread(run).unwrap();
        out.push(format!("{name}, thread: {said} {:?}", RECORD.take()));
        static RUN: std::sync::Mutex<Option<fn() -> String>> = std::sync::Mutex::new(None);
        *RUN.lock().unwrap() = Some(run);
        on_a_foreign_thread(|| {
            let run = RUN.lock().unwrap().unwrap();
            let said = run();
            RECORD.add(said);
        });
        out.push(format!("{name}, foreign thread: {:?}", RECORD.take()));
    }
    out
}
