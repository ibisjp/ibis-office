// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The PDFs macOS's Quartz writes set the line width before a matrix that scales it down (`19050 w`, then `0.0000787 0 0 -0.0000787 1 177 cm` for a line 1.5 points thick): the width is
//! in user space, as the matrix is when the path is stroked, so the line is 1.5 points. The viewer took it for 19050 points and painted the whole window in the line's colour (the morning
//! run of 2026-12-01 saw it on the phones; the desktop's viewer did the same). `mac-office-shape.pdf` is two blue ellipses with a dark outline, `xlsb-sales.pdf` a table with a chart:
//! their own colours are on the screen, at the size of a computer's window and of a phone's, and the outline's colour is not the whole of it.
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::pdf_quartz_line_width_is_in_user_space_so_the_page_is_not_one_colour", quartz_line_width as fn())]
}

/// The share of the screenshot's pixels within 3 of `rgb` in every channel.
fn share(shot: &image::RgbaImage, rgb: [u8; 3]) -> f32 {
    let n = shot.pixels().filter(|p| (0..3).all(|c| p[c].abs_diff(rgb[c]) <= 3)).count();
    n as f32 / (shot.width() * shot.height()) as f32
}

fn quartz_line_width() {
    // (file, the colour of its fills, the colour that was the whole window, what the fills are at the least, what the flat colour is at the most)
    let files: [(&str, [u8; 3], [u8; 3]); 2] = [
        // fill 0.0823 0.3765 0.5098, stroke 0.0157 0.1412 0.2
        ("test/editing/mac-office-shape.pdf", [21, 96, 130], [4, 36, 51]),
        // the table's head 0.1216 0.3059 0.4745; the window was one grey
        ("test/editing/xlsb-sales.pdf", [31, 78, 121], [136, 136, 136]),
    ];
    for (file, fill, flat) in files {
        for (w, h) in [(1200., 900.), (390., 780.)] {
            let mut s = Scenario::open(file);
            s.size(w, h);
            for _ in 0..8 {
                s.wait(100);
                s.settle();
            }
            let (width, raw) = s.picture();
            let shot = image::RgbaImage::from_raw(width, (raw.len() / 4) as u32 / width, raw).expect("the window's pixels");
            let (own, whole) = (share(&shot, fill), share(&shot, flat));
            eprintln!("PDF line width {file} {w}x{h}: its own colour {own:.4}, the old flat colour {whole:.4}");
            assert!(own > 0.003, "{file} at {w}x{h}: its own colour {fill:?} is on the screen ({own:.4})");
            assert!(whole < 0.5, "{file} at {w}x{h}: the window is not one colour ({whole:.4} is {flat:?})");
        }
    }
}
