// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 X103 (design F01): how much graphics memory a document of many big pictures takes (docx, xlsx, pptx: designs B02 to B04). The pictures are made by this benchmark
//! (a photo-like JPEG of 4096 x 3072, each with its own bytes), put into a document, and the document is scrolled through, then back. At each step the graphics memory the
//! application counts (`gpui::gpu_memory`, by kind), the Office pictures' cache, the driver's own count (Metal `currentAllocatedSize`) and the resident set are written out (`IMGBENCH`).
//! It is not a test: it is listed only when `IBIS_IMG_BENCH_KIND` (`docx`, `xlsx`, `pptx-slides`, `pptx-one-slide`, `pptx-grid`: all the pictures small in a grid on one slide, every one on the screen at once) is set. `IBIS_IMG_BENCH_COUNT` is how many pictures (default 100),
//! `IBIS_IMG_BENCH_SIDE` the long side of one (default 4096; the other is three quarters of it). `IBIS_IMG_BENCH_SAVE` a path to save the made document to and stop (a document
//! none of whose pictures has been drawn yet), `IBIS_IMG_BENCH_OPEN` a path of such a document to open and scroll through instead of making one.
use crate::docx::ext::*;
use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;
use gpui_kit::gpu_memory::{self, Kind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    if std::env::var_os("IBIS_IMG_BENCH_KIND").is_some() {
        vec![("shell::office_image_bench", bench as fn())]
    } else {
        vec![]
    }
}

/// The resident set in KB. On Windows the peak working set of this process, from PowerShell (a spawn of 0.3 s: only where a measurement is written out, never inside a timed run).
#[cfg(windows)]
pub(super) fn resident_kb() -> u64 {
    let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &format!("(Get-Process -Id {}).PeakWorkingSet64 / 1024", std::process::id())]).output();
    out.ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok()).map(|v| v as u64).unwrap_or(0)
}

#[cfg(not(windows))]
pub(super) fn resident_kb() -> u64 {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<u64>().unwrap_or(0)
}

/// A photo-like JPEG (smooth gradients with texture, so that it does not compress to nothing) with its own bytes for picture `i` (a comment segment after the start of the image).
pub(super) fn photo(i: usize, side: u32) -> Vec<u8> {
    static BASE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let base = BASE.get_or_init(|| {
        let (w, h) = (side, side * 3 / 4);
        let image = image::RgbImage::from_fn(w, h, |x, y| {
            let n = (x.wrapping_mul(2654435761) ^ y.wrapping_mul(40503)).wrapping_mul(2246822519) >> 27;
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            image::Rgb([
                (fx * 200.0 + n as f32 * 1.5 + (fy * 40.0).sin() * 20.0).clamp(0.0, 255.0) as u8,
                (fy * 200.0 + n as f32 + (fx * 30.0).cos() * 25.0).clamp(0.0, 255.0) as u8,
                ((fx + fy) * 100.0 + n as f32 * 2.0).clamp(0.0, 255.0) as u8,
            ])
        });
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85).encode_image(&image).expect("a JPEG");
        out
    });
    let comment = format!("ibis-bench-{i}");
    let mut bytes = Vec::with_capacity(base.len() + comment.len() + 4);
    bytes.extend_from_slice(&base[..2]);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    bytes.extend_from_slice(&((comment.len() + 2) as u16).to_be_bytes());
    bytes.extend_from_slice(comment.as_bytes());
    bytes.extend_from_slice(&base[2..]);
    bytes
}

struct Stats {
    peak_total: usize,
    peak_driver: usize,
    peak_rss_kb: u64,
}

