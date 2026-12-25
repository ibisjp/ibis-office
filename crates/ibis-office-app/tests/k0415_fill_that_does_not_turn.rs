// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0415 (design: tasks/doc/test-design/K0415.md): what `rotWithShape` of a shape's fill does when the shape is turned or flipped. With "0" the fill stands upright in the box that holds the
//! turned shape, whatever the shape's flips and turns (its group's too) are; with "1" or without it, it turns and flips with the shape. Office's own PDFs of the same files are so at every place
//! looked at here (Word, Excel and PowerPoint, 432 shapes each; measured 2026-12-24), so no picture of Office is needed.
//! `test/fixtures/k0415/fill.*`: a page a context, 12 columns (`rotWithShape` 0, 1, none x flip none, H, V, HV) by 4 rows (turned by 0, 30, 90, 180 degrees); `gen.py` writes them.
#![cfg(any(windows, target_os = "macos", target_os = "linux"))]
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use image::RgbaImage;

const CONTEXTS: [&str; 9] = ["stretch", "srcRect", "fillRect", "tile", "grad", "group-flipV", "group-flipH", "group-rot90-flipV", "pic"];
const FORMATS: [&str; 3] = ["pptx", "docx", "xlsx"];
const WITH_SHAPE: [&str; 3] = ["0", "1", "none"];
const FLIPS: [(&str, f64, f64); 4] = [("no flip", 1.0, 1.0), ("H", -1.0, 1.0), ("V", 1.0, -1.0), ("HV", -1.0, -1.0)];
const TURNS: [f64; 4] = [0.0, 30.0, 90.0, 180.0];
/// A shape's size, and where the first one is and the steps between them (inches).
const SIZE: (f64, f64) = (0.9, 0.6);
const FIRST: (f64, f64) = (0.25, 0.6);
const STEP: (f64, f64) = (1.08, 1.6);
/// The pixels of an inch of the pictures looked at.
const DPI: f64 = 200.0;

type Matrix = [[f64; 2]; 2];

fn times(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| a[r][0] * b[0][c] + a[r][1] * b[1][c]))
}

/// The shape's own axes on the page: flipped, then turned clockwise.
fn placed(degrees: f64, h: f64, v: f64) -> Matrix {
    let (sin, cos) = degrees.to_radians().sin_cos();
    [[cos * h, -sin * v], [sin * h, cos * v]]
}

/// The picture of the files: an orange edge, and red, green, blue and magenta from the top left to the bottom right.
fn picture(u: f64, v: f64) -> [i32; 3] {
    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
        return [255; 3];
    }
    let (x, y) = (u * 96.0, v * 96.0);
    if !(8.0..88.0).contains(&x) || !(8.0..88.0).contains(&y) {
        return [255, 140, 0];
    }
    match (x < 48.0, y < 48.0) {
        (true, true) => [220, 0, 0],
        (false, true) => [0, 170, 0],
        (true, false) => [0, 0, 220],
        (false, false) => [230, 0, 230],
    }
}

/// The colour of the fill at (`x`, `y`) inches from the top left of its box of `w` by `h`. The gradient's is how far it has gone (0 to 1000), in the blue.
fn fill(context: &str, x: f64, y: f64, w: f64, h: f64) -> [i32; 3] {
    let (u, v) = (x / w, y / h);
    match context {
        // 96 pixels at 96 to the inch, a quarter of the size.
        "tile" => picture((x / 0.25).rem_euclid(1.0), (y / 0.25).rem_euclid(1.0)),
        "grad" => [0, 0, (((x - w / 2.0) + (y - h / 2.0)) / (w + h) * 1000.0 + 500.0) as i32],
        "fillRect" => picture((u - 0.3) / 0.7, (v - 0.2) / 0.8),
        "srcRect" => picture(if (0.0..1.0).contains(&u) { 0.5 + u / 2.0 } else { 2.0 }, v),
        _ => picture(u, v),
    }
}

/// What is seen at (`x`, `y`) inches from the middle of a shape; nothing outside it.
fn seen(context: &str, with_shape: bool, m: Matrix, x: f64, y: f64) -> Option<[i32; 3]> {
    // (The matrix is of turns and flips only: its inverse is its transpose.)
    let own = (m[0][0] * x + m[1][0] * y, m[0][1] * x + m[1][1] * y);
    if own.0.abs() > SIZE.0 / 2.0 || own.1.abs() > SIZE.1 / 2.0 {
        return None;
    }
    if with_shape {
        return Some(fill(context, own.0 + SIZE.0 / 2.0, own.1 + SIZE.1 / 2.0, SIZE.0, SIZE.1));
    }
    let w = m[0][0].abs() * SIZE.0 + m[0][1].abs() * SIZE.1;
    let h = m[1][0].abs() * SIZE.0 + m[1][1].abs() * SIZE.1;
    Some(fill(context, x + w / 2.0, y + h / 2.0, w, h))
}

/// Whether the picture shows, for the pairs (how far the gradient has gone, blue less red), one that goes on with the other (which colours are between the ends is not looked at here).
fn goes_on(mut pairs: Vec<(i32, i32)>) -> bool {
    pairs.sort();
    let tenth = pairs.len() / 10;
    let mean = |p: &[(i32, i32)]| p.iter().map(|(_, c)| f64::from(*c)).sum::<f64>() / p.len() as f64;
    let steps: Vec<f64> = pairs.chunks(tenth.max(1)).map(mean).collect();
    steps.windows(2).all(|w| w[1] >= w[0] - 6.0) && steps[steps.len() - 1] - steps[0] > 200.0
}

