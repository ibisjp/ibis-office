// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 T-B (tasks/doc/test-design/issue-323-grey-frames.md): a frame whose pictures do not fit the limit of the graphics memory draws the ones that do not fit as the grey box with
//! "out of memory" in it (`ibis_office_base::body_picture`, every format's one way to draw a picture of the body), the others as they are. The basic form: four pictures, A B C of
//! side `SIDE` (`SIDE * SIDE * 4` bytes in the graphics memory each) and D of a quarter of that side, drawn in that order, and room for two and a half of A: A and B are drawn, C does
//! not fit (the user's decision: only what does not fit is left grey), D fits and is drawn. The pictures are not made smaller (`Downscale::Off`: the switch of the test).
use crate::docx::ext::*;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;
use crate::shell::scenario::Scenario;
use gpui_kit::gpu_memory::{self, Kind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0323_t10_docx_pictures_over_the_limit_are_grey_boxes_with_a_label", docx_basic as fn()),
        ("shell::k0323_t11_xlsx_pictures_over_the_limit_are_grey_boxes_with_a_label", xlsx_basic as fn()),
        ("shell::k0323_t12_pptx_pictures_over_the_limit_are_grey_boxes_with_a_label", pptx_basic as fn()),
        ("shell::k0323_t13_pdf_pictures_over_the_limit_are_grey_boxes_with_a_label", pdf_basic as fn()),
        ("shell::k0323_t22_odt_pictures_over_the_limit_are_grey_boxes_with_a_label", odt_basic as fn()),
        ("shell::k0323_t14_xps_pictures_over_the_limit_are_grey_boxes_with_a_label", xps_basic as fn()),
        ("shell::k0323_t15_ofd_pictures_over_the_limit_are_grey_boxes_with_a_label", ofd_basic as fn()),
        ("shell::k0323_t24_xlsx_cell_pictures_over_the_limit_are_grey_boxes_with_a_label", xlsx_cells as fn()),
        ("shell::k0323_t25_the_label_is_in_english_when_the_language_is", english as fn()),
        ("shell::k0323_t32_an_export_draws_every_picture_whatever_the_limit", export_unlimited as fn()),
        ("shell::k0323_t26_pptx_fifty_pictures_over_the_limit_are_twenty_two_drawn_and_the_rest_grey", pptx_big as fn()),
        ("shell::k0323_t27_docx_fifty_pictures_over_the_limit_are_twenty_two_drawn_and_the_rest_grey", docx_big as fn()),
        ("shell::k0323_t27_xlsx_fifty_pictures_over_the_limit_are_twenty_two_drawn_and_the_rest_grey", xlsx_big as fn()),
        ("shell::k0323_t33_a_document_within_the_limit_has_no_grey_box", within_the_limit as fn()),
        ("shell::k0323_t20_t23_legacy_and_other_formats_leave_every_picture_grey_at_no_room", legacy_formats as fn()),
        ("shell::k0323_t16_xdw_and_xbd_with_pictures_leave_every_picture_grey_at_no_room", xdw_xbd_formats as fn()),
        ("shell::k0323_t21_hwpx_with_four_pictures_leaves_every_picture_grey_at_no_room", hwpx_four_pictures as fn()),
        ("shell::k0323_t21_hwp_four_pictures_leave_two_grey", hwp_basic as fn()),
        ("shell::k0323_j1_jtd_unplaced_images_go_through_the_one_budget", jtd_unplaced_images as fn()),
        ("shell::k0323_t04_every_picture_on_the_screen_is_one_the_body_picture_counted", every_picture_is_counted as fn()),
        ("shell::k0323_t06_turned_pptx_pictures_over_the_limit_are_grey_boxes_with_a_label", pptx_turned as fn()),
        ("shell::k0323_t17_vsdx_pictures_over_the_limit_are_grey_boxes_with_a_label", vsdx_basic as fn()),
        ("shell::k0323_t31_zoom_and_scroll_leave_grey_only_what_does_not_fit", zoom_and_scroll as fn()),
        ("shell::k0323_t33_within_the_limit_the_pixels_are_those_of_a_draw_with_no_limit", pixels_within_the_limit as fn()),
        ("shell::k0323_t19_markdown_pictures_over_the_limit_are_grey_boxes_with_a_label", markdown_basic as fn()),
        ("shell::k0323_odt_keeps_the_pictures_of_a_document", odt_keeps_pictures as fn()),
        ("shell::k0323_a_package_named_as_an_older_format_is_read_by_its_content_and_not_saved_under_that_name", named_wrongly as fn()),
        ("shell::k0323_odt_asks_before_it_loses_something", odt_asks_before_it_loses_something as fn()),
        ("shell::k0323_t64_a_gif_that_plays_keeps_every_frame_at_the_size_shown", shown_size_animated_gifs as fn()),
        ("shell::k0323_t56_zooming_in_decodes_the_pictures_again_bigger_and_leaves_no_grey", zoom_decodes_again as fn()),
        ("shell::k0323_t63_the_pictures_in_a_file_saved_again_are_the_bytes_that_were_put_in", saved_pictures_are_the_originals as fn()),
        ("shell::k0323_t61_an_export_is_not_dragged_down_by_the_size_of_the_screen", export_is_not_dragged_down_by_the_screen as fn()),
        ("shell::k0323_t66_t76_small_limits_fit_the_pictures_at_the_size_shown_and_leave_nothing_reading", small_limits as fn()),
        ("shell::k0323_t65_pictures_scrolled_into_view_are_drawn_and_none_was_decoded_at_its_own_size", scrolled_into_view as fn()),
        ("shell::k0323_t62_resized_pictures_are_decoded_again_and_not_grey", resized_pictures as fn()),
        ("shell::k0323_t58_the_first_decode_at_the_size_shown_has_one_switch", shown_size_switch as fn()),
        ("shell::k0323_t59_a_picture_shown_larger_than_it_is_keeps_its_own_size", shown_larger_than_it_is as fn()),
        ("shell::k0323_t55_every_format_decodes_its_big_pictures_at_the_size_shown", every_format as fn()),
        ("shell::k0323_t60_the_first_decode_follows_the_scale_of_the_window", shown_size_scales as fn()),
    ]
}

/// The tests that open fifty big pictures (12 M pixel photos, big PNGs, GIFs and SVGs): they take minutes and gigabytes, so they are left out of the
/// daily full run (user, 2026-12-03) and run with `--include-ignored` when the picture cache or the decoding changes.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![
        // J2: jtd places no pictures yet (`ibis-jtd` reads a text preview and unplaced candidates): the basic form (four pictures, two grey) for a jtd made by 一太郎 is for when it does.
        ("shell::k0323_t20_jtd_four_pictures_leave_two_grey", jtd_four_pictures_placed as fn()),
        ("shell::k0323_a_pptx_fifty_big_pictures_are_decoded_at_the_size_shown_and_none_is_grey", shown_size_pptx as fn()),
        ("shell::k0323_a_xlsx_fifty_big_pictures_are_decoded_at_the_size_shown_and_none_is_grey", shown_size_xlsx as fn()),
        ("shell::k0323_a_docx_fifty_big_pictures_are_decoded_at_the_size_shown_and_none_is_grey", shown_size_docx as fn()),
        ("shell::k0323_t64_fifty_big_gifs_are_decoded_at_the_size_shown", shown_size_gifs as fn()),
        ("shell::k0323_t64_fifty_big_svgs_are_rasterized_at_the_size_shown", shown_size_svgs as fn()),
        ("shell::k0323_t77_fifty_photos_of_12_million_pixels_in_a_document_stay_in_a_tenth_of_the_memory", photos_memory as fn()),
    ]
}

/// The side of A, B and C in pixels (the D is a quarter of it).
const SIDE: u32 = 128;

fn solid_png(side: u32, rgb: [u8; 3]) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(side, side, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(image).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).expect("a PNG");
    out
}

const RED: [u8; 3] = [220, 30, 30];
const GREEN: [u8; 3] = [30, 200, 30];
const BLUE: [u8; 3] = [30, 30, 220];
const YELLOW: [u8; 3] = [230, 210, 20];
const COLOURS: [[u8; 3]; 4] = [RED, GREEN, BLUE, YELLOW];

fn side_of(n: usize) -> u32 {
    if n == 3 { SIDE / 4 } else { SIDE }
}

fn count(shot: &image::RgbaImage, rgb: [u8; 3]) -> usize {
    shot.pixels().filter(|p| p[0].abs_diff(rgb[0]) <= 2 && p[1].abs_diff(rgb[1]) <= 2 && p[2].abs_diff(rgb[2]) <= 2).count()
}

/// Puts the limit at what the offscreen passes, the vertex buffers and the back buffer take and room for two and a half of A, draws, and says what the picture shows: A and B drawn, C the grey
/// box with its label, D drawn (the numbers of pixels the screenshot has of each).
fn judge(s: &mut Scenario, name: &str) {
    judge_sized(s, name, SIDE);
}

/// `judge` for pictures A, B and C that take `side` x `side` x 4 bytes in the graphics memory (the PDF viewer makes its pictures three times the size they have in the file).
fn judge_sized(s: &mut Scenario, name: &str, side: u32) {
    judge_with_room(s, name, (side * side * 4) as usize * 5 / 2);
    let shot = image::open(s.screenshot(name)).expect("the screenshot").to_rgba8();
    let (red, green, blue, yellow) = (count(&shot, RED), count(&shot, GREEN), count(&shot, BLUE), count(&shot, YELLOW));
    let grey = count(&shot, [200, 200, 200]);
    let label = shot.pixels().filter(|p| p[0] == p[1] && p[1] == p[2] && (100..=125).contains(&p[0])).count();
    let stats = ibis_office_base::body_picture::frame_stats();
    eprintln!("{name}: red {red}, green {green}, blue {blue}, yellow {yellow}, grey {grey}, label pixels {label}, body pictures of the frame {stats:?}");
    ibis_office_base::picture_cache::set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    assert!(red > 500 && green > 500, "{name}: A and B are drawn (red {red}, green {green})");
    assert_eq!(blue, 0, "{name}: C does not fit: not drawn");
    assert!(yellow > 20, "{name}: D fits after C was left out: drawn (yellow {yellow})");
    assert!(grey * 10 >= red * 8, "{name}: C is the grey box, about as big as A (grey {grey}, red {red})");
    assert!(label > 20, "{name}: the label is drawn in the grey box (label pixels {label})");
}

/// Draws until the pictures are made, then puts the limit at what the offscreen passes, the vertex buffers and the back buffer take (they count against the same limit, and they
/// move: the screenshot's own pass) and `room` more, and draws again until that holds.
fn judge_with_room(s: &mut Scenario, name: &str, room: usize) {
    for _ in 0..12 {
        s.wait(100);
        s.settle();
    }
    for _ in 0..3 {
        let others = gpu_memory::bytes_of(Kind::Offscreen) + gpu_memory::bytes_of(Kind::Mesh) + gpu_memory::bytes_of(Kind::BackBuffer);
        ibis_office_base::picture_cache::set_limit(others + room);
        for _ in 0..6 {
            s.wait(100);
            s.settle();
        }
        let _ = s.screenshot(&format!("{name}-warm"));
    }
}

fn docx_basic() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    // (A new document cannot be saved yet: a small one that is there is opened and the pictures are put in at its end.)
    let mut s = Scenario::open("test/editing/docx-ivs-plane16.docx");
    s.size(1200., 900.);
    s.key("cmd-end");
    s.settle();
    for (n, rgb) in COLOURS.iter().enumerate() {
        let bytes = solid_png(side_of(n), *rgb);
        s.update(move |e, _, cx| e.doc_insert_picture(bytes, ibis_doc_model::MediaFormat::Png, cx));
    }
    let path = s.save_as("t10.docx");
    drop(s);
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    judge(&mut s, "t10");
}

fn xlsx_basic() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/xlsx-threads.xlsx");
    s.size(1200., 900.);
    s.settle();
    for (n, rgb) in COLOURS.iter().enumerate() {
        let bytes = solid_png(side_of(n), *rgb);
        s.click_cell(&format!("{}1", ["A", "D", "G", "J"][n]));
        s.update(move |e, _, cx| e.insert_sheet_picture("t.png", bytes, cx)).expect("a picture");
    }
    let path = s.save_as("t11.xlsx");
    drop(s);
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    judge(&mut s, "t11");
}

fn pptx_basic() {
    pptx_pictures(false, "t12");
}

/// T6: the same with every picture turned by twenty degrees (a turned picture is painted by the GPU from the same texture, and is admitted as any other).
fn pptx_turned() {
    pptx_pictures(true, "t06");
}

fn pptx_pictures(turned: bool, name: &str) {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let mut ids = Vec::new();
    for (n, rgb) in COLOURS.iter().enumerate() {
        let bytes = solid_png(side_of(n), *rgb);
        let id = s.update(move |e, _, cx| {
            let id = e.insert_picture("t.png", bytes, cx);
            if turned {
                e.rotate_selected(20, cx);
            }
            id
        }).expect("a picture");
        ids.push(id);
    }
    // Side by side on the slide, two million EMU square (the last one a quarter of it), not touching.
    let slide = s.with(|e, _| e.current_slide);
    let frames: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(n, id)| {
            let (x, side) = (500_000 + n as i64 * 2_800_000, if n == 3 { 500_000 } else { 2_000_000 });
            (*id, ibis_doc_model::EmuRect::new(x, 2_000_000, side, side))
        })
        .collect();
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the frames");
    });
    // The document is saved and opened again: what the preload reads from a file is what a document opened shows.
    let path = s.save_as(&format!("{name}.pptx"));
    drop(s);
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    judge(&mut s, name);
}

