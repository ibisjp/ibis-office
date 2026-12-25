// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0303, K0304: a photo is put in a file as its EXIF orientation says it is seen, as Word, Excel and PowerPoint do (what they write:
//! `scripts/corpus/k0303_office_photo_orientation_win.ps1`), on each screen, by a drop and by the browser's `insertPicture`. The photos are
//! `test/fixtures/exif-orientation/orientation-1.jpg` to `-8.jpg`: seen as the tag says, each is 160 x 80 with red, green over blue, yellow.

use std::path::{Path, PathBuf};

use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowRunKind, Presentation, ShapeKind};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0303_dropped_photos_are_turned_on_the_three_screens", dropped),
        ("shell::k0303_photos_in_a_file_powerpoint_wrote_are_turned_once", powerpoints_file),
        ("shell::k0303_offices_files_keep_their_photos_when_saved", offices_files_saved),
        ("shell::k0303_the_browsers_insert_picture_turns_photos", by_command),
    ]
}

fn photo(n: u16) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../test/fixtures/exif-orientation/orientation-{n}.jpg"))
}

/// What Office writes for each orientation: `rot` in degrees, `flipH`, `flipV`.
const OFFICE: [(i32, bool, bool); 8] = [(0, false, false), (0, true, false), (180, false, false), (0, false, true), (90, false, true), (90, false, false), (270, false, true), (270, false, false)];

/// Each picture of the file: its turn, flips, width and height before the turn.
fn pictures(p: &Presentation) -> Vec<(i32, bool, bool, i64, i64)> {
    if let Some(flow) = &p.flow {
        let mut out = Vec::new();
        for block in &flow.body {
            let Block::Paragraph(p) = block else { continue };
            for run in &p.runs {
                if let FlowRunKind::Picture { size, look, .. } = &run.kind {
                    out.push((look.rotation / 60_000, look.flip_h, look.flip_v, size.width, size.height));
                }
            }
        }
        return out;
    }
    let shapes = p.slides.iter().flat_map(|s| &s.shapes);
    shapes.filter(|s| matches!(s.kind, ShapeKind::Picture(_))).map(|s| (s.rotation / 60_000, s.flip_h, s.flip_v, s.frame.width, s.frame.height)).collect()
}

fn check(s: &mut Scenario, n: u16, what: &str) {
    let (turn, flip_h, flip_v) = OFFICE[usize::from(n) - 1];
    // Saved and read again, too.
    let (now, bytes) = s.with(|e, _| (pictures(e.presentation()), e.current_bytes().expect("saved")));
    let again = pictures(&ibis_formats::read(&bytes).expect("read again"));
    for (when, list) in [("in the window", now), ("saved and read again", again)] {
        let [(t, h, v, width, height)] = list[..] else { panic!("{what} {n} {when}: {list:?}") };
        assert_eq!((t, h, v), (turn, flip_h, flip_v), "{what} {n} {when}");
        let (w, h) = if n >= 5 { (height, width) } else { (width, height) };
        assert!((w - 2 * h).abs() <= 4, "{what} {n} {when}: seen {w} x {h}");
    }
    if what == "docx" {
        s.key("right"); // The dropped picture is selected, and a selected one is shown tinted.
    }
    on_the_screen(s, n, what);
}

/// Where the middle of each colour is on the screen.
fn on_the_screen(s: &mut Scenario, n: u16, what: &str) {
    let shot = image::open(s.screenshot(&format!("{what}-{n}"))).expect("the screenshot").to_rgb8();
    let middle = |colour: [u8; 3]| {
        let at: Vec<(f64, f64)> = shot.enumerate_pixels().filter(|(_, _, p)| p.0.iter().zip(colour).all(|(a, b)| a.abs_diff(b) <= 6)).map(|(x, y, _)| (f64::from(x), f64::from(y))).collect();
        assert!(at.len() > 1000, "{what} {n}: {} pixels of {colour:?}", at.len());
        (at.iter().map(|p| p.0).sum::<f64>() / at.len() as f64, at.iter().map(|p| p.1).sum::<f64>() / at.len() as f64)
    };
    let [red, green, blue, yellow] = [[220, 30, 30], [30, 170, 60], [30, 60, 220], [240, 210, 40]].map(middle);
    assert!(green.0 - red.0 > 40.0 && (green.1 - red.1).abs() < 4.0, "{what} {n}: red {red:?}, green {green:?} to its right");
    assert!(blue.1 - red.1 > 20.0 && (blue.0 - red.0).abs() < 4.0, "{what} {n}: red {red:?}, blue {blue:?} below it");
    assert!((yellow.0 - green.0).abs() < 4.0 && (yellow.1 - blue.1).abs() < 4.0, "{what} {n}: yellow {yellow:?} at the corner");
}

