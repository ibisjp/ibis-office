// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The readings the ルビ dialog puts over kanji (GitHub issue #380, R14): the system's (`ibis_calc::text_order::japanese_reading`, the one place the
//! application asks for them, T28). A reading that still has kanji in it is no reading: the ruby is left for the user to type (D9 A).

use std::cell::Cell;

ibis_tls::thread_local! {
    /// The readings a scenario gives in place of the system's (the tests do not depend on the IME of the machine they run on).
    static GIVEN: Cell<Option<fn(&str) -> Option<String>>> = const { Cell::new(None) };
}

/// The readings `reading` answers from now on in this thread, in place of the system's (`None`: the system's again). For the scenarios.
pub fn give_readings(reading: Option<fn(&str) -> Option<String>>) {
    GIVEN.with(|g| g.set(reading));
}

/// The reading of `text` in hiragana, `None` where the system has none.
pub fn reading(text: &str) -> Option<String> {
    let found = match GIVEN.with(Cell::get) {
        Some(given) => given(text),
        None => ibis_calc::text_order::japanese_reading(text),
    };
    found.filter(|r| !r.is_empty() && !r.chars().any(crate::ruby_pairs::is_kanji))
}