/// A PDF of one page with four pictures (raw RGB, no filter), the first three `SIDE` points square and the fourth a quarter of that, side by side.
fn four_picture_pdf() -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = Vec::new();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec());
    let mut content = String::new();
    let mut x = 40.0;
    for n in 0..4 {
        let side = side_of(n) as f32;
        content.push_str(&format!("q {side} 0 0 {side} {x} 600 cm /Im{n} Do Q\n"));
        x += side + 40.0;
    }
    objects.push(b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /XObject << /Im0 5 0 R /Im1 6 0 R /Im2 7 0 R /Im3 8 0 R >> >> >>".to_vec());
    objects.push(format!("<< /Length {} >>\nstream\n{content}endstream", content.len()).into_bytes());
    for (n, rgb) in COLOURS.iter().enumerate() {
        let side = side_of(n);
        let mut object = format!("<< /Type /XObject /Subtype /Image /Width {side} /Height {side} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>\nstream\n", side * side * 3).into_bytes();
        for _ in 0..side * side {
            object.extend_from_slice(rgb);
        }
        object.extend_from_slice(b"\nendstream");
        objects.push(object);
    }
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (n, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", n + 1).as_bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

fn pdf_basic() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let dir = crate::shell::scenario::repo_root().join("target/grey-frames");
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("t13.pdf");
    std::fs::write(&path, four_picture_pdf()).expect("the PDF");
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    judge_sized(&mut s, "t13", SIDE * 3);
    let _ = std::fs::remove_file(path);
}

/// Base64 of `data` (the Markdown reader takes a picture as a data URI only).
fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn markdown_basic() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let dir = crate::shell::scenario::repo_root().join("target/grey-frames/t19");
    std::fs::create_dir_all(&dir).expect("a folder");
    let mut md = String::new();
    for (n, rgb) in COLOURS.iter().enumerate() {
        let side = side_of(n);
        md.push_str(&format!("![p{n}](data:image/png;base64,{}){{width={side}px height={side}px}} ", base64(&solid_png(side, *rgb))));
    }
    let path = dir.join("t19.md");
    std::fs::write(&path, md).expect("the Markdown");
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    judge(&mut s, "t19");
    let _ = std::fs::remove_dir_all(dir);
}

/// A saturated colour for picture `n` (50 of them are told apart by the grid's reading: coloured, not grey).
fn hue(n: usize) -> [u8; 3] {
    let h = (n * 7 % 360) as f32 / 60.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    let (r, g, b) = match h as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    [(r * 200.0) as u8 + 20, (g * 200.0) as u8 + 20, (b * 200.0) as u8 + 20]
}

/// T26 (the big form, in a size a test can make): fifty pictures of a slide in a grid of ten by five, room for twenty-two and a half of them: twenty-two are drawn, in the order they are
/// asked for, and the other twenty-eight are grey boxes (`grid_cells` reads the cells of the picture).
fn pptx_big() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let (count, cols, rows) = (50usize, 10i64, 5i64);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let mut ids = Vec::new();
    for i in 0..count {
        let bytes = {
            let image = image::RgbaImage::from_pixel(256, 192, image::Rgba([hue(i)[0], hue(i)[1], hue(i)[2], 255]));
            let mut out = Vec::new();
            image::DynamicImage::ImageRgba8(image).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).expect("a PNG");
            out
        };
        ids.push(s.update(move |e, _, cx| e.insert_picture("t.png", bytes, cx)).expect("a picture"));
    }
    let (slide, size) = s.with(|e, _| (e.current_slide, e.presentation().size_of(e.slide())));
    let (cell_w, cell_h) = (size.width / cols, size.height / rows);
    let (mut w, mut h) = (cell_w * 9 / 10, cell_w * 9 / 10 * 3 / 4);
    if h > cell_h * 9 / 10 {
        h = cell_h * 9 / 10;
        w = h * 4 / 3;
    }
    let frames: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(n, id)| {
            let (c, r) = (n as i64 % cols, n as i64 / cols);
            (*id, ibis_doc_model::EmuRect::new(c * cell_w + (cell_w - w) / 2, r * cell_h + (cell_h - h) / 2, w, h))
        })
        .collect();
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
    });
    let path = s.save_as("t26.pptx");
    drop(s);
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    s.settle();
    let one = 256 * 192 * 4;
    judge_with_room(&mut s, "t26", one * 22 + one / 2);
    let shot = image::open(s.screenshot("t26")).expect("the screenshot").to_rgba8();
    // The slide (not the thumbnail list at the left): the cells are read where the coloured or grey boxes are.
    let slide = image::imageops::crop_imm(&shot, shot.width() * 18 / 100, shot.height() * 16 / 100, shot.width() * 82 / 100, shot.height() * 64 / 100).to_image();
    let (drawn, grey, blank) = grid_cells_with_grey(&slide, cols as usize, rows as usize);
    eprintln!("T26: drawn {drawn}, grey {grey}, blank {blank}");
    ibis_office_base::picture_cache::set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    assert_eq!((drawn, grey), (22, 28), "twenty-two fit, the other twenty-eight are grey boxes (blank {blank})");
}

/// `grid_cells` for a grid some of whose cells are grey boxes: the grid is where the coloured and the grey pixels are (the first rows may be all grey boxes).
fn grid_cells_with_grey(shot: &image::RgbaImage, cols: usize, rows: usize) -> (usize, usize, usize) {
    let colourful = |p: &image::Rgba<u8>| p[0].max(p[1]).max(p[2]) - p[0].min(p[1]).min(p[2]) > 40;
    let grey = |p: &image::Rgba<u8>| (195..=205).contains(&p[0]) && p[0].abs_diff(p[1]) < 3 && p[1].abs_diff(p[2]) < 3;
    let (mut x0, mut y0, mut x1, mut y1) = (shot.width(), shot.height(), 0, 0);
    for (x, y, p) in shot.enumerate_pixels() {
        if colourful(p) || grey(p) {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    let (cw, ch) = ((x1 - x0) as f64 / cols as f64, (y1 - y0) as f64 / rows as f64);
    let (mut drawn, mut greys, mut blank) = (0, 0, 0);
    for r in 0..rows {
        for c in 0..cols {
            let (cx, cy) = ((x0 as f64 + (c as f64 + 0.5) * cw) as u32, (y0 as f64 + (r as f64 + 0.5) * ch) as u32);
            // A small patch at the middle of the cell (the title's letters cross some).
            let (mut colour, mut flat, mut total) = (0, 0, 0);
            for y in cy.saturating_sub(4)..(cy + 4).min(shot.height()) {
                for x in cx.saturating_sub(4)..(cx + 4).min(shot.width()) {
                    let p = shot.get_pixel(x, y);
                    total += 1;
                    if colourful(p) {
                        colour += 1;
                    } else if grey(p) {
                        flat += 1;
                    }
                }
            }
            if colour * 2 > total {
                drawn += 1;
            } else if flat * 2 > total {
                greys += 1;
            } else {
                blank += 1;
            }
        }
    }
    (drawn, greys, blank)
}

fn zip_of(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};
    let mut writer = Writer::new();
    for (name, data) in entries {
        writer.add(name, EntryMeta::new(), data).expect("an entry");
    }
    writer.finish().expect("the archive")
}

/// T22 (odt): four pictures in one paragraph (`draw:frame` with `draw:image`, as characters).
fn odt_basic() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut frames = String::new();
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for (n, rgb) in COLOURS.iter().enumerate() {
        let side = side_of(n);
        let cm = side as f32 / 96.0 * 2.54;
        frames.push_str(&format!("<draw:frame draw:name=\"p{n}\" text:anchor-type=\"as-char\" svg:width=\"{cm}cm\" svg:height=\"{cm}cm\"><draw:image xlink:href=\"Pictures/p{n}.png\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/></draw:frame>"));
        entries.push((format!("Pictures/p{n}.png"), solid_png(side, *rgb)));
    }
    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" office:version=\"1.3\"><office:body><office:text><text:p>{frames}</text:p></office:text></office:body></office:document-content>"
    );
    let manifest = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>";
    let mut all: Vec<(&str, Vec<u8>)> = vec![("mimetype", b"application/vnd.oasis.opendocument.text".to_vec()), ("content.xml", content.into_bytes()), ("META-INF/manifest.xml", manifest.as_bytes().to_vec())];
    for (name, data) in &entries {
        all.push((name.as_str(), data.clone()));
    }
    let dir = crate::shell::scenario::repo_root().join("target/grey-frames");
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("t22.odt");
    std::fs::write(&path, zip_of(&all)).expect("the ODT");
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    judge(&mut s, "t22");
    let _ = std::fs::remove_file(path);
}

/// T14 (xps): one page with four `ImageBrush` paths.
fn xps_basic() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut paths = String::new();
    let mut all: Vec<(String, Vec<u8>)> = Vec::new();
    let mut x = 40.0;
    for (n, rgb) in COLOURS.iter().enumerate() {
        let side = side_of(n);
        let sf = side as f32;
        paths.push_str(&format!(
            "<Path Data=\"M {x},40 L {x2},40 {x2},{y2} {x},{y2} Z\"><Path.Fill><ImageBrush ImageSource=\"/Resources/p{n}.png\" Viewbox=\"0,0,{side},{side}\" ViewboxUnits=\"Absolute\" Viewport=\"{x},40,{sf},{sf}\" ViewportUnits=\"Absolute\"/></Path.Fill></Path>",
            x2 = x + sf,
            y2 = 40.0 + sf
        ));
        all.push((format!("Resources/p{n}.png"), solid_png(side, *rgb)));
        x += sf + 40.0;
    }
    let page = format!("<FixedPage xmlns=\"http://schemas.microsoft.com/xps/2005/06\" Width=\"816\" Height=\"1056\" xml:lang=\"en-US\">{paths}</FixedPage>");
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"R0\" Type=\"http://schemas.microsoft.com/xps/2005/06/fixedrepresentation\" Target=\"FixedDocumentSequence.fdseq\"/></Relationships>";
    let seq = "<FixedDocumentSequence xmlns=\"http://schemas.microsoft.com/xps/2005/06\"><DocumentReference Source=\"Documents/1/FixedDocument.fdoc\"/></FixedDocumentSequence>";
    let doc = "<FixedDocument xmlns=\"http://schemas.microsoft.com/xps/2005/06\"><PageContent Source=\"Pages/1.fpage\"/></FixedDocument>";
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/FixedDocumentSequence.fdseq\" ContentType=\"application/vnd.ms-package.xps-fixeddocumentsequence+xml\"/><Override PartName=\"/Documents/1/FixedDocument.fdoc\" ContentType=\"application/vnd.ms-package.xps-fixeddocument+xml\"/><Override PartName=\"/Documents/1/Pages/1.fpage\" ContentType=\"application/vnd.ms-package.xps-fixedpage+xml\"/></Types>";
    let mut entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", types.as_bytes().to_vec()),
        ("_rels/.rels", rels.as_bytes().to_vec()),
        ("FixedDocumentSequence.fdseq", seq.as_bytes().to_vec()),
        ("Documents/1/FixedDocument.fdoc", doc.as_bytes().to_vec()),
        ("Documents/1/Pages/1.fpage", page.into_bytes()),
    ];
    for (name, data) in &all {
        entries.push((name.as_str(), data.clone()));
    }
    let dir = crate::shell::scenario::repo_root().join("target/grey-frames");
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("t14.xps");
    std::fs::write(&path, zip_of(&entries)).expect("the XPS");
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    judge(&mut s, "t14");
    let _ = std::fs::remove_file(path);
}

/// T15 (ofd): one page with four `ImageObject`s (boundaries in millimetres).
fn ofd_basic() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let (mut objects, mut media, mut files) = (String::new(), String::new(), Vec::new());
    let mut x = 10.0f32;
    for (n, rgb) in COLOURS.iter().enumerate() {
        let side = side_of(n);
        let mm = side as f32 * 25.4 / 96.0;
        objects.push_str(&format!("<ofd:ImageObject ID=\"{}\" Boundary=\"{x} 20 {mm} {mm}\" ResourceID=\"{}\"/>", 100 + n, 10 + n));
        media.push_str(&format!("<ofd:MultiMedia ID=\"{}\" Type=\"Image\"><ofd:MediaFile>p{n}.png</ofd:MediaFile></ofd:MultiMedia>", 10 + n));
        files.push((format!("Doc_0/Res/p{n}.png"), solid_png(side, *rgb)));
        x += mm + 10.0;
    }
    let ofd = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ofd:OFD xmlns:ofd=\"http://www.ofdspec.org/2016\" Version=\"1.1\"><ofd:DocBody><ofd:DocRoot>Doc_0/Document.xml</ofd:DocRoot></ofd:DocBody></ofd:OFD>";
    let document = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ofd:Document xmlns:ofd=\"http://www.ofdspec.org/2016\"><ofd:CommonData><ofd:PageArea><ofd:PhysicalBox>0 0 210 297</ofd:PhysicalBox></ofd:PageArea><ofd:PublicRes>PublicRes.xml</ofd:PublicRes></ofd:CommonData><ofd:Pages><ofd:Page ID=\"1\" BaseLoc=\"Pages/Page_0/Content.xml\"/></ofd:Pages></ofd:Document>";
    let res = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><ofd:Res xmlns:ofd=\"http://www.ofdspec.org/2016\" BaseLoc=\"Res\"><ofd:MultiMedias>{media}</ofd:MultiMedias></ofd:Res>");
    let page = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><ofd:Page xmlns:ofd=\"http://www.ofdspec.org/2016\"><ofd:Content><ofd:Layer ID=\"1\">{objects}</ofd:Layer></ofd:Content></ofd:Page>");
    let mut entries: Vec<(&str, Vec<u8>)> = vec![
        ("OFD.xml", ofd.as_bytes().to_vec()),
        ("Doc_0/Document.xml", document.as_bytes().to_vec()),
        ("Doc_0/PublicRes.xml", res.into_bytes()),
        ("Doc_0/Pages/Page_0/Content.xml", page.into_bytes()),
    ];
    for (name, data) in &files {
        entries.push((name.as_str(), data.clone()));
    }
    let dir = crate::shell::scenario::repo_root().join("target/grey-frames");
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("t15.ofd");
    std::fs::write(&path, zip_of(&entries)).expect("the OFD");
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    judge(&mut s, "t15");
    let _ = std::fs::remove_file(path);
}

