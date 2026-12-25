// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Drawing each page once (K0304): the PDF, the pictures and the print of a document, and a drawing put on the clipboard. The window draws again when a picture comes (the
//! browser's own resizing, an address fetched, a border's picture, a character the browser sets in vertical text); these do not, and lost what came late. The one place for it:
//! while a `DrawnOnce` is held, what can be made at once is made at once (`on`), and what cannot says so (`waits`), so that whoever draws waits for it and draws again
//! (`web_pdf::make`); a picture that cannot be had is counted (`lost`), so that the result says it is not there.
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

ibis_tls::thread_local! {
    static HELD: Cell<usize> = const { Cell::new(0) };
    static WAITS: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
    static LOST: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
}

/// What the pictures of the drawing came to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// On their way when they were drawn: drawn again after a while, they may be there.
    pub waiting: usize,
    /// Cannot be had (broken, over the limit, an address that does not answer).
    pub lost: usize,
}

/// Each page is drawn once for as long as this is held (on this thread).
pub struct DrawnOnce(());

/// Starts it; the counts start again with the outermost.
pub fn begin() -> DrawnOnce {
    if HELD.with(|h| h.replace(h.get() + 1)) == 0 {
        WAITS.with(|w| w.borrow_mut().clear());
        LOST.with(|l| l.borrow_mut().clear());
    }
    DrawnOnce(())
}

impl DrawnOnce {
    pub fn outcome(&self) -> Outcome {
        Outcome { waiting: WAITS.with(|w| w.borrow().len()), lost: LOST.with(|l| l.borrow().len()) }
    }
}

impl Drop for DrawnOnce {
    fn drop(&mut self) {
        HELD.with(|h| h.set(h.get().saturating_sub(1)));
    }
}

/// Whether the page being drawn is drawn once: nothing is left to come later that can be made now.
pub fn on() -> bool {
    HELD.with(|h| h.get() > 0)
}

fn key(what: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    what.hash(&mut hasher);
    hasher.finish()
}

/// The picture `what` was asked for and is not there yet.
pub fn waits(what: impl Hash) {
    if on() {
        WAITS.with(|w| w.borrow_mut().insert(key(&what)));
    }
}

/// The picture `what` was asked for and cannot be had.
pub fn lost(what: impl Hash) {
    if on() {
        LOST.with(|l| l.borrow_mut().insert(key(&what)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn k0304_the_counts_are_of_the_drawing_held_and_each_picture_counts_once() {
        waits("before");
        assert!(!on());
        let drawing = begin();
        assert!(on());
        assert_eq!(drawing.outcome(), Outcome::default());
        waits("a");
        waits("a");
        lost("b");
        let inner = begin();
        waits("c");
        drop(inner);
        assert!(on(), "the outer one still holds");
        assert_eq!(drawing.outcome(), Outcome { waiting: 2, lost: 1 });
        drop(drawing);
        assert!(!on());
        assert_eq!(begin().outcome(), Outcome::default());
    }
}
