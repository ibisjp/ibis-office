// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What the tests of both ways share: a record of what happened, values that record being built and dropped, and threads.
#![allow(dead_code)]

use std::sync::Mutex;

/// What happened in a case, in order.
pub struct Record(Mutex<Vec<String>>);

impl Record {
    pub const fn new() -> Self {
        Record(Mutex::new(Vec::new()))
    }

    pub fn add(&self, what: impl Into<String>) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).push(what.into());
    }

    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The record in the order of the alphabet: the order values are dropped in is not promised.
    pub fn take_sorted(&self) -> Vec<String> {
        let mut all = self.take();
        all.sort();
        all
    }
}

/// Records being dropped.
pub struct Noisy {
    pub name: &'static str,
    pub record: &'static Record,
}

impl Noisy {
    pub const fn new(name: &'static str, record: &'static Record) -> Self {
        Noisy { name, record }
    }

    /// As [`Noisy::new`], recording that it is built.
    pub fn built(name: &'static str, record: &'static Record) -> Self {
        record.add(format!("build {name}"));
        Noisy { name, record }
    }
}

impl Drop for Noisy {
    fn drop(&mut self) {
        self.record.add(format!("drop {}", self.name));
    }
}

/// Runs `f` on a new thread and waits for the thread's end (its values are dropped by then).
pub fn on_a_thread<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> std::thread::Result<R> {
    std::thread::Builder::new().spawn(f).unwrap().join()
}

/// Runs `f` on a thread Rust did not make.
pub fn on_a_foreign_thread(f: fn()) {
    extern "C" fn start(f: *mut libc::c_void) -> *mut libc::c_void {
        // SAFETY: `f` is the function given below.
        let f: fn() = unsafe { std::mem::transmute::<*mut libc::c_void, fn()>(f) };
        f();
        std::ptr::null_mut()
    }
    // SAFETY: the thread takes a function pointer and is waited for.
    unsafe {
        let mut thread: libc::pthread_t = std::mem::zeroed();
        assert_eq!(libc::pthread_create(&mut thread, std::ptr::null(), start, f as *mut libc::c_void), 0);
        assert_eq!(libc::pthread_join(thread, std::ptr::null_mut()), 0);
    }
}

/// How a panic said itself.
pub fn message(panic: Box<dyn std::any::Any + Send>) -> String {
    panic.downcast_ref::<String>().cloned().or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
}

/// Runs the test `child` of this program in a process of its own for `case`: whether it ended well, and what it wrote.
pub fn in_a_process(case: &str) -> (bool, String) {
    let out = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "child", "--nocapture", "--test-threads=1"]).env("IBIS_TLS_CASE", case).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// The pthread keys the process can still take.
pub fn keys_left() -> usize {
    let mut keys = Vec::new();
    // SAFETY: the keys are made and given back here.
    unsafe {
        let mut key: libc::pthread_key_t = 0;
        while libc::pthread_key_create(&mut key, None) == 0 {
            keys.push(key);
        }
        for key in &keys {
            libc::pthread_key_delete(*key);
        }
    }
    keys.len()
}
