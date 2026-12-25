// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A workbook read a sheet at a time (GitHub issue #418): opening reads the sheet the file shows and stands the others in as empty sheets
//! of their names (`Sheet::unread`); the rest is read afterwards, a sheet at each step (`BookRest::step`), the sheet asked for first
//! (`BookRest::read_now`), and the whole workbook's last steps (the hidden sheets, the formulas the file has no value for, the pivot
//! tables built on opening...) when the last sheet is in (`BookRest::finish`, which also gives the `Source` a save needs).
//!
//! The reading is the one of `reader::read_xlsx_core`, the same code a whole read runs: an `async` function that stops after each sheet
//! (`yield_now`) when it is staged, driven here by polling it (no executor, no thread: the browser has one).

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

use ibis_doc_model::{Media, Presentation, ShapeKind, Slide, SlideId};

use super::{Package, Source, SourceMap};
use crate::{Error, Kind};

/// A sheet read after opening: its page (in place of the stand-in of the same id) and what it brings with it.
pub struct BookPiece {
    /// Its position among the pages.
    pub position: usize,
    pub slide: Slide,
    /// The pictures it adds to the model's (`Presentation::media`, after those of the model now).
    pub media: Vec<Media>,
    /// The ids it took (`Presentation::take_ids_to`).
    pub ids_to: u64,
}

impl BookPiece {
    /// Puts the sheet read into `presentation` in place of its stand-in. Returns its page, or `None` where the page is not the stand-in it
    /// was (the model was replaced meanwhile).
    pub fn put_into(self, presentation: &mut Presentation) -> Option<SlideId> {
        presentation.slides.get(self.position).filter(|s| s.id == self.slide.id && is_unread(s))?;
        presentation.slides[self.position] = self.slide;
        presentation.media.extend(self.media);
        presentation.take_ids_to(self.ids_to);
        Some(presentation.slides[self.position].id)
    }
}

/// The sheets of `slide` with a formula that has no value yet marked as waiting (`Sheet::calc_waiting`): the sheets they refer to may not be read.
pub(crate) fn mark_calc_waiting(slide: &mut Slide) {
    for shape in &mut slide.shapes {
        if let ShapeKind::Sheet(sheet) = &mut shape.kind {
            if sheet.cells.iter().any(|c| c.formula.is_some() && matches!(c.value, ibis_doc_model::CellValue::Empty)) {
                *Arc::make_mut(sheet).calc_waiting = true;
            }
        }
    }
}

/// Whether `slide` is a sheet not read yet (`Sheet::unread`).
pub fn is_unread(slide: &Slide) -> bool {
    slide.shapes.iter().any(|s| matches!(&s.kind, ShapeKind::Sheet(sheet) if *sheet.unread))
}

/// What the reading and its driver share: the sheets asked for first, and what was read since the driver last looked.
#[derive(Default)]
pub(crate) struct Staging {
    state: Mutex<StagingState>,
}

#[derive(Default)]
struct StagingState {
    wanted: Vec<usize>,
    first: Option<(Presentation, crate::save::xlsx::SourceMap)>,
    pieces: Vec<BookPiece>,
    /// How many sheets there are and how many are read.
    total: usize,
    read: usize,
    /// The sheets that could not be read (name, why), not told yet: read as empty sheets, the workbook is not saved (`BookRest::take_broken`).
    broken: Vec<(String, String)>,
}

impl Staging {
    fn lock(&self) -> std::sync::MutexGuard<'_, StagingState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The sheet to read next: one asked for, not read yet, if any.
    pub(crate) fn next_wanted(&self, done: &[bool]) -> Option<usize> {
        let mut state = self.lock();
        while let Some(at) = state.wanted.pop() {
            if done.get(at) == Some(&false) {
                return Some(at);
            }
        }
        None
    }

    /// A sheet that could not be read: the reading goes on, the sheet empty.
    pub(crate) fn broke(&self, name: &str, why: &Error) {
        self.lock().broken.push((name.to_string(), why.to_string()));
    }

    pub(crate) fn set_total(&self, total: usize) {
        self.lock().total = total;
    }

    /// The model as opening shows it: the first sheet read, the others standing in.
    pub(crate) fn set_first(&self, presentation: Presentation, map: crate::save::xlsx::SourceMap) {
        let mut state = self.lock();
        state.first = Some((presentation, map));
        state.read += 1;
    }

    pub(crate) fn push(&self, piece: BookPiece) {
        let mut state = self.lock();
        state.pieces.push(piece);
        state.read += 1;
    }
}

/// Lets the reading stop where it is staged (after a sheet): ready the second time it is polled.
pub(crate) struct Yield(bool);

impl Future for Yield {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
        }
    }
}

pub(crate) fn yield_now() -> Yield {
    Yield(false)
}

/// Runs `future` to its end here (it waits on nothing but `yield_now`).
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(value) = future.as_mut().poll(&mut cx) {
            return value;
        }
    }
}

/// The reading's end: the whole model, the parts it came from, and which pages the workbook's last steps changed.
pub(crate) type BookRead = (Presentation, crate::save::xlsx::SourceMap, Vec<bool>);

type Reading = Pin<Box<dyn Future<Output = Result<BookRead, Error>> + Send>>;

/// The rest of a workbook opened a sheet at a time (see the module).
pub struct BookRest {
    staging: Arc<Staging>,
    reading: Option<Reading>,
    end: Option<Result<BookRead, Error>>,
    package: Package,
    source_sha256: [u8; 32],
}

impl BookRest {
    fn poll(&mut self) -> bool {
        if self.end.is_some() {
            return true;
        }
        let Some(reading) = self.reading.as_mut() else { return true };
        let mut cx = Context::from_waker(Waker::noop());
        if let Poll::Ready(end) = reading.as_mut().poll(&mut cx) {
            self.reading = None;
            self.end = Some(end);
            return true;
        }
        false
    }

