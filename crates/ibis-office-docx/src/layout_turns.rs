// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A document laid out in turns of the window's thread as it opens (K0426, `tasks/doc/design/2026-12-25-k0426-b1-layout-in-turns.md`): between two turns the window draws and takes what
//! is pressed. A turn ends where a block is done; what it laid out stays with the blocks' cache (`flow_layout`'s `PIECES`), its pages are thrown away, and the next one starts at the
//! document's top again, over blocks that are there. So no page is ever made from half a document, and the pages are those of a layout in one go.
//!
//! The blocks go first by themselves, with no pages made (`Turn::next`): only what the pages decide (a block beside a shape, a column of another width) is left to the pages' own pass.
//! Outside a turn nothing here stops anything: an export, the print, MCP and an edit lay out in one go as before.

use std::collections::HashSet;
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher, Hash};
use std::sync::Arc;
use std::time::Duration;

use ibis_doc_model::{FlowDocument, Presentation};

use crate::clock;
use crate::render::shape_view::Resources;

/// The turn of the window's thread going on.
struct Turn {
    slice: Duration,
    started: clock::Instant,
    /// How long the turn worked on blocks no turn before it had laid out. The rest of it went over what was there.
    fresh_time: Duration,
    fresh: usize,
    known: Known,
    /// Whether the layout may stop here: the first pass of a document's pages. The second (the pages' count, the notes numbered by page) lays some of the same blocks another way, so a
    /// layout stopped in it would find them to do again for ever.
    may_stop: bool,
    /// Whether a block of the body is being laid out by itself: the layout may then stop inside it (a table's rows), as nothing uses it but the cache.
    alone: bool,
    stopped: bool,
}

/// What each cell of a table's rows asks for (`Layouter::cell_content_widths`).
pub(crate) type MeasuredRows = Vec<Vec<(f32, f32, f32)>>;

/// What the turns so far have laid out of the document as it is.
#[derive(Default)]
struct Known {
    /// The blocks laid out (their keys' hashes). A block counts as new once: one laid out again (the cache was emptied, its page's number changed) moves nothing on, so the layout does not stop
    /// for it, and the turns come to an end whatever happens to the cache.
    blocks: HashSet<u64>,
    /// The first block of the body the pass without pages has not reached.
    next: usize,
    /// The table of that block when it is one whose columns are fitted to its text: what its rows ask for, as far as they are measured. Every row is
    /// measured before the first is laid out.
    rows: Option<(u32, MeasuredRows)>,
}

ibis_tls::thread_local! {
    static TURN: std::cell::RefCell<Option<Turn>> = const { std::cell::RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Turn) -> R) -> Option<R> {
    TURN.with(|t| t.borrow_mut().as_mut().map(f))
}

/// A block about to be laid out (`laid`); `None` outside a turn.
pub(crate) struct Laying {
    from: clock::Instant,
    fresh_before: Duration,
}

pub(crate) fn laying() -> Option<Laying> {
    with(|t| Laying { from: clock::Instant::now(), fresh_before: t.fresh_time })
}

/// The block of `key` is laid out, and may be kept: not where the layout stopped inside it.
pub(crate) fn laid(laying: Option<Laying>, key: &impl Hash) -> bool {
    let Some(laying) = laying else { return true };
    with(|t| {
        if !t.stopped && t.known.blocks.insert(BuildHasherDefault::<DefaultHasher>::default().hash_one(key)) {
            t.fresh += 1;
            // (With what is inside it, a table's cells, which were counted one by one.)
            t.fresh_time = laying.fresh_before + laying.from.elapsed();
        }
        !t.stopped
    })
    .unwrap_or(true)
}

/// Whether the turn is over: it did at least one block no turn before it had, worked its time on such blocks, and at least as long on them as on going over the rest (a long document would
/// otherwise go over more than it moves on). Once over, it stays so, and what is being laid out is thrown away.
pub(crate) fn over() -> bool {
    with(|t| {
        if !t.stopped && t.may_stop && t.fresh > 0 && t.fresh_time >= t.slice {
            t.stopped = t.slice.is_zero() || t.fresh_time * 2 >= t.started.elapsed();
        }
        t.stopped
    })
    .unwrap_or(false)
}

