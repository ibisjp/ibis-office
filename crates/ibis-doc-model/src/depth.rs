// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! How deep the parsers of expressions and nested data of this crate may recurse (GitHub issues #350, #351): a formula, a condition, a schema or a step of `((((...` or `----...` without end takes a
//! frame of the stack for each level and overflows it (the whole program is gone then, not the file alone). A recursive function takes a `Depth::enter()` first and gives up (an error, nothing,
//! `None`: what suits it) when there is none.
use std::cell::Cell;

/// The deepest nesting the parsers follow: the limit of nested parts of the readers (`ibis_ooxml::nesting::MAX_ELEMENT_NESTING`), the number a document is held to everywhere else.
pub const MAX_PARSE_DEPTH: usize = 256;

ibis_tls::thread_local! {
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// One level of recursion taken; given back when it is dropped.
pub(crate) struct Depth;

impl Depth {
    /// A level, or `None` when `MAX_PARSE_DEPTH` levels of this thread are taken.
    pub(crate) fn enter() -> Option<Depth> {
        DEPTH.with(|d| {
            if d.get() >= MAX_PARSE_DEPTH {
                None
            } else {
                d.set(d.get() + 1);
                Some(Depth)
            }
        })
    }
}

impl Drop for Depth {
    fn drop(&mut self) {
        DEPTH.with(|d| d.set(d.get().saturating_sub(1)));
    }
}