    fn take_pieces(&self) -> Vec<BookPiece> {
        std::mem::take(&mut self.staging.lock().pieces)
    }

    /// One step: the next sheet read (none when the reading is at its end). `finished` says whether the reading is at its end.
    pub fn step(&mut self) -> Vec<BookPiece> {
        self.poll();
        self.take_pieces()
    }

    /// The sheet at `position` read now (and whatever was read on the way); nothing when it is read already.
    pub fn read_now(&mut self, position: usize) -> Vec<BookPiece> {
        self.staging.lock().wanted.push(position);
        let mut pieces = self.take_pieces();
        while !pieces.iter().any(|p| p.position == position) {
            if self.poll() {
                pieces.extend(self.take_pieces());
                break;
            }
            pieces.extend(self.take_pieces());
        }
        pieces
    }

    /// The sheets found to be unreadable since this was last asked (name, why): the rest of the workbook is shown, and these told (GitHub issue
    /// #418, T22). The sheet is empty in the model, so the workbook must not be saved over its file.
    pub fn take_broken(&self) -> Vec<(String, String)> {
        std::mem::take(&mut self.staging.lock().broken)
    }

    /// Whether every sheet is read (what is left is `finish`).
    pub fn finished(&mut self) -> bool {
        self.end.is_some()
    }

    /// How many sheets are not read yet.
    pub fn left(&self) -> usize {
        let state = self.staging.lock();
        state.total.saturating_sub(state.read)
    }

    /// The rest read to its end and put into `presentation` (the model opened, with what the window did to it since: its rows fitted):
    /// the pages still standing in and those the workbook's last steps changed come from the reading, the others stay; the workbook's own
    /// things (its sheets, names, pictures) are the reading's. Returns the pages taken from the reading and the `Source` a save needs, whose
    /// baseline is the model as it is then (nothing was changed by the person before: any change reads the rest first).
    pub fn finish(mut self, presentation: &mut Presentation) -> Result<(Vec<SlideId>, Source, Vec<(String, String)>), Error> {
        while !self.poll() {}
        let (read, map, changed) = self.end.take().expect("the reading's end")?;
        let broken = self.take_broken();
        let mut taken = Vec::new();
        for (position, slide) in read.slides.iter().enumerate() {
            let keep = presentation.slides.get(position).is_some_and(|mine| mine.id == slide.id && !is_unread(mine)) && !changed.get(position).copied().unwrap_or(true);
            if keep {
                // The sheet stays as it is; what it was waiting for is read.
                for shape in &mut presentation.slides[position].shapes {
                    if let ShapeKind::Sheet(sheet) = &mut shape.kind {
                        if *sheet.calc_waiting {
                            *Arc::make_mut(sheet).calc_waiting = false;
                        }
                    }
                }
                continue;
            }
            match presentation.slides.get_mut(position) {
                Some(mine) if mine.id == slide.id => *mine = slide.clone(),
                _ => return Err(Error::new("the workbook read later does not match the one opened")),
            }
            taken.push(slide.id);
        }
        presentation.workbook = read.workbook.clone();
        presentation.media = read.media.clone();
        presentation.slide_size = read.slide_size;
        presentation.typeface_traits = read.typeface_traits.clone();
        presentation.take_ids_to(read.next_free_id());
        let source = Source {
            kind: Kind::Workbook,
            package: self.package,
            from_text: false,
            baseline: presentation.clone(),
            map: SourceMap::Workbook(map),
            new_slides: Default::default(),
            new_charts: Default::default(),
            chart_data: Default::default(),
            chart_workbook_ok: Default::default(), made_rich: Default::default(),
            source_sha256: self.source_sha256,
            raw_markdown: None,
        };
        Ok((taken, source, broken))
    }
}

/// Opens the workbook in `data` (an .xlsx package) a sheet at a time: the model as opening shows it, its `Source` (to stand until
/// `BookRest::finish` gives the real one), and the rest. A workbook that cannot be read so (one whose new charts read the cells of every
/// sheet, `chartEx`) is read whole, with no rest.
pub(crate) fn open_staged(data: Arc<[u8]>) -> Result<(super::Opened, Option<BookRest>), Error> {
    let source_sha256 = super::sha256_bytes(&data);
    let package = Package::open(data.clone())?;
    let staging = Arc::new(Staging::default());
    let shared = staging.clone();
    let mut reading: Reading = Box::pin(async move {
        let reader = crate::package::Package::new(&data)?;
        crate::reader::read_xlsx_core(&reader, None, Some(&shared)).await
    });
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(end) = reading.as_mut().poll(&mut cx) {
            let (presentation, map, _) = end?;
            let source = Source { kind: Kind::Workbook, package, from_text: false, baseline: presentation.clone(), map: SourceMap::Workbook(map), new_slides: Default::default(), new_charts: Default::default(), chart_data: Default::default(), chart_workbook_ok: Default::default(), made_rich: Default::default(), source_sha256, raw_markdown: None };
            return Ok((super::Opened { presentation, source }, None));
        }
        let first = staging.lock().first.take();
        if let Some((presentation, map)) = first {
            let source = Source { kind: Kind::Workbook, package: package.clone(), from_text: false, baseline: presentation.clone(), map: SourceMap::Workbook(map), new_slides: Default::default(), new_charts: Default::default(), chart_data: Default::default(), chart_workbook_ok: Default::default(), made_rich: Default::default(), source_sha256, raw_markdown: None };
            let rest = BookRest { staging, reading: Some(reading), end: None, package, source_sha256 };
            return Ok((super::Opened { presentation, source }, Some(rest)));
        }
    }
}
