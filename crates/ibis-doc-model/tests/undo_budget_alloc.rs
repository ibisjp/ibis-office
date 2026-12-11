// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #350 T16 (U4): the bytes the undo history counts a step as are not fewer than the heap the step really holds. The heap is measured by an allocator of this test
//! binary that counts what is allocated and freed (not in the program). Measured 2026-12-05: a short text 1.52, a text of 100 KB 1.02, a frame 1.14, 100 boxes inserted 2.35,
//! 100 boxes deleted 1.82. Each step is measured as the heap the history holds after it, less before it, with the document's own
//! change taken out (the same edit applied to a copy of the document without history).

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, Ordering};

use ibis_doc_model::geometry::EmuRect;
use ibis_doc_model::{Command, Document, Presentation, Shape};

struct Counting;
static LIVE: AtomicIsize = AtomicIsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LIVE.fetch_add(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        LIVE.fetch_add(new_size as isize - layout.size() as isize, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn live() -> isize {
    LIVE.load(Ordering::Relaxed)
}

/// The heap a document's history holds: the document with its history, less the same document made again without it.
fn history_heap(doc: &Document) -> isize {
    let before = live();
    let without = Document::new(doc.presentation().clone());
    let presentation_only = live() - before;
    drop(without);
    // The heap of `doc` is not measurable from outside: measure a clone (the history and the presentation) and take the presentation out.
    let before = live();
    let copy = doc.clone();
    let whole = live() - before;
    drop(copy);
    whole - presentation_only
}

/// T16: for steps of several kinds and sizes the history's count is at least 0.9 of the heap it holds and at most 4 times it (the design's range); the counts are printed.
#[test]
fn issue350_size_estimate_matches_heap() {
    let mut doc = Document::new(Presentation::new());
    let slide = doc.presentation().slides[0].id;
    let shape = doc.ids().new_shape_id();
    doc.execute(vec![Command::InsertShape { slide, shapes: vec![(0, Shape::text_box(shape, EmuRect::new(0, 0, 100, 50), "start"))] }]).unwrap();
    let mut cases: Vec<(&str, Box<dyn Fn(&mut Document)>)> = Vec::new();
    cases.push(("a short text", Box::new(move |d: &mut Document| d.execute(vec![Command::SetText { slide, shape, text: "abc".into() }]).unwrap())));
    cases.push(("a text of 100 KB", Box::new(move |d: &mut Document| d.execute(vec![Command::SetText { slide, shape, text: "q".repeat(100_000) }]).unwrap())));
    cases.push(("a text of 100 KB set again", Box::new(move |d: &mut Document| d.execute(vec![Command::SetText { slide, shape, text: "r".into() }]).unwrap())));
    cases.push(("a frame", Box::new(move |d: &mut Document| d.execute(vec![Command::SetFrame { slide, frames: vec![(shape, EmuRect::new(5, 5, 50, 50))], with_attached: true }]).unwrap())));
    cases.push((
        "100 boxes inserted",
        Box::new(move |d: &mut Document| {
            let shapes = (0..100).map(|i| (1 + i, Shape::text_box(d.ids().new_shape_id(), EmuRect::new(0, 0, 10, 10), "box"))).collect();
            d.execute(vec![Command::InsertShape { slide, shapes }]).unwrap()
        }),
    ));
    cases.push((
        "100 boxes deleted",
        Box::new(move |d: &mut Document| {
            let ids: Vec<_> = d.presentation().slide(slide).unwrap().shapes.iter().map(|s| s.id).filter(|id| *id != shape).collect();
            d.execute(vec![Command::DeleteShape { slide, shapes: ids, with_attached: true }]).unwrap()
        }),
    ));
    let mut report = Vec::new();
    for (name, edit) in &cases {
        let heap_before = history_heap(&doc);
        let count_before = doc.history_bytes() as isize;
        edit(&mut doc);
        let heap = history_heap(&doc) - heap_before;
        let count = doc.history_bytes() as isize - count_before;
        report.push(format!("{name}: counted {count}, heap {heap}, {:.2}", count as f64 / heap.max(1) as f64));
        assert!(count as f64 >= 0.9 * heap as f64 && count as f64 <= 4.0 * heap.max(1) as f64, "T16: {name}: counted {count} bytes, the heap is {heap}");
    }
    eprintln!("{}", report.join("\n"));
}