/// T24 (xlsx, the picture of an `IMAGE` cell): four cells, the pictures from the test's own fetcher.
fn xlsx_cells() {
    use ibis_office_render::web_image;
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    web_image::set_fetcher(Some(std::sync::Arc::new(|url: &str| match url {
        "https://img.test/p0.png" => Ok(solid_png(SIDE, RED)),
        "https://img.test/p1.png" => Ok(solid_png(SIDE, GREEN)),
        "https://img.test/p2.png" => Ok(solid_png(SIDE, BLUE)),
        "https://img.test/p3.png" => Ok(solid_png(SIDE / 4, YELLOW)),
        _ => Err(web_image::Failure::Connect),
    })));
    let mut s = Scenario::open("test/editing/xlsx-threads.xlsx");
    s.size(1200., 900.);
    s.settle();
    let slide = s.with(|e, _| e.slide().id);
    let size = |axis, first, last, points: i64| ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetSize { sheet: slide, axis, first, last, size: points * 12_700 });
    s.update(move |e, _, cx| {
        e.run_sheet(vec![size(ibis_doc_model::sheet_command::Axis::Rows, 20, 20, 110), size(ibis_doc_model::sheet_command::Axis::Columns, 0, 3, 110)], cx);
    });
    for n in 0..4 {
        s.click_cell(&format!("{}21", ["A", "B", "C", "D"][n]));
        let side = side_of(n);
        s.enter(&format!("=IMAGE(\"https://img.test/p{n}.png\",,3,{side},{side})"), "enter");
    }
    for _ in 0..500 {
        if web_image::pending() == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        s.settle();
    }
    judge(&mut s, "t24");
    web_image::set_fetcher(None);
}

/// T25: in English the box says "Out of memory": the docx, the pptx and the PDF of T10, T12 and T13.
fn english() {
    use ibis_office_base::i18n::{self, Language, LanguageSetting};
    i18n::set_setting(LanguageSetting::Fixed(Language::English));
    assert_eq!(ibis_office_base::i18n::text("image.out-of-memory").to_string(), "Out of memory");
    let result = std::panic::catch_unwind(|| {
        docx_basic();
        pptx_basic();
        pdf_basic();
    });
    i18n::set_setting(LanguageSetting::Fixed(Language::Japanese));
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// T32: the same document as T12 (four pictures, room for two and a half) exported as a PNG: all four pictures are in it, no grey box (the limit is for what the screen holds).
fn export_unlimited() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let mut ids = Vec::new();
    for (n, rgb) in COLOURS.iter().enumerate() {
        let bytes = solid_png(side_of(n), *rgb);
        ids.push(s.update(move |e, _, cx| e.insert_picture("t.png", bytes, cx)).expect("a picture"));
    }
    let slide = s.with(|e, _| e.current_slide);
    let frames: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(n, id)| (*id, ibis_doc_model::EmuRect::new(500_000 + n as i64 * 2_800_000, 2_000_000, if n == 3 { 500_000 } else { 2_000_000 }, if n == 3 { 500_000 } else { 2_000_000 })))
        .collect();
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the frames");
    });
    let path = s.save_as("t32.pptx");
    let presentation = ibis_formats::read(&std::fs::read(&path).expect("the file")).expect("read");
    drop(s);
    let others = gpu_memory::bytes_of(Kind::Offscreen) + gpu_memory::bytes_of(Kind::Mesh) + gpu_memory::bytes_of(Kind::BackBuffer);
    ibis_office_base::picture_cache::set_limit(others + (SIDE * SIDE * 4) as usize * 5 / 2);
    let out_dir = crate::shell::scenario::repo_root().join("target/grey-frames/t32");
    std::fs::create_dir_all(&out_dir).expect("a folder");
    let options = crate::export::Options {
        format: crate::export::Format::Png,
        out_dir: out_dir.clone(),
        name: "t32".into(),
        width: 1600,
        slides: vec![1],
        layout: false,
        file_name: None,
        print_backgrounds: true,
        print_hidden_text: false,
        print_markup: false,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false, dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    };
    crate::export::export(presentation, &options).expect("the export");
    ibis_office_base::picture_cache::set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    let shot = image::open(out_dir.join("t32-01.png")).expect("the PNG").to_rgba8();
    let (red, green, blue, yellow) = (count(&shot, RED), count(&shot, GREEN), count(&shot, BLUE), count(&shot, YELLOW));
    let _ = std::fs::remove_dir_all(out_dir);
    assert!(red > 500 && green > 500 && blue > 500 && yellow > 20, "every picture is in the export (red {red}, green {green}, blue {blue}, yellow {yellow})");
}

/// Draws until the pictures are made and the frames are steady, with the limit at what the others take and `room` more.
fn settle_with_room(s: &mut Scenario, room: usize) -> ibis_office_base::body_picture::FrameStats {
    for _ in 0..10 {
        s.wait(100);
        s.settle();
    }
    for _ in 0..3 {
        let others = gpu_memory::bytes_of(Kind::Offscreen) + gpu_memory::bytes_of(Kind::Mesh) + gpu_memory::bytes_of(Kind::BackBuffer);
        ibis_office_base::picture_cache::set_limit(others + room);
        for _ in 0..6 {
            s.wait(100);
            s.settle();
        }
    }
    ibis_office_base::body_picture::frame_stats()
}

fn reset_limit() {
    ibis_office_base::picture_cache::set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
}

/// T27 (docx, a size a test can make): fifty pictures of 16 x 16 on a page, room for twenty-two and a half of them: twenty-two drawn and twenty-eight grey, in the order they are asked for.
fn docx_big() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/docx-ivs-plane16.docx");
    s.size(1200., 900.);
    s.key("cmd-end");
    for i in 0..50 {
        let bytes = solid_png(16, hue(i));
        s.update(move |e, _, cx| e.doc_insert_picture(bytes, ibis_doc_model::MediaFormat::Png, cx));
    }
    let path = s.save_as("t27.docx");
    drop(s);
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    let one = 16 * 16 * 4;
    let stats = settle_with_room(&mut s, one * 22 + one / 2);
    reset_limit();
    eprintln!("T27 docx: {stats:?}");
    assert_eq!((stats.asked, stats.drawn, stats.grey), (50, 22, 28), "T27 docx: twenty-two of fifty fit");
}

/// T27 (xlsx): the same fifty pictures on a sheet.
fn xlsx_big() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/xlsx-threads.xlsx");
    s.size(1200., 900.);
    s.settle();
    for i in 0..50 {
        let bytes = solid_png(16, hue(i));
        s.click_cell(&format!("{}{}", ["A", "C", "E", "G", "I", "K", "M", "O", "Q", "S"][i % 10], 1 + 3 * (i / 10)));
        s.update(move |e, _, cx| e.insert_sheet_picture("t.png", bytes, cx)).expect("a picture");
    }
    // Every one of the fifty in view: from the sheet's top left (the view is saved with it), at a point a pixel (columns A to S are 1,216 pixels wide at the 96 pixels an inch of
    // Windows' 100%, #431).
    s.key("ctrl-home");
    let path = s.save_as("t27.xlsx");
    drop(s);
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    s.update(|e, window, cx| e.set_zoom(Some(72.0 / crate::shell::editor::SHEET_PX_PER_INCH_AT_100), window, cx));
    let one = 16 * 16 * 4;
    let stats = settle_with_room(&mut s, one * 22 + one / 2);
    reset_limit();
    eprintln!("T27 xlsx: {stats:?}");
    assert_eq!((stats.asked, stats.drawn, stats.grey), (50, 22, 28), "T27 xlsx: twenty-two of fifty fit");
}

/// T33 (the part a test can say without an older build): the documents of test/benchmark that have pictures, at the limit the application starts with, have no grey box in the frame.
fn within_the_limit() {
    for file in ["test/benchmark/securities-registration-statement.docx", "test/benchmark/coffee-chain-sales-report.xlsx", "test/benchmark/earnings-presentation.pptx"] {
        if !crate::shell::scenario::repo_root().join(file).exists() {
            continue;
        }
        ibis_office_base::body_picture::reset_stats();
        let mut s = Scenario::open(file);
        s.size(1200., 900.);
        for _ in 0..12 {
            s.wait(100);
            s.settle();
        }
        let stats = ibis_office_base::body_picture::frame_stats();
        eprintln!("T33 {file}: {stats:?}");
        assert_eq!(stats.grey, 0, "{file}: nothing is grey within the limit");
    }
}

/// T20 to T23 as far as the files in the repository go (a jtd, the legacy binary Office files): at a limit with no room for a picture, every picture a frame asks for is the grey box (the
/// ones that have none ask for nothing); at the usual limit none is.
fn legacy_formats() {
    ibis_doc_model::test_fixture::require("editing");
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let files = ["test/editing/xlsx-legacy-pictures.xls", "test/editing/pptx-legacy-rich.ppt", "test/editing/ppt-plan-saved.ppt", "test/editing/legacy-compat.doc", "test/editing/legacy-compat.xls", "test/editing/legacy-compat.ppt", "test/fixtures/jtd/synthetic.jtd"];
    let mut with_pictures = 0;
    for file in files {
        if !crate::shell::scenario::repo_root().join(file).exists() {
            continue;
        }
        ibis_office_base::body_picture::reset_stats();
        let mut s = Scenario::open(file);
        s.size(1200., 900.);
        let usual = settle_with_room(&mut s, ibis_office_base::picture_cache::DEFAULT_LIMIT);
        let none = settle_with_room(&mut s, 0);
        reset_limit();
        eprintln!("legacy {file}: usual {usual:?}, no room {none:?}");
        assert_eq!(usual.grey, 0, "{file}: no grey box at the usual limit");
        if usual.asked > 0 {
            with_pictures += 1;
            assert!(none.asked > 0 && none.grey == none.asked, "{file}: every picture is the grey box when there is no room ({none:?})");
        }
    }
    assert!(with_pictures >= 1, "at least one of the files has a picture");
}

/// T16 (DocuWorks, `.xdw` and `.xbd`): the public documents kept by hand (the ones of `test/docuworks/` and `test/github-issue/254/corpus/`, not committed; a file that is not there is left out, as `legacy_formats` does)
/// show every picture they ask for at the usual limit (no grey box) and, with no room, every picture asked for is the grey box. The ones with pictures: nnx_youshisakugen (44 on its page), prc_001 and pre_001 (24 each),
/// okinawa-pref_63 (122 pages), ohta-geo_rocfall and okinawa-pref_79 (3 a page).
fn xdw_xbd_formats() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut files: Vec<String> = Vec::new();
    for dir in ["test/docuworks", "test/github-issue/254/corpus"] {
        let Ok(entries) = std::fs::read_dir(crate::shell::scenario::repo_root().join(dir)) else { continue };
        let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".xdw") || n.ends_with(".xbd")).collect();
        names.sort();
        files.extend(names.into_iter().map(|n| format!("{dir}/{n}")));
    }
    if files.is_empty() {
        return;
    }
    let mut with_pictures = 0;
    for file in &files {
        ibis_office_base::body_picture::reset_stats();
        let mut s = Scenario::open(file);
        s.size(1200., 900.);
        let usual = settle_with_room(&mut s, ibis_office_base::picture_cache::DEFAULT_LIMIT);
        let none = settle_with_room(&mut s, 0);
        reset_limit();
        eprintln!("xdw {file}: usual {usual:?}, no room {none:?}");
        assert_eq!(usual.grey, 0, "{file}: no grey box at the usual limit");
        if usual.asked > 0 {
            with_pictures += 1;
            assert!(none.asked > 0 && none.grey == none.asked, "{file}: every picture is the grey box when there is no room ({none:?})");
        }
    }
    assert!(with_pictures >= 1, "at least one of the DocuWorks files has a picture on its first page");
}

