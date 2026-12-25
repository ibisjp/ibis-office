// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0411 in the PDF and the picture export (design: tasks/doc/test-design/K0411.md; P01... are its numbers): what Word's PDF shows of the shapes and pictures deleted while changes are recorded
//! (`tasks/doc/requests/K0411-word-deleted-shape-look.md`). `test/fixtures/k0411/` is one page three times: `kept` (nothing recorded), `deleted` (each object recorded as deleted), `gone`.
#![cfg(any(windows, target_os = "macos", target_os = "linux"))]
use std::path::{Path, PathBuf};
use std::process::Command;

use image::RgbaImage;

/// The pixels a point of the pictures compared.
const K: f32 = 2.0;
/// The picture in the line (points, as Word puts it with the font Arial; only its middle is looked at, so that a line height that differs a little does no harm).
const TEAL: [u8; 3] = [0, 150, 150];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/k0411")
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

fn page(name: &str, markup: bool) -> RgbaImage {
    // A folder of its own for each call: the tests run side by side, and one read the page another was writing.
    static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("k0411-{name}-{markup}-{}-{call}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(["--export", "pdf", "--no-font-prompt", if markup { "--print-markup" } else { "--no-print-markup" }, "--out-dir"])
        .arg(&dir)
        .arg(fixtures().join(format!("{name}.docx")))
        .env("IBIS_SETTINGS_DIR", dir.join("settings"))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{name}: {}", String::from_utf8_lossy(&done.stderr));
    let status = Command::new(pdftoppm()).args(["-r", "144", "-png", "-singlefile"]).arg(dir.join(format!("{name}.pdf"))).arg(dir.join(name)).status().expect("pdftoppm runs");
    assert!(status.success(), "pdftoppm");
    image::open(dir.join(format!("{name}.png"))).unwrap().to_rgba8()
}

fn far(a: &image::Rgba<u8>, b: &image::Rgba<u8>) -> bool {
    (0..3).any(|i| a[i].abs_diff(b[i]) > 40)
}

/// The box (x0, y0, x1, y1) of the pixels of `image` near `colour`.
fn box_of(image: &RgbaImage, colour: [u8; 3]) -> Option<(u32, u32, u32, u32)> {
    let near = |p: &image::Rgba<u8>| (0..3).all(|i| p[i].abs_diff(colour[i]) < 24);
    image.enumerate_pixels().filter(|(_, _, p)| near(p)).fold(None, |b, (x, y, _)| Some(b.map_or((x, y, x, y), |(l, t, r, m): (u32, u32, u32, u32)| (l.min(x), t.min(y), r.max(x), m.max(y)))))
}

/// The differences of two pages out of the margin at the left (x under 64 pt) and out of `but`.
fn differences(a: &RgbaImage, b: &RgbaImage, but: Option<(u32, u32, u32, u32)>) -> usize {
    assert_eq!(a.dimensions(), b.dimensions());
    a.enumerate_pixels()
        .zip(b.pixels())
        .filter(|((x, y, p), q)| *x as f32 > 64.0 * K && !but.is_some_and(|(l, t, r, m)| (l..=r).contains(x) && (t..=m).contains(y)) && far(p, q))
        .count()
}

/// Whether the margin holds something dark at the height `y`.
fn margin_marked(image: &RgbaImage, y: u32) -> bool {
    (0..(64.0 * K) as u32).any(|x| image.get_pixel(x, y).0[..3].iter().all(|c| *c < 128))
}

/// The middle height of the letters of each of the five lines: the first rows of text at the left edge of the text (x 72 to 100 pt), grouped.
fn lines(image: &RgbaImage) -> Vec<u32> {
    let dark = |y: u32| ((72.0 * K) as u32..(100.0 * K) as u32).any(|x| image.get_pixel(x, y).0[..3].iter().all(|c| *c < 128));
    let mut rows: Vec<(u32, u32)> = Vec::new();
    for y in (0..image.height()).filter(|y| dark(*y)) {
        match rows.last_mut() {
            // (The dot of an "i" is above its letter by 1 pt: one line.)
            Some((_, end)) if y - *end <= (2.0 * K) as u32 => *end = y,
            _ => rows.push((y, y)),
        }
    }
    rows.into_iter().map(|(from, to)| (from + to) / 2).collect()
}

/// P01: exported with the changes shown, the five objects are there as if nothing were recorded.
#[test]
fn p01_with_the_changes_the_objects_are_there() {
    let (kept, deleted) = (page("kept", true), page("deleted", true));
    let teal = box_of(&kept, TEAL).expect("the picture in the line");
    assert_eq!(differences(&kept, &deleted, Some(teal)), 0, "the objects and the text are where they are without the changes");
    let (_, t, _, b) = teal;
    let inside = box_of(&deleted, TEAL).expect("the picture in the line is there");
    assert!(inside.1.abs_diff(t) <= 2 && inside.3.abs_diff(b) <= 2, "{inside:?} for {teal:?}");
}

/// P02: exported with the changes shown, the margin has a line at each of the five lines of text, the ones of the floating shapes too; the last line has none.
#[test]
fn p02_a_line_in_the_margin_for_every_kind() {
    let deleted = page("deleted", true);
    let ys = lines(&deleted);
    assert_eq!(ys.len(), 6, "setup: six lines of text: {ys:?}");
    let marked: Vec<bool> = ys.iter().map(|y| margin_marked(&deleted, *y)).collect();
    assert_eq!(marked, [true, true, true, true, true, false], "shape with a text, shape, picture, group, picture in the line, the line with no change");
}

/// P03: only the picture in the line is struck through: one red line over its middle, as wide as it is.
#[test]
fn p03_the_picture_in_the_line_is_struck_through() {
    let (kept, deleted) = (page("kept", true), page("deleted", true));
    let (l, t, r, b) = box_of(&kept, TEAL).expect("the picture in the line");
    let red = |x: u32, y: u32| {
        let p = deleted.get_pixel(x, y);
        i32::from(p[0]) - i32::from(p[1]) > 80
    };
    let rows: Vec<u32> = (t..=b).filter(|y| (l + 2..r - 1).all(|x| red(x, *y))).collect();
    assert!(!rows.is_empty(), "a red line from edge to edge");
    assert!(rows.len() as f32 <= 3.0 * K && rows[rows.len() - 1] - rows[0] < rows.len() as u32, "one thin line: {rows:?}");
    let middle = (rows[0] + rows[rows.len() - 1]) as f32 / 2.0;
    assert!((middle - (t + b) as f32 / 2.0).abs() <= (b - t) as f32 * 0.1, "at the middle: {middle} of {t}..{b}");
}

/// P04: exported without the changes, nothing of the objects or of the marks is there: the page without them, the letters after the picture in the line closed up.
#[test]
fn p04_without_the_changes_the_objects_are_not_there() {
    let (gone, deleted) = (page("gone", false), page("deleted", false));
    assert_eq!(gone.dimensions(), deleted.dimensions());
    let n = gone.pixels().zip(deleted.pixels()).filter(|(a, b)| far(a, b)).count();
    // Word's own two pages differ by 235 such pixels: the runs are cut in other places, and the letters' edges with them. One object is 9600 pixels.
    assert!(n <= 400, "{n} pixels differ from the page without the objects");
}

/// P05: what is not deleted is left alone: without a change recorded, the page is the same whichever way it is exported.
#[test]
fn p05_nothing_recorded_nothing_shown() {
    for name in ["kept", "gone"] {
        assert!(page(name, true) == page(name, false), "{name}");
    }
}

fn is_red(p: &image::Rgba<u8>) -> bool {
    i32::from(p[0]) - i32::from(p[1]) > 80 && i32::from(p[0]) - i32::from(p[2]) > 80
}

/// P06: the line in the margin is beside the line of text the object belongs to, not beside the object (150 pt lower here).
#[test]
fn p06_the_margin_is_marked_beside_the_line_of_the_anchor() {
    let page = page("anchor", true);
    let marked: Vec<bool> = lines(&page).iter().map(|y| margin_marked(&page, *y)).collect();
    assert!(marked.len() >= 20 && marked[1], "the second line holds the anchor: {marked:?}");
    assert_eq!(marked.iter().filter(|m| **m).count(), 1, "and no other line is marked: {marked:?}");
}

/// P07: a shape and a group in the line, deleted: the shapes are not struck through (only a picture is).
#[test]
fn p07_a_shape_in_the_line_is_not_struck_through() {
    let page = page("inline", true);
    for colour in [[0x00, 0x60, 0xc0], [0x80, 0x00, 0xc0]] {
        let (l, t, r, b) = box_of(&page, colour).unwrap_or_else(|| panic!("{colour:?} is there"));
        let struck: Vec<u32> = (t..=b).filter(|y| (l + 2..r - 1).all(|x| is_red(page.get_pixel(x, *y)))).collect();
        assert!(struck.is_empty(), "{colour:?}: {struck:?} in {t}..{b}");
    }
}

/// P08: the objects inserted: every line of text is marked in the margin, and a picture and a shape in the line have a red line right under them, a floating one has none.
#[test]
fn p08_inserted_objects() {
    let page = page("ins", true);
    let marked: Vec<bool> = lines(&page).iter().map(|y| margin_marked(&page, *y)).collect();
    assert_eq!(marked, [true; 6], "the margin");
    for (colour, in_the_line) in [([0xc0, 0x50, 0x00], false), (TEAL, true), ([0x00, 0x60, 0xc0], true)] {
        let (l, _, r, b) = box_of(&page, colour).unwrap_or_else(|| panic!("{colour:?} is there"));
        let under = (b + 1..=b + (4.0 * K) as u32).any(|y| (l + 2..r - 1).all(|x| is_red(page.get_pixel(x, y))));
        assert_eq!(under, in_the_line, "{colour:?}: a red line right under it");
    }
}

/// P09: the red line over a picture is as thick whatever the picture's size is (10 to 160 pt high), and at its middle.
#[test]
fn p09_the_line_over_a_picture_has_one_thickness() {
    let page = page("size", true);
    // A column through all the pictures: 20 pt into them ("p " is about 10 pt wide).
    let x = (100.0 * K) as u32;
    let teal = |y: u32| (0..3).all(|i| page.get_pixel(x, y)[i].abs_diff(TEAL[i]) < 24);
    let (mut found, mut y) = (Vec::new(), 0);
    while y < page.height() {
        if teal(y) {
            let top = y;
            let mut red = Vec::new();
            while y < page.height() && (teal(y) || page.get_pixel(x, y)[0] > 60 && page.get_pixel(x, y)[1] < 200) {
                if !teal(y) {
                    red.push(y);
                }
                y += 1;
            }
            found.push((y - top, red.len(), red.first().map_or(0, |r| r - top)));
        }
        y += 1;
    }
    assert_eq!(found.len(), 5, "five pictures: {found:?}");
    let (least, most) = (found.iter().map(|f| f.1).min().unwrap(), found.iter().map(|f| f.1).max().unwrap());
    assert!(least >= 1 && most as f32 <= 3.0 * K && most - least <= 1, "one thickness: {found:?}");
    for (height, red, at) in &found {
        let middle = *at as f32 + *red as f32 / 2.0;
        assert!((middle - *height as f32 / 2.0).abs() <= 1.0 + *height as f32 * 0.1, "at the middle: {found:?}");
    }
}