fn sample(stats: &mut Stats, label: &str) {
    let total = gpu_memory::total();
    let driver = gpu_memory::driver_allocated().unwrap_or(0);
    let rss = resident_kb();
    stats.peak_total = stats.peak_total.max(total);
    stats.peak_driver = stats.peak_driver.max(driver);
    stats.peak_rss_kb = stats.peak_rss_kb.max(rss);
    let mb = |b: usize| b >> 20;
    eprintln!(
        "IMGBENCH {label}: decodes {} (preload), counted {} MB (atlas {}, dedicated {}, offscreen {}, mesh {}, backbuffer {}, picture {}), office pictures {} MB, decoded pixels held on the CPU {} MB, driver {} MB, resident {} MB",
        ibis_office_render::preload::decodes(), mb(total), mb(gpu_memory::bytes_of(Kind::Atlas)), mb(gpu_memory::bytes_of(Kind::Dedicated)), mb(gpu_memory::bytes_of(Kind::Offscreen)), mb(gpu_memory::bytes_of(Kind::Mesh)), mb(gpu_memory::bytes_of(Kind::BackBuffer)),
        mb(gpu_memory::bytes_of(Kind::Picture)), mb(ibis_office_base::picture_cache::total_bytes()), mb(gpui_kit::cpu_pixel_bytes()), mb(driver), rss / 1024
    );
}