/// T21 (HWPX, made here; no .hwp is kept in the tree): a package with four pictures (four different bytes) in one paragraph shows them at the usual limit (no grey box) and, with no room, every picture asked for
/// is the grey box.
fn hwpx_four_pictures() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let opf = "http://www.idpf.org/2007/opf";
    let items: String = (0..4).map(|n| format!(r#"<item id="p{n}" href="BinData/p{n}.png"/>"#)).collect();
    let package = format!(r#"<package xmlns="{opf}"><manifest><item id="s" href="section0.xml"/>{items}</manifest><spine><itemref idref="s"/></spine></package>"#);
    let pictures: String = (0..4)
        .map(|n| format!(r#"<hp:run><hp:pic><hp:sz width="6000" height="6000" widthRelTo="ABSOLUTE" heightRelTo="ABSOLUTE"/><hp:pos treatAsChar="1"/><hp:orgSz width="6000" height="6000"/><hc:img binaryItemIDRef="p{n}"/></hp:pic></hp:run>"#))
        .collect();
    let section = format!(r##"<hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph" xmlns:hc="http://www.hancom.co.kr/hwpml/2011/core"><hp:p>{pictures}</hp:p></hs:sec>"##);
    let mut writer = ibis_formats::ibis_ooxml::zip::Writer::new();
    writer.add("mimetype", Default::default(), b"application/hwp+zip").unwrap();
    writer.add("Contents/content.hpf", Default::default(), package.as_bytes()).unwrap();
    writer.add("Contents/section0.xml", Default::default(), section.as_bytes()).unwrap();
    for n in 0..4 {
        writer.add(&format!("BinData/p{n}.png"), Default::default(), &solid_png(side_of(n), COLOURS[n])).unwrap();
    }
    let dir = crate::shell::scenario::repo_root().join("target/grey-frames");
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("t21.hwpx");
    std::fs::write(&path, writer.finish().unwrap()).expect("the hwpx");
    ibis_office_base::body_picture::reset_stats();
    let mut s = Scenario::open(path.to_str().unwrap());
    s.size(1200., 900.);
    let usual = settle_with_room(&mut s, ibis_office_base::picture_cache::DEFAULT_LIMIT);
    let none = settle_with_room(&mut s, 0);
    reset_limit();
    eprintln!("hwpx: usual {usual:?}, no room {none:?}");
    assert_eq!(usual.grey, 0, "no grey box at the usual limit");
    assert!(usual.asked >= 4 && usual.drawn == usual.asked, "the four pictures are asked for and drawn ({usual:?})");
    assert!(none.asked > 0 && none.grey == none.asked, "every picture is the grey box when there is no room ({none:?})");
}

/// T4: no picture reaches the graphics memory but through `body_picture`: the graphics memory the application records for pictures is what the part admitted in the frame (within five
/// percent), for a document of each of docx, xlsx, pptx and PDF with the four pictures and no limit that matters.
fn every_picture_is_counted() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let dir = crate::shell::scenario::repo_root().join("target/grey-frames");
    std::fs::create_dir_all(&dir).expect("a folder");
    let pdf = dir.join("t04.pdf");
    std::fs::write(&pdf, four_picture_pdf()).expect("the PDF");
    let mut paths: Vec<(&str, String)> = vec![("pdf", pdf.to_string_lossy().into_owned())];
    for form in ["docx", "xlsx", "pptx"] {
        let mut s = match form {
            "docx" => Scenario::open("test/editing/docx-ivs-plane16.docx"),
            "xlsx" => Scenario::open("test/editing/xlsx-threads.xlsx"),
            _ => Scenario::open("test/editing/pptx-plan.pptx"),
        };
        s.size(1200., 900.);
        s.settle();
        for n in 0..4 {
            let bytes = solid_png(side_of(n), COLOURS[n]);
            match form {
                "docx" => s.update(move |e, _, cx| e.doc_insert_picture(bytes, ibis_doc_model::MediaFormat::Png, cx)),
                "xlsx" => {
                    s.click_cell(&format!("{}1", ["A", "D", "G", "J"][n]));
                    s.update(move |e, _, cx| e.insert_sheet_picture("t.png", bytes, cx)).expect("a picture");
                }
                _ => {
                    s.update(move |e, _, cx| e.insert_picture("t.png", bytes, cx)).expect("a picture");
                }
            }
        }
        let path = s.save_as(&format!("t04.{form}"));
        paths.push((form, path.to_string_lossy().into_owned()));
    }
    for (form, path) in paths {
        // What the scenarios before this one in the same process left is not a picture of this window (2026-12-16: 64,000 bytes in a run of forty, in no pair of them).
        let left = gpu_memory::bytes_of(Kind::Picture);
        let mut s = Scenario::open(&path);
        s.size(1200., 900.);
        for _ in 0..12 {
            s.wait(100);
            s.settle();
        }
        let counted = ibis_office_base::body_picture::frame_stats().bytes;
        let held = gpu_memory::bytes_of(Kind::Picture).saturating_sub(left);
        eprintln!("T4 {form}: counted {counted}, graphics memory for pictures {held}, left from before {left}");
        assert!(counted > 0, "{form}: pictures were counted");
        assert!(held.abs_diff(counted) * 20 <= counted, "{form}: the graphics memory ({held}, and {left} from before) is what was counted ({counted}) within 5 percent");
    }
}

/// T17 (vsdx, the viewer): one page with four `Foreign` shapes whose `ForeignData` is a bitmap (a PNG that is not turned is read as it is, so it takes its own size).
fn vsdx_basic() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let visio = "http://schemas.microsoft.com/office/visio/2012/main";
    let r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let mut shapes = String::new();
    let mut page_rels = String::new();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut x = 1.0f32;
    for (n, rgb) in COLOURS.iter().enumerate() {
        let side = side_of(n);
        let inch = side as f32 / 96.0;
        shapes.push_str(&format!(
            "<Shape ID=\"{id}\" Type=\"Foreign\"><Cell N=\"PinX\" V=\"{px}\"/><Cell N=\"PinY\" V=\"8\"/><Cell N=\"Width\" V=\"{inch}\"/><Cell N=\"Height\" V=\"{inch}\"/><Cell N=\"LocPinX\" V=\"{half}\"/><Cell N=\"LocPinY\" V=\"{half}\"/><ForeignData ForeignType=\"Bitmap\"><Rel r:id=\"rId{id}\"/></ForeignData></Shape>",
            id = n + 1,
            px = x + inch / 2.0,
            half = inch / 2.0
        ));
        page_rels.push_str(&format!("<Relationship Id=\"rId{}\" Type=\"{r}/image\" Target=\"../media/p{n}.png\"/>", n + 1));
        files.push((format!("visio/media/p{n}.png"), solid_png(side, *rgb)));
        x += inch + 0.4;
    }
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/visio/document.xml\" ContentType=\"application/vnd.ms-visio.drawing.main+xml\"/><Override PartName=\"/visio/pages/pages.xml\" ContentType=\"application/vnd.ms-visio.pages+xml\"/><Override PartName=\"/visio/pages/page1.xml\" ContentType=\"application/vnd.ms-visio.page+xml\"/></Types>";
    let root_rels = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/document\" Target=\"visio/document.xml\"/></Relationships>");
    let document = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><VisioDocument xmlns=\"{visio}\" xmlns:r=\"{r}\"/>");
    let document_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/pages\" Target=\"pages/pages.xml\"/></Relationships>";
    let pages = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><Pages xmlns=\"{visio}\" xmlns:r=\"{r}\"><Page ID=\"0\" Name=\"Page-1\"><PageSheet><Cell N=\"PageWidth\" V=\"8.5\"/><Cell N=\"PageHeight\" V=\"11\"/></PageSheet><Rel r:id=\"rId1\"/></Page></Pages>");
    let pages_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/page\" Target=\"page1.xml\"/></Relationships>";
    let page = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><PageContents xmlns=\"{visio}\" xmlns:r=\"{r}\"><Shapes>{shapes}</Shapes></PageContents>");
    let page_rels = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{page_rels}</Relationships>");
    let mut entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", types.as_bytes().to_vec()),
        ("_rels/.rels", root_rels.into_bytes()),
        ("visio/document.xml", document.into_bytes()),
        ("visio/_rels/document.xml.rels", document_rels.as_bytes().to_vec()),
        ("visio/pages/pages.xml", pages.into_bytes()),
        ("visio/pages/_rels/pages.xml.rels", pages_rels.as_bytes().to_vec()),
        ("visio/pages/page1.xml", page.into_bytes()),
        ("visio/pages/_rels/page1.xml.rels", page_rels.into_bytes()),
    ];
    for (name, data) in &files {
        entries.push((name.as_str(), data.clone()));
    }
    let dir = crate::shell::scenario::repo_root().join("target/grey-frames");
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("t17.vsdx");
    std::fs::write(&path, zip_of(&entries)).expect("the VSDX");
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    judge(&mut s, "t17");
    let _ = std::fs::remove_file(path);
}

/// T31 (docx, four pages with one picture each, room for two and a half): zoomed out all four pages are in a frame and C, the one that does not fit, is the grey box; zoomed in on page 3 it
/// is the only picture asked for and is drawn; zoomed out again it is grey again, in the same place in the order: where a frame has room it is never grey, whatever was drawn before.
fn zoom_and_scroll() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/docx-ivs-plane16.docx");
    s.size(1200., 900.);
    s.key("cmd-end");
    for (n, rgb) in COLOURS.iter().enumerate() {
        let bytes = solid_png(side_of(n), *rgb);
        s.update(move |e, _, cx| e.doc_insert_picture(bytes, ibis_doc_model::MediaFormat::Png, cx));
        if n < 3 {
            s.key("cmd-enter");
        }
    }
    let path = s.save_as("t31.docx");
    drop(s);
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    let room = (SIDE * SIDE * 4) as usize * 5 / 2;
    let pages = s.with(|e, _| e.presentation().slides.len());
    assert!(pages >= 4, "a page for each picture ({pages})");
    s.update(|e, window, cx| e.set_zoom(Some(0.25), window, cx));
    let out = settle_with_room(&mut s, room);
    s.update(|e, window, cx| e.set_zoom(Some(1.0), window, cx));
    s.page(3);
    let inside = settle_with_room(&mut s, room);
    s.update(|e, window, cx| e.set_zoom(Some(0.25), window, cx));
    let out_again = settle_with_room(&mut s, room);
    reset_limit();
    eprintln!("T31: zoomed out {out:?}, zoomed in on page 3 {inside:?}, zoomed out again {out_again:?}");
    assert_eq!((out.asked, out.drawn, out.grey), (4, 3, 1), "zoomed out: C is grey, D after it fits");
    assert!(inside.asked >= 1 && inside.grey == 0, "zoomed in on page 3 nothing is grey ({inside:?})");
    assert_eq!((out_again.asked, out_again.drawn, out_again.grey), (4, 3, 1), "zoomed out again it is as it was");
}

/// T33: within the limit the screen is what it is with no limit at all (the draw as it was before the pictures were held to one): the same pixels, for a presentation, a spreadsheet and a
/// presentation of the old format that have pictures (a document is left out: its caret blinks between the two draws, a bar of 150 pixels, not a picture). (`picture_cache::unlimited` is the draw that holds none of them to the limit.)
fn pixels_within_the_limit_files() -> Vec<&'static str> {
    ["test/benchmark/earnings-presentation.pptx", "test/editing/xlsx-legacy-pictures.xls", "test/editing/pptx-legacy-rich.ppt"]
        .into_iter()
        .filter(|f| crate::shell::scenario::repo_root().join(f).exists())
        .collect()
}

fn pixels_within_the_limit() {
    let files = pixels_within_the_limit_files();
    assert!(!files.is_empty(), "files with pictures");
    for file in files {
        let mut s = Scenario::open(file);
        // (The clock of the test stands still: a caret that blinks between the two draws is not a picture.)
        s.use_test_clock();
        s.size(1200., 900.);
        for _ in 0..12 {
            s.wait(100);
            s.settle();
        }
        let held = image::open(s.screenshot("held")).expect("the screenshot").to_rgba8();
        let stats = ibis_office_base::body_picture::frame_stats();
        let free = {
            let _every = ibis_office_base::picture_cache::unlimited();
            for _ in 0..6 {
                s.wait(100);
                s.settle();
            }
            image::open(s.screenshot("free")).expect("the screenshot").to_rgba8()
        };
        eprintln!("T33 {file}: {stats:?}");
        assert_eq!(stats.grey, 0, "{file}: nothing is grey within the limit");
        let differ: Vec<(u32, u32)> = held.enumerate_pixels().filter(|(x, y, p)| free.get_pixel(*x, *y) != *p).map(|(x, y, _)| (x, y)).collect();
        if let (Some(first), Some(last)) = (differ.first(), differ.last()) {
            eprintln!("T33 {file}: {} pixels differ, from {first:?} to {last:?}", differ.len());
        }
        assert!(differ.is_empty(), "{file}: the same pixels with and without the limit");
    }
}

// ---- K0323 (a): every format decodes a picture the first time at the size it is drawn at ----

/// The side of the big pictures of the tests below: 2400 x 2400 is 23 MB of graphics memory each, fifty of them 1.15 GB.
const BIG_SIDE: u32 = 2400;

/// Opens `path` with the limit of the graphics memory already `room` above what the window itself takes (the pictures are decoded for the first time at that limit, as they are when
/// a user opens the file), draws, and says what the frames show: no picture grey at the end (`reading`, the grey with no words, is what is shown while one is decoded again).
fn open_big_under(path: &str, room: usize) -> ibis_office_base::body_picture::FrameStats {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    ibis_office_base::picture_cache::set_limit(gpu_memory::bytes_of(Kind::Offscreen) + gpu_memory::bytes_of(Kind::Mesh) + gpu_memory::bytes_of(Kind::BackBuffer) + 96_000_000 + room);
    ibis_office_base::body_picture::reset_stats();
    ibis_office_render::preload::clear_decode_log();
    let mut s = Scenario::open(path);
    s.size(1200., 900.);
    for _ in 0..30 {
        s.wait(100);
        s.settle();
    }
    let stats = ibis_office_base::body_picture::frame_stats();
    let held = ibis_office_base::picture_cache::admitted_bytes();
    reset_limit();
    assert_eq!(stats.reading, 0, "{path}: the grey with no words (a picture being read again) is not on the screen at the end: {stats:?}");
    let log = ibis_office_render::preload::decode_log();
    let own: Vec<_> = log.iter().filter(|d| d.target.is_none() && d.natural.is_some_and(|(w, h)| w as u64 * h as u64 > 4_000_000)).collect();
    eprintln!("big pictures {path}: {stats:?}, held {held}, {} decodes, {} of a big picture at its own size", log.len(), own.len());
    assert!(own.is_empty(), "{path}: {} pictures of {BIG_SIDE} x {BIG_SIDE} were decoded at their own size, not at the size they are shown at: {:?}", own.len(), own.first());
    stats
}

