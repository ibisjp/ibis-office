// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! How far reading or writing a file has got, for the bar of the box a window shows meanwhile (opening, and saving: K0200).
//!
//! Each window has its own [`Progress`] (K0200 R12: one window's save does not move another's bar). The work reports to the
//! progress of the thread it runs on ([`Progress::run`]); work on a thread that was given none reports to one of the process
//! (the command line, the tests), which nothing shows. The value only goes forward.
//!
//! Opening reports in stages, each a part (`lo`..`hi`, in thousandths) of the whole. Saving (K0200) has two halves: the first
//! (0 to 1/2) is the parts of the package made (`made parts / all parts`), the second (1/2 to 1) the bytes written
//! (`written / all`); a file that is not a package is one part (K0200 D2).

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, Mutex};

const WHOLE: u32 = 1000;
const HALF: u32 = 500;

#[derive(Default)]
struct Inner {
    value: AtomicU32,
    lo: AtomicU32,
    hi: AtomicU32,
    rows_total: AtomicU64,
    rows_done: AtomicU64,
    rows_from: AtomicU32,
    rows_to: AtomicU32,
    saving: AtomicBool,
    parts_total: AtomicU64,
    parts_done: AtomicU64,
    bytes_total: AtomicU64,
    bytes_done: AtomicU64,
    /// The bytes of several files are counted as one (`bytes_begin_all`): a file's own `bytes_begin` does not start the count again.
    bytes_all: AtomicBool,
    /// This process was started to make a file for a window's save (`CHILD_VARIABLE`): what a save of it goes to is written for that window (`to_parent`).
    to_parent: AtomicBool,
    /// Every value it went to, when asked for (`record`: the tests of K0200 R2 to R4).
    log: Mutex<Option<Vec<u32>>>,
}

/// The progress of one window's reading or writing of a file: 0 to 1. Cloned, it is the same progress.
#[derive(Clone)]
pub struct Progress(Arc<Inner>);

impl Default for Progress {
    fn default() -> Self {
        let progress = Self(Arc::new(Inner::default()));
        progress.reset();
        progress
    }
}

impl std::fmt::Debug for Progress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Progress({})", self.current())
    }
}

ibis_tls::thread_local! {
    static CURRENT: RefCell<Option<Progress>> = const { RefCell::new(None) };
}

/// The progress of work done where no window gave one.
static PROCESS: LazyLock<Progress> = LazyLock::new(Progress::default);

/// The progress the work on this thread reports to.
fn sink() -> Progress {
    CURRENT.with(|c| c.borrow().clone()).unwrap_or_else(|| PROCESS.clone())
}

impl Progress {
    pub fn new() -> Self {
        Self::default()
    }

    /// Run `work` on this thread with what it reports going to this progress.
    pub fn run<R>(&self, work: impl FnOnce() -> R) -> R {
        let before = CURRENT.with(|c| c.replace(Some(self.clone())));
        struct Restore(Option<Progress>);
        impl Drop for Restore {
            fn drop(&mut self) {
                let before = self.0.take();
                CURRENT.with(|c| *c.borrow_mut() = before);
            }
        }
        let _restore = Restore(before);
        work()
    }

    /// How far it has got: 0 to 1.
    pub fn current(&self) -> f32 {
        self.0.value.load(Relaxed) as f32 / WHOLE as f32
    }

    /// Start a new file to read: 0, and the whole range for the next stages.
    pub fn reset(&self) {
        let i = &self.0;
        i.value.store(0, Relaxed);
        i.lo.store(0, Relaxed);
        i.hi.store(WHOLE, Relaxed);
        i.rows_total.store(0, Relaxed);
        i.rows_done.store(0, Relaxed);
        i.rows_from.store(0, Relaxed);
        i.rows_to.store(WHOLE, Relaxed);
        i.saving.store(false, Relaxed);
        i.parts_total.store(0, Relaxed);
        i.parts_done.store(0, Relaxed);
        i.bytes_total.store(0, Relaxed);
        i.bytes_done.store(0, Relaxed);
        i.bytes_all.store(false, Relaxed);
    }

    /// Start a save (K0200): 0, and the packages written from now on count their parts in the first half.
    pub fn begin_save(&self) {
        self.reset();
        self.0.saving.store(true, Relaxed);
    }

    /// Whether a save is reported (`begin_save` and not yet `end`).
    pub fn is_saving(&self) -> bool {
        self.0.saving.load(Relaxed)
    }

    /// The save is over: what is written after this (a package made while a file is read) does not move it.
    pub fn end(&self) {
        self.0.saving.store(false, Relaxed);
    }

    fn advance(&self, thousandths: u32) {
        let thousandths = thousandths.min(WHOLE);
        let before = self.0.value.fetch_max(thousandths, Relaxed);
        if thousandths > before && self.0.to_parent.load(Relaxed) && self.is_saving() {
            // One line on the error output, which the window that started this program reads (`child_line`).
            eprintln!("{CHILD_MARK}{thousandths}");
        }
        if thousandths > before
            && let Ok(mut log) = self.0.log.lock()
            && let Some(log) = log.as_mut()
        {
            log.push(thousandths);
        }
    }

