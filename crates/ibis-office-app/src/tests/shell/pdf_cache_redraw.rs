// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 c3: a picture the PDF viewer's cache let go of (dropped from the window's sprite atlas, its pixels handed back) is drawn again, right, when its page is shown
//! again: not blank, not black, not the picture of another page. The pages are one coloured picture each (left half one colour, right half its complement); the cache's
//! limit is made small so that only a picture or two stays, and the pages are shown in turn and again.
use crate::shell::scenario::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    let mut all = vec![("shell::k0323_a_picture_dropped_from_the_atlas_is_drawn_again_right", redraw_after_drop as fn())];
    // Listed only with IBIS_REDRAW_FILE: the same visit and revisit on a PDF of one's own (a scan), not a test.
    if std::env::var_os("IBIS_REDRAW_FILE").is_some() {
        all.push(("shell::k0323_redraw_a_file_after_its_pictures_were_dropped", redraw_a_file as fn()));
    }
    all
}

const PAGES: usize = 6;
const SIDE: (usize, usize) = (400, 560);

/// The colour of the left half of page `i`'s picture (the right half is the complement).
fn colour(i: usize) -> [u8; 3] {
    [(40 + i * 40) as u8, (230 - i * 35) as u8, ((i * 83) % 200 + 30) as u8]
}