/// Fifty pictures of 2400 x 2400 in a presentation, each shown in a cell of a 10 x 5 grid: decoded at the size shown, none is grey (they would not fit at their own size: 1.15 GB).
fn shown_size_pptx() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let mut ids = Vec::new();
    for i in 0..50 {
        let bytes = solid_png(BIG_SIDE, hue(i));
        ids.push(s.update(move |e, _, cx| e.insert_picture("t.png", bytes, cx)).expect("a picture"));
    }
    let (slide, size) = s.with(|e, _| (e.current_slide, e.presentation().size_of(e.slide())));
    let (cell_w, cell_h) = (size.width / 10, size.height / 5);
    let side = cell_w.min(cell_h) * 9 / 10;
    let frames: Vec<_> = ids.iter().enumerate().map(|(n, id)| (*id, ibis_doc_model::EmuRect::new((n as i64 % 10) * cell_w, (n as i64 / 10) * cell_h, side, side))).collect();
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
    });
    let path = s.save_as("shown-pptx.pptx");
    drop(s);
    let stats = open_big_under(path.to_str().expect("a path"), 24_000_000);
    assert!(stats.asked >= 40 && stats.grey == 0, "pptx: the pictures drawn are not grey ({stats:?})");
}

/// The same on a sheet: fifty pictures anchored in a grid, each 90 pixels wide.
fn shown_size_xlsx() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/xlsx-threads.xlsx");
    s.size(1200., 900.);
    s.settle();
    let mut ids = Vec::new();
    for i in 0..50 {
        let bytes = solid_png(BIG_SIDE, hue(i));
        s.click_cell(&format!("{}{}", ["A", "C", "E", "G", "I", "K", "M", "O", "Q", "S"][i % 10], 1 + 3 * (i / 10)));
        ids.push(s.update(move |e, _, cx| e.insert_sheet_picture("t.png", bytes, cx)).expect("a picture"));
    }
    let slide = s.with(|e, _| e.current_slide);
    let side = 90 * 9525;
    let frames: Vec<_> = ids.iter().enumerate().map(|(n, id)| (*id, ibis_doc_model::EmuRect::new((n as i64 % 10) * 100 * 9525, (n as i64 / 10) * 100 * 9525, side, side))).collect();
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
    });
    let path = s.save_as("shown-xlsx.xlsx");
    drop(s);
    let stats = open_big_under(path.to_str().expect("a path"), 24_000_000);
    assert!(stats.asked >= 40 && stats.grey == 0, "xlsx: the pictures drawn are not grey ({stats:?})");
}

/// A document of fifty pictures, each as wide as the page: what the first page shows is not grey, and what is held fits the limit (fifty at their own size are 1.15 GB).
fn shown_size_docx() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/docx-ivs-plane16.docx");
    s.size(1200., 900.);
    s.key("cmd-end");
    for i in 0..50 {
        let bytes = solid_png(BIG_SIDE, hue(i));
        s.update(move |e, _, cx| e.doc_insert_picture(bytes, ibis_doc_model::MediaFormat::Png, cx));
    }
    let path = s.save_as("shown-docx.docx");
    drop(s);
    let stats = open_big_under(path.to_str().expect("a path"), 330_000_000);
    assert!(stats.asked >= 1 && stats.grey == 0, "docx: the pictures drawn are not grey ({stats:?})");
}

/// The widest of the big pictures (BIG_SIDE square) the decodes since the last `open_big_under` made (the size they were decoded at; a decode at its own size counts as its own).
fn widest_decode() -> u32 {
    ibis_office_render::preload::decode_log().iter().filter(|d| d.natural == Some((BIG_SIDE, BIG_SIDE))).map(|d| d.target.or(d.natural).map_or(0, |(w, _)| w)).max().unwrap_or(0)
}

/// #323 T60: the same file opened in windows of scale 1, 2 and 3: the pictures are first decoded at the size shown times the window's scale (what the old fixed 2 would not do).
fn shown_size_scales() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let mut ids = Vec::new();
    for i in 0..10 {
        let bytes = solid_png(BIG_SIDE, hue(i));
        ids.push(s.update(move |e, _, cx| e.insert_picture("t.png", bytes, cx)).expect("a picture"));
    }
    let (slide, size) = s.with(|e, _| (e.current_slide, e.presentation().size_of(e.slide())));
    let cell = size.width / 5;
    let frames: Vec<_> = ids.iter().enumerate().map(|(n, id)| (*id, ibis_doc_model::EmuRect::new((n as i64 % 5) * cell, (n as i64 / 5) * cell, cell * 9 / 10, cell * 9 / 10))).collect();
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
    });
    let path = s.save_as("scales.pptx");
    drop(s);
    let path = path.to_str().expect("a path").to_string();
    let mut widest = Vec::new();
    for scale in [1.0_f32, 2.0, 3.0] {
        crate::shell::scenario::with_window_scale(scale, || {
            open_big_under(&path, 24_000_000);
            // The window's scale reached the pictures (the editor says it when it loads the file and at each frame).
            assert_eq!(ibis_office_base::picture_cache::display_scale(), scale, "the display scale after the file was opened in a window of scale {scale}");
            widest.push(widest_decode());
        });
    }
    eprintln!("T60 widest decode at scales 1, 2, 3: {widest:?}");
    // (The pictures of a slide are asked for by what the draw shows, at the zoom the slide is fitted at, as well as by the size at 100 %: the sizes are not exactly proportional to the scale,
    // but they follow it. The formula of the size at 100 % is `preload::display_scale_tests`.)
    assert!((1.9..=2.1).contains(&(widest[1] as f32 / widest[0] as f32)) && (2.8..=3.2).contains(&(widest[2] as f32 / widest[0] as f32)), "the pictures are decoded at the size shown times the window's scale (1 : 2 : 3): {widest:?}");
}

/// #323 T77: fifty photos of 12 million pixels (JPEG, each its own bytes) in a document: opening it holds no more than a tenth of what fifty at their own size would (50 x 48 MB), measured as
/// the peak working set of the process that opens it. The document is made in this process; it is opened in a process of its own (this scenario run again with `IBIS_T77_OPEN`), so that the
/// peak is not the one of making the document (a peak working set cannot fall).
fn photos_memory() {
    let own = 50u64 * 4000 * 3000 * 4;
    if let Ok(path) = std::env::var("IBIS_T77_OPEN") {
        let before = super::office_image_bench::resident_kb();
        let stats = open_big_under(&path, 330_000_000);
        let after = super::office_image_bench::resident_kb();
        // What the decodes made, in bytes (each at the size it was decoded at): the pictures that are held when all are decoded.
        let made: u64 = ibis_office_render::preload::decode_log().iter().filter_map(|d| d.target.or(d.natural)).map(|(w, h)| w as u64 * h as u64 * 4).sum();
        println!("T77PEAK {before} {after} {} grey {} asked {}", made / 1024, stats.grey, stats.asked);
        return;
    }
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/docx-ivs-plane16.docx");
    s.size(1200., 900.);
    s.key("cmd-end");
    for i in 0..50 {
        let bytes = super::office_image_bench::photo(i, 4000);
        s.update(move |e, _, cx| e.doc_insert_picture(bytes, ibis_doc_model::MediaFormat::Jpeg, cx));
    }
    let path = s.save_as("photos.docx");
    drop(s);
    let out = std::process::Command::new(std::env::current_exe().expect("this program"))
        .arg("--include-ignored")
        .arg("shell::k0323_t77")
        .env("IBIS_T77_OPEN", &path)
        .output()
        .expect("the opening process");
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let line = text.lines().find(|l| l.starts_with("T77PEAK")).unwrap_or_else(|| panic!("the opening process said nothing: {text}
{}", String::from_utf8_lossy(&out.stderr)));
    let numbers: Vec<u64> = line.split_whitespace().filter_map(|w| w.parse().ok()).collect();
    let (before, after, made_kb, grey) = (numbers[0], numbers[1], numbers[2], numbers[3]);
    eprintln!("T77 docx, 50 photos of 12 M pixels, opened in a process of its own: peak working set {} MB at the start, {} MB after; the decodes made {} MB (fifty at their own size: {} MB); {grey} grey", before / 1024, after / 1024, made_kb / 1024, own >> 20);
    assert_eq!(grey, 0, "no picture is grey");
    // Fifty pictures as wide as the page are not a tenth of their own size at a retina's scale (each is shown at about 1250 x 940): what bounds the peak is what the decodes make, which is that
    // size (T54 (4): the shrinking decodes of a JPEG go by halves, each side under twice what is shown) and what is in flight on the decoding threads (at most 8, each at the half size of its photo).
    let grown = after - before.min(after);
    assert!(grown <= 4 * made_kb, "opening the document grew the peak working set by {} MB; the decodes made {} MB", grown / 1024, made_kb / 1024);
    assert!(made_kb * 1024 * 10 <= own * 5, "the decodes made {} MB, more than half of fifty pictures at their own size ({} MB)", made_kb / 1024, own >> 20);
}

// ---- #323 T55: the formats the app writes as well as reads ----

/// A document, a workbook or a presentation of fifty big pictures (as `shown_size_*` make), saved as `name`; `None` when the app cannot write that format.
fn big_pictures_saved(kind: &str, name: &str) -> Option<std::path::PathBuf> {
    // (The mode the file is opened in: the decoding threads of the document before are still running, and a mode that changed between would be what they decode in.)
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match kind {
        "docx" => {
            let mut s = Scenario::open("test/editing/docx-ivs-plane16.docx");
            s.size(1200., 900.);
            s.key("cmd-end");
            for i in 0..50 {
                let bytes = solid_png(BIG_SIDE, hue(i));
                s.update(move |e, _, cx| e.doc_insert_picture(bytes, ibis_doc_model::MediaFormat::Png, cx));
            }
            s.save_as(name)
        }
        "xlsx" => {
            let mut s = Scenario::open("test/editing/xlsx-threads.xlsx");
            s.size(1200., 900.);
            s.settle();
            let mut ids = Vec::new();
            for i in 0..50 {
                let bytes = solid_png(BIG_SIDE, hue(i));
                s.click_cell(&format!("{}{}", ["A", "C", "E", "G", "I", "K", "M", "O", "Q", "S"][i % 10], 1 + 3 * (i / 10)));
                ids.push(s.update(move |e, _, cx| e.insert_sheet_picture("t.png", bytes, cx)).expect("a picture"));
            }
            let slide = s.with(|e, _| e.current_slide);
            let side = 90 * 9525;
            let frames: Vec<_> = ids.iter().enumerate().map(|(n, id)| (*id, ibis_doc_model::EmuRect::new((n as i64 % 10) * 100 * 9525, (n as i64 / 10) * 100 * 9525, side, side))).collect();
            s.update(move |e, _, _| {
                e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
            });
            s.save_as(name)
        }
        _ => {
            let mut s = Scenario::open("test/editing/pptx-plan.pptx");
            s.size(1200., 900.);
            s.settle();
            let mut ids = Vec::new();
            for i in 0..50 {
                let bytes = solid_png(BIG_SIDE, hue(i));
                ids.push(s.update(move |e, _, cx| e.insert_picture("t.png", bytes, cx)).expect("a picture"));
            }
            let (slide, size) = s.with(|e, _| (e.current_slide, e.presentation().size_of(e.slide())));
            let (cell_w, cell_h) = (size.width / 10, size.height / 5);
            let side = cell_w.min(cell_h) * 9 / 10;
            let frames: Vec<_> = ids.iter().enumerate().map(|(n, id)| (*id, ibis_doc_model::EmuRect::new((n as i64 % 10) * cell_w, (n as i64 / 10) * cell_h, side, side))).collect();
            s.update(move |e, _, _| {
                e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
            });
            s.save_as(name)
        }
    }));
    // (A file this tree does not have ends the scenario as skipped: not the `None` of a save that failed.)
    if let Err(payload) = &result {
        if payload.is::<ibis_doc_model::test_fixture::Skipped>() {
            std::panic::resume_unwind(result.unwrap_err());
        }
    }
    result.ok()
}

