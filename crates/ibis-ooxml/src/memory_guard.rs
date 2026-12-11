// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The memory the process may still use, for the places that make the memory grow with the size of a file: a Quick Look extension on iOS is killed at about 120 MB (K0068), and a
//! file whose parts, parse trees or pages would take more than what is left must be refused (a card says so) or cut short, not drawn until the system kills the process.
//!
//! Nothing is bounded until a host `install`s a function that says how many bytes are left (the Quick Look extension does; the app, the CLI and the tests do not, and for them every
//! question is answered "enough"). The readers ask before they unpack a part (`claim`), and the layout asks between its blocks (`stop_layout`).
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// How many bytes are left, asked of the system each time (an extension on iOS: `os_proc_available_memory`, on the simulator the limit less the footprint).
struct Guard {
    left: fn() -> u64,
    /// Gives back to the system the memory the process has freed but still holds (it counts in what the system holds the process to): asked before a decision that would refuse.
    relieve: fn(),
}

static GUARD: RwLock<Option<Guard>> = RwLock::new(None);
/// The bytes claimed by parts that are being unpacked (the threads of a reader claim before any of them has allocated, so the claims are added up).
static PENDING: AtomicU64 = AtomicU64::new(0);

/// The pages the request is for (the preview's cap, the thumbnail's one); 0: all of them.
static KEEP_PAGES: AtomicUsize = AtomicUsize::new(0);
/// What was left when the request's layout began (0: not begun).
static LEFT_AT_START: AtomicU64 = AtomicU64::new(0);
/// What was left when the request began (0: not begun).
static LEFT_AT_REQUEST: AtomicU64 = AtomicU64::new(0);
/// The room could not hold the drawing of the pages asked for: the request is to end as the card of low memory, not to draw.
static STARVED: AtomicBool = AtomicBool::new(false);

/// What a refused request says (the extension maps it to its "not enough memory" card).
pub const LOW_MEMORY: &str = "not enough memory left";

/// How many more representations of what the layout has made come after it: the pages are drawn into paint records (one) and the records are written as the PDF (two). What the request
/// has taken of the room since its layout began (`begin_layout`: the document as the layout holds it) is what each of them is made of, so that many times it is what the drawing needs:
/// the count is that of the stages the pages go through, the size is this file's own. No figure from other files. The two are held at the same time (read in `ibis-office-app`'s `pdf_vector.rs`):
/// `PdfWriter::add_page_shifted` pushes each page's paint records into `self.pages` (`PendingPage { layers: vec![Layer { records, .. }] }`) and keeps them until `finish()` builds the PDF
/// document from all of them, so while the PDF is made the records of every page are still held: records and PDF coexist, hence two and not one.
pub const LATER_REPRESENTATIONS: u64 = 2;

/// Whether a host bounds the process (readers that would work side by side then work one after the other, so that what each takes can be seen before the next begins).
pub fn bounded() -> bool {
    GUARD.read().unwrap_or_else(|p| p.into_inner()).is_some()
}

/// With `IBIS_QL_TRACE` set, what is left at a stage is told on stderr (how the stages of a request take the room: `tasks/scratch/k0068`).
pub fn trace(stage: &str) {
    if std::env::var_os("IBIS_QL_TRACE").is_some() {
        eprintln!("trace {stage}: left {:?} MB", left_now().map(|l| l >> 20));
    }
}

/// Bound the process: `left` says how many bytes may still be used, `relieve` gives back what is freed.
pub fn install(left: fn() -> u64, relieve: fn()) {
    *GUARD.write().unwrap_or_else(|p| p.into_inner()) = Some(Guard { left, relieve });
}

/// What is left after what the process has freed is given back (nothing bounded: `None`).
fn left_relieved() -> Option<u64> {
    {
        let guard = GUARD.read().unwrap_or_else(|p| p.into_inner());
        (guard.as_ref()?.relieve)();
    }
    left_now()
}

/// Unbound the process again.
pub fn uninstall() {
    *GUARD.write().unwrap_or_else(|p| p.into_inner()) = None;
    PENDING.store(0, Ordering::Relaxed);
    KEEP_PAGES.store(0, Ordering::Relaxed);
    LEFT_AT_START.store(0, Ordering::Relaxed);
    STARVED.store(false, Ordering::Relaxed);
}

fn left_now() -> Option<u64> {
    let guard = GUARD.read().unwrap_or_else(|p| p.into_inner());
    Some((guard.as_ref()?.left)())
}

