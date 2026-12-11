// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! `ql_render <file> <out.pdf> [--read-fonts] [--again <file> <out.pdf>]...`: what the Quick Look extension does for one file, in a process of its own, so that the tests measure its memory
//! (`/usr/bin/time -l`). Prints the status number. Each `--again` draws one more file in the same process, as an extension that serves several requests does (it prints its status too). `--read-fonts` is only for the test that shows the fonts the setup downloaded are what costs the memory.
/// `ql_render --probe <file> <out.pdf>`: what the Quick Look extension does on macOS (the platform made on the main thread once, the drawing on a thread of its own) while the main thread
/// serves its queue as the extension's does; a thread posts `dispatch_async(main)` every 20 ms and the time each takes to run is the main queue's answer time (K0068 Q07: at most 200 ms).
#[cfg(target_os = "macos")]
fn probe(file: &str, out: &str) {
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use ibis_office_base::clock;
    use std::time::Duration;
    unsafe extern "C" {
        static _dispatch_main_q: c_void;
        fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
        fn dispatch_sync_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
        fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, return_after_source: u8) -> i32;
        static kCFRunLoopDefaultMode: *const c_void;
    }
    struct Ping {
        posted: clock::Instant,
        answers: Arc<Mutex<Vec<f64>>>,
    }
    extern "C" fn answer(context: *mut c_void) {
        let ping = unsafe { Box::from_raw(context as *mut Ping) };
        ping.answers.lock().unwrap().push(ping.posted.elapsed().as_secs_f64() * 1000.0);
    }
    extern "C" fn prepare(context: *mut c_void) {
        let took = unsafe { &mut *(context as *mut f64) };
        let start = clock::Instant::now();
        ibis_quicklook::ibis_ql_prepare();
        *took = start.elapsed().as_secs_f64() * 1000.0;
    }
    let answers: Arc<Mutex<Vec<f64>>> = Arc::default();
    let done = Arc::new(AtomicBool::new(false));
    let pinger = {
        let (answers, done) = (answers.clone(), done.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                let ping = Box::new(Ping { posted: clock::Instant::now(), answers: answers.clone() });
                unsafe { dispatch_async_f(&_dispatch_main_q, Box::into_raw(ping) as *mut c_void, answer) };
                std::thread::sleep(Duration::from_millis(20));
            }
        })
    };
    let (file, out) = (file.to_string(), out.to_string());
    let worker = std::thread::spawn(move || {
        let mut prepare_ms = 0.0f64;
        let started = clock::Instant::now();
        unsafe { dispatch_sync_f(&_dispatch_main_q, &mut prepare_ms as *mut f64 as *mut c_void, prepare) };
        let waited = started.elapsed().as_secs_f64() * 1000.0;
        let drawn = clock::Instant::now();
        let input = ibis_quicklook::read_input(std::path::Path::new(&file), ibis_quicklook::Limits::default()).map_err(|s| s as i32);
        let status = match input {
            Ok(input) => {
                let name = std::path::Path::new(&file).file_name().and_then(|n| n.to_str()).unwrap_or("file").to_string();
                ibis_quicklook::guarded(|| ibis_quicklook::render_with(&ibis_quicklook::Request { name: &name, input: &input, out: std::path::Path::new(&out), max_pages: 0, read_downloaded_fonts: false })) as i32
            }
            Err(status) => status,
        };
        (status, prepare_ms, waited, drawn.elapsed().as_secs_f64())
    });
    // The main thread: serve the main queue until the drawing is over.
    while !worker.is_finished() {
        unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, 1) };
    }
    let (status, prepare_ms, waited_ms, seconds) = worker.join().unwrap();
    done.store(true, Ordering::Relaxed);
    pinger.join().unwrap();
    unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, 0) };
    let mut times = answers.lock().unwrap().clone();
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let max = times.last().copied().unwrap_or(f64::NAN);
    let median = times.get(times.len() / 2).copied().unwrap_or(f64::NAN);
    println!("status {status}; drawing {seconds:.2} s; platform step on the main thread {prepare_ms:.1} ms (waited {waited_ms:.1} ms); main queue answers {}: median {median:.1} ms, max {max:.1} ms", times.len());
}

fn main() {
    #[cfg(target_os = "macos")]
    if std::env::args().nth(1).as_deref() == Some("--probe") {
        let args: Vec<String> = std::env::args().collect();
        if !ibis_quicklook::use_app_renderer() {
            eprintln!("no renderer on this system");
            std::process::exit(65);
        }
        probe(&args[2], &args[3]);
        return;
    }
    let mut args = std::env::args().skip(1);
    let (Some(file), Some(out)) = (args.next(), args.next()) else {
        eprintln!("usage: ql_render <file> <out.pdf> [--read-fonts]");
        std::process::exit(64);
    };
    let rest: Vec<String> = args.collect();
    let read_fonts = rest.first().map(String::as_str) == Some("--read-fonts");
    // `--pages N`: the first N pages (0 or none: every page, as the preview).
    let max_pages: u32 = rest.iter().position(|a| a == "--pages").and_then(|i| rest.get(i + 1)).and_then(|n| n.parse().ok()).unwrap_or(0);
    if !ibis_quicklook::use_app_renderer() {
        eprintln!("no renderer on this system");
        std::process::exit(65);
    }
    // `--budget-mb N`: the process is bounded to N MB of footprint as an extension on iOS is (the readers refuse what does not fit, the layout stops when the room is gone).
    if let Some(mb) = rest.iter().position(|a| a == "--budget-mb").and_then(|i| rest.get(i + 1)).and_then(|n| n.parse::<u64>().ok()) {
        ibis_quicklook::bound_memory(mb << 20);
    }
    let draw = |file: &str, out: &str| -> i32 {
        let input = match ibis_quicklook::read_input(std::path::Path::new(file), ibis_quicklook::Limits::default()) {
            Ok(input) => input,
            Err(status) => return status as i32,
        };
        let name = std::path::Path::new(file).file_name().and_then(|n| n.to_str()).unwrap_or("file");
        ibis_quicklook::guarded(|| ibis_quicklook::render_with(&ibis_quicklook::Request { name, input: &input, out: std::path::Path::new(out), max_pages, read_downloaded_fonts: read_fonts })) as i32
    };
    // `--footprint`: after each drawing the freed memory goes back to the system (as the extension does) and the footprint is told on stderr (`footprint-after N` MB): what a drawing leaves in the
    // process for the next request (K0068 Q6: 189 MB stayed after a 160-page docx).
    let tell = rest.iter().any(|a| a == "--footprint");
    let after = |tell: bool| {
        if tell {
            #[cfg(target_os = "macos")]
            {
                unsafe extern "C" {
                    fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
                }
                unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
            }
            eprintln!("footprint-after {:.0}", ibis_quicklook::footprint() as f64 / 1048576.0);
        }
    };
    println!("{}", draw(&file, &out));
    after(tell);
    // The same process draws the next files (`--again <file> <out.pdf>`): the caches of the one before must not be taken for the next (GitHub K0068/K0176, 2026-12-06).
    let mut again = rest.iter().skip_while(|a| a.as_str() != "--again").peekable();
    while let Some(_) = again.next() {
        let (Some(f), Some(o)) = (again.next(), again.next()) else { break };
        println!("{}", draw(f, o));
        after(tell);
        while again.peek().is_some_and(|a| a.as_str() != "--again") { again.next(); }
    }
    // For looking at the process with vmmap and heap (the tests do not set this).
    if let Some(seconds) = std::env::var("QL_HOLD_SECONDS").ok().and_then(|v| v.parse().ok()) {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
}
