// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323: the benchmark that decides the limit of the PDF viewer's image cache (`ibis_office_pdf::cache`): a scan of 200 pages, one image to a page, is scrolled page by page
//! under a given limit, and what the process holds, the frame times and what the cache did are written out. It is not a test: it is listed only when `IBIS_PDF_BENCH_FILE` is set
//! (`scripts/pdf-cache-bench/`). The process's peak resident set is read by the script that runs it (`time -l`).
//!
//! `IBIS_PDF_BENCH_FILE` the PDF, `IBIS_PDF_BENCH_LIMIT_MB` the limit of the textures' bytes, exactly (default: the cache's own), `IBIS_PDF_BENCH_SCENES` how many pages' scenes are kept (default: the cache's own), `IBIS_PDF_BENCH_PAGES` how many pages to scroll (default: all of them), `IBIS_PDF_BENCH_HOLD_SECONDS` a pause at the end (to read `footprint` and `vmmap`), `IBIS_PDF_BENCH_WARN` how many times to warn the cache that the memory is low at the end (what iOS's `didReceiveMemoryWarning` and Android's `onTrimMemory` do through `ibis_office_pdf::cache::warn_memory`; `PDFWARN` lines).
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    if std::env::var_os("IBIS_PDF_BENCH_FILE").is_some() {
        vec![("shell::pdf_cache_bench_scroll_page_by_page", scroll_page_by_page as fn())]
    } else {
        vec![]
    }
}

/// The resident set of this process now, in KB (`ps`, the same on macOS and Linux).
fn resident_kb() -> u64 {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<u64>().unwrap_or(0)
}

fn scroll_page_by_page() {
    let file = std::env::var("IBIS_PDF_BENCH_FILE").unwrap();
    let limit = std::env::var("IBIS_PDF_BENCH_LIMIT_MB").ok().and_then(|v| v.parse::<usize>().ok()).map(|mb| mb << 20);
    let mut s = Scenario::open(&file);
    s.size(1200., 900.);
    let pages = s.with(|e, _| e.presentation().slides.len());
    let count = std::env::var("IBIS_PDF_BENCH_PAGES").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(pages).min(pages);
    let scenes = std::env::var("IBIS_PDF_BENCH_SCENES").ok().and_then(|v| v.parse::<usize>().ok());
    s.with(|e, _| ibis_office_pdf::editor::set_cache_limits_for_benchmark(e, limit, scenes));
    s.settle();
    let at_start = resident_kb();
    let mut frames: Vec<f64> = Vec::new();
    let (mut peak_cache, mut peak_rss) = (0usize, at_start);
    let mut samples = Vec::new();
    for page in 0..count {
        let start = crate::clock::Instant::now();
        s.update(move |e, _, cx| ibis_office_pdf::editor::show_page(e, page, cx));
        s.settle();
        frames.push(start.elapsed().as_secs_f64() * 1000.0);
        let stats = s.with(|e, _| ibis_office_pdf::editor::cache_stats(e)).unwrap_or_default();
        peak_cache = peak_cache.max(stats.bytes);
        if page % 10 == 9 || page + 1 == count {
            let rss = resident_kb();
            peak_rss = peak_rss.max(rss);
            samples.push(format!("{}:{}MB/{}MB", page + 1, rss / 1024, stats.bytes >> 20));
        }
    }
    let warnings = std::env::var("IBIS_PDF_BENCH_WARN").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    for n in 0..warnings {
        let before = s.with(|e, _| ibis_office_pdf::editor::cache_stats(e)).unwrap_or_default();
        let driver_before = gpui_kit::gpu_memory::driver_allocated().unwrap_or(0);
        ibis_office_pdf::cache::warn_memory();
        s.update(move |e, _, cx| ibis_office_pdf::editor::show_page(e, count.saturating_sub(1), cx));
        s.settle();
        let after = s.with(|e, _| ibis_office_pdf::editor::cache_stats(e)).unwrap_or_default();
        eprintln!(
            "PDFWARN {}: limit {} MB -> {} MB ({:.0}%), cache bytes {} MB -> {} MB, images {} -> {}, driver {} MB -> {} MB",
            n + 1, before.limit >> 20, after.limit >> 20, after.limit as f64 * 100.0 / before.limit.max(1) as f64, before.bytes >> 20, after.bytes >> 20, before.images, after.images,
            driver_before >> 20, gpui_kit::gpu_memory::driver_allocated().unwrap_or(0) >> 20
        );
    }
    let stats = s.with(|e, _| ibis_office_pdf::editor::cache_stats(e)).unwrap_or_default();
    let mut sorted = frames.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let at = |q: f64| sorted[((sorted.len() as f64 * q) as usize).min(sorted.len() - 1)];
    if let Some(seconds) = std::env::var("IBIS_PDF_BENCH_HOLD_SECONDS").ok().and_then(|v| v.parse::<u64>().ok()) {
        eprintln!("PDFBENCH holding {seconds} s: pid {}", std::process::id());
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
    eprintln!(
        "PDFBENCH file={} pages={} limit_mb={} start_rss_mb={} sampled_peak_rss_mb={} frame_ms p50={:.0} p95={:.0} p99={:.0} max={:.0} first10_mean={:.0} cache_bytes_final_mb={} cache_bytes_peak_mb={} scenes={} images={} evictions={} loads={} gray_total={} samples(page:rss/cache)={}",
        std::path::Path::new(&file).file_name().unwrap().to_string_lossy(),
        count,
        stats.limit >> 20,
        at_start / 1024,
        peak_rss / 1024,
        at(0.5),
        at(0.95),
        at(0.99),
        sorted.last().unwrap(),
        frames.iter().take(10).sum::<f64>() / 10.0f64.min(frames.len() as f64),
        stats.bytes >> 20,
        peak_cache >> 20,
        stats.scenes,
        stats.images,
        stats.evictions,
        stats.loads,
        stats.gray_total,
        samples.join(" "),
    );
}
