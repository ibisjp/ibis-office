// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! `thread_local!` with one key does what the standard library's does (tasks/doc/test-design/android-tls-keys.md, 4.1; K01 is in tls_keys.rs).
//!
//! Every case (tests/common/cases.rs) runs with both, and what happened is compared: nothing is written here from what the code does.
//! These run on macOS and Linux too, where the app itself uses the standard library's.
#![cfg(unix)]

mod common;

mod std_way {
    use std::thread::LocalKey as Key;
    use std::thread_local as tls;
    include!("common/cases.rs");
}

mod one_way {
    use ibis_tls::one_key::LocalKey as Key;
    use ibis_tls::one_key_thread_local as tls;
    include!("common/cases.rs");
}

macro_rules! same {
    ($($test:ident = $case:ident($($arg:expr)?);)+) => {
        $(#[test]
        fn $test() {
            // (On threads of their own: a test's thread may have been used before.)
            let std = common::on_a_thread(|| std_way::$case($($arg)?)).unwrap();
            let one = common::on_a_thread(|| one_way::$case($($arg)?)).unwrap();
            assert!(!std.is_empty());
            assert_eq!(std, one);
        })+
    };
}

same! {
    tls_s01_const_values_start_and_keep = s01();
    tls_s02_built_values_start_and_keep = s02();
    tls_s03_built_once_on_the_first_touch = s03();
    tls_s04_other_cells = s04();
    tls_s05_values_that_are_not_send = s05();
    tls_s06_statics_of_one_block_are_apart = s06();
    tls_s07_seen_from_other_modules = s07();
    tls_s08_attributes_are_kept = s08();
    tls_s09_inside_functions = s09();
    tls_s10_ways_of_writing = s10();
    tls_s11_same_name_and_type_are_apart = s11();
    tls_s12_sizes_and_alignments = s12();
    tls_s13_building_touches_others = s13();
    tls_u01_refcell_rules_hold = u01();
    tls_u02_cell_operations = u02();
    tls_u03_closures_and_returns = u03();
    tls_u04_try_with_while_alive = u04();
    tls_u05_direct_operations = u05();
    tls_u06_nested_with_of_one = u06();
    tls_u07_nested_with_of_many = u07();
    tls_t06_t07_p3_each_value_dropped_once = t06_t07_p3();
    tls_t08_dropped_before_join_returns = t08();
    tls_p1_panic_while_building = p1();
    tls_p2_panic_inside_with = p2();
}

/// Touching values while a thread's values are dropped: the standard library itself differs between systems here (keys on Android, a list of
/// its own on macOS and Linux), so the two are compared on Android; elsewhere `check` says what must hold in any case.
macro_rules! teardown {
    ($($test:ident = $case:ident, $check:expr;)+) => {
        $(#[test]
        fn $test() {
            let one = one_way::$case();
            let check: fn(&[String]) -> bool = $check;
            assert!(check(&one), "{one:?}");
            if cfg!(target_os = "android") {
                assert_eq!(std_way::$case(), one);
            }
        })+
    };
}

teardown! {
    tls_t01_own_value_while_dropped = t01, |log| log == ["own: Err(AccessError)"];
    tls_t02_a_living_one_while_dropped = t02, |log| log.len() == 1 && ["Ok(\"one\") Ok(\"two\")", "Ok(\"\") Ok(\"two\")", "Ok(\"one\") Ok(\"\")", "Ok(\"\") Ok(\"\")"].contains(&log[0].as_str());
    tls_t03_a_gone_one_while_dropped = t03, |log| log.iter().all(|l| l == "-" || l.ends_with("Ok(())") || l.ends_with("Err(AccessError)")) && log.contains(&"a sees b: Ok(())".to_string());
    tls_t04_a_new_one_while_dropped = t04, |log| log == ["build new", "new: Ok(\"new\")", "drop new"];
    tls_t05_teardown_ends = t05, |log| !log.is_empty() && log.len() < 100;
}

