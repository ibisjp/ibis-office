// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #502 (design: tasks/doc/test-design/issue-502.md): a shape filled with a picture is painted at the places where the same shape filled with a colour is painted, whatever its form,
//! its turn, its line and its effects are. Office's own PDFs of the same files are so (every shape and every variant; measured 2026-12-24), so no picture of Office is needed here:
//! `test/fixtures/issue502/<format>-img.*` (a red picture) is compared with `<format>-red.*` (the red). `pages.txt` names the shapes of each page; `gen.py` writes the files.
#![cfg(any(windows, target_os = "macos", target_os = "linux"))]
use std::path::{Path, PathBuf};
use std::process::Command;

use image::RgbaImage;

/// How far (points) a painted place may be from the other's: the edges of a picture and of a path are smoothed in two ways. (The corner of the samples' rounded rectangle sticks out by 3.7.)
const EDGE: f32 = 0.75;
/// The steps between the shapes of a page (points).
const STEP: (f32, f32) = (90.0, 82.8);

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue502")
}

/// The names of the shapes of each page, with the page's own name.
fn pages() -> Vec<(String, Vec<String>)> {
    let text = std::fs::read_to_string(fixtures().join("pages.txt")).unwrap();
    text.lines().map(|l| l.split_once('\t').unwrap()).map(|(name, shapes)| (name.into(), shapes.split(' ').map(String::from).collect())).collect()
}

/// Poppler's `pdftoppm`: the PATH's, or winget's.
fn pdftoppm() -> PathBuf {
    let exe = if cfg!(windows) { "pdftoppm.exe" } else { "pdftoppm" };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    dirs.extend(["/opt/homebrew/bin".into(), "/usr/local/bin".into()]);
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        for package in std::fs::read_dir(Path::new(&local).join("Microsoft/WinGet/Packages")).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().to_lowercase().contains("poppler")) {
            dirs.extend(std::fs::read_dir(package.path()).into_iter().flatten().flatten().map(|v| v.path().join("Library/bin")));
        }
    }
    dirs.into_iter().map(|d| d.join(exe)).find(|p| p.is_file()).expect("pdftoppm (poppler)")
}

/// The pages of `file` as this program exports them: pictures, and the pixels a point.
fn exported(file: &str, format: &str, dir: &Path) -> Vec<RgbaImage> {
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(["--export", format, "--no-font-prompt", "--out-dir"])
        .arg(dir)
        .arg(fixtures().join(file))
        .env("IBIS_SETTINGS_DIR", dir.join("settings"))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{file}: {}", String::from_utf8_lossy(&done.stderr));
    let stem = Path::new(file).file_stem().unwrap().to_string_lossy().to_string();
    if format == "pdf" {
        let status = Command::new(pdftoppm()).args(["-r", "144", "-png"]).arg(dir.join(format!("{stem}.pdf"))).arg(dir.join(&stem)).status().expect("pdftoppm runs");
        assert!(status.success(), "pdftoppm");
    }
    (1..=pages().len()).map(|n| image::open(dir.join(format!("{stem}-{n:02}.png"))).unwrap_or_else(|e| panic!("{stem}-{n:02}: {e}")).to_rgba8()).collect()
}

struct Painted {
    w: usize,
    h: usize,
    red: Vec<bool>,
}

impl Painted {
    fn of(image: &RgbaImage) -> Self {
        let red = image.pixels().map(|p| i32::from(p[0]) - i32::from(p[1]) > 60 && p[3] > 128).collect();
        Self { w: image.width() as usize, h: image.height() as usize, red }
    }

    fn at(&self, x: usize, y: usize) -> bool {
        x < self.w && y < self.h && self.red[y * self.w + x]
    }

    /// The first painted column and row.
    fn corner(&self) -> (usize, usize) {
        let y = (0..self.h).find(|&y| (0..self.w).any(|x| self.at(x, y))).expect("something red");
        let x = (0..self.w).find(|&x| (0..self.h).any(|y| self.at(x, y))).unwrap();
        (x, y)
    }