/// The shapes of the page of `context` that show something else than they should.
fn wrong(image: &RgbaImage, context: &str) -> Vec<String> {
    let group = match context {
        "group-flipV" => placed(0.0, 1.0, -1.0),
        "group-flipH" => placed(0.0, -1.0, 1.0),
        "group-rot90-flipV" => placed(90.0, 1.0, -1.0),
        _ => placed(0.0, 1.0, 1.0),
    };
    let mut out = Vec::new();
    for column in 0..12 {
        for (row, degrees) in TURNS.into_iter().enumerate() {
            let (flip, h, v) = FLIPS[column % 4];
            let with_shape = column / 4 != 0;
            let m = times(group, placed(degrees, h, v));
            let middle = (FIRST.0 + column as f64 * STEP.0 + SIZE.0 / 2.0, FIRST.1 + row as f64 * STEP.1 + SIZE.1 / 2.0);
            let (mut bad, mut all, mut gradient) = (0, 0, Vec::new());
            for iy in -26..=26 {
                for ix in -28..=28 {
                    let (x, y) = (f64::from(ix) * 0.02, f64::from(iy) * 0.02);
                    let Some(want) = seen(context, with_shape, m, x, y) else { continue };
                    // Not at an edge of a colour or of the shape: programs round these to their own pixels.
                    let near = [-0.018, 0.0, 0.018].into_iter().flat_map(|dx| [-0.018, 0.0, 0.018].map(|dy| seen(context, with_shape, m, x + dx, y + dy)));
                    let inside = near.clone().all(|c| c.is_some());
                    if !inside || context != "grad" && near.into_iter().any(|c| c != Some(want)) {
                        continue;
                    }
                    let (px, py) = (((middle.0 + x) * DPI) as u32, ((middle.1 + y) * DPI) as u32);
                    let got = if px < image.width() && py < image.height() { image.get_pixel(px, py).0 } else { [0; 4] };
                    all += 1;
                    if context == "grad" {
                        gradient.push((want[2], i32::from(got[2]) - i32::from(got[0])));
                    } else if (0..3).any(|c| (i32::from(got[c]) - want[c]).abs() > 40) {
                        bad += 1;
                    }
                }
            }
            assert!(all > 100, "{context}: enough places are looked at ({all})");
            if context == "grad" && !goes_on(gradient) {
                bad = all;
            }
            // (The largest share of Office's own files is 8 %, in Excel's: whole pixels.)
            if bad * 10 > all {
                out.push(format!("{} {flip} {degrees}: {bad}/{all}", WITH_SHAPE[column / 4]));
            }
        }
    }
    out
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

/// The nine pages of `fill.<format>` in the PDF this program writes.
fn pages(format: usize) -> &'static [RgbaImage] {
    static PAGES: [OnceLock<Vec<RgbaImage>>; 3] = [const { OnceLock::new() }; 3];
    PAGES[format].get_or_init(|| {
        let format = FORMATS[format];
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k0415-{format}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .args(["--export", "pdf", "--no-font-prompt", "--out-dir"])
            .arg(&dir)
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0415").join(format!("fill.{format}")))
            .env("IBIS_SETTINGS_DIR", dir.join("settings"))
            .output()
            .expect("the app runs");
        assert!(done.status.success(), "{format}: {}", String::from_utf8_lossy(&done.stderr));
        let status = Command::new(pdftoppm()).args(["-r", "200", "-png"]).arg(dir.join("fill.pdf")).arg(dir.join("page")).status().expect("pdftoppm runs");
        assert!(status.success(), "pdftoppm");
        (1..=CONTEXTS.len()).map(|n| image::open(dir.join(format!("page-{n}.png"))).unwrap_or_else(|e| panic!("{format} page {n}: {e}")).to_rgba8()).collect()
    })
}

fn check(contexts: &[&str]) {
    let mut faults = Vec::new();
    for (index, format) in FORMATS.iter().enumerate() {
        for context in contexts {
            let page = CONTEXTS.iter().position(|c| c == context).unwrap();
            let bad = wrong(&pages(index)[page], context);
            if !bad.is_empty() {
                faults.push(format!("{format} {context}: {} of 48 shapes ({})", bad.len(), bad[..bad.len().min(6)].join(", ")));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

#[test]
#[ignore = "K0415: not fixed yet"]
fn k0415_t01_a_stretched_picture() {
    check(&["stretch", "srcRect", "fillRect"]);
}

#[test]
#[ignore = "K0415: not fixed yet"]
fn k0415_t02_a_tiled_picture() {
    check(&["tile"]);
}

#[test]
#[ignore = "K0415: not fixed yet"]
fn k0415_t03_a_gradient() {
    check(&["grad"]);
}

#[test]
#[ignore = "K0415: not fixed yet"]
fn k0415_t04_a_shape_of_a_flipped_or_turned_group() {
    check(&["group-flipV", "group-flipH", "group-rot90-flipV"]);
}

#[test]
#[ignore = "K0415: not fixed yet"]
fn k0415_t05_a_picture_of_its_own() {
    check(&["pic"]);
}
