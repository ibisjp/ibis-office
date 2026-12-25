// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! `--bench-slideshow <slides> --bench-out <file> [--bench-frames 60] [--bench-hz 60]` (GitHub issue #324, test design B02): the slide show is played in the real window
//! (not rendered to an image: the frame time is the presented one), and for each slide number given the show is started on the slide before it, the next slide is asked
//! for, and the intervals between the draws of the window are recorded until `--bench-frames` of them are in (or 6 seconds). One row is appended to the file for each slide
//! (slide, draws, mean, median, p95, p99, longest in ms, frames over 1.5 refresh periods, their share), then the program ends. The window is the one the program opens: it is the
//! slide show's (full screen), and nothing else is touched.
use gpui_kit::*;
use std::io::Write;
use std::time::Duration;

use crate::BaseEditor;
use crate::pptx::ext::*;
use crate::shell::actions::NextSlide;

pub(crate) fn start(slides: String, out: Option<std::path::PathBuf>, frames: usize, hz: f64, window: &mut Window, cx: &mut Context<BaseEditor>) {
    let slides: Vec<usize> = slides.split(',').filter_map(|n| n.trim().parse().ok()).collect();
    let period = 1000.0 / hz.max(1.0);
    cx.spawn_in(window, async move |this, cx| {
        let executor = cx.background_executor().clone();
        let wait = move |ms: u64| executor.timer(Duration::from_millis(ms));
        // The document is open (it is read while the window starts).
        for _ in 0..300 {
            wait(200).await;
            if this.update_in(cx, |e, _, _| e.has_document && !e.presentation().slides.is_empty()).unwrap_or(false) {
                break;
            }
        }
        wait(2000).await;
        let mut rows = String::new();
        rows.push_str(&format!("# refresh {hz} Hz, period {period:.2} ms; slide\tdraws\tmean\tmedian\tp95\tp99\tmax\tover 1.5 periods\tshare\tCPU work of a draw (ms): mean\tmedian\tp95\tmax\n"));
        for number in slides {
            this.update_in(cx, move |e, window, cx| {
                e.show_slide_number(number.saturating_sub(1).max(1), window, cx);
                e.start_slideshow(window, cx);
            })
            .ok();
            // The first slide's own entry (its transition) and the caches it makes have played out.
            wait(3000).await;
            this.update_in(cx, |e, window, cx| {
                crate::shell::frame_bench::start();
                e.next_slide(&NextSlide, window, cx);
            })
            .ok();
            for _ in 0..60 {
                wait(100).await;
                if this.update_in(cx, |_, _, _| crate::shell::frame_bench::count() > frames).unwrap_or(true) {
                    break;
                }
            }
            let (intervals, work) = crate::shell::frame_bench::stop();
            let intervals = &intervals[..intervals.len().min(frames)];
            let work = &work[..work.len().min(frames)];
            rows.push_str(&format!("{number}\t{}\t{}\n", crate::shell::frame_bench::summarize(intervals, period), crate::shell::frame_bench::summarize_work(work)));
            // The show ends (Escape), and a moment for the window to settle.
            cx.update(|window, app| {
                window.dispatch_keystroke(Keystroke { modifiers: Modifiers::default(), key: "escape".into(), key_char: None }, app);
            })
            .ok();
            wait(1500).await;
        }
        match out {
            Some(path) => {
                if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                    file.write_all(rows.as_bytes()).ok();
                }
            }
            None => eprint!("{rows}"),
        }
        // (The browser version has no program to end, and no such option.)
        #[cfg(not(target_family = "wasm"))]
        ibis_office_base::end::now(0);
    })
    .detach();
}
