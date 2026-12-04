// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! `ql_render <file> <out.pdf> [--read-fonts]`: what the Quick Look extension does for one file, in a process of its own, so that the tests measure its memory
//! (`/usr/bin/time -l`). Prints the status number. `--read-fonts` is only for the test that shows the fonts the setup downloaded are what costs the memory.
fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(file), Some(out)) = (args.next(), args.next()) else {
        eprintln!("usage: ql_render <file> <out.pdf> [--read-fonts]");
        std::process::exit(64);
    };
    let read_fonts = args.next().as_deref() == Some("--read-fonts");
    if !ibis_quicklook::use_app_renderer() {
        eprintln!("no renderer on this system");
        std::process::exit(65);
    }
    let input = match ibis_quicklook::read_input(std::path::Path::new(&file), ibis_quicklook::Limits::default()) {
        Ok(input) => input,
        Err(status) => {
            println!("{}", status as i32);
            std::process::exit(0);
        }
    };
    let name = std::path::Path::new(&file).file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let status = ibis_quicklook::guarded(|| ibis_quicklook::render_with(&ibis_quicklook::Request { name, input: &input, out: std::path::Path::new(&out), read_downloaded_fonts: read_fonts }));
    println!("{}", status as i32);
    // For looking at the process with vmmap and heap (the tests do not set this).
    if let Some(seconds) = std::env::var("QL_HOLD_SECONDS").ok().and_then(|v| v.parse().ok()) {
        std::thread::sleep(std::time::Duration::from_secs(seconds));
    }
}
