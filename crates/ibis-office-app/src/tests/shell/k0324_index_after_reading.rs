// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0324 (design: tasks/doc/test-design/K0324.md, S02): a workbook opened in the window a sheet at a time. Once all of it is read, the index of every sheet's formulas is made ahead without an edit, so the
//! first edit does not make it on the window's thread.
use crate::shell::scenario::Scenario;

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0324_s02_the_index_is_made_ahead_once_the_whole_workbook_is_read", s02)]
}

fn s02() {
    let path = crate::shell::scenario::fixture("test/editing/xlsx-sales.xlsx");
    let mut s = Scenario::start_view();
    let loaded = crate::shell::read_file::read_file_staged(&path).unwrap();
    assert!(loaded.rest.is_some(), "read a sheet at a time");
    s.update(|e, w, cx| {
        e.load(loaded.presentation, "xlsx-sales.xlsx".into(), w, cx);
        e.set_loaded_source(loaded.source);
        e.set_book_rest(loaded.rest, w);
    });
    s.settle();
    // The index is made on a thread of its own: up to ten seconds of real time.
    for _ in 0..1000 {
        s.update(|_, w, cx| w.simulate_next_frame(cx));
        s.wait(2);
        let known = s.with(|e, _| {
            let p = e.presentation();
            let formulas = ibis_doc_model::BookView::new(p).formula_cells().len();
            let read = !p.slides.iter().any(ibis_formats::is_unread);
            let held = p.workbook.as_deref().unwrap().calc_index.0.lock().unwrap();
            read && held.as_ref().is_some_and(|i| i.parsed.len() == formulas)
        });
        if known {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("the whole workbook is read and no index of its formulas is made ahead: the first edit makes it on the window's thread");
}