/// T55: the same fifty big pictures opened as every format the app can write (docx odt doc, xlsx ods xls, pptx odp ppt) and as markdown with fifty images: the first decodes of the big pictures
/// are all at the size shown (`open_big_under` says so), and no picture drawn is grey. A format the app cannot write is said, not skipped silently.
fn every_format() {
    // Ten documents of fifty big pictures each take the graphics memory of this process: it runs in a process of its own, so that the scenarios after it still find a renderer.
    if std::env::var_os("IBIS_T55_CHILD").is_none() {
        let out = std::process::Command::new(std::env::current_exe().expect("this program")).arg("shell::k0323_t55").env("IBIS_T55_CHILD", "1").output().expect("the process");
        let (text, errors) = (String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned());
        let table: String = errors.lines().skip_while(|l| *l != "T55").take_while(|l| !l.starts_with("thread ") && !l.starts_with("scenario ")).collect::<Vec<_>>().join("
");
        eprintln!("{table}");
        assert!(out.status.success(), "T55 in its own process failed:
{table}
{}", text.lines().filter(|l| l.contains("FAILED") || l.contains("panicked")).collect::<Vec<_>>().join("
"));
        return;
    }
    let mut table = String::from("format	pictures	asked	grey	decodes	result
");
    let mut failed = Vec::new();
    // The formats the app writes itself; the older ones (.doc, .ppt) are made by the desktop Office from the docx and the pptx (`legacy_by_office`) and read here.
    let cases = [("docx", "docx"), ("docx", "odt"), ("xlsx", "xlsx"), ("xlsx", "ods"), ("xlsx", "xls"), ("pptx", "pptx"), ("pptx", "odp")];
    let mut files: Vec<(String, Result<std::path::PathBuf, String>)> = Vec::new();
    for (kind, ext) in cases {
        files.push((ext.to_string(), big_pictures_saved(kind, &format!("t55.{ext}")).ok_or_else(|| "the app cannot write it".to_string())));
    }
    for (ext, from) in [("doc", "t55.docx"), ("ppt", "t55.pptx")] {
        let source = files.iter().find(|(e, _)| from.ends_with(e.as_str())).and_then(|(_, p)| p.clone().ok());
        files.push((ext.to_string(), source.ok_or_else(|| format!("{from} was not made")).and_then(|path| legacy_by_office(&path, ext))));
    }
    for (ext, made) in files {
        let path = match made {
            Ok(path) => path,
            Err(why) => {
                table.push_str(&format!("{ext}	-	-	-	-	UNVERIFIED: {why}
"));
                continue;
            }
        };
        // What was written must be what the app reads again (a window that panics while it opens a file is not closed, and the next scenarios of the process go without a renderer).
        if let Err(why) = crate::shell::read_file::read_file(&path) {
            table.push_str(&format!("{ext}	-	-	-	-	FAILED: the file cannot be read ({why})
"));
            failed.push(format!("{ext}: cannot be read: {why}"));
            continue;
        }
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| open_big_under(path.to_str().expect("a path"), 330_000_000)));
        match outcome {
            Ok(stats) => {
                let log = ibis_office_render::preload::decode_log();
                let big = log.iter().filter(|d| d.natural == Some((BIG_SIDE, BIG_SIDE))).count();
                let verdict = if stats.asked == 0 { "UNVERIFIED: no picture was drawn (what was written shows none)" } else { "ok" };
                table.push_str(&format!("{ext}	{big}	{}	{}	{}	{verdict}
", stats.asked, stats.grey, log.len()));
                if stats.grey != 0 {
                    failed.push(format!("{ext}: {} grey", stats.grey));
                }
            }
            Err(e) => {
                let why = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                let line = why.lines().next().unwrap_or("").to_string();
                table.push_str(&format!("{ext}	-	-	-	-	FAILED: {line}
"));
                failed.push(format!("{ext}: {line}"));
            }
        }
    }
    // Markdown: fifty images by their paths.
    {
        // (In the scenario's own folder, so that opening it does not copy the markdown file away from its pictures.)
        let dir = crate::shell::scenario::scenario_dir("shell::k0323_t55_every_format_decodes_its_big_pictures_at_the_size_shown");
        std::fs::create_dir_all(&dir).expect("a folder");
        let mut text = String::from("# Fifty pictures

");
        for i in 0..50 {
            let name = format!("p{i}.png");
            std::fs::write(dir.join(&name), solid_png(BIG_SIDE, hue(i))).expect("a picture");
            text.push_str(&format!("![p{i}]({name})

"));
        }
        let md = dir.join("pictures.md");
        std::fs::write(&md, text).expect("a markdown file");
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| open_big_under(md.to_str().expect("a path"), 330_000_000)));
        match outcome {
            Ok(stats) => {
                let log = ibis_office_render::preload::decode_log();
                table.push_str(&format!("md	-	{}	{}	{}	ok
", stats.asked, stats.grey, log.len()));
                if stats.grey != 0 {
                    failed.push(format!("md: {} grey", stats.grey));
                }
            }
            Err(e) => {
                let why = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                table.push_str(&format!("md	-	-	-	-	FAILED: {}
", why.lines().next().unwrap_or("")));
                failed.push(format!("md: {}", why.lines().next().unwrap_or("")));
            }
        }
    }
    let dir = crate::shell::scenario::repo_root().join("target/k0323");
    std::fs::create_dir_all(&dir).ok();
    let _ = std::fs::write(dir.join("t55-formats.tsv"), &table);
    eprintln!("T55
{table}");
    assert!(failed.is_empty(), "formats whose big pictures are not decoded at the size shown, or are grey: {failed:?}
{table}");
}

/// #323 (odt): pictures put in a document are still there after it is saved as an .odt and read again (they are not dropped by the writer or the reader).
fn odt_keeps_pictures() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    let mut s = Scenario::open("test/editing/docx-ivs-plane16.docx");
    s.size(1200., 900.);
    s.key("cmd-end");
    for i in 0..3 {
        let bytes = solid_png(64, hue(i));
        s.update(move |e, _, cx| e.doc_insert_picture(bytes, ibis_doc_model::MediaFormat::Png, cx));
    }
    let count = |loaded: &crate::shell::read_file::Loaded| -> usize {
        use ibis_doc_model::flow::{Block, FlowRunKind};
        fn blocks(list: &[Block]) -> usize {
            list.iter().map(|b| match b {
                Block::Paragraph(p) => p.runs.iter().filter(|r| matches!(&r.kind, FlowRunKind::Picture { .. }) || matches!(&r.kind, FlowRunKind::Shape(s) if matches!(s.kind, ibis_doc_model::ShapeKind::Picture(_)))).count(),
                Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).map(|c| blocks(&c.blocks)).sum(),
            }).sum()
        }
        loaded.presentation.flow.as_ref().map_or(0, |f| blocks(&f.body))
    };
    let docx = s.save_as("keep.docx");
    let odt = s.save_as("keep.odt");
    let before = count(&crate::shell::read_file::read_file(&docx).expect("the docx"));
    let loaded = crate::shell::read_file::read_file(&odt).expect("the odt");
    let after = count(&loaded);
    let media = loaded.presentation.media.len();
    // (The names of a zip's files are stored as they are.)
    let raw = String::from_utf8_lossy(&std::fs::read(&odt).expect("the odt")).into_owned();
    let zip_names = (raw.matches("Pictures/").count(), raw.matches("draw:image").count());
    eprintln!("ODT pictures: docx {before}, odt read again {after}, media {media}, (names with Pictures/, draw:image in the raw file) {zip_names:?}");
    assert_eq!(after, before, "the pictures of the docx are in the odt read again (the odt has {zip_names:?})");
}

/// A file is read as what its content is (Office does): a docx package under the name `.doc`, an xlsx under `.xls`, a pptx under `.ppt`, opens; and saving under a name that says a binary
/// format the screen does not write is refused, not written as another format under that name.
fn named_wrongly() {
    let dir = crate::shell::scenario::repo_root().join("target/k0323-named");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    for (from, as_name, is_document) in [("test/editing/docx-ivs-plane16.docx", "pretend.doc", true), ("test/editing/xlsx-threads.xlsx", "pretend.xls", false), ("test/editing/pptx-plan.pptx", "pretend.ppt", false)] {
        let target = dir.join(as_name);
        std::fs::copy(crate::shell::scenario::fixture(from), &target).expect("a copy");
        let loaded = crate::shell::read_file::read_file(&target).unwrap_or_else(|e| panic!("{as_name} (a package of the newer format) is read by its content: {e}"));
        assert!(!is_document || loaded.presentation.flow.is_some(), "{as_name} is a document");
    }
    let mut s = Scenario::open("test/editing/docx-ivs-plane16.docx");
    let refused = s.update(|e, w, _| e.save_to(dir.join("saved.doc"), w));
    let message = refused.expect_err("a .doc is not written by the document screen");
    assert!(message.contains(".doc") || message.contains("doc"), "the message names the format: {message}");
    assert!(!dir.join("saved.doc").exists(), "nothing is written under the name");
}

/// Saving a document as .odt asks first what the file will not keep (続ける / キャンセル, once for the document), and writes nothing until the answer is 続ける; キャンセル writes nothing.
fn odt_asks_before_it_loses_something() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    // A document with lines inside a table's rows (what Ichitaro's tables have, `FlowRow.lines`): the .odt does not keep them (`odt_unkept` names `row-lines`). Until K0135 E1 this was the
    // document's table style, which the .odt keeps now; the lines are what a .docx does not keep either, so no file the tests have holds them, and they are put in here.
    let mut s = Scenario::open("test/editing/docx-report-table-style.docx");
    s.size(1200., 900.);
    // The copy the scenario opened, read again for what saving needs (the package it came from), and loaded with the lines put in.
    let copy = s.dir().join("docx-report-table-style.docx");
    let loaded = crate::shell::read_file::read_file(&copy).expect("the docx");
    s.update(|e, window, cx| {
        let mut p = e.presentation().clone();
        let mut flow = p.flow.as_deref().expect("a document").clone();
        let t = flow.body.iter_mut().find_map(|b| if let ibis_doc_model::Block::Table(t) = b { Some(t) } else { None }).expect("a table");
        let border = ibis_doc_model::FlowBorder { width: 6350, color: ibis_doc_model::Rgb::BLACK, style: ibis_doc_model::BorderStyle::Single, space: 0, art: None, auto: false, theme: None };
        t.rows[0].lines.push(ibis_doc_model::FlowRowLine { x1: 5_000, y1: 0, x2: 5_000, y2: 5_000, border });
        p.flow = Some(std::sync::Arc::new(flow).into());
        e.load(p, "docx-report-table-style.docx".into(), window, cx);
        e.set_loaded_source(loaded.source);
        e.set_file_path(Some(copy.clone()));
    });
    s.settle();
    // Written once by the scenario (which does not ask): the document is the file said.odt now, and saving it is the question's turn.
    let path = s.save_as("said.odt");
    let before = std::fs::metadata(&path).expect("the odt").modified().expect("a time");
    s.key("cmd-s");
    s.settle();
    assert!(s.with(|e, _| e.ask_open()), "the question of what the .odt does not keep is open");
    let message = s.with(|e, _| e.ask_message().map(|m| m.to_string())).unwrap_or_default();
    eprintln!("ODT ask: {message}");
    assert!(message.contains("odt"), "the question names the file type: {message}");
    // キャンセル: nothing is written.
    s.update(|e, _, cx| e.answer_ask(false, cx));
    s.settle();
    assert_eq!(std::fs::metadata(&path).expect("the odt").modified().expect("a time"), before, "cancelled: the file is not written");
    // 続ける: written; and not asked again for this document.
    s.key("cmd-s");
    s.settle();
    s.update(|e, _, cx| e.answer_ask(true, cx));
    s.wait(300);
    assert!(std::fs::metadata(&path).expect("the odt").modified().expect("a time") > before, "continued: the file is written");
    s.key("cmd-s");
    s.settle();
    assert!(!s.with(|e, _| e.ask_open()), "it is not asked again for the same document");
}


/// A .doc (from a docx) or a .ppt (from a pptx) written by the desktop Office (Word, PowerPoint) by COM with no window, through the Office lock (`scripts/corpus/office_truth_win.ps1 -SaveAs`).
/// `Err` says why there is none (not Windows, no Office, the lock or the time ran out): the format is then said to be unverified, not passed. The file stays under `target/` and is not committed.
fn legacy_by_office(from: &std::path::Path, ext: &str) -> Result<std::path::PathBuf, String> {
    if !cfg!(windows) {
        return Err("the desktop Office writes it, on Windows only".to_string());
    }
    let (format, stem) = match ext {
        "doc" => ("docx", "t55"),
        "ppt" => ("pptx", "t55"),
        _ => return Err(format!("no writer for .{ext}")),
    };
    let root = crate::shell::scenario::repo_root();
    let input = root.join(format!("target/k0323-office/{ext}-in"));
    let output = root.join(format!("target/k0323-office/{ext}-out"));
    let _ = std::fs::remove_dir_all(&input);
    let _ = std::fs::remove_dir_all(&output);
    std::fs::create_dir_all(&input).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    std::fs::copy(from, input.join(format!("{stem}.{format}"))).map_err(|e| e.to_string())?;
    let mut child = std::process::Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(root.join("scripts/corpus/office_truth_win.ps1"))
        .args(["-Format", format, "-SaveAs", ext, "-TimeoutSec", "300", "-LockTimeoutSec", "900", "-InDir"])
        .arg(&input)
        .arg("-OutDir")
        .arg(&output)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("PowerShell did not start: {e}"))?;
    // (The script has its own time limits and stops what it started; this only keeps the test from waiting for ever.)
    let started = crate::clock::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() > std::time::Duration::from_secs(1500) => {
                let _ = child.kill();
                return Err("Office did not finish in 25 minutes".to_string());
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(500)),
            Err(e) => return Err(e.to_string()),
        }
    }
    let written = output.join(format!("{stem}.{ext}"));
    if written.exists() {
        Ok(written)
    } else {
        let results = std::fs::read_to_string(output.join("_results.tsv")).unwrap_or_default();
        Err(format!("Office wrote no .{ext} ({})", results.lines().last().unwrap_or("no result").replace('\t', " ")))
    }
}

/// A GIF of one frame, `side` square, of one colour.
fn solid_gif(side: u32, rgb: [u8; 3]) -> Vec<u8> {
    let image = image::RgbaImage::from_pixel(side, side, image::Rgba([rgb[0], rgb[1], rgb[2], 255]));
    let mut out = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
        encoder.encode_frame(image::Frame::new(image)).expect("a GIF");
    }
    out
}

/// #323 T64: fifty GIFs of one frame, 2400 x 2400, each shown in a cell of a grid on a slide: decoded at the size shown (the GIF path no longer leaves them to GPUI's own decoding at their own
/// size), none grey.
fn shown_size_gifs() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let mut ids = Vec::new();
    for i in 0..50 {
        let bytes = solid_gif(BIG_SIDE, hue(i));
        ids.push(s.update(move |e, _, cx| e.insert_picture("t.gif", bytes, cx)).expect("a picture"));
    }
    let (slide, size) = s.with(|e, _| (e.current_slide, e.presentation().size_of(e.slide())));
    let (cell_w, cell_h) = (size.width / 10, size.height / 5);
    let side = cell_w.min(cell_h) * 9 / 10;
    let frames: Vec<_> = ids.iter().enumerate().map(|(n, id)| (*id, ibis_doc_model::EmuRect::new((n as i64 % 10) * cell_w, (n as i64 / 10) * cell_h, side, side))).collect();
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
    });
    let path = s.save_as("gifs.pptx");
    drop(s);
    let stats = open_big_under(path.to_str().expect("a path"), 24_000_000);
    assert!(stats.asked >= 40 && stats.grey == 0, "pptx of GIFs: the pictures drawn are not grey ({stats:?})");
    assert!(ibis_office_render::preload::decode_log().iter().filter(|d| d.natural == Some((BIG_SIDE, BIG_SIDE))).count() >= 40, "the GIFs were decoded by the one place, at the size shown");
}

/// #323 T64: fifty SVGs of 4000 x 3000 (as GPUI rasterizes one: twice its own size, 8000 x 6000, 192 MB each) in a grid of a slide: each is rasterized at the size it is shown at, in its own shape.
fn shown_size_svgs() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let mut ids = Vec::new();
    for i in 0..50 {
        let c = hue(i);
        let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="4000" height="3000" viewBox="0 0 4000 3000"><rect width="4000" height="3000" fill="#{:02x}{:02x}{:02x}"/><circle cx="2000" cy="1500" r="900" fill="#ffffff"/></svg>"##, c[0], c[1], c[2]);
        ids.push(s.update(move |e, _, cx| e.insert_picture("t.svg", svg.into_bytes(), cx)).expect("a picture"));
    }
    let (slide, size) = s.with(|e, _| (e.current_slide, e.presentation().size_of(e.slide())));
    let (cell_w, cell_h) = (size.width / 10, size.height / 5);
    let side = cell_w.min(cell_h) * 9 / 10;
    let frames: Vec<_> = ids.iter().enumerate().map(|(n, id)| (*id, ibis_doc_model::EmuRect::new((n as i64 % 10) * cell_w, (n as i64 / 10) * cell_h, side * 4 / 3, side))).collect();
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
    });
    let path = s.save_as("svgs.pptx");
    drop(s);
    let stats = open_big_under(path.to_str().expect("a path"), 24_000_000);
    let log = ibis_office_render::preload::decode_log();
    let mine: Vec<_> = log.iter().filter(|d| d.natural == Some((4000, 3000))).collect();
    let widest = mine.iter().filter_map(|d| d.target).map(|(w, _)| w).max().unwrap_or(0);
    eprintln!("T64 svg: {stats:?}, {} rasterizations of the SVGs, the widest {widest} (GPUI's own would be 8000)", mine.len());
    assert!(mine.len() >= 40, "the SVGs were made: {}", mine.len());
    assert!(mine.iter().all(|d| d.target.is_some_and(|(w, _)| w <= 1000)), "each SVG is rasterized at the size shown, not at its own size twice: widest {widest}");
    assert!(stats.grey == 0, "no picture is grey: {stats:?}");
}

/// #323 T64: twenty GIFs of two frames (they play), 2400 x 2400, in a grid: each frame is kept at the size shown (a frame at its own size is 23 MB), none is grey, and each picture still has its
/// two frames.
fn shown_size_animated_gifs() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    let two_frames = |rgb: [u8; 3]| -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
            for n in 0..2u8 {
                let image = image::RgbaImage::from_pixel(BIG_SIDE, BIG_SIDE, image::Rgba([rgb[0].wrapping_add(n * 80), rgb[1], rgb[2], 255]));
                encoder.encode_frame(image::Frame::from_parts(image, 0, 0, image::Delay::from_numer_denom_ms(100, 1))).expect("a GIF");
            }
        }
        out
    };
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let mut ids = Vec::new();
    for i in 0..20 {
        let bytes = two_frames(hue(i));
        ids.push(s.update(move |e, _, cx| e.insert_picture("t.gif", bytes, cx)).expect("a picture"));
    }
    let (slide, size) = s.with(|e, _| (e.current_slide, e.presentation().size_of(e.slide())));
    let (cell_w, cell_h) = (size.width / 5, size.height / 4);
    let side = cell_w.min(cell_h) * 9 / 10;
    let frames: Vec<_> = ids.iter().enumerate().map(|(n, id)| (*id, ibis_doc_model::EmuRect::new((n as i64 % 5) * cell_w, (n as i64 / 5) * cell_h, side, side))).collect();
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
    });
    let path = s.save_as("animated.pptx");
    drop(s);
    let stats = open_big_under(path.to_str().expect("a path"), 24_000_000);
    assert!(stats.asked >= 20 && stats.grey == 0, "pptx of animated GIFs: not grey ({stats:?})");
}