/// The bytes left less the claims; `None` where nothing is bounded.
pub fn room() -> Option<u64> {
    Some(left_now()?.saturating_sub(PENDING.load(Ordering::Relaxed)))
}

/// A request begins: nothing of an earlier one is held.
pub fn begin_request() {
    STARVED.store(false, Ordering::Relaxed);
    LEFT_AT_REQUEST.store(left_now().unwrap_or(0), Ordering::Relaxed);
}

/// Whether a reader that makes the document from its text should stop and leave the rest unread: what is left is what the later stages need of what has been made so far (the same
/// rule as the layout's, `stop_layout`: each of `LATER_REPRESENTATIONS` stages holds as much as the document made so far). The document is then cut there, as a layout cut is.
pub fn stop_reading() -> bool {
    let Some(mut left) = room() else { return false };
    let start = LEFT_AT_REQUEST.load(Ordering::Relaxed);
    if left > start.saturating_sub(left).saturating_mul(LATER_REPRESENTATIONS) {
        return false;
    }
    // About to stop: what has been freed is given back first, and the room is looked at again.
    left = left_relieved().unwrap_or(left).saturating_sub(PENDING.load(Ordering::Relaxed));
    left <= start.saturating_sub(left).saturating_mul(LATER_REPRESENTATIONS)
}

/// Whether the room could not hold the drawing of the pages asked for (see `stop_layout`): the drawing is not made.
pub fn starved() -> bool {
    STARVED.load(Ordering::Relaxed)
}

/// The layout of a request begins and `pages` are what it is for (0: all of them).
pub fn begin_layout(pages: usize) {
    // What the reading of the file has freed is given back: the layout is seen from what the document holds.
    let _ = left_relieved();
    KEEP_PAGES.store(pages, Ordering::Relaxed);
    LEFT_AT_START.store(left_now().unwrap_or(0), Ordering::Relaxed);
    if pages > 0 {
        trace("layout begins");
    }
}

/// The request's layout is over.
pub fn end_layout() {
    begin_layout(0);
}

/// Whether a layout that has `laid_out` pages should stop: what is left is no more than the drawing of what has been made needs (`LATER_REPRESENTATIONS` times what the request has
/// taken of the room since `begin_layout`). When the pages asked for are not all there yet, they cannot be drawn: the request is refused (`starved`) before it draws any.
pub fn stop_layout(laid_out: usize) -> bool {
    let Some(mut left) = room() else { return false };
    let mut used = LEFT_AT_START.load(Ordering::Relaxed).saturating_sub(left);
    if left <= used.saturating_mul(LATER_REPRESENTATIONS) {
        // About to stop: what the layout has freed is given back first, and the room is looked at again.
        left = left_relieved().unwrap_or(left).saturating_sub(PENDING.load(Ordering::Relaxed));
        used = LEFT_AT_START.load(Ordering::Relaxed).saturating_sub(left);
    }
    if laid_out <= 1 || laid_out == KEEP_PAGES.load(Ordering::Relaxed) {
        trace(&format!("layout at {laid_out} pages"));
    }
    if left > used.saturating_mul(LATER_REPRESENTATIONS) {
        return false;
    }
    if laid_out < KEEP_PAGES.load(Ordering::Relaxed) {
        STARVED.store(true, Ordering::Relaxed);
    }
    true
}

/// Whether the room is gone (never where nothing is bounded).
pub fn low() -> bool {
    room() == Some(0)
}

/// A part of `bytes` being unpacked: held until it is dropped (the part is in memory by then, and the next question sees it in what is left).
pub struct Claim(u64);

impl Drop for Claim {
    fn drop(&mut self) {
        PENDING.fetch_sub(self.0, Ordering::Relaxed);
    }
}

/// Take `bytes` of the room for a part about to be unpacked; `None` when they do not fit. Where nothing is bounded: always a claim of nothing.
pub fn claim(bytes: u64) -> Option<Claim> {
    match room() {
        None => Some(Claim(0)),
        Some(room) if room >= bytes => {
            PENDING.fetch_add(bytes, Ordering::Relaxed);
            Some(Claim(bytes))
        }
        Some(_) => {
            // Refused: but what the process has freed is given back first, and it is asked again.
            let room = left_relieved()?.saturating_sub(PENDING.load(Ordering::Relaxed));
            if room >= bytes {
                PENDING.fetch_add(bytes, Ordering::Relaxed);
                Some(Claim(bytes))
            } else {
                None
            }
        }
    }
}