    /// The painted places farther than `edge` pixels from all of `other`'s.
    fn beyond(&self, other: &Self, edge: f32) -> Vec<(usize, usize)> {
        let r = edge.ceil() as isize;
        let near: Vec<(isize, isize)> = (-r..=r).flat_map(|dy| (-r..=r).map(move |dx| (dx, dy))).filter(|&(dx, dy)| ((dx * dx + dy * dy) as f32).sqrt() <= edge).collect();
        let mut out = Vec::new();
        for y in 0..self.h {
            for x in 0..self.w {
                if self.at(x, y) && !near.iter().any(|&(dx, dy)| x as isize + dx >= 0 && y as isize + dy >= 0 && other.at((x as isize + dx) as usize, (y as isize + dy) as usize)) {
                    out.push((x, y));
                }
            }
        }
        out
    }
}

/// Every shape of `format`'s files, in a PDF or in PNGs.
fn check(format: &str, export: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue502").join(format!("{format}-{export}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (picture, colour) = (exported(&format!("{format}-img.{format}"), export, &dir), exported(&format!("{format}-red.{format}"), export, &dir));
    // The first page begins with two whole boxes side by side: they tell where the shapes are and how many pixels a point has.
    let first = Painted::of(&colour[0]);
    let (left, top) = first.corner();
    let row = top + 20;
    let second = (left..first.w).skip_while(|&x| first.at(x, row)).find(|&x| first.at(x, row)).expect("the second box");
    let scale = (second - left) as f32 / STEP.0;
    let (mut wrong, mut shapes) = (Vec::new(), 0);
    for ((page, names), (a, b)) in pages().iter().zip(picture.iter().zip(&colour)) {
        shapes += names.len();
        assert_eq!(a.dimensions(), b.dimensions(), "{page}: the pages are of one size");
        let (a, b) = (Painted::of(a), Painted::of(b));
        let mut by_shape = vec![(0usize, 0usize); names.len()];
        let mut place = |spots: Vec<(usize, usize)>, too_much: bool| {
            for (x, y) in spots {
                // (The middle of a shape is 36 pt right of its left edge and 27 below its top; the shapes stand 10 in a row.)
                let column = (((x as f32 - left as f32) / scale - 36.0) / STEP.0).round().clamp(0.0, 9.0) as usize;
                let line = (((y as f32 - top as f32) / scale - 27.0) / STEP.1).round().max(0.0) as usize;
                let n = &mut by_shape[(line * 10 + column).min(names.len() - 1)];
                if too_much { n.0 += 1 } else { n.1 += 1 }
            }
        };
        place(a.beyond(&b, EDGE * scale), true);
        place(b.beyond(&a, EDGE * scale), false);
        let bad: Vec<String> = names.iter().zip(&by_shape).filter(|(_, n)| n.0 + n.1 > 0).map(|(name, (more, less))| format!("{name} +{more} -{less}")).collect();
        if !bad.is_empty() {
            wrong.push((bad.len(), format!("{page}: {}", bad.join(", "))));
        }
    }
    assert_eq!(shapes, 176 + 13 * 14);
    let count: usize = wrong.iter().map(|(n, _)| n).sum();
    assert!(wrong.is_empty(), "{count} of {shapes} shapes with a picture are not painted where the colour is (pixels too many, too few):\n{}", wrong.into_iter().map(|(_, l)| l).collect::<Vec<_>>().join("\n"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T01: pptx, PDF.
#[test]
#[ignore = "#502: 実装待ち"]
fn issue502_t01_pptx_pdf() {
    check("pptx", "pdf");
}

/// T02: docx, PDF.
#[test]
#[ignore = "#502: 実装待ち"]
fn issue502_t02_docx_pdf() {
    check("docx", "pdf");
}

/// T03: xlsx, PDF.
#[test]
#[ignore = "#502: 実装待ち"]
fn issue502_t03_xlsx_pdf() {
    check("xlsx", "pdf");
}

/// T04: pptx, PNG.
#[test]
#[ignore = "#502: 実装待ち"]
fn issue502_t04_pptx_png() {
    check("pptx", "png");
}

/// T05: docx, PNG.
#[test]
#[ignore = "#502: 実装待ち"]
fn issue502_t05_docx_png() {
    check("docx", "png");
}

/// T06: xlsx, PNG.
#[test]
#[ignore = "#502: 実装待ち"]
fn issue502_t06_xlsx_png() {
    check("xlsx", "png");
}
