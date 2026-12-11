// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Writes workbooks as old Excel files (.xls), as the window's "save as .xls" does: `xls_write_convert <in> <out.xls>`,
//! or `xls_write_convert --dir <in dir> <out dir>` for each .xlsx/.ods in it; `--wrap <stream> <out.xls>` puts a raw
//! Workbook stream in a compound file.

fn convert(input: &std::path::Path, output: &std::path::Path) -> Result<(), String> {
    let data = std::fs::read(input).map_err(|e| format!("{}: {e}", input.display()))?;
    let presentation = ibis_formats::open(data).map_err(|e| format!("{}: {e}", input.display()))?.presentation;
    let (bytes, report) = ibis_formats::write_xls_report(&presentation).map_err(|e| format!("{}: {e}", input.display()))?;
    std::fs::write(output, bytes).map_err(|e| format!("{}: {e}", output.display()))?;
    println!("{}\t{report:?}", output.display());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        Some("--dir") if args.len() == 4 => {
            let (from, to) = (std::path::Path::new(&args[2]), std::path::Path::new(&args[3]));
            std::fs::create_dir_all(to).expect("the output folder");
            let mut entries: Vec<_> = std::fs::read_dir(from).expect("the input folder").filter_map(|e| e.ok().map(|e| e.path())).collect();
            entries.sort();
            entries
                .iter()
                .filter(|p| p.extension().is_some_and(|e| e == "xlsx" || e == "ods"))
                .map(|p| convert(p, &to.join(p.file_stem().unwrap()).with_extension("xls")))
                .find(Result::is_err)
                .unwrap_or(Ok(()))
        }
        // A Workbook stream (raw records) put in a compound file, to compare records while finding a problem.
        Some("--wrap") if args.len() == 4 => {
            let stream = std::fs::read(&args[2]).expect("the stream");
            std::fs::write(&args[3], ibis_formats::ibis_ooxml::cfb::write(&[ibis_formats::ibis_ooxml::cfb::Item::stream("Workbook", stream)])).map_err(|e| e.to_string())
        }
        Some(_) if args.len() == 3 => convert(std::path::Path::new(&args[1]), std::path::Path::new(&args[2])),
        _ => Err("usage: xls_write_convert <in> <out.xls> | --dir <in dir> <out dir>".into()),
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
