// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0371: a run ended with `ibis_office_base::end` gives its exit code and all it printed, and on Windows the libraries' ends are not run (a graphics driver never came back from its own).
//! Each case is this test program started again as the run that ends.
#![cfg(not(target_family = "wasm"))]

use ibis_office_base::end;

/// Stands for a library that has work to do when the process ends in order. On Windows a call of the fiber-local storage, which `ExitProcess` makes as it ends the DLLs
/// (the C library's `atexit` is not reached from `std::process::exit` there: it would say nothing whatever the end is).
#[cfg(windows)]
fn work_at_the_end() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FlsAlloc(call: extern "system" fn(*const u8)) -> u32;
        fn FlsSetValue(index: u32, value: *const u8) -> i32;
    }
    extern "system" fn at_the_end(_: *const u8) {
        println!("[the libraries ended]");
    }
    // SAFETY: a function of this program that prints; the value is only not null, which is what has the call made.
    assert!(unsafe { FlsSetValue(FlsAlloc(at_the_end), std::ptr::dangling()) } != 0);
}
#[cfg(not(windows))]
fn work_at_the_end() {
    unsafe extern "C" {
        fn atexit(call: extern "C" fn()) -> i32;
    }
    extern "C" fn at_the_end() {
        println!("[the libraries ended]");
    }
    // SAFETY: a function without arguments that prints.
    assert_eq!(unsafe { atexit(at_the_end) }, 0);
}

/// Not a test of its own: what the cases start.
#[test]
fn run_that_ends() {
    let Ok(case) = std::env::var("K0371_CASE") else { return };
    work_at_the_end();
    println!("[the work is done]");
    match case.as_str() {
        "now" => {
            print!("printed without a new line");
            end::now(7)
        }
        "after" => end::after(|| 3),
        "panic" => end::after(|| panic!("the work fails")),
        "plain" => std::process::exit(5),
        _ => unreachable!(),
    }
}

fn run(case: &str) -> (Option<i32>, String, String) {
    let out = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "run_that_ends", "--nocapture", "--test-threads", "1"]).env("K0371_CASE", case).output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn k0371_t01_the_code_and_what_was_printed_come_out() {
    let (code, printed, _) = run("now");
    assert_eq!(code, Some(7));
    assert!(printed.contains("printed without a new line"), "{printed}");
    assert_eq!(run("after").0, Some(3));
}

#[test]
fn k0371_t02_a_panic_ends_the_run_too() {
    let (code, _, said) = run("panic");
    assert_eq!(code, Some(101));
    assert!(said.contains("the work fails"), "{said}");
}

#[test]
fn k0371_t03_on_windows_the_libraries_do_not_run_their_ends() {
    // "plain" is the end this replaces: it must say that the libraries ended, or the other three show nothing.
    for (case, code, ended) in [("plain", 5, true), ("now", 7, !cfg!(windows)), ("after", 3, !cfg!(windows)), ("panic", 101, !cfg!(windows))] {
        let (got, printed, said) = run(case);
        assert_eq!(got, Some(code), "{case}: {printed}{said}");
        assert!(printed.contains("[the work is done]"), "{case}: {printed}{said}");
        assert_eq!(printed.contains("[the libraries ended]"), ended, "{case}: {printed}");
    }
}