/// A PDF of `PAGES` pages, one uncompressed RGB picture each (A4, the picture over the whole page).
fn pdf() -> Vec<u8> {
    let mut objects: Vec<Vec<u8>> = vec![Vec::new(), Vec::new()];
    let mut kids = Vec::new();
    for i in 0..PAGES {
        let c = colour(i);
        let mut data = Vec::with_capacity(SIDE.0 * SIDE.1 * 3);
        for _y in 0..SIDE.1 {
            for x in 0..SIDE.0 {
                let left = x < SIDE.0 / 2;
                data.extend(if left { c } else { [255 - c[0], 255 - c[1], 255 - c[2]] });
            }
        }
        let mut image = format!("<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>\nstream\n", SIDE.0, SIDE.1, data.len()).into_bytes();
        image.extend(data);
        image.extend(b"\nendstream");
        objects.push(image);
        let image_id = objects.len();
        let content = b"q 595 0 0 842 0 0 cm /Im0 Do Q".to_vec();
        let mut stream = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
        stream.extend(content);
        stream.extend(b"\nendstream");
        objects.push(stream);
        let content_id = objects.len();
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /XObject << /Im0 {image_id} 0 R >> >> /Contents {content_id} 0 R >>").into_bytes());
        kids.push(objects.len());
    }
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R >>".to_vec();
    objects[1] = format!("<< /Type /Pages /Kids [{}] /Count {PAGES} >>", kids.iter().map(|k| format!("{k} 0 R")).collect::<Vec<_>>().join(" ")).into_bytes();
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (n, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", n + 1).as_bytes());
        out.extend(body);
        out.extend(b"\nendobj\n");
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

/// The share of the pixels of `image` within 24 of `want` in every channel.
fn share(image: &image::RgbaImage, want: [u8; 3]) -> f32 {
    let near = |p: &image::Rgba<u8>| (0..3).all(|c| (i32::from(p[c]) - i32::from(want[c])).abs() <= 24);
    image.pixels().filter(|p| near(p)).count() as f32 / (image.width() * image.height()) as f32
}

fn redraw_after_drop() {
    let dir = crate::shell::scenario::repo_root().join("target").join(format!("k0323-redraw-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("pictures.pdf");
    std::fs::write(&path, pdf()).unwrap();
    let mut s = Scenario::open(path.to_str().unwrap());
    s.size(1200., 900.);
    // The first page is shown once with the cache's own limit, so that what the others hold of the graphics memory (the window's back buffer, the pictures of other
    // documents' caches) is counted as it is while pictures are drawn; then the limit leaves room for two pictures of a page (two pages are on the screen at once when
    // one is scrolled to) and the scenes of two pages: every page shown after them lets one go.
    s.update(|e, _, cx| ibis_office_pdf::editor::show_page(e, 0, cx));
    s.settle();
    // (The texture of a page's picture is what the cache counted for page 0's: the viewer makes it at the size it draws the page at, not the picture's own 400 x 560.)
    let texture = s.with(|e, _| ibis_office_pdf::editor::cache_stats(e)).unwrap().bytes;
    assert!(texture > 0, "page 0's picture is held");
    let others = {
        use gpui_kit::gpu_memory::{Kind, bytes_of};
        (bytes_of(Kind::Offscreen) + bytes_of(Kind::Mesh) + bytes_of(Kind::BackBuffer) + bytes_of(Kind::Picture)).saturating_sub(texture)
    };
    s.with(|e, _| ibis_office_pdf::editor::set_cache_limits_for_benchmark(e, Some(others + 2 * texture + texture / 2), Some(2)));
    s.settle();
    let look = |s: &mut Scenario, page: usize, label: &str| -> image::RgbaImage {
        s.update(move |e, _, cx| ibis_office_pdf::editor::show_page(e, page, cx));
        s.settle();
        image::open(s.screenshot(label)).expect("the screenshot").to_rgba8()
    };
    let check = |image: &image::RgbaImage, page: usize, when: &str| {
        let c = colour(page);
        let complement = [255 - c[0], 255 - c[1], 255 - c[2]];
        assert!(share(image, c) > 0.08, "page {page} {when}: the left half of its picture is there ({:.3})", share(image, c));
        assert!(share(image, complement) > 0.08, "page {page} {when}: the right half is there ({:.3})", share(image, complement));
        assert!(share(image, [0, 0, 0]) < 0.01, "page {page} {when}: nothing is black ({:.3})", share(image, [0, 0, 0]));
        for other in (0..PAGES).filter(|o| *o != page) {
            let o = colour(other);
            if (0..3).all(|k| (i32::from(o[k]) - i32::from(c[k])).abs() > 60 && (i32::from(o[k]) - i32::from(complement[k])).abs() > 60) {
                assert!(share(image, o) < 0.01, "page {page} {when}: the picture of page {other} is not on it ({:.3})", share(image, o));
            }
        }
    };
    let first: Vec<image::RgbaImage> = (0..PAGES).map(|p| look(&mut s, p, &format!("first-{p}"))).collect();
    for (p, image) in first.iter().enumerate() {
        check(image, p, "the first time");
    }
    let stats = s.with(|e, _| ibis_office_pdf::editor::cache_stats(e)).unwrap();
    assert!(stats.evictions > 0 && stats.images <= 2, "the cache let pictures go: {stats:?}");
    // Again, in the order that comes back to what was let go of long ago, and backwards.
    for p in (0..PAGES).chain((0..PAGES).rev()) {
        let again = look(&mut s, p, &format!("again-{p}"));
        check(&again, p, "again");
        assert!(again.as_raw() == first[p].as_raw(), "page {p} again is the same picture as the first time");
    }
    let stats = s.with(|e, _| ibis_office_pdf::editor::cache_stats(e)).unwrap();
    assert!(stats.loads > PAGES, "the pictures were made again: {stats:?}");
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}

/// `IBIS_REDRAW_FILE` a PDF, `IBIS_REDRAW_PAGES` how many of its first pages (default 8): the pages are shown with the cache's limit made room for two of the first page's
/// picture, and shown again in reverse; each page again is the same screenshot as the first time (a picture let go of is drawn again, right).
fn redraw_a_file() {
    let file = std::env::var("IBIS_REDRAW_FILE").unwrap();
    let pages = std::env::var("IBIS_REDRAW_PAGES").ok().and_then(|v| v.parse::<usize>().ok()).unwrap_or(8);
    let mut s = Scenario::open(&file);
    s.size(1200., 900.);
    let pages = pages.min(s.with(|e, _| e.presentation().slides.len()));
    let look = |s: &mut Scenario, page: usize, label: &str| -> Vec<u8> {
        s.update(move |e, _, cx| ibis_office_pdf::editor::show_page(e, page, cx));
        s.settle();
        image::open(s.screenshot(label)).expect("the screenshot").to_rgba8().into_raw()
    };
    let first0 = look(&mut s, 0, "first-0");
    let texture = s.with(|e, _| ibis_office_pdf::editor::cache_stats(e)).unwrap().bytes;
    let others = {
        use gpui_kit::gpu_memory::{Kind, bytes_of};
        (bytes_of(Kind::Offscreen) + bytes_of(Kind::Mesh) + bytes_of(Kind::BackBuffer) + bytes_of(Kind::Picture)).saturating_sub(texture)
    };
    s.with(|e, _| ibis_office_pdf::editor::set_cache_limits_for_benchmark(e, Some(others + 2 * texture + texture / 2), Some(2)));
    s.settle();
    let mut first = vec![first0];
    for p in 1..pages {
        first.push(look(&mut s, p, &format!("first-{p}")));
    }
    let stats = s.with(|e, _| ibis_office_pdf::editor::cache_stats(e)).unwrap();
    let mut different = 0;
    for p in (0..pages).rev().chain(0..pages) {
        let again = look(&mut s, p, &format!("again-{p}"));
        if again != first[p] {
            different += 1;
            eprintln!("REDRAW page {p}: the screenshot differs from the first time");
        }
    }
    let end = s.with(|e, _| ibis_office_pdf::editor::cache_stats(e)).unwrap();
    eprintln!("REDRAW file={file} pages={pages} texture_mb={} limit_mb={} first_pass={stats:?} end={end:?} different={different}", texture >> 20, end.limit >> 20);
    assert_eq!(different, 0, "every page again is the picture it was the first time");
}
