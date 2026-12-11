// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0179 T12 (`tasks/doc/test-design/K0177-K0179-xlsx-pdf-borders-wrap.md`): vd.xlsx's B8 (Arial 20, "915-01 あいう", a column 24 wide, wrapped) takes the same lines from the same
//! places in the outputs that print it: the command line's `--export pdf` (page 2, read at 600 dpi by Poppler's `pdftoppm`) and `--export png --dpi 600` (the sheet as one picture).
//! In each, the cell is found between the bottom borders of rows 7 and 8 (rows 1 to 12 of 108 pt, each with a bottom border); its text is the second run of ink across the row (after A8's);
//! the lines (runs of rows of ink, a run starting less than 0.7 of the size under its line's first row being part of it), their tops from the border, and how far the text starts
//! from A8's: equal within a printer pixel (1/600 in). (The print preview and printing through Windows are not taken here.)
use std::path::{Path, PathBuf};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("xlsx::k0179_t12_outputs_agree", outputs_agree)]
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn program() -> PathBuf {
    ibis_office_shell::file_actions::export_program().expect("the ibisOffice program next to the scenarios (cargo build --release -p ibis-office-app)")
}

/// Poppler's `pdftoppm`: the PATH's, or winget's; `None` where there is none (the test is then skipped).
fn pdftoppm() -> Option<PathBuf> {
    let name = if cfg!(windows) { "pdftoppm.exe" } else { "pdftoppm" };
    if let Some(path) = std::env::var_os("PATH") {
        if let Some(p) = std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file()) {
            return Some(p);
        }
    }
    let packages = Path::new(&std::env::var_os("LOCALAPPDATA")?).join("Microsoft/WinGet/Packages");
    std::fs::read_dir(packages)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().contains("poppler"))
        .flat_map(|p| std::fs::read_dir(p.path()).into_iter().flatten().flatten())
        .map(|v| v.path().join("Library/bin/pdftoppm.exe"))
        .find(|p| p.is_file())
}

fn export(book: &Path, out: &Path, args: &[&str]) {
    std::fs::create_dir_all(out).unwrap();
    let status = std::process::Command::new(program()).args(args).arg("--out-dir").arg(out).arg(book).status().unwrap();
    assert!(status.success(), "{args:?}");
}

/// What B8 shows between the borders `top..bottom` (rows of `ink`): the lines' tops from the border above, and how far the text starts right of A8's.
fn cell(ink: &dyn Fn(u32, u32) -> bool, width: u32, (top, bottom): (u32, u32), pitch: u32) -> (Vec<u32>, u32) {
    let columns: Vec<u32> = (0..width).filter(|&x| (top + 1..bottom).any(|y| ink(x, y))).collect();
    // The runs of ink across the row, apart by more than 60 pixels (a tenth of an inch): A8's text, then B8's.
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for x in columns {
        match runs.last_mut() {
            Some(r) if x <= r.1 + 60 => r.1 = x,
            _ => runs.push((x, x)),
        }
    }
    assert!(runs.len() >= 2, "A8's and B8's text in the row");
    let (x0, x1) = runs[1];
    let mut lines: Vec<(u32, u32)> = Vec::new();
    for y in (top + 1..bottom).filter(|&y| (x0..=x1).any(|x| ink(x, y))) {
        match lines.last_mut() {
            Some(l) if y <= l.1 + 3 || y < l.0 + pitch => l.1 = y,
            _ => lines.push((y, y)),
        }
    }
    (lines.iter().map(|l| l.0 - top).collect(), x0 - runs[0].0)
}

/// A page's bottom borders (rows with ink across half the inked width or more), each as its first and last row.
fn borders(ink: &dyn Fn(u32, u32) -> bool, (width, height): (u32, u32)) -> Vec<(u32, u32)> {
    let inked = (0..width).filter(|&x| (0..height).any(|y| ink(x, y))).count() as u32;
    let mut out: Vec<(u32, u32)> = Vec::new();
    for y in (0..height).filter(|&y| (0..width).filter(|&x| ink(x, y)).count() as u32 * 2 >= inked) {
        match out.last_mut() {
            Some(b) if y == b.1 + 1 => b.1 = y,
            _ => out.push((y, y)),
        }
    }
    out
}

fn outputs_agree() {
    let Some(pdftoppm) = pdftoppm() else {
        eprintln!("k0179 T12: skipped (no pdftoppm)");
        return;
    };
    let dir = repo().join("target/scenario/k0179-t12");
    let _ = std::fs::remove_dir_all(&dir);
    let book = repo().join("test/fixtures/xlsx-k-305side/vd.xlsx");
    export(&book, &dir.join("pdf"), &["--export", "pdf"]);
    export(&book, &dir.join("png"), &["--export", "png", "--dpi", "600"]);
    let page = dir.join("page2");
    let status = std::process::Command::new(pdftoppm).args(["-f", "2", "-l", "2", "-r", "600", "-png", "-singlefile"]).arg(dir.join("pdf/vd.pdf")).arg(&page).status().unwrap();
    assert!(status.success(), "pdftoppm");
    let read = |p: PathBuf| image::open(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())).to_luma8();
    let (pdf, png) = (read(page.with_extension("png")), read(dir.join("png/vd-01.png")));
    // 20 pt at 600 dpi, times 0.7: a line's strokes are closer than that to its first row.
    let pitch = (20.0 * 600.0 / 72.0 * 0.7) as u32;
    let measure = |img: &image::GrayImage, row: usize| {
        let ink = |x: u32, y: u32| img.get_pixel(x, y).0[0] < 128;
        let b = borders(&ink, img.dimensions());
        cell(&ink, img.width(), (b[row - 1].1, b[row].0), pitch)
    };
    // Page 2 starts with row 7 under its top border; the sheet's picture with row 1 under its own.
    let (by_pdf, by_png) = (measure(&pdf, 2), measure(&png, 8));
    eprintln!("k0179 T12: PDF {by_pdf:?}, PNG {by_png:?}");
    assert_eq!(by_pdf.0.len(), by_png.0.len(), "lines: PDF {by_pdf:?}, PNG {by_png:?}");
    assert!(by_pdf.0.len() >= 2, "B8 wraps: {by_pdf:?}");
    let off = by_pdf.0.iter().zip(&by_png.0).map(|(a, b)| a.abs_diff(*b)).chain([by_pdf.1.abs_diff(by_png.1)]).max().unwrap();
    assert!(off <= 1, "the lines' places differ by {off} printer pixels: PDF {by_pdf:?}, PNG {by_png:?}");
}