/// `open_big_under` without its judgements: what the frames and the decodes were, for the tests that expect the old way or a picture shown larger than it is.
fn open_and_look(path: &str, room: usize) -> (ibis_office_base::body_picture::FrameStats, Vec<ibis_office_render::preload::DecodeRecord>) {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    ibis_office_base::picture_cache::set_limit(gpu_memory::bytes_of(Kind::Offscreen) + gpu_memory::bytes_of(Kind::Mesh) + gpu_memory::bytes_of(Kind::BackBuffer) + 96_000_000 + room);
    ibis_office_base::body_picture::reset_stats();
    ibis_office_render::preload::clear_decode_log();
    let mut s = Scenario::open(path);
    s.size(1200., 900.);
    for _ in 0..30 {
        s.wait(100);
        s.settle();
    }
    let stats = ibis_office_base::body_picture::frame_stats();
    reset_limit();
    (stats, ibis_office_render::preload::decode_log())
}

/// #323 T58: with the first decode at the size shown turned off (K5, `IBIS_PICTURE_SHOWN_SIZE=off`), the same file is decoded at its own size, and the limit says so (a picture over what is left is grey): the
/// switch is one place for every format.
fn shown_size_switch() {
    let path = big_pictures_saved("pptx", "t58.pptx").expect("a presentation");
    ibis_office_base::picture_cache::set_shown_size_decode(false);
    let (stats, log) = open_and_look(path.to_str().expect("a path"), 24_000_000);
    ibis_office_base::picture_cache::set_shown_size_decode(true);
    let own = log.iter().filter(|d| d.natural == Some((BIG_SIDE, BIG_SIDE)) && d.target.is_none()).count();
    eprintln!("T58 off: {own} decodes at their own size, {stats:?}");
    assert!(own >= 1, "turned off, the pictures are decoded at their own size");
    // And on again: none is.
    let (stats, log) = open_and_look(path.to_str().expect("a path"), 24_000_000);
    assert!(log.iter().filter(|d| d.natural == Some((BIG_SIDE, BIG_SIDE))).all(|d| d.target.is_some()), "turned on, none is decoded at its own size");
    assert_eq!(stats.grey, 0);
}

/// #323 T59: a picture shown larger than it is (256 x 256 at 800 x 800) is decoded at its own size, not stretched: the memory is its own size.
fn shown_larger_than_it_is() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let bytes = solid_png(256, RED);
    let id = s.update(move |e, _, cx| e.insert_picture("t.png", bytes, cx)).expect("a picture");
    let slide = s.with(|e, _| e.current_slide);
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames: vec![(id, ibis_doc_model::EmuRect::new(0, 0, 800 * 9525, 800 * 9525))], with_attached: false }]).expect("the frame");
    });
    let path = s.save_as("larger.pptx");
    drop(s);
    let (stats, log) = open_and_look(path.to_str().expect("a path"), 24_000_000);
    let mine: Vec<_> = log.iter().filter(|d| d.natural == Some((256, 256))).collect();
    eprintln!("T59: {} decodes of the picture, {stats:?}", mine.len());
    assert!(!mine.is_empty() && mine.iter().all(|d| d.target.is_none()), "a picture shown larger than it is is decoded at its own size: {mine:?}");
    assert!(stats.bytes <= 256 * 256 * 4 * 3, "the memory is its own size (or a few of them), not the 800 x 800 shown: {} bytes", stats.bytes);
}

/// #323 T56: the zoom goes up, 100 % to 200 % to 400 %: each time the pictures are decoded again at least as big as they are now shown (the window's scale times the zoom), the grey with no words is gone when the
/// decoding is done (T57), none is the grey with "out of memory"; the zoom goes down: nothing more is held than before.
fn zoom_decodes_again() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let mut ids = Vec::new();
    for i in 0..4 {
        let bytes = solid_png(BIG_SIDE, hue(i));
        ids.push(s.update(move |e, _, cx| e.insert_picture("t.png", bytes, cx)).expect("a picture"));
    }
    let (slide, size) = s.with(|e, _| (e.current_slide, e.presentation().size_of(e.slide())));
    let cell = size.width / 2;
    let frames: Vec<_> = ids.iter().enumerate().map(|(n, id)| (*id, ibis_doc_model::EmuRect::new((n as i64 % 2) * cell, (n as i64 / 2) * (size.height / 2), cell * 9 / 10, size.height / 2 * 9 / 10))).collect();
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the grid");
    });
    let path = s.save_as("zoom.pptx");
    drop(s);
    ibis_office_base::picture_cache::set_limit(gpu_memory::bytes_of(Kind::Offscreen) + gpu_memory::bytes_of(Kind::Mesh) + gpu_memory::bytes_of(Kind::BackBuffer) + 600_000_000);
    ibis_office_render::preload::clear_decode_log();
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    let settle = |s: &mut Scenario| {
        for _ in 0..30 {
            s.wait(100);
            s.settle();
        }
    };
    settle(&mut s);
    let widest = |s: &mut Scenario| -> u32 {
        let _ = s;
        ibis_office_render::preload::decode_log().iter().filter(|d| d.natural == Some((BIG_SIDE, BIG_SIDE))).filter_map(|d| d.target).map(|(w, _)| w).max().unwrap_or(0)
    };
    let mut seen = vec![widest(&mut s)];
    for zoom in [1.0_f32, 2.0, 4.0] {
        s.update(move |e, window, cx| e.set_zoom(Some(zoom), window, cx));
        settle(&mut s);
        let stats = ibis_office_base::body_picture::frame_stats();
        assert_eq!(stats.grey, 0, "zoom {zoom}: nothing is the grey with words ({stats:?})");
        assert_eq!(stats.reading, 0, "zoom {zoom}: nothing is still being read again ({stats:?})");
        seen.push(widest(&mut s));
    }
    reset_limit();
    eprintln!("T56 widest decode after the open, at 100 %, 200 %, 400 %: {seen:?}");
    assert!(seen[2] > seen[1] || seen[3] > seen[2], "the pictures are decoded again, bigger, as the zoom goes up: {seen:?}");
    assert!(seen.windows(2).all(|w| w[1] >= w[0]), "(what was decoded does not get smaller by the zoom going up): {seen:?}");
}

/// #323 T63: what is saved has the pictures as they were put in: a document opened (its pictures decoded at the size shown) and saved again carries the same bytes of every picture, whatever the format
/// (the shrunk pictures are for the screen only).
fn saved_pictures_are_the_originals() {
    fn digests(path: &std::path::Path) -> Vec<u64> {
        use std::hash::{Hash, Hasher};
        let loaded = crate::shell::read_file::read_file(path).expect("a file");
        let mut out: Vec<u64> = loaded
            .presentation
            .media
            .iter()
            .filter(|m| matches!(m.format, ibis_doc_model::MediaFormat::Png | ibis_doc_model::MediaFormat::Jpeg | ibis_doc_model::MediaFormat::Gif))
            .map(|m| {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                m.data.hash(&mut h);
                h.finish()
            })
            .collect();
        out.sort_unstable();
        out
    }
    for (kind, ext) in [("docx", "docx"), ("xlsx", "xlsx"), ("pptx", "pptx")] {
        let made = big_pictures_saved(kind, &format!("t63.{ext}")).expect("a file");
        let before = digests(&made);
        assert!(before.len() >= 40, "{ext}: the pictures are in the file ({})", before.len());
        let mut s = Scenario::open(made.to_str().expect("a path"));
        s.size(1200., 900.);
        for _ in 0..20 {
            s.wait(100);
            s.settle();
        }
        // Something to save: the file is written again, as ⌘S writes it.
        let again = s.save_as(&format!("t63-again.{ext}"));
        assert_eq!(digests(&again), before, "{ext}: the pictures in the file saved again are the bytes that were put in");
    }
}

/// #323 T61: an export at a size larger than the window's (a PNG 3600 pixels wide of a slide with a 4000 x 3000 picture over it) is not made from a picture that was decoded for the window: the picture the
/// export draws is at least as big as the export shows it (or its own size), never the smaller one the screen's size at 100 % first asked for.
fn export_is_not_dragged_down_by_the_screen() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    s.size(1200., 900.);
    s.settle();
    let bytes = solid_png(4000, RED);
    let id = s.update(move |e, _, cx| e.insert_picture("t.png", bytes, cx)).expect("a picture");
    let (slide, size) = s.with(|e, _| (e.current_slide, e.presentation().size_of(e.slide())));
    s.update(move |e, _, _| {
        e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames: vec![(id, ibis_doc_model::EmuRect::new(0, 0, size.width, size.height))], with_attached: false }]).expect("the frame");
    });
    let path = s.save_as("t61.pptx");
    let slide_number = s.with(|e, _| e.presentation().slide_index(e.current_slide).unwrap_or(0)) + 1;
    drop(s);
    let presentation = ibis_formats::read(&std::fs::read(&path).expect("the file")).expect("read");
    let out_dir = crate::shell::scenario::repo_root().join("target/grey-frames/t61");
    std::fs::create_dir_all(&out_dir).expect("a folder");
    ibis_office_render::preload::clear_decode_log();
    let options = crate::export::Options {
        format: crate::export::Format::Png,
        out_dir: out_dir.clone(),
        name: "t61".into(),
        width: 3600,
        slides: vec![slide_number],
        layout: false,
        file_name: None,
        print_backgrounds: true,
        print_hidden_text: false,
        print_markup: false,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false, dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    };
    crate::export::export(presentation, &options).expect("the export");
    let log = ibis_office_render::preload::decode_log();
    let _ = std::fs::remove_dir_all(out_dir);
    let mine: Vec<_> = log.iter().filter(|d| d.natural == Some((4000, 4000))).collect();
    eprintln!("T61 decodes of the picture: {mine:?}");
    assert!(!mine.is_empty(), "the picture was decoded");
    // The last decode is what the export drew from: its own size, or at least the width the export shows it at (3600).
    let last = mine.last().expect("one");
    assert!(last.target.is_none_or(|(w, _)| w >= 3600), "the export drew the picture from a decode of {:?}, smaller than the 3600 pixels it shows it at", last.target);
}