/// 300 statics touched for the first time do not move a value, nor touch what is borrowed. (The standard library's take a key each on Android.)
#[test]
fn tls_u08_addresses_stay() {
    let one = common::on_a_thread(one_way::u08).unwrap();
    assert_eq!(one, ["true [1, 2, 3] [1, 2, 3]", "44850"]);
    #[cfg(not(target_os = "android"))]
    assert_eq!(common::on_a_thread(std_way::u08).unwrap(), one);
}

#[test]
fn tls_t09_first_touch_at_once() {
    assert_eq!(one_way::t09(100), ["wrong 0"]);
    #[cfg(not(target_os = "android"))]
    assert_eq!(std_way::t09(3), ["wrong 0"]);
}

#[test]
fn tls_t10_many_short_threads() {
    for way in ["t10-std", "t10-one"] {
        let (ok, out) = common::in_a_process(way);
        assert!(ok, "{way}: {out}");
    }
}

/// The process ends in the same way: not by itself, and the panic is told.
#[test]
fn tls_t01_p4_a_panic_while_dropped_ends_the_process() {
    for (case, says) in [("t01-with", "during or after destruction"), ("p4", "in a drop")] {
        for way in ["std", "one"] {
            let (ok, out) = common::in_a_process(&format!("{case}-{way}"));
            assert!(!ok && out.contains(says) && out.contains("thread local panicked on drop") && !out.contains("came back"), "{case} {way}: {out}");
        }
    }
}

/// What a process of its own runs (`common::in_a_process`); nothing otherwise.
#[test]
fn child() {
    let Ok(case) = std::env::var("IBIS_TLS_CASE") else { return };
    match case.as_str() {
        "t10-std" => std_way::t10(),
        "t10-one" => one_way::t10(),
        "t01-with-std" => std_way::t01_with(),
        "t01-with-one" => one_way::t01_with(),
        "p4-std" => std_way::p4(),
        "p4-one" => one_way::p4(),
        other => panic!("no such case: {other}"),
    }
    println!("came back");
}

/// Other systems than Android keep the standard library's type, so nothing changes there.
#[cfg(not(any(target_os = "android", feature = "one-key")))]
#[test]
fn tls_v01_other_systems_use_std() {
    ibis_tls::thread_local! { static A: std::cell::Cell<u32> = const { std::cell::Cell::new(1) }; }
    let a: &'static std::thread::LocalKey<std::cell::Cell<u32>> = &A;
    assert_eq!(a.get(), 1);
}

/// `cargo test --release -p ibis-tls -- --ignored --nocapture tls_v05`
#[test]
#[ignore = "a measurement; run it alone on a quiet machine"]
fn tls_v05_time_of_a_touch() {
    let middle = |f: fn() -> f64| {
        let mut times: Vec<f64> = (0..7).map(|_| f()).collect();
        times.sort_by(f64::total_cmp);
        times[3]
    };
    println!("ns a touch                 std     one key");
    println!("Cell, 1 static          {:>6.2}  {:>6.2}", middle(|| std_way::time_of_a_touch(1)), middle(|| one_way::time_of_a_touch(1)));
    // (More than a process has keys for with the standard library's on Android.)
    let many = if cfg!(target_os = "android") { f64::NAN } else { middle(|| std_way::time_of_a_touch(300)) };
    let one = middle(|| one_way::time_of_a_touch(300));
    println!("Cell, 300 statics       {many:>6.2}  {one:>6.2}");
    println!("RefCell borrow_mut      {:>6.2}  {:>6.2}", middle(std_way::time_of_a_borrow), middle(one_way::time_of_a_borrow));
    let many = if cfg!(target_os = "android") { f64::NAN } else { middle(std_way::time_of_a_first_touch) };
    println!("the first touch         {many:>6.1}  {:>6.1}", middle(one_way::time_of_a_first_touch));
    assert!(one < 10.0 * middle(|| one_way::time_of_a_touch(1)).max(1.0));
}