fn new_document(kind: Kind) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    s.settle();
    s.size(1200., 900.);
    s
}

fn dropped() {
    for (kind, what) in [(Kind::Presentation, "pptx"), (Kind::Document, "docx"), (Kind::Workbook, "xlsx")] {
        for n in 1..=8 {
            let mut s = new_document(kind);
            let undo = s.with(|e, _| e.document.undo_len());
            s.drop_files((700., 500.), vec![photo(n)]);
            check(&mut s, n, what);
            assert_eq!(s.with(|e, _| e.document.undo_len()), undo + 1, "{what} {n}: one step to undo");
            s.update(|e, w, cx| e.undo(&crate::shell::actions::Undo, w, cx));
            assert_eq!(s.with(|e, _| pictures(e.presentation())), [], "{what} {n}: undone");
        }
    }
}

/// PowerPoint's own file (orientation n on slide n), and the same with photos shown smaller than they are: GPUI's decoder follows the tag too (at a photo's own size, not when it is
/// read shrunk), and the small ones were turned twice. (The document's and the sheet's as pictures and PDFs: `scripts/check-photo-orientation.py --exe`.)
fn powerpoints_file() {
    for folder in ["office", "office-large"] {
        let mut s = Scenario::open(&format!("test/fixtures/exif-orientation/{folder}/orientation.pptx"));
        s.size(1200., 900.);
        for n in 1..=8 {
            s.update(|e, w, cx| {
                let slide = e.presentation().slides[usize::from(n) - 1].id;
                e.select_slide(slide, w, cx);
            });
            s.settle();
            on_the_screen(&mut s, n, folder);
        }
    }
}

/// The files Office wrote, saved and read again: the photos' bytes (with their tags) and turns are what they were.
fn offices_files_saved() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/fixtures/exif-orientation");
    for folder in ["office", "office-large"] {
        for kind in ["docx", "pptx", "xlsx"] {
            let opened = ibis_formats::open(std::fs::read(root.join(folder).join(format!("orientation.{kind}"))).expect("the file")).expect("it opens");
            // save-bytes-ok: a test saves the file as it is.
            let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).expect("saved");
            let again = ibis_formats::read(&saved).expect("read again");
            let turns = |p: &Presentation| pictures(p).iter().map(|p| (p.0, p.1, p.2)).collect::<std::collections::BTreeSet<_>>();
            assert_eq!(turns(&opened.presentation), OFFICE.into_iter().collect(), "{folder} {kind}: as Office writes them");
            assert_eq!(pictures(&again), pictures(&opened.presentation), "{folder} {kind}");
            let bytes = |p: &Presentation| p.media.iter().map(|m| m.data.to_vec()).collect::<std::collections::BTreeSet<_>>();
            assert_eq!(bytes(&again), bytes(&opened.presentation), "{folder} {kind}: the photos' bytes");
        }
    }
}

fn by_command() {
    for (kind, what) in [(Kind::Presentation, "command-pptx"), (Kind::Document, "command-docx")] {
        for n in 1..=8 {
            let mut s = new_document(kind);
            let bytes = std::fs::read(photo(n)).expect("the photo");
            let answer = s.update_app(|cx| crate::host_commands::insert_picture_json(cx, bytes, "{}"));
            assert!(answer.contains(r#""ok":true"#), "{what} {n}: {answer}");
            s.settle();
            check(&mut s, n, what);
        }
    }
}
