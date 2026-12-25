// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #502 (design: tasks/doc/test-design/issue-502.md): on the screen too, a shape filled with a red picture is painted where the same shape filled with the red is. The exports are in
//! `tests/issue502_picture_filled_shapes.rs`; the files are of `test/fixtures/issue502/`.
use crate::docx::ext::*;
use crate::shell::scenario::Scenario;

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::issue502_t07_pptx_on_screen", || check("pptx")), ("shell::issue502_t08_docx_on_screen", || check("docx")), ("shell::issue502_t09_xlsx_on_screen", || check("xlsx"))]
}

fn frames(file: &str, pages: usize) -> Vec<image::RgbaImage> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue502").join(file);
    let mut s = Scenario::open(&path.to_string_lossy());
    (0..pages)
        .map(|n| {
            if file.ends_with(".docx") {
                s.update(|e, _, cx| e.scroll_into_view(n, 0.0, 500.0, cx));
            } else {
                s.page(n + 1);
            }
            s.settle();
            s.first_frame()
        })
        .collect()
}

fn check(format: &str) {
    let names = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/issue502/pages.txt")).unwrap();
    let names: Vec<&str> = names.lines().map(|l| l.split('\t').next().unwrap()).collect();
    let (picture, colour) = (frames(&format!("{format}-img.{format}"), names.len()), frames(&format!("{format}-red.{format}"), names.len()));
    let mut wrong = Vec::new();
    for (name, (a, b)) in names.iter().zip(picture.iter().zip(&colour)) {
        let red = |i: &image::RgbaImage, x: i64, y: i64| x >= 0 && y >= 0 && i.get_pixel_checked(x as u32, y as u32).is_some_and(|p| i32::from(p[0]) - i32::from(p[1]) > 60);
        // A place farther than 1.5 pixels from all the other's: the edges are smoothed in two ways.
        let beyond = |a: &image::RgbaImage, b: &image::RgbaImage| {
            let all = (0..i64::from(a.height())).flat_map(|y| (0..i64::from(a.width())).map(move |x| (x, y)));
            all.filter(|&(x, y)| red(a, x, y) && !(-1..=1).any(|dy| (-1..=1).any(|dx| red(b, x + dx, y + dy)))).count()
        };
        assert!(b.pixels().filter(|p| i32::from(p[0]) - i32::from(p[1]) > 60).count() > 5000, "{name}: the page is on the screen");
        let (more, less) = (beyond(a, b), beyond(b, a));
        if more + less > 0 {
            wrong.push(format!("{name} +{more} -{less}"));
        }
    }
    assert!(wrong.is_empty(), "{format}: {} of {} pages are painted elsewhere (pixels too many, too few): {}", wrong.len(), names.len(), wrong.join(", "));
}