/// The claim for unpacking the part `name` of `size` bytes: the bytes the unpacked part takes, as its entry says (no more is guessed of what the readers make of it: the parsers stop a tree
/// that grows past the room by their own growth, `ParseWatch`, and the layout stops by what is left). The refusal says which part.
pub fn claim_part(name: &str, size: u64) -> Result<Claim, String> {
    if size > (1 << 20) {
        trace(&format!("claim {name} {size} B"));
    }
    claim(size).ok_or_else(|| format!("{name}: {LOW_MEMORY}"))
}

/// What the parts of a stage took of the room, part by part, as the stage works through them one after the other (a bounded process does): the most the process grew for each byte of a
/// part done so far is what the next part will take for each of its own bytes (the biggest part first: the parts after it are no bigger, so the figure is not that of a few bytes) (the parts of one file are made into trees by the same reader). Read off this file as it is read, so it
/// is no figure from other files; the first part has nothing before it to be seen by and is admitted by its own bytes (`claim` has asked for those).
pub struct Meter {
    /// The most any part took for each byte of it so far, in thousandths.
    per_byte_milli: AtomicU64,
}

impl Meter {
    pub const fn new() -> Self {
        Meter { per_byte_milli: AtomicU64::new(0) }
    }

    /// Do `f` for the part `name` of `bytes`: refused before it when what is left cannot hold what the parts before it took for each byte; after it, what it took is kept.
    pub fn run<R>(&self, name: &str, bytes: u64, f: impl FnOnce() -> Result<R, String>) -> Result<R, String> {
        // What was freed by the part before is given back first: the room is seen from what is held.
        let Some(before) = left_relieved() else { return f() };
        let projected = (self.per_byte_milli.load(Ordering::Relaxed) as u128 * bytes as u128 / 1000).min(u64::MAX as u128) as u64;
        trace(&format!("part {name} {bytes} B: before {} MB, projected {} MB", before >> 20, projected >> 20));
        if projected > before {
            return Err(format!("{name}: {LOW_MEMORY}"));
        }
        let made = f()?;
        // What the part took, with what it freed on the way and the allocator still holds (not given back yet): that is what the process was held to while it worked, its peak.
        let after = left_now().unwrap_or(before);
        if bytes > 0 {
            self.per_byte_milli.fetch_max((before.saturating_sub(after) as u128 * 1000 / bytes as u128).min(u64::MAX as u128) as u64, Ordering::Relaxed);
        }
        Ok(made)
    }
}

impl Default for Meter {
    fn default() -> Self {
        Self::new()
    }
}

/// Watches a parse that builds a tree from `total` bytes of text: the tree has grown by what the room has gone down by since the parse began, and the rest of the text grows it in
/// the same measure (a tree is made node by node from the text, so its size follows the part of the text read). When the whole text would take more than the room the parse began with,
/// it is stopped: the projection is made from this part's own growth, not from a figure of other files.
pub struct ParseWatch {
    start_left: Option<u64>,
    total: usize,
}

impl ParseWatch {
    pub fn new(total: usize) -> Self {
        ParseWatch { start_left: room(), total }
    }

