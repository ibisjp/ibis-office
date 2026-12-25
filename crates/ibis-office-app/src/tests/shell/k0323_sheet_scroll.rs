// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #323 (b): a worksheet builds every picture it has at once and paints only the ones in view, so the pictures are admitted to the limit of the graphics memory as they are painted,
//! and only the ones in view (`body_picture::seen_only`, the fork's `Img::filter_at_paint`). A sheet of many pictures scrolled down: the pictures in view are drawn and none of them is
//! grey while there is room for them, whatever lies above and below; before, the pictures were admitted in the order they were built, from the top, and the ones scrolled to were grey.
use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;
use gpui_kit::gpu_memory::{self, Kind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0323_sheet_scroll_draws_the_pictures_in_view_and_leaves_none_grey_while_there_is_room", scrolled_sheet as fn())]
}

const SIDE: u32 = 96;
const COUNT: usize = 8;

fn png(n: usize) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(SIDE, SIDE, |x, y| image::Rgba([(n * 17 % 200) as u8 + 30, (x * 2) as u8, (y * 2) as u8, 255]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(image).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).expect("a PNG");
    out
}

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

fn scrolled_sheet() {
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Off);
    let mut s = Scenario::open("test/editing/xlsx-threads.xlsx");
    s.size(1200., 900.);
    s.settle();
    // A picture at the cell the selection is at, a page down between them (the picture of each screen of the sheet).
    for i in 0..COUNT {
        let bytes = png(i);
        s.update(move |e, _, cx| e.insert_sheet_picture("t.png", bytes, cx)).expect("a picture");
        s.key("pagedown");
    }
    let path = s.save_as("k0323_scroll.xlsx");
    drop(s);
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1200., 900.);
    let one = (SIDE * SIDE * 4) as usize;
    // Room for two pictures and a half: the sheet has eight, one every forty rows (about one in a screen).
    let room = one * 5 / 2;
    let frames: Vec<(i64, i64)> = s.with(|e, _| e.slide().shapes.iter().filter(|sh| matches!(sh.kind, ibis_doc_model::ShapeKind::Picture(_))).map(|sh| (sh.frame.x, sh.frame.y)).collect());
    eprintln!("K0323 pictures at {frames:?}");
    let top = settle_with_room(&mut s, room);
    assert!(top.asked >= 1 && top.grey == 0, "the top of the sheet: the pictures in view are drawn ({top:?})");
    // Down the sheet a screen at a time (a page down moves the view about thirty-six rows; a picture is one in forty): whatever is in view is drawn, and the pictures far down the sheet
    // (past the room for two and a half, which the old way had left grey: they came after those above in the order they were built) are drawn too.
    s.key("cmd-up");
    let mut deep = 0;
    for step in 1..COUNT {
        s.key("pagedown");
        let seen = settle_with_room(&mut s, room);
        eprintln!("K0323 sheet page down {step}: {seen:?} (frame now {})", ibis_office_base::picture_cache::frame());
        assert!(seen.asked >= 1, "page down {step}: a picture is in view ({seen:?})");
        assert_eq!(seen.grey, 0, "page down {step}: what is in view is drawn, not left grey for the pictures above ({seen:?})");
        assert_eq!(seen.drawn, seen.asked, "page down {step}: every picture in view is drawn ({seen:?})");
        if step >= 3 {
            deep += 1;
        }
    }
    assert!(deep >= 3, "pictures far down the sheet were drawn in view ({deep} screens)");
    // What does not fit in view is still grey: room for one picture and a half, and the screen showing more than that (zoomed out, at the top of the sheet: the pictures are
    // closer than forty rows where a page has fewer, at 96 pixels an inch, and the end of the sheet shows the last one alone).
    s.key("cmd-up");
    s.update(|e, window, cx| e.set_zoom(Some(0.25), window, cx));
    let all = settle_with_room(&mut s, one + one / 2);
    eprintln!("K0323 sheet zoomed out with room for one and a half: {all:?}");
    assert!(all.asked >= 2 && all.grey >= 1 && all.drawn >= 1, "pictures in view that do not fit are grey, the first ones are drawn ({all:?})");
    ibis_office_base::picture_cache::set_limit(ibis_office_base::picture_cache::DEFAULT_LIMIT);
    ibis_office_base::picture_cache::set_downscale(ibis_office_base::picture_cache::Downscale::Cpu);
}
