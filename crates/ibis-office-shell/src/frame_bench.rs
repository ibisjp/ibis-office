// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! `--bench-slideshow` (GitHub issue #324, test design B02): the times at which the window's editor was drawn while a slide show's transition played, so that the
//! intervals between the frames can be read (mean, median, p95, p99, the longest, the frames that took more than 1.5 refresh periods). The window of the editor is
//! drawn once for each frame that is presented, and presenting waits for the display's refresh, so the interval between two draws is the frame's time as the viewer has it.
//! Nothing is recorded unless `start` was called (the benchmark's own run).

use std::cell::RefCell;
use std::time::Duration;

/// When the draws began (the editor's `render`) and ended (the last element of the window was painted), since `start`.
struct Log {
    begun: crate::clock::Instant,
    starts: Vec<Duration>,
    ends: Vec<Duration>,
}

ibis_tls::thread_local! {
    static LOG: RefCell<Option<Log>> = const { RefCell::new(None) };
}

/// Begin recording (the frames drawn from now on).
pub fn start() {
    LOG.with(|log| *log.borrow_mut() = Some(Log { begun: crate::clock::Instant::now(), starts: Vec::new(), ends: Vec::new() }));
}

/// The editor was drawn now (a no-op unless recording).
pub fn mark() {
    LOG.with(|log| {
        if let Some(log) = log.borrow_mut().as_mut() {
            log.starts.push(log.begun.elapsed());
        }
    });
}

/// The window's last element was painted now (a no-op unless recording): the draw's work on the CPU is from its `mark` to this.
pub fn mark_end() {
    LOG.with(|log| {
        if let Some(log) = log.borrow_mut().as_mut() {
            log.ends.push(log.begun.elapsed());
        }
    });
}

/// An element that is painted when the whole window has been (put last in the window's root).
pub fn end_marker() -> impl gpui_kit::IntoElement {
    use gpui_kit::*;
    canvas(|_, _, _| {}, |_, _, _, _| mark_end()).absolute().top_0().left_0().w_0().h_0()
}

/// How many draws have been recorded.
pub fn count() -> usize {
    LOG.with(|log| log.borrow().as_ref().map_or(0, |log| log.starts.len()))
}

/// Stop recording and give the intervals between the draws, in milliseconds (the first draw has none: n draws, n - 1 intervals), and how long each draw's work took
/// on the CPU (from the start of the editor's render to the last element painted), which does not wait for the display.
pub fn stop() -> (Vec<f64>, Vec<f64>) {
    LOG.with(|log| {
        let Some(log) = log.borrow_mut().take() else { return (Vec::new(), Vec::new()) };
        let intervals = log.starts.windows(2).map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.0).collect();
        let work = log.starts.iter().zip(&log.ends).map(|(start, end)| end.saturating_sub(*start).as_secs_f64() * 1000.0).collect();
        (intervals, work)
    })
}

/// The statistics of `intervals` (ms): count, mean, median, p95, p99, longest, and how many are more than `1.5 * period_ms` (a frame the viewer sees dropped).
pub fn summarize(intervals: &[f64], period_ms: f64) -> String {
    if intervals.is_empty() {
        return "0\t-\t-\t-\t-\t-\t0\t-".to_string();
    }
    let mut sorted = intervals.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let at = |q: f64| sorted[(((sorted.len() - 1) as f64) * q).round() as usize];
    let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
    let dropped = sorted.iter().filter(|v| **v > 1.5 * period_ms).count();
    format!(
        "{}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{}\t{:.1}%",
        sorted.len(),
        mean,
        at(0.5),
        at(0.95),
        at(0.99),
        sorted[sorted.len() - 1],
        dropped,
        100.0 * dropped as f64 / sorted.len() as f64
    )
}

/// The work of each draw (ms): mean, median, p95 and the longest.
pub fn summarize_work(work: &[f64]) -> String {
    if work.is_empty() {
        return "-\t-\t-\t-".to_string();
    }
    let mut sorted = work.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let at = |q: f64| sorted[(((sorted.len() - 1) as f64) * q).round() as usize];
    format!("{:.2}\t{:.2}\t{:.2}\t{:.2}", sorted.iter().sum::<f64>() / sorted.len() as f64, at(0.5), at(0.95), sorted[sorted.len() - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_statistics_are_read_from_the_intervals() {
        let intervals: Vec<f64> = (1..=100).map(|n| if n == 100 { 50.0 } else { 16.0 }).collect();
        let row = summarize(&intervals, 16.667);
        let fields: Vec<&str> = row.split('\t').collect();
        assert_eq!(fields[0], "100");
        assert_eq!(fields[2], "16.00", "median");
        assert_eq!(fields[5], "50.00", "longest");
        assert_eq!(fields[6], "1", "one frame over 1.5 periods");
        assert_eq!(summarize(&[], 16.0), "0\t-\t-\t-\t-\t-\t0\t-");
    }

    #[test]
    fn nothing_is_recorded_until_it_is_started() {
        mark();
        assert_eq!(count(), 0);
        start();
        mark();
        mark();
        assert_eq!(count(), 2);
        assert_eq!(stop().0.len(), 1);
        assert_eq!(count(), 0);
    }
}