    /// Whether the parse should stop, `read` bytes of the text being done. Asked at intervals.
    pub fn over(&self, read: usize) -> bool {
        let Some(start) = self.start_left else { return false };
        if read == 0 {
            return false;
        }
        let left = room().unwrap_or(start);
        let grown = start.saturating_sub(left) as u128;
        left == 0 || grown * self.total as u128 / read as u128 > start as u128
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    // The guard is the process's: the tests take turns.
    static TURN: Mutex<()> = Mutex::new(());
    static LEFT: AtomicU64 = AtomicU64::new(0);
    fn left() -> u64 {
        LEFT.load(Ordering::Relaxed)
    }

    #[test]
    fn nothing_is_bounded_until_a_host_installs_a_function() {
        let _t = TURN.lock().unwrap_or_else(|p| p.into_inner());
        uninstall();
        assert!(room().is_none() && !low() && !stop_layout(100));
        assert!(claim(u64::MAX).is_some());
        assert!(!ParseWatch::new(1000).over(10));
    }

    #[test]
    fn a_claim_is_the_bytes_asked_and_takes_room_until_it_is_dropped() {
        let _t = TURN.lock().unwrap_or_else(|p| p.into_inner());
        LEFT.store(100, Ordering::Relaxed);
        install(left, || {});
        let a = claim_part("word/document.xml", 50).expect("fits");
        assert_eq!(room(), Some(50));
        let refused = claim_part("xl/worksheets/sheet1.xml", 51).err().expect("the claims add up");
        assert!(refused.contains("sheet1.xml") && refused.contains(LOW_MEMORY), "{refused}");
        let b = claim_part("x.xml", 50).expect("fits exactly");
        assert!(low());
        drop((a, b));
        assert_eq!(room(), Some(100));
        uninstall();
    }

    #[test]
    fn the_layout_stops_when_what_is_left_is_what_the_drawing_of_what_it_made_needs() {
        let _t = TURN.lock().unwrap_or_else(|p| p.into_inner());
        LEFT.store(100, Ordering::Relaxed);
        install(left, || {});
        begin_layout(2);
        LEFT.store(80, Ordering::Relaxed); // 20 taken: the drawing needs 2 x 20 = 40
        assert!(!stop_layout(1) && !starved());
        LEFT.store(40, Ordering::Relaxed); // 60 taken: the drawing needs 120
        assert!(stop_layout(3), "the pages asked for are there: the document is cut here");
        assert!(!starved());
        LEFT.store(100, Ordering::Relaxed);
        begin_layout(2);
        LEFT.store(30, Ordering::Relaxed);
        assert!(stop_layout(1) && starved(), "the pages asked for are not there and cannot be drawn: refused before drawing");
        begin_request();
        assert!(!starved());
        end_layout();
        assert!(!stop_layout(100));
        uninstall();
        assert!(!stop_layout(100));
    }

    #[test]
    fn a_reader_stops_when_what_is_left_is_what_the_later_stages_need_of_what_it_made() {
        let _t = TURN.lock().unwrap_or_else(|p| p.into_inner());
        LEFT.store(120, Ordering::Relaxed);
        install(left, || {});
        begin_request();
        LEFT.store(60, Ordering::Relaxed); // 60 made, 60 left: the later stages need 120
        assert!(stop_reading());
        LEFT.store(90, Ordering::Relaxed); // 30 made, 90 left: they need 60
        assert!(!stop_reading());
        uninstall();
        assert!(!stop_reading());
    }

    #[test]
    fn a_part_is_refused_when_the_room_cannot_hold_what_the_parts_before_it_took_per_byte() {
        let _t = TURN.lock().unwrap_or_else(|p| p.into_inner());
        LEFT.store(1000, Ordering::Relaxed);
        install(left, || {});
        let meter = Meter::new();
        meter.run("a.xml", 10, || { LEFT.store(900, Ordering::Relaxed); Ok(()) }).expect("the first part is admitted by its bytes");
        // 10 bytes took 100: 10 each. 90 bytes would take 900 and 900 is left: admitted; 91 would take 910.
        assert!(meter.run("b.xml", 91, || Ok(())).is_err());
        meter.run("c.xml", 90, || { LEFT.store(0, Ordering::Relaxed); Ok(()) }).expect("fits exactly");
        // The most for a byte was 10 (a part took 900 for 90 bytes: 10 too); nothing is left.
        let refused = meter.run("d.xml", 1, || Ok(())).err().expect("nothing left");
        assert!(refused.contains("d.xml") && refused.contains(LOW_MEMORY));
        uninstall();
        assert!(Meter::new().run("e.xml", u64::MAX, || Ok(())).is_ok(), "nothing is bounded");
    }

    #[test]
    fn a_parse_that_would_take_more_than_the_room_is_stopped_by_its_own_growth() {
        let _t = TURN.lock().unwrap_or_else(|p| p.into_inner());
        LEFT.store(1000, Ordering::Relaxed);
        install(left, || {});
        let watch = ParseWatch::new(100);
        LEFT.store(900, Ordering::Relaxed); // a tenth of the text took 100: all of it takes 1000
        assert!(!watch.over(10), "exactly the room: it fits");
        LEFT.store(899, Ordering::Relaxed);
        assert!(watch.over(10), "101 for a tenth: 1010 for all of it");
        LEFT.store(500, Ordering::Relaxed); // a half took 500: all of it takes 1000
        assert!(!watch.over(50));
        uninstall();
    }
}