    /// Keep every value it goes to from now on (`recorded`).
    pub fn record(&self) {
        if let Ok(mut log) = self.0.log.lock() {
            *log = Some(Vec::new());
        }
    }

    /// The values it went to since `record` (0 to 1), in order.
    pub fn recorded(&self) -> Vec<f32> {
        self.0.log.lock().ok().and_then(|log| log.clone()).unwrap_or_default().into_iter().map(|v| v as f32 / WHOLE as f32).collect()
    }

    fn span(&self, lo: u32, hi: u32) {
        self.0.lo.store(lo, Relaxed);
        self.0.hi.store(hi, Relaxed);
    }

    fn fraction(&self, fraction: f64) {
        let (lo, hi) = (self.0.lo.load(Relaxed), self.0.hi.load(Relaxed));
        self.advance((lo as f64 + hi.saturating_sub(lo) as f64 * fraction.clamp(0.0, 1.0)) as u32);
    }

    /// A package of `total` parts is about to be made (K0200 R2).
    fn parts_begin(&self, total: u64) {
        if self.is_saving() {
            self.0.parts_total.store(total.max(1), Relaxed);
            self.0.parts_done.store(0, Relaxed);
        }
    }

    /// One more part of the package is made: the first half, `made / all` of it.
    fn part_done(&self) {
        if !self.is_saving() {
            return;
        }
        let done = self.0.parts_done.fetch_add(1, Relaxed) + 1;
        let total = self.0.parts_total.load(Relaxed).max(1);
        self.advance((HALF as u64 * done.min(total) / total) as u32);
    }

    /// The file is made (all its parts): the first half is over.
    pub fn made(&self) {
        if self.is_saving() {
            self.advance(HALF);
        }
    }

    /// `total` bytes are about to be written (K0200 R3).
    pub fn bytes_begin(&self, total: u64) {
        if self.is_saving() && !self.0.bytes_all.load(Relaxed) {
            self.made();
            self.0.bytes_total.store(total.max(1), Relaxed);
            self.0.bytes_done.store(0, Relaxed);
        }
    }

    /// The bytes of several files, `total` in all, are about to be written (the pictures of an export): each file's `bytes_begin` is a part of them.
    pub fn bytes_begin_all(&self, total: u64) {
        self.bytes_begin(total);
        self.0.bytes_all.store(true, Relaxed);
    }

    /// A program this save started (`CHILD_VARIABLE`) has got `thousandths` of the way through its work (`child_line`): the work is the making of the file, the first half.
    pub fn from_child(&self, thousandths: u32) {
        if self.is_saving() {
            self.advance(HALF * thousandths.min(WHOLE) / WHOLE);
        }
    }

    /// How many bytes the second half is of (the last `bytes_begin`; 0 before it).
    pub fn bytes_total(&self) -> u64 {
        self.0.bytes_total.load(Relaxed)
    }

    /// `bytes` more were written: the second half, `written / all` of it; 1 only when all are.
    pub fn bytes_written(&self, bytes: u64) {
        if !self.is_saving() {
            return;
        }
        let done = self.0.bytes_done.fetch_add(bytes, Relaxed) + bytes;
        let total = self.0.bytes_total.load(Relaxed).max(1);
        let second = if done >= total { HALF } else { (HALF as u64 * done / total).min(HALF as u64 - 1) as u32 };
        self.advance(HALF + second);
    }
}

// ----- A program started to make a file for a window's save (the export's `--export`) ------------------------------------------

/// The variable a program started for a window's save is given: it writes how far it has got on its error output, a line each (`report_to_parent`), and the window reads them
/// (`child_line`, `Progress::from_child`). One way for every export that makes its file in a program of its own (K0200 T5).
pub const CHILD_VARIABLE: &str = "IBIS_PROGRESS_TO_PARENT";

/// The start of a line of how far the program has got (a control character no message starts with), then the thousandths.
const CHILD_MARK: &str = "\u{1}ibis-progress ";

/// When this program was started for a window's save (`CHILD_VARIABLE`): what its saves go to (`pages_begin` and the file written) is written for the window.
pub fn report_to_parent() {
    if std::env::var_os(CHILD_VARIABLE).is_some() {
        PROCESS.0.to_parent.store(true, Relaxed);
    }
}

/// The thousandths a line of the program's error output says (`None`: a line of its own, a message).
pub fn child_line(line: &str) -> Option<u32> {
    line.trim_end().strip_prefix(CHILD_MARK)?.parse().ok()
}

/// An export is about to draw `total` pages (slides, sheets: K0200 D3), its first half. Counted when a save of a window is reported, or when this program was started for one
/// (`report_to_parent`: the reading of the file before is not counted).
pub fn pages_begin(total: u64) {
    let s = sink();
    if s.0.to_parent.load(Relaxed) && !s.is_saving() {
        s.begin_save();
    }
    s.parts_begin(total);
}

