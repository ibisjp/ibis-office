// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issues #350, #351: an M expression nested without end is refused in the 2 MiB of a thread (it does not overflow the stack).
use std::sync::mpsc;
use std::time::Duration;

fn within(what: &'static str, work: impl FnOnce() + Send + 'static) {
    let (send, receive) = mpsc::channel();
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            work();
            let _ = send.send(());
        })
        .unwrap();
    if receive.recv_timeout(Duration::from_secs(60)).is_err() {
        panic!("{what}: not done in 60 s");
    }
}

const N: usize = 100_000;

#[test]
fn an_expression_nested_without_end_is_refused() {
    within("m expression", || {
        for text in [format!("{}1{}", "(".repeat(N), ")".repeat(N)), format!("{}1", "-".repeat(N)), format!("{}1", "1 ?? ".repeat(N)), format!("{}1", "not ".repeat(N)), format!("{}1", "let a = ".repeat(N)), format!("{}1", "{".repeat(N))] {
            assert!(ibis_m_lang::parse::parse(&text).is_err());
        }
    });
}