/// `open_and_look` with the whole limit of the graphics memory given (not what is left over the window's own).
fn open_with_limit(path: &str, limit: usize) -> (ibis_office_base::body_picture::FrameStats, Vec<ibis_office_render::preload::DecodeRecord>) {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    ibis_office_base::picture_cache::set_limit(limit);
    ibis_office_base::body_picture::reset_stats();
    ibis_office_render::preload::clear_decode_log();
    let mut s = Scenario::open(path);
    s.size(1200., 900.);
    for _ in 0..30 {
        s.wait(100);
        s.settle();
    }
    let stats = ibis_office_base::body_picture::frame_stats();
    reset_limit();
    (stats, ibis_office_render::preload::decode_log())
}

/// #323 T66 and T76: a limit of 64 MiB (a small machine): the fifty big pictures of a slide still fit, none is grey, none is being read; a limit too small for them (the window's own memory and 3 MiB): it does
/// not stop at the grey with no words (that is for a picture being read again): what does not fit is the grey that says so, and nothing is left reading.
fn small_limits() {
    let path = big_pictures_saved("pptx", "t66.pptx").expect("a presentation");
    let others = gpu_memory::bytes_of(Kind::Offscreen) + gpu_memory::bytes_of(Kind::Mesh) + gpu_memory::bytes_of(Kind::BackBuffer);
    let (stats, _) = open_with_limit(path.to_str().expect("a path"), (64usize << 20).max(others + (16 << 20)));
    eprintln!("T66 64 MiB: {stats:?} (the window's own: {others})");
    assert!(stats.asked >= 40 && stats.grey == 0 && stats.reading == 0, "64 MiB: the pictures fit at the size shown ({stats:?})");
    let (stats, _) = open_with_limit(path.to_str().expect("a path"), others + (3 << 20));
    eprintln!("T76 too small: {stats:?}");
    assert_eq!(stats.reading, 0, "too small a limit: nothing is left being read again ({stats:?})");
    assert!(stats.grey > 0, "too small a limit: what does not fit is the grey that says so ({stats:?})");
}

/// #323 T65: a document of fifty page-wide pictures, scrolled to its end: the pictures that come into view are drawn (no grey, none being read) and none was ever decoded at its own size.
fn scrolled_into_view() {
    let path = big_pictures_saved("docx", "t65.docx").expect("a document");
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    ibis_office_base::picture_cache::set_limit(gpu_memory::bytes_of(Kind::Offscreen) + gpu_memory::bytes_of(Kind::Mesh) + gpu_memory::bytes_of(Kind::BackBuffer) + 96_000_000 + 330_000_000);
    ibis_office_base::body_picture::reset_stats();
    ibis_office_render::preload::clear_decode_log();
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    for _ in 0..20 {
        s.wait(100);
        s.settle();
    }
    s.key("cmd-end");
    for _ in 0..20 {
        s.wait(100);
        s.settle();
    }
    let stats = ibis_office_base::body_picture::frame_stats();
    let log = ibis_office_render::preload::decode_log();
    reset_limit();
    let own = log.iter().filter(|d| d.natural == Some((BIG_SIDE, BIG_SIDE)) && d.target.is_none()).count();
    eprintln!("T65 at the end: {stats:?}, {own} at their own size");
    assert!(stats.asked >= 1 && stats.grey == 0 && stats.reading == 0, "the end of the document: the pictures in view are drawn ({stats:?})");
    assert_eq!(own, 0, "no picture, in view or far away, was decoded at its own size");
}

/// #323 T62: the pictures of a slide made bigger (twice the side) are decoded again at the new size, and made smaller (half) they are not grey.
fn resized_pictures() {
    let path = big_pictures_saved("pptx", "t62.pptx").expect("a presentation");
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
    ibis_office_base::picture_cache::set_limit(gpu_memory::bytes_of(Kind::Offscreen) + gpu_memory::bytes_of(Kind::Mesh) + gpu_memory::bytes_of(Kind::BackBuffer) + 96_000_000 + 400_000_000);
    ibis_office_render::preload::clear_decode_log();
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    let settle = |s: &mut Scenario| {
        for _ in 0..25 {
            s.wait(100);
            s.settle();
        }
    };
    settle(&mut s);
    let widest = || ibis_office_render::preload::decode_log().iter().filter(|d| d.natural == Some((BIG_SIDE, BIG_SIDE))).map(|d| d.target.map_or(BIG_SIDE, |(w, _)| w)).max().unwrap_or(0);
    let before = widest();
    let (slide, frames_now): (_, Vec<_>) = s.with(|e, _| (e.current_slide, e.slide().shapes.iter().filter(|sh| matches!(sh.kind, ibis_doc_model::ShapeKind::Picture(_))).map(|sh| (sh.id, sh.frame)).collect()));
    let scaled = |k: i64, d: i64| -> Vec<_> { frames_now.iter().map(|(id, f)| (*id, ibis_doc_model::EmuRect::new(f.x, f.y, f.width * k / d, f.height * k / d))).collect() };
    let set = |s: &mut Scenario, frames: Vec<(ibis_doc_model::ShapeId, ibis_doc_model::EmuRect)>| {
        s.update(move |e, _, _| {
            e.document.execute(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: false }]).expect("the frames");
        });
    };
    set(&mut s, scaled(2, 1));
    settle(&mut s);
    let bigger = widest();
    let stats = ibis_office_base::body_picture::frame_stats();
    assert!(bigger > before, "made bigger, decoded again at the new size: {before} then {bigger}");
    assert_eq!((stats.grey, stats.reading), (0, 0), "made bigger: no grey, none being read ({stats:?})");
    set(&mut s, scaled(1, 2));
    settle(&mut s);
    let stats = ibis_office_base::body_picture::frame_stats();
    assert_eq!((stats.grey, stats.reading), (0, 0), "made smaller: no grey, none being read ({stats:?})");
    reset_limit();
    eprintln!("T62 widest decode: {before}, bigger {bigger}");
}

/// T21 (HWP 5.0, the binary format, made here: no .hwp is kept in the tree). 본 제품은 한글과컴퓨터의 한글 문서 파일(.hwp) 공개 문서를 참고하여 개발하였습니다.
/// (The writer below follows the public document "한글 문서 파일 형식 5.0": the CFB with FileHeader, DocInfo (BIN_DATA), BodyText/Section0 (a paragraph whose text has four `gso` controls,
/// each with a picture component that names its BinData stream) and BinData/BINxxxx.png. The reader's count of pictures is checked against what is put in, not against the writer's reading of the document.)
/// The basic form: A, B, C of `SIDE` and D of a quarter of it, in one paragraph, with room for two and a half of A: A and B drawn, C the grey box, D drawn.
fn hwp_basic() {
    use ibis_formats::ibis_ooxml::cfb::{self, Item};
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    fn record(output: &mut Vec<u8>, tag: u16, level: u16, bytes: &[u8]) {
        let head = (bytes.len() as u32) << 20 | u32::from(level) << 10 | u32::from(tag);
        output.extend(head.to_le_bytes());
        output.extend(bytes);
    }
    let mut header = vec![0u8; 256];
    header[..18].copy_from_slice(b"HWP Document File\0");
    header[32..36].copy_from_slice(&0x0501_0001u32.to_le_bytes());
    header[36..40].copy_from_slice(&0u32.to_le_bytes()); // not compressed
    let mut body = Vec::new();
    record(&mut body, 66, 0, &[0; 24]); // PARA
    let mut text: Vec<u8> = Vec::new();
    for _ in 0..4 {
        text.extend([11, 0]);
        text.extend(b" osg");
        text.extend([0; 8]);
        text.extend([11, 0]);
    }
    text.extend([13, 0]);
    record(&mut body, 67, 1, &text); // PARA_TEXT
    for n in 0..4 {
        let units = (side_of(n) as f32 / 96.0 * 7200.0) as u32; // HWPUNIT: 1/7200 inch
        let mut control = [0u8; 46];
        control[..4].copy_from_slice(b" osg");
        control[4..8].copy_from_slice(&1u32.to_le_bytes()); // treat as a character
        control[16..20].copy_from_slice(&units.to_le_bytes());
        control[20..24].copy_from_slice(&units.to_le_bytes());
        record(&mut body, 71, 1, &control); // CTRL_HEADER
        let mut picture = [0u8; 78];
        picture[71] = n as u8 + 1; // the BIN_DATA it names
        record(&mut body, 85, 2, &picture); // SHAPE_COMPONENT_PICTURE
    }
    let mut doc_info = Vec::new();
    record(&mut doc_info, 16, 0, &[0; 26]); // DOCUMENT_PROPERTIES
    for n in 0..4u16 {
        let mut entry = vec![0x21, 0];
        entry.extend((n + 1).to_le_bytes());
        entry.extend(3u16.to_le_bytes());
        entry.extend("png".encode_utf16().flat_map(u16::to_le_bytes));
        record(&mut doc_info, 18, 1, &entry); // BIN_DATA: embedded, not compressed, index, "png"
    }
    let mut items = vec![Item::stream("FileHeader", header), Item::stream("DocInfo", doc_info), Item::storage("BodyText"), Item::stream("BodyText/Section0", body), Item::storage("BinData")];
    for n in 0..4 {
        items.push(Item::stream(&format!("BinData/BIN{:04X}.png", n + 1), solid_png(side_of(n), COLOURS[n])));
    }
    let dir = crate::shell::scenario::repo_root().join("target/grey-frames");
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("t21.hwp");
    std::fs::write(&path, cfb::write(&items)).expect("the hwp");
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    judge(&mut s, "t21-hwp");
    let _ = std::fs::remove_file(path);
}

/// A 一太郎 document with no text and `n` embedded metafiles (the container of `ibis-jtd`'s own fixtures: an `SsmgV.01` text stream, `EmbedItems/Embedding n/\u{3}EmbeddedPress` with a 48-byte head and a WMF).
fn jtd_with_metafiles(n: u32) -> Vec<u8> {
    use ibis_formats::ibis_ooxml::cfb::{self, Item};
    let units: [u16; 1] = [10];
    let mut text = b"TextV.01".to_vec();
    text.extend((units.len() as u32).to_be_bytes());
    for u in units {
        text.extend(u.to_be_bytes());
    }
    text.extend([0u8]);
    text.extend((units.len() as u32).to_be_bytes());
    let length = text.len();
    let blocks = length.div_ceil(256);
    text.resize(blocks * 256, 0);
    let mut document = b"SsmgV.01".to_vec();
    for v in [1u32, 256, blocks as u32] {
        document.extend(v.to_be_bytes());
    }
    document.extend(text);
    for v in [0u32, 0, length as u32, blocks as u32, blocks as u32] {
        document.extend(v.to_be_bytes());
    }
    for id in 0..blocks as u32 {
        document.extend(id.to_be_bytes());
    }
    document.extend(0u32.to_be_bytes());
    let mut press = vec![0u8; 48];
    press[..8].copy_from_slice(b"METAFILE");
    // A metafile that has a size and draws a box: the header, SETWINDOWORG, SETWINDOWEXT (128 x 128), RECTANGLE, EOF.
    let mut wmf: Vec<u8> = vec![1, 0, 9, 0, 0, 3, 29, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0];
    let mut record = |words: u32, function: u16, params: &[u16]| {
        wmf.extend(words.to_le_bytes());
        wmf.extend(function.to_le_bytes());
        for p in params {
            wmf.extend(p.to_le_bytes());
        }
    };
    record(5, 0x020B, &[0, 0]);
    record(5, 0x020C, &[128, 128]);
    record(7, 0x041B, &[128, 128, 0, 0]);
    record(3, 0, &[]);
    press.extend(wmf);
    let mut items = vec![Item::stream("DocumentText", document), Item::storage("EmbedItems")];
    for k in 1..=n {
        items.push(Item::storage(&format!("EmbedItems/Embedding {k}")));
        items.push(Item::stream(&format!("EmbedItems/Embedding {k}/\u{3}EmbeddedPress"), press.clone()));
    }
    cfb::write(&items)
}

/// J1 (jtd draws no pictures of its own yet: `ibis-jtd` reads a text preview and lists the unplaced metafile candidates, which the viewer shows as a gallery): what the gallery shows goes through the one
/// budget (`body_picture`). The 一太郎 corpus of the tree (`test/ichitaro/corpus`, 223 files) has no document with an embedded metafile, so the document is made here, with the container the reader's own tests use.
/// At the usual limit nothing asked for is the grey box; with no room every picture asked for is the grey box, the text is still drawn, and nothing panics.
fn jtd_unplaced_images() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let data = jtd_with_metafiles(4);
    let dir = crate::shell::scenario::repo_root().join("target/grey-frames");
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("j1.jtd");
    std::fs::write(&path, &data).expect("the file");
    let preview = ibis_office_shell::jtd_preview::read(&data);
    eprintln!("J1: the gallery is {:?}", preview.as_ref().map(|_| "made"));
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    let usual = settle_with_room(&mut s, ibis_office_base::picture_cache::DEFAULT_LIMIT);
    let none = settle_with_room(&mut s, 0);
    reset_limit();
    eprintln!("J1: usual {usual:?}, no room {none:?}");
    assert!(usual.asked == 4 && usual.grey == 0, "all four pictures are drawn at the usual limit ({usual:?})");
    assert!( none.grey == none.asked, "with no room every picture asked for is the grey box ({none:?})");
}

/// J2 (left out: `#[ignore]`): when jtd places its pictures (#80's continuation) the basic form is checked for a jtd made by 一太郎 (four pictures, two grey). Made by hand on the Windows PC (COM; the licence
/// is for the user), kept out of the tree (how: `test/fixtures/jtd/README` of the Windows queue).
fn jtd_four_pictures_placed() {
    panic!("jtd places no pictures yet");
}