/// One more page is drawn.
pub fn page_done() {
    sink().part_done();
}

// ----- What the work reports, to the progress of its thread --------------------------------------------------------------

/// Start a new file to read. A file read while a save is reported (a save that writes the file and reads it again: a theme changed) is a step of the save: its stages do not
/// move the save's progress.
pub fn reset() {
    let s = sink();
    if !s.is_saving() {
        s.reset();
    }
}

/// The part of the whole (thousandths) the stages after this report in.
pub fn span(lo: u32, hi: u32) {
    let s = sink();
    if !s.is_saving() {
        s.span(lo, hi);
    }
}

/// The part of the current span a stage ends at, `fraction` of the way (0 to 1) through it.
pub fn fraction(fraction: f64) {
    let s = sink();
    if !s.is_saving() {
        s.fraction(fraction);
    }
}

/// Sheets' XML of `total` bytes in all are about to be read, taking the part `from`..`to` (0 to 1) of the stage.
pub fn rows_begin(total: u64, from: f64, to: f64) {
    let s = sink();
    s.0.rows_from.store((from * WHOLE as f64) as u32, Relaxed);
    s.0.rows_to.store((to * WHOLE as f64) as u32, Relaxed);
    s.0.rows_total.store(total.max(1), Relaxed);
    s.0.rows_done.store(0, Relaxed);
}

/// `bytes` more of the sheets' XML were read.
pub fn rows_done(bytes: u64) {
    let s = sink();
    if s.is_saving() {
        return;
    }
    let (from, to) = (s.0.rows_from.load(Relaxed) as f64 / WHOLE as f64, s.0.rows_to.load(Relaxed) as f64 / WHOLE as f64);
    let done = s.0.rows_done.fetch_add(bytes, Relaxed) + bytes;
    let total = s.0.rows_total.load(Relaxed).max(1);
    s.fraction(from + (to - from) * (done as f64 / total as f64).min(1.0));
}

/// A package of `total` parts is about to be made (saving only).
pub fn parts_begin(total: u64) {
    sink().parts_begin(total);
}

/// One more part of the package is made (saving only).
pub fn part_done() {
    sink().part_done();
}

/// The progress of this thread's work: what a writer that runs on it reports to.
pub fn of_this_thread() -> Progress {
    sink()
}

/// How far the work on this thread has got: 0 to 1.
pub fn current() -> f32 {
    sink().current()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_counts_parts_then_bytes_and_never_goes_back() {
        let p = Progress::new();
        p.begin_save();
        p.run(|| {
            parts_begin(4);
            let mut seen = Vec::new();
            for _ in 0..4 {
                part_done();
                seen.push(current());
            }
            assert_eq!(seen, [0.125, 0.25, 0.375, 0.5]);
        });
        p.bytes_begin(1000);
        p.bytes_written(400);
        assert_eq!(p.current(), 0.7);
        p.bytes_written(599);
        assert!(p.current() < 1.0, "not 1 before the last byte");
        p.bytes_written(1);
        assert_eq!(p.current(), 1.0);
    }

    #[test]
    fn each_progress_is_its_own_and_reading_does_not_count_parts() {
        let a = Progress::new();
        let b = Progress::new();
        a.begin_save();
        a.run(|| {
            parts_begin(2);
            part_done();
        });
        assert_eq!(a.current(), 0.25);
        assert_eq!(b.current(), 0.0, "b is not moved by a");
        b.run(|| {
            parts_begin(2);
            part_done();
        });
        assert_eq!(b.current(), 0.0, "not saving: parts are not counted");
        b.run(|| fraction(0.5));
        assert_eq!(b.current(), 0.5);
        assert_eq!(a.current(), 0.25);
    }

    #[test]
    fn a_file_read_during_a_save_does_not_move_it() {
        let p = Progress::new();
        p.begin_save();
        p.run(|| {
            parts_begin(2);
            part_done();
            reset();
            span(0, 1000);
            fraction(1.0);
            rows_begin(10, 0.0, 1.0);
            rows_done(10);
        });
        assert_eq!(p.current(), 0.25, "the reading's stages are steps of the save");
        assert!(p.is_saving());
    }

    #[test]
    fn several_files_are_one_count_and_a_child_is_the_first_half() {
        let p = Progress::new();
        p.begin_save();
        p.from_child(500);
        assert_eq!(p.current(), 0.25, "the program's half way is a quarter: its work is the making");
        p.from_child(1000);
        assert_eq!(p.current(), 0.5);
        p.bytes_begin_all(100);
        p.bytes_begin(60);
        p.bytes_written(60);
        assert_eq!(p.current(), 0.8, "a file's own begin does not start the count again");
        p.bytes_begin(40);
        p.bytes_written(40);
        assert_eq!(p.current(), 1.0);
        assert_eq!(child_line("\u{1}ibis-progress 250\r"), Some(250));
        assert_eq!(child_line("ibisOffice: a warning"), None);
    }
}