fn bench() {
    let kind = std::env::var("IBIS_IMG_BENCH_KIND").unwrap();
    let count: usize = std::env::var("IBIS_IMG_BENCH_COUNT").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
    let side: u32 = std::env::var("IBIS_IMG_BENCH_SIDE").ok().and_then(|v| v.parse().ok()).unwrap_or(4096);
    let file = match kind.as_str() {
        "docx" => "test/editing/docx-report.docx",
        "xlsx" => "test/editing/xlsx-threads.xlsx",
        _ => "test/editing/pptx-plan.pptx",
    };
    let open = std::env::var("IBIS_IMG_BENCH_OPEN").ok();
    let save = std::env::var("IBIS_IMG_BENCH_SAVE").ok();
    let mut s = Scenario::open(open.as_deref().unwrap_or(file));
    s.size(1200., 900.);
    s.settle();
    let mut stats = Stats { peak_total: 0, peak_driver: 0, peak_rss_kb: 0 };
    eprintln!(
        "IMGBENCH kind {kind}, {count} pictures of {side} x {}: the system's budget {} MB, the biggest texture {:?}",
        side * 3 / 4,
        gpu_memory::budget().unwrap_or(0) >> 20,
        gpu_memory::max_texture_size()
    );
    sample(&mut stats, "empty document");
    let every = (count / 10).max(1);
    // The pages (or slides, or places) the document is scrolled through, by `show`.
    let show: Box<dyn Fn(&mut Scenario, usize)>;
    let mut grid: Option<(usize, usize)> = None;
    let places: usize;
    match kind.as_str() {
        "docx" => {
            s.key("cmd-down");
            for i in 0..if open.is_some() { 0 } else { count } {
                s.update(move |e, _, cx| e.doc_insert_picture(photo(i, side), ibis_doc_model::MediaFormat::Jpeg, cx));
                s.key("cmd-enter");
                if i % every == every - 1 {
                    s.settle();
                    sample(&mut stats, &format!("inserted {}", i + 1));
                }
            }
            s.settle();
            let first_page = 1;
            places = s.with(|e, _| e.presentation().slides.len());
            eprintln!("IMGBENCH {places} pages");
            show = Box::new(move |s, p| s.update(move |e, window, cx| e.show_slide_number(first_page + p, window, cx)));
        }
        "xlsx" => {
            for i in 0..if open.is_some() { 0 } else { count } {
                // Ten rows of pictures a column (the writer keeps a picture past the sheet's last row at row 0), the next column of pictures 8 columns on.
                s.click_cell(&format!("{}{}", ["A", "I", "Q", "Y", "AG", "AO", "AW", "BE", "BM", "BU"][i / 10 % 10], 1 + 30 * (i % 10)));
                s.update(move |e, _, cx| { e.insert_sheet_picture("bench.jpg", photo(i, side), cx); });
                if i % every == every - 1 {
                    s.settle();
                    sample(&mut stats, &format!("inserted {}", i + 1));
                }
            }
            places = count;
            show = Box::new(|s, p| s.click_cell(&format!("{}{}", ["A", "I", "Q", "Y", "AG", "AO", "AW", "BE", "BM", "BU"][p / 10 % 10], 1 + 30 * (p % 10))));
        }
        "pptx-grid" => {
            let mut ids = Vec::new();
            for i in 0..count {
                if let Some(id) = s.update(move |e, _, cx| e.insert_picture("bench.jpg", photo(i, side), cx)) {
                    ids.push(id);
                }
                if i % every == every - 1 {
                    s.settle();
                    sample(&mut stats, &format!("inserted {}", i + 1));
                }
            }
            // Every picture into its own cell of a grid over the slide (4:3, 90% of the cell), so that all of them are on the screen at once.
            let (slide, size) = s.with(|e, _| (e.current_slide, e.presentation().size_of(e.slide())));
            let cols = (count as f64).sqrt().ceil() as i64;
            let rows = (count as i64 + cols - 1) / cols;
            let (cell_w, cell_h) = (size.width / cols, size.height / rows);
            let mut w = cell_w * 9 / 10;
            let mut h = w * 3 / 4;
            if h > cell_h * 9 / 10 {
                h = cell_h * 9 / 10;
                w = h * 4 / 3;
            }
            let frames: Vec<_> = ids
                .iter()
                .enumerate()
                .map(|(n, id)| {
                    let (c, r) = (n as i64 % cols, n as i64 / cols);
                    (*id, ibis_doc_model::EmuRect::new(c * cell_w + (cell_w - w) / 2, r * cell_h + (cell_h - h) / 2, w, h))
                })
                .collect();
            s.update(move |e, _, _| {
                e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
            });
            s.settle();
            sample(&mut stats, "grid");
            grid = Some((cols as usize, rows as usize));
            places = 1;
            show = Box::new(|s, _| s.settle());
        }
        "pptx-two" => {
            // Two slides of `count` pictures each in a grid (#323, the two ways of making a picture smaller: `IBIS_IMG_BENCH_SWITCH` times the switch between them).
            let have = open.is_some();
            let cols = (count as f64).sqrt().ceil() as i64;
            let rows = (count as i64 + cols - 1) / cols;
            if !have {
                for slide_no in 0..2usize {
                    if slide_no == 1 {
                        s.update(|e, window, cx| e.add_slide(window, cx));
                        let id = s.with(|e, _| e.presentation().slides.last().map(|sl| sl.id)).expect("the second slide");
                        s.update(move |e, window, cx| e.select_slide(id, window, cx));
                    }
                    let mut ids = Vec::new();
                    for i in 0..count {
                        if let Some(id) = s.update(move |e, _, cx| e.insert_picture("bench.jpg", photo(slide_no * count + i, side), cx)) {
                            ids.push(id);
                        }
                    }
                    let (slide, size) = s.with(|e, _| (e.current_slide, e.presentation().size_of(e.slide())));
                    let (cell_w, cell_h) = (size.width / cols, size.height / rows);
                    let mut w = cell_w * 9 / 10;
                    let mut h = w * 3 / 4;
                    if h > cell_h * 9 / 10 {
                        h = cell_h * 9 / 10;
                        w = h * 4 / 3;
                    }
                    let frames: Vec<_> = ids
                        .iter()
                        .enumerate()
                        .map(|(n, id)| {
                            let (c, r) = (n as i64 % cols, n as i64 / cols);
                            (*id, ibis_doc_model::EmuRect::new(c * cell_w + (cell_w - w) / 2, r * cell_h + (cell_h - h) / 2, w, h))
                        })
                        .collect();
                    s.update(move |e, _, _| {
                        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
                    });
                    s.settle();
                    sample(&mut stats, &format!("slide {} made", slide_no + 1));
                }
            }
            grid = Some((cols as usize, rows as usize));
            places = 2;
            show = Box::new(|s, p| s.update(move |e, window, cx| e.show_slide_number(p + 1, window, cx)));
        }
        "pptx-one-slide" => {
            for i in 0..if open.is_some() { 0 } else { count } {
                s.update(move |e, _, cx| { e.insert_picture("bench.jpg", photo(i, side), cx); });
                if i % every == every - 1 {
                    s.settle();
                    sample(&mut stats, &format!("inserted {}", i + 1));
                }
            }
            places = 1;
            show = Box::new(|s, _| s.settle());
        }
        _ => {
            let have = s.with(|e, _| e.presentation().slides.len());
            for _ in have..if open.is_some() { 0 } else { count } {
                s.update(|e, window, cx| e.add_slide(window, cx));
            }
            let ids: Vec<_> = s.with(|e, _| e.presentation().slides.iter().map(|sl| sl.id).collect());
            for i in 0..if open.is_some() { 0 } else { count } {
                let id = ids[i];
                s.update(move |e, window, cx| e.select_slide(id, window, cx));
                s.update(move |e, _, cx| { e.insert_picture("bench.jpg", photo(i, side), cx); });
                if i % every == every - 1 {
                    s.settle();
                    sample(&mut stats, &format!("inserted {}", i + 1));
                }
            }
            places = if open.is_some() { s.with(|e, _| e.presentation().slides.len()) } else { count };
            show = Box::new(|s, p| s.update(move |e, window, cx| e.show_slide_number(p + 1, window, cx)));
        }
    }
    s.settle();
    if let Some(path) = save {
        s.update(move |e, window, _| { let _ = e.save_to(std::path::PathBuf::from(&path), window); });
        eprintln!("IMGBENCH saved");
        return;
    }
    sample(&mut stats, if open.is_some() { "opened" } else { "after inserting" });
    if let Some(rounds) = std::env::var("IBIS_IMG_BENCH_ZOOM").ok().and_then(|v| v.parse::<usize>().ok()) {
        zoom_in_and_out(&mut s, rounds);
        return;
    }
    if let Some(rounds) = std::env::var("IBIS_IMG_BENCH_SWITCH").ok().and_then(|v| v.parse::<usize>().ok()) {
        switch_between_slides(&mut s, rounds, grid, &mut stats);
        return;
    }
    let step = (places / 10).max(1);
    for p in 0..places {
        show(&mut s, p);
        s.settle();
        if p % step == step - 1 || p + 1 == places {
            sample(&mut stats, &format!("scrolled to {}/{places}", p + 1));
        }
    }
    for p in (0..places).rev() {
        show(&mut s, p);
        s.settle();
        if p % step == 0 {
            sample(&mut stats, &format!("back to {}/{places}", p + 1));
        }
    }
    if let Some((cols, rows)) = grid {
        let dir = std::env::var("IBIS_IMG_BENCH_SHOTS_DIR").unwrap_or_else(|_| "target/imgb-grid".to_string());
        std::fs::create_dir_all(&dir).ok();
        let look = |s: &mut Scenario, label: &str, stats: &mut Stats| {
            s.settle();
            sample(stats, label);
            let path = s.screenshot(label);
            let kept = std::path::Path::new(&dir).join(format!("{label}.png"));
            std::fs::copy(&path, &kept).ok();
            let shot = image::open(&kept).expect("the screenshot").to_rgba8();
            let (drawn, grey, blank) = grid_cells(&shot, cols, rows);
            eprintln!("IMGBENCH GRID {label}: {cols} x {rows} cells: {drawn} drawn, {grey} grey boxes, {blank} blank; screenshot {}", std::fs::canonicalize(&kept).unwrap().display());
        };
        look(&mut s, "grid-fit", &mut stats);
        for zoom in [2.0f32, 4.0] {
            s.update(move |e, window, cx| e.set_zoom(Some(zoom), window, cx));
            look(&mut s, &format!("grid-zoom-{zoom}"), &mut stats);
            for step in 0..3 {
                s.wheel((600.0, 450.0), -400.0);
                look(&mut s, &format!("grid-zoom-{zoom}-scroll-{}", step + 1), &mut stats);
            }
        }
        s.update(|e, window, cx| e.set_zoom(None, window, cx));
        look(&mut s, "grid-fit-again", &mut stats);
    }
    // At rest (`IBIS_IMG_BENCH_REST`): the window is drawn again and again with nothing changed; does the decoding go on (a picture let go of and read again every frame)?
    if std::env::var_os("IBIS_IMG_BENCH_REST").is_some() {
        for n in 0..8 {
            let generation = s.with(|e, _| e.resources.preload.generation());
            let frame_before = ibis_office_base::picture_cache::frame();
            s.settle();
            eprintln!("IMGBENCH rest {n}: the picture cache's frame {frame_before} -> {}", ibis_office_base::picture_cache::frame());
            let after = s.with(|e, _| e.resources.preload.generation());
            eprintln!("IMGBENCH rest {n}: generation {generation} -> {after}, decodes {}, held on the CPU {} MB, dedicated {} MB", ibis_office_render::preload::decodes(), (gpui_kit::cpu_pixel_bytes() >> 20), gpu_memory::bytes_of(Kind::Dedicated) >> 20);
        }
    }
    // What the window shows at the end (`IBIS_IMG_BENCH_SHOT`): how much of it is the grey box of a picture that did not fit the limit (colour 208 grey), and the path of the screenshot.
    if std::env::var_os("IBIS_IMG_BENCH_SHOT").is_some() {
        let shot = image::open(s.screenshot("imgbench-final")).expect("the screenshot").to_rgba8();
        let grey = shot.pixels().filter(|p| (200..=216).contains(&p[0]) && p[0] == p[1] && p[1] == p[2]).count();
        eprintln!("IMGBENCH final screenshot: {}x{}, grey (200..216) pixels {:.2}%", shot.width(), shot.height(), grey as f64 * 100.0 / (shot.width() * shot.height()) as f64);
    }
    eprintln!(
        "IMGBENCH peak {kind} {count}: counted {} MB, driver {} MB, resident {} MB; budget {} MB",
        stats.peak_total >> 20, stats.peak_driver >> 20, stats.peak_rss_kb / 1024, gpu_memory::budget().unwrap_or(0) >> 20
    );
}