/// `over`, inside a block: only where nothing uses the block (`block_alone`).
pub(crate) fn over_inside() -> bool {
    with(|t| t.alone).unwrap_or(false) && over()
}

/// The rows of the table `id` that turns before measured, the table being the block laid out by itself.
pub(crate) fn measured_rows(id: u32) -> MeasuredRows {
    with(|t| if t.alone { t.known.rows.take().filter(|(of, _)| *of == id).map(|(_, rows)| rows) } else { None }).flatten().unwrap_or_default()
}

/// They are measured this far.
pub(crate) fn keep_measured_rows(id: u32, rows: &MeasuredRows) {
    with(|t| if t.alone { t.known.rows = Some((id, rows.clone())) });
}

pub(crate) fn block_alone(alone: bool) {
    with(|t| t.alone = alone);
}

pub(crate) fn stopped() -> bool {
    with(|t| t.stopped).unwrap_or(false)
}

/// Whether the body's blocks go first by themselves here, and from which (`reached` tells how far they are).
pub(crate) fn blocks_first() -> Option<usize> {
    with(|t| t.may_stop.then_some(t.known.next)).flatten()
}

pub(crate) fn reached(next: usize) {
    with(|t| t.known.next = next);
}

/// The first pass of a document's pages begins (true) or is through (false).
pub(crate) fn may_stop(may: bool) {
    with(|t| t.may_stop = may);
}

/// The document's pages are all there: what is laid out next is another document (its table of contents written).
pub(crate) fn pages_done() {
    with(|t| t.known = Known::default());
}

/// Ends the turn, also where laying out panics.
struct End;

impl End {
    fn take(self) -> Known {
        TURN.with(|t| t.borrow_mut().take()).map_or_else(Known::default, |t| t.known)
    }
}

impl Drop for End {
    fn drop(&mut self) {
        TURN.with(|t| *t.borrow_mut() = None);
    }
}

fn begin(slice: Duration, known: Known) -> End {
    let turn = Turn { slice, started: clock::Instant::now(), fresh_time: Duration::ZERO, fresh: 0, known, may_stop: false, alone: false, stopped: false };
    TURN.with(|t| *t.borrow_mut() = Some(turn));
    End
}

/// A document being opened: how far its fields and its pages are.
#[derive(Default)]
pub(crate) struct Opening {
    known: Known,
    /// The fonts it is laid out with, and the document as it was read: fonts that come before the end start it again (the page numbers written in it are of the old widths).
    fonts: u64,
    read: Option<Arc<FlowDocument>>,
    pub(crate) fields: super::flow_layout::FieldsOnOpen,
    turns: usize,
}

impl Opening {
    /// One turn of the window's thread. Returns whether the document is ready.
    pub(crate) fn turn(&mut self, presentation: &mut Presentation, res: &Resources, file_name: Option<&str>, slice: Duration) -> bool {
        let fonts = ibis_office_render::shape_view::fonts_generation();
        if self.turns == 0 {
            self.read = presentation.flow.clone();
        } else if self.fonts != fonts {
            presentation.flow = self.read.clone();
            (self.known, self.fields) = Default::default();
        }
        self.fonts = fonts;
        self.turns += 1;
        let turn = begin(slice, std::mem::take(&mut self.known));
        let done = self.fields.update(presentation, res) && super::flow_layout::expand_pages_in_turn(presentation, res, file_name);
        self.known = turn.take();
        done
    }
}

/// Whether the turn has used its time (between two steps of `FieldsOnOpen`, each a whole layout).
pub(crate) fn used_up() -> bool {
    with(|t| t.started.elapsed() >= t.slice).unwrap_or(false)
}
