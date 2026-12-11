// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #372 (`tasks/doc/test-design/issue-372.md`, section 3): what the tests read off a picture of a sheet and off a PDF: the lines that have red, the
//! cells' cyan borders of the test books (`scripts/issue372/make_fixtures.py`), a shape by its line colour, the ink in a box; the colours a PDF fills with and the
//! pictures a PDF of pictures holds. Used by the export tests (`issue372_export.rs`) and the scenarios of the ways in (`issue372_entries.rs`).
#![allow(dead_code)]

use image::{Rgb, RgbImage};

pub fn reddish(p: &Rgb<u8>) -> bool {
    let [r, g, b] = p.0;
    r > 100 && u16::from(r) > 2 * u16::from(g) && u16::from(r) > 2 * u16::from(b)
}

/// A pixel that is not a grey (black, white and the anti-aliasing between them are greys).
pub fn coloured(p: &Rgb<u8>) -> bool {
    let [r, g, b] = p.0;
    r.max(g).max(b) - r.min(g).min(b) > 24
}

/// Dark enough to be the ink of a black text.
pub fn dark(p: &Rgb<u8>) -> bool {
    let [r, g, b] = p.0;
    u16::from(r) + u16::from(g) + u16::from(b) < 300 && !coloured(p)
}

/// Any ink of the text, the grey of an edge too: a stem thinner than a pixel (the "I" of IBM Plex Sans at 96 dpi, 0.53 px) is drawn grey, lighter than `dark`, and
/// a line's width measured by `dark` lost it at small sizes (#372 T07).
pub fn inked(p: &Rgb<u8>) -> bool {
    let [r, g, b] = p.0;
    u16::from(r) + u16::from(g) + u16::from(b) < 600 && !coloured(p)
}

pub fn near(p: &Rgb<u8>, c: [u8; 3], tolerance: u8) -> bool {
    p.0.iter().zip(c).all(|(a, b)| a.abs_diff(b) <= tolerance)
}

/// The cyan of the cells' borders of the test books.
pub const CYAN: [u8; 3] = [0x00, 0xB0, 0xF0];

/// The bands of pixel rows that have a pixel `which` says yes to: (first row, last row).
pub fn band_rows(img: &RgbImage, which: fn(&Rgb<u8>) -> bool) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut start = None;
    for y in 0..=img.height() {
        let hit = y < img.height() && (0..img.width()).any(|x| which(img.get_pixel(x, y)));
        match (hit, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                out.push((s, y - 1));
                start = None;
            }
            _ => {}
        }
    }
    out
}

pub fn bands(img: &RgbImage, which: fn(&Rgb<u8>) -> bool) -> usize {
    band_rows(img, which).len()
}

/// The box (left, top, right, bottom) of the pixels `which` says yes to inside `area` (left, top, right, bottom, not included).
pub fn ink(img: &RgbImage, area: (u32, u32, u32, u32), which: impl Fn(&Rgb<u8>) -> bool) -> Option<(u32, u32, u32, u32)> {
    let mut b: Option<(u32, u32, u32, u32)> = None;
    for y in area.1..area.3.min(img.height()) {
        for x in area.0..area.2.min(img.width()) {
            if which(img.get_pixel(x, y)) {
                b = Some(match b {
                    None => (x, y, x, y),
                    Some((l, t, r, bo)) => (l.min(x), t.min(y), r.max(x), bo.max(y)),
                });
            }
        }
    }
    b
}

/// The centres of the cyan border lines across the picture: columns (`vertical`: lines that run down) or rows, where at least a fifth of the line is cyan
/// (the shapes over the cells hide some of it).
pub fn grid(img: &RgbImage, vertical: bool) -> Vec<f64> {
    let (count, other) = if vertical { (img.width(), img.height()) } else { (img.height(), img.width()) };
    let hits: Vec<bool> = (0..count)
        .map(|i| {
            let n = (0..other).filter(|&j| near(if vertical { img.get_pixel(i, j) } else { img.get_pixel(j, i) }, CYAN, 60)).count();
            n * 5 > other as usize
        })
        .collect();
    let mut centres = Vec::new();
    let mut start = None;
    for (i, on) in hits.iter().copied().chain([false]).enumerate() {
        match (on, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                centres.push((s + i - 1) as f64 / 2.0);
                start = None;
            }
            _ => {}
        }
    }
    centres
}

/// Where `v` is between the lines: (the line before it, counted from 0, and the fraction of the way to the next).
pub fn cell_of(v: f64, lines: &[f64]) -> Option<(usize, f64)> {
    lines.windows(2).position(|w| w[0] <= v && v < w[1]).map(|i| (i, (v - lines[i]) / (lines[i + 1] - lines[i])))
}

/// The box of a shape's line colour (the whole picture).
pub fn shape_box(img: &RgbImage, line: [u8; 3]) -> Option<(u32, u32, u32, u32)> {
    ink(img, (0, 0, img.width(), img.height()), |p| near(p, line, 30))
}

/// The streams of a PDF, inflated where they are compressed.
pub fn pdf_streams(pdf: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = pdf[at..].windows(6).position(|w| w == b"stream") {
        let head_start = pdf[..at + i].windows(3).rposition(|w| w == b"obj").unwrap_or(0);
        let head = String::from_utf8_lossy(&pdf[head_start..at + i]).into_owned();
        let start = at + i + 6;
        let start = start + pdf[start..].iter().take_while(|b| **b == b'\r' || **b == b'\n').count();
        let Some(len) = pdf[start..].windows(9).position(|w| w == b"endstream") else { break };
        let raw = &pdf[start..start + len];
        let data = miniz_oxide::inflate::decompress_to_vec_zlib(raw).unwrap_or_else(|_| raw.to_vec());
        out.push((head, data));
        at = start + len + 9;
    }
    out
}

/// The colours (`r g b rg` and `RG`) the PDF's content streams fill and stroke with.
pub fn pdf_colours(pdf: &[u8]) -> Vec<[f32; 3]> {
    let mut out = Vec::new();
    for (_, data) in pdf_streams(pdf) {
        let text = String::from_utf8_lossy(&data);
        let t: Vec<&str> = text.split_whitespace().collect();
        for w in t.windows(4) {
            if (w[3] == "rg" || w[3] == "RG")
                && let (Ok(r), Ok(g), Ok(b)) = (w[0].parse::<f32>(), w[1].parse::<f32>(), w[2].parse::<f32>())
            {
                out.push([r, g, b]);
            }
        }
    }
    out
}

/// The RGB pictures of a PDF (the pages of a PDF of pictures).
pub fn pdf_pictures(pdf: &[u8]) -> Vec<RgbImage> {
    let number = |head: &str, key: &str| -> Option<u32> {
        let at = head.rfind(key)? + key.len();
        head[at..].split_whitespace().next()?.parse().ok()
    };
    pdf_streams(pdf)
        .into_iter()
        .filter(|(head, _)| head.contains("/Subtype /Image") && head.contains("/DeviceRGB"))
        .filter_map(|(head, data)| RgbImage::from_raw(number(&head, "/Width")?, number(&head, "/Height")?, data))
        .collect()
}