/// Over the screenshot of a slide with a grid of pictures: how many cells have their picture drawn (colourful), how many are a grey box (the grey of a picture that was not made, one grey all over) and how many
/// are blank. The cells are laid over the bounding box of what is not the slide's white or the window's grey.
pub(crate) fn grid_cells(shot: &image::RgbaImage, cols: usize, rows: usize) -> (usize, usize, usize) {
    let colourful = |p: &image::Rgba<u8>| {
        let (max, min) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
        max - min > 40
    };
    let (mut x0, mut y0, mut x1, mut y1) = (shot.width(), shot.height(), 0, 0);
    for (x, y, p) in shot.enumerate_pixels() {
        if colourful(p) {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return (0, 0, cols * rows);
    }
    let (cw, ch) = ((x1 - x0) as f64 / cols as f64, (y1 - y0) as f64 / rows as f64);
    let (mut drawn, mut grey, mut blank) = (0, 0, 0);
    for r in 0..rows {
        for c in 0..cols {
            let (mut total, mut colour, mut flat) = (0usize, 0usize, 0usize);
            for y in (y0 as f64 + r as f64 * ch + ch * 0.3) as u32..(y0 as f64 + r as f64 * ch + ch * 0.7) as u32 {
                for x in (x0 as f64 + c as f64 * cw + cw * 0.3) as u32..(x0 as f64 + c as f64 * cw + cw * 0.7) as u32 {
                    let p = shot.get_pixel(x.min(shot.width() - 1), y.min(shot.height() - 1));
                    total += 1;
                    if colourful(p) {
                        colour += 1;
                    } else if (190..=225).contains(&p[0]) && p[0].abs_diff(p[1]) < 4 && p[1].abs_diff(p[2]) < 4 {
                        flat += 1;
                    }
                }
            }
            if total == 0 {
                blank += 1;
            } else if colour * 100 / total >= 30 {
                drawn += 1;
            } else if flat * 100 / total >= 60 {
                grey += 1;
            } else {
                blank += 1;
            }
        }
    }
    (drawn, grey, blank)
}

/// Whether the window has drawn every picture of the slide in its final form (`Preload::all_final`) after a frame; the frames are drawn one at a time, the way the window draws them.
fn wait_until_drawn(s: &mut Scenario, preload: &ibis_office_render::preload::Preload, peak_gpu: &mut usize) -> bool {
    let started = std::time::Instant::now();
    loop {
        s.render_frame();
        *peak_gpu = (*peak_gpu).max(gpu_memory::total());
        if preload.all_final() {
            // One more frame draws with what the last one gave.
            s.render_frame();
            *peak_gpu = (*peak_gpu).max(gpu_memory::total());
            if preload.all_final() {
                return true;
            }
        }
        if started.elapsed() > std::time::Duration::from_secs(120) {
            return false;
        }
    }
}

/// #323: the slides of a presentation of two grids of big pictures, switched between `rounds` times each way (P1 to P2, P2 to P1, ...): the time from the switch to the end of the drawing
/// of the other slide (every picture in its final form: `Preload::all_final` and a frame after it), the graphics memory at most, how many pictures were decoded.
/// The lines are `IMGBENCH SWITCH mode direction round ms decodes gpu_peak_mb resident_peak_mb cells_drawn cells_grey cells_blank`.
fn switch_between_slides(s: &mut Scenario, rounds: usize, grid: Option<(usize, usize)>, stats: &mut Stats) {
    let preload = s.with(|e, _| e.resources.preload.clone());
    let mode = format!("{:?}", ibis_office_base::picture_cache::downscale()).to_lowercase();
    let mut peak_gpu = 0usize;
    // The second grid is on the last slide (the template presentation has slides of its own between them).
    let last = s.with(|e, _| e.presentation().slides.len());
    s.update(|e, window, cx| e.show_slide_number(1, window, cx));
    assert!(wait_until_drawn(s, &preload, &mut peak_gpu), "slide 1 was not drawn in 120 s");
    eprintln!("IMGBENCH SWITCH {mode} start: slide 1 drawn, decodes {}", ibis_office_render::preload::decodes());
    for round in 0..rounds * 2 {
        let (to, direction) = if round % 2 == 0 { (last, "P1>P2") } else { (1, "P2>P1") };
        let decodes0 = ibis_office_render::preload::decodes();
        peak_gpu = 0;
        let started = std::time::Instant::now();
        s.update_without_settling(move |e, window, cx| e.show_slide_number(to, window, cx));
        let ok = wait_until_drawn(s, &preload, &mut peak_gpu);
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let cells = match (ok, grid) {
            (true, Some((cols, rows))) if std::env::var_os("IBIS_IMG_BENCH_CELLS").is_some() => {
                let path = s.screenshot("switch");
                let shot = image::open(&path).expect("the screenshot").to_rgba8();
                // Only the slide's own area (not the thumbnails' column on the left, which shows the grid too).
                let (x0, y0) = (shot.width() * 19 / 100, shot.height() / 6);
                let slide_area = image::imageops::crop_imm(&shot, x0, y0, shot.width() - x0, shot.height() - y0 - shot.height() / 8).to_image();
                grid_cells(&slide_area, cols, rows)
            }
            _ => (0, 0, 0),
        };
        eprintln!(
            "IMGBENCH SWITCH {mode} {direction} {} {}{ms:.0} {} {} {} {} {} {}",
            round / 2 + 1,
            if ok { "" } else { "FAILED " },
            ibis_office_render::preload::decodes() - decodes0,
            peak_gpu >> 20,
            resident_kb() / 1024,
            cells.0,
            cells.1,
            cells.2
        );
    }
    sample(stats, "end of the switching");
}

/// #323 (a): the time from a zoom to the end of the drawing (every picture in its final form): the pictures held at the size they are shown at 100 % are decoded again, bigger, for a zoom
/// in. The lines are `IMGBENCH ZOOM <zoom> <round> <ms> <decodes> <gpu_peak_mb>`.
fn zoom_in_and_out(s: &mut Scenario, rounds: usize) {
    let preload = s.with(|e, _| e.resources.preload.clone());
    let mut peak = 0usize;
    s.update(|e, window, cx| e.show_slide_number(1, window, cx));
    assert!(wait_until_drawn(s, &preload, &mut peak), "slide 1 was not drawn in 120 s");
    for round in 1..=rounds {
        for zoom in [Some(2.0f32), Some(4.0), None] {
            let decodes0 = ibis_office_render::preload::decodes();
            peak = 0;
            let started = std::time::Instant::now();
            s.update_without_settling(move |e, window, cx| e.set_zoom(zoom, window, cx));
            let ok = wait_until_drawn(s, &preload, &mut peak);
            eprintln!("IMGBENCH ZOOM {} {round} {}{} {} {}", zoom.map_or("fit".to_string(), |z| z.to_string()), if ok { "" } else { "FAILED " }, started.elapsed().as_millis(), ibis_office_render::preload::decodes() - decodes0, peak >> 20);
        }
    }
}
