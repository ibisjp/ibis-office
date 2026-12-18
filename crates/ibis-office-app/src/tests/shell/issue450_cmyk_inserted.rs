// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #450 (design: `tasks/doc/test-design/issue-450.md`): a CMYK or YCCK JPEG shows the same colours however it got into the document. One put in after the file was opened was drawn by
//! GPUI's own decoder, which turns the inks into RGB by the plain formula (full cyan is (0, 255, 255)); one read from a file, and the PDF, by the converter in use (the open model: (0, 174, 239)).
//!
//! The pictures (`scripts/make-cmyk-jpeg-fixtures.py`) are 1600 x 1200 with full cyan, magenta, yellow and black in the quadrants, in three ways such a JPEG is
//! written: the Adobe marker with transform 0, with transform 2 (YCCK), and no marker. Word reads the inks inverted in all three.
use ibis_doc_model::{Cmyk, CmykConverter as _, Crop, MediaFormat, OpenCmykConverter};
use ibis_formats::Kind;

use crate::docx::ext::*;
use crate::pptx::ext::*;
use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;

const PICTURES: [&str; 3] = ["cmyk-450-adobe.jpg", "cmyk-450-ycck.jpg", "cmyk-450-plain.jpg"];
/// What the plain formula makes of full cyan, magenta and yellow: the fluorescent colours of the report.
const NEON: [[u8; 3]; 3] = [[0, 255, 255], [255, 0, 255], [255, 255, 0]];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue450_t01_an_inserted_picture_shows_the_inks_on_the_three_screens", t01_inserted as fn()),
        ("shell::issue450_t02_a_reopened_file_shows_the_inks", t02_reopened as fn()),
        ("shell::issue450_t03_the_slide_show_of_an_inserted_picture", t03_slide_show as fn()),
        ("shell::issue450_t04_compressing_keeps_the_colours", t04_compressed as fn()),
        ("shell::issue450_t05_an_rgb_jpeg_is_shown_as_it_is", t05_rgb as fn()),
        ("shell::issue450_t06_a_file_without_the_adobe_marker_is_read_as_word_does", t06_no_marker as fn()),
        ("shell::issue450_t07_the_profile_inside_the_picture_is_used_however_it_got_in", t07_profile as fn()),
        ("shell::issue450_t08_dropped_and_pasted_pictures", t08_dropped_and_pasted as fn()),
        ("shell::issue450_t09_the_saved_file_has_the_jpeg_as_it_was", t09_bytes as fn()),
        ("shell::issue450_t10_the_diagrams_and_the_clipboards_picture", t10_made_again as fn()),
        ("shell::issue450_t11_a_big_picture_is_not_decoded_on_the_windows_thread", t11_worker as fn()),
        ("shell::issue450_t12_a_cut_picture_does_not_panic", t12_cut as fn()),
    ]
}

fn bytes(name: &str) -> Vec<u8> {
    let path = crate::shell::scenario::repo_root().join("test/editing").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The converter's colours of the four full inks.
fn inks() -> [[u8; 3]; 4] {
    [Cmyk::new(100, 0, 0, 0), Cmyk::new(0, 100, 0, 0), Cmyk::new(0, 0, 100, 0), Cmyk::new(0, 0, 0, 100)].map(|ink| {
        let c = OpenCmykConverter.to_rgb(ink);
        [c.r(), c.g(), c.b()]
    })
}

/// How many pixels are within `tolerance` of `colour` on every channel.
fn count(pixels: &[u8], colour: [u8; 3], tolerance: u8) -> usize {
    pixels.chunks_exact(4).filter(|p| p[..3].iter().zip(colour).all(|(a, b)| a.abs_diff(b) <= tolerance)).count()
}

/// The window's pixels once the picture is decoded.
fn shown(s: &mut Scenario) -> Vec<u8> {
    for _ in 0..12 {
        s.wait(100);
        s.settle();
    }
    s.picture().1
}

/// Why the window does not show the four inks in patches of one size (`before`: the window without the picture), if it does not.
fn wrong(before: &[u8], after: &[u8], what: &str) -> Option<String> {
    let gained = |c: [u8; 3]| count(after, c, 8).saturating_sub(count(before, c, 8));
    let patches = inks().map(gained);
    let neon = NEON.map(gained);
    let (least, most) = (*patches.iter().min()?, *patches.iter().max()?);
    let good = least > 2_000 && most * 10 <= least * 13 && neon.iter().all(|n| *n < 200);
    (!good).then(|| format!("{what}: pixels of C, M, Y, K {patches:?}; of the plain formula's C, M, Y {neon:?}"))
}

fn insert(s: &mut Scenario, kind: Kind, name: &str) {
    let (data, name) = (bytes(name), name.to_string());
    match kind {
        Kind::Document => s.update(move |e, _, cx| e.doc_insert_picture(data, MediaFormat::Jpeg, cx)),
        Kind::Workbook => {
            s.update(move |e, _, cx| e.insert_sheet_picture(&name, data, cx)).expect("a picture");
        }
        _ => {
            s.update(move |e, _, cx| e.insert_picture(&name, data, cx)).expect("a picture");
        }
    }
}

const SCREENS: [(Kind, &str); 3] = [(Kind::Document, "docx"), (Kind::Workbook, "xlsx"), (Kind::Presentation, "pptx")];

/// A blank document of `kind` as a file (one that was never saved has nothing to be saved from), opened, with the caret in the text of a document.
fn blank(kind: Kind, name: &str) -> Scenario {
    let dir = crate::test_support::private_dir(&format!("issue450_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join(name);
    std::fs::write(&path, ibis_formats::blank_file(kind).expect("a blank file")).expect("the file");
    let mut s = Scenario::open(path.to_str().expect("a path"));
    s.size(1400., 1000.);
    if kind == Kind::Document {
        s.key("cmd-end");
    }
    s
}

/// The top of the document, where the picture is.
fn from_the_top(s: &mut Scenario, kind: Kind) {
    if kind == Kind::Document {
        s.key("cmd-home");
    }
}

/// T1: put into each of the three documents, each of the three pictures shows the converter's colours at once, before any save.
fn t01_inserted() {
    let mut failures = Vec::new();
    for (kind, ext) in SCREENS {
        for name in PICTURES {
            let mut s = blank(kind, &format!("t1.{ext}"));
            let before = shown(&mut s);
            insert(&mut s, kind, name);
            from_the_top(&mut s, kind);
            let after = shown(&mut s);
            s.screenshot(&format!("{ext}-{name}"));
            failures.extend(wrong(&before, &after, &format!("{ext} {name}")));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The pictures `names`, each put into a document of each screen, saved and opened again.
fn reopened(names: &[&str]) -> Vec<String> {
    let mut failures = Vec::new();
    for (kind, ext) in SCREENS {
        for name in names {
            let mut s = blank(kind, &format!("t2.{ext}"));
            let before = shown(&mut s);
            insert(&mut s, kind, name);
            s.save_as(&format!("{name}.{ext}"));
            s.reload_saved();
            let after = shown(&mut s);
            failures.extend(wrong(&before, &after, &format!("{ext} {name}")));
        }
    }
    failures
}

/// T2: the files with the Adobe marker saved and opened again (this way was right before too).
fn t02_reopened() {
    let failures = reopened(&PICTURES[..2]);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// T6: a file with no Adobe marker, opened: its inks are inverted too, as Word reads them.
fn t06_no_marker() {
    let failures = reopened(&PICTURES[2..]);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// T3: the slide show of a picture just put in.
fn t03_slide_show() {
    let mut s = blank(Kind::Presentation, "t3.pptx");
    insert(&mut s, Kind::Presentation, PICTURES[0]);
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    let after = shown(&mut s);
    assert_eq!(wrong(&[], &after, "slide show"), None);
}

/// T4: 図の圧縮 writes a new three-component picture into the file: with the converter's colours, or the picture's colours are lost for good.
fn t04_compressed() {
    for name in PICTURES {
        let made = crate::shell::compress::compress_picture(&bytes(name), MediaFormat::Jpeg, 2 * 914_400, 3 * 914_400 / 2, Crop::default(), 96.0, false).expect("smaller");
        let picture = image::load_from_memory(&made.data).expect("a picture").to_rgba8();
        let (w, h) = picture.dimensions();
        for ((x, y), want) in [(w / 4, h / 4), (3 * w / 4, h / 4), (w / 4, 3 * h / 4), (3 * w / 4, 3 * h / 4)].into_iter().zip(inks()) {
            let got = picture.get_pixel(x, y).0;
            assert!(got[..3].iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 8), "{name}: {got:?}, the converter gives {want:?}");
        }
    }
}

/// T5: a three-component JPEG with the neon colours themselves is drawn as it is: the converter is not for it.
fn t05_rgb() {
    let picture = image::RgbImage::from_fn(1600, 1200, |x, _| image::Rgb(NEON[(x * 3 / 1600) as usize]));
    let mut data = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 95).encode_image(&picture).expect("a JPEG");
    let mut s = blank(Kind::Presentation, "t5.pptx");
    let before = shown(&mut s);
    s.update(move |e, _, cx| e.insert_picture("rgb.jpg", data, cx)).expect("a picture");
    let after = shown(&mut s);
    for c in NEON {
        assert!(count(&after, c, 8) > count(&before, c, 8) + 2_000, "{c:?} is shown as it is");
    }
}

/// The four colours of a picture of quadrants, against what the converter gives for the inks.
fn quadrants_are(picture: &image::RgbaImage, want: [[u8; 3]; 4], what: &str) {
    let (w, h) = picture.dimensions();
    for ((x, y), want) in [(w / 4, h / 4), (3 * w / 4, h / 4), (w / 4, 3 * h / 4), (3 * w / 4, 3 * h / 4)].into_iter().zip(want) {
        let got = picture.get_pixel(x, y).0;
        assert!(got[..3].iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 8), "{what}: {got:?}, not {want:?}");
    }
}

/// T7: a picture with a CMYK profile inside shows the profile's colours, put in and opened again alike (the profile is the system's: it is not in the repository, and Linux has none).
fn t07_profile() {
    let known = ["/System/Library/ColorSync/Profiles/Generic CMYK Profile.icc", "C:\\Windows\\System32\\spool\\drivers\\color\\RSWOP.icm"];
    let Some(profile) = known.iter().find_map(|p| std::fs::read(p).ok()) else {
        assert!(!cfg!(any(windows, target_os = "macos")), "the system's CMYK profile is not where it was");
        println!("no CMYK profile on this system: nothing to see");
        return;
    };
    let plain = bytes(PICTURES[0]);
    let mut data = plain[..2].to_vec();
    let pieces = profile.chunks(60_000);
    let total = pieces.len() as u8;
    for (n, piece) in pieces.enumerate() {
        data.extend([0xff, 0xe2]);
        data.extend(((piece.len() + 16) as u16).to_be_bytes());
        data.extend(b"ICC_PROFILE\0");
        data.extend([n as u8 + 1, total]);
        data.extend(piece);
    }
    data.extend(&plain[2..]);
    let own = ibis_office_render::cmyk_jpeg::jpeg_pixels(&data).expect("a picture").to_rgba8();
    let (w, h) = own.dimensions();
    let colours = [(w / 4, h / 4), (3 * w / 4, h / 4), (w / 4, 3 * h / 4), (3 * w / 4, 3 * h / 4)].map(|(x, y)| {
        let p = own.get_pixel(x, y).0;
        [p[0], p[1], p[2]]
    });
    assert!(colours[0].iter().zip(inks()[0]).any(|(a, b)| a.abs_diff(b) > 8), "the profile's cyan {:?} is not the open model's", colours[0]);
    let mut s = blank(Kind::Presentation, "t7.pptx");
    let before = shown(&mut s);
    s.update(move |e, _, cx| e.insert_picture("icc.jpg", data, cx)).expect("a picture");
    let inserted = shown(&mut s);
    s.save_as("icc.pptx");
    s.reload_saved();
    let reopened = shown(&mut s);
    for (what, after) in [("inserted", &inserted), ("reopened", &reopened)] {
        for c in colours {
            let gained = count(after, c, 8).saturating_sub(count(&before, c, 8));
            assert!(gained > 2_000, "{what}: {gained} pixels of {c:?}");
        }
    }
}

/// T8 (the other ways in are tested beside the functions they call: `docx::issue450_t08_*`, `pptx::issue450_t08_*`): a file dropped on each screen, and a picture copied and pasted.
fn t08_dropped_and_pasted() {
    for (kind, ext) in SCREENS {
        let mut s = blank(kind, &format!("t8.{ext}"));
        s.drop_files((700., 500.), vec![crate::shell::scenario::repo_root().join("test/editing").join(PICTURES[0])]);
        s.check_cmyk_pictures(1, &format!("{ext}: dropped"));
    }
    let mut s = blank(Kind::Presentation, "t8-paste.pptx");
    insert(&mut s, Kind::Presentation, PICTURES[0]);
    let shapes = s.with(|e, _| e.slide().shapes.len());
    s.key("secondary-c");
    s.key("secondary-v");
    assert_eq!(s.with(|e, _| e.slide().shapes.len()), shapes + 1, "pasted");
    s.check_cmyk_pictures(1, "pptx: pasted");
}

/// T9: the file keeps the JPEG's own bytes: only what is shown is converted.
fn t09_bytes() {
    for (kind, ext) in SCREENS {
        let mut s = blank(kind, &format!("t9.{ext}"));
        insert(&mut s, kind, PICTURES[0]);
        let path = s.save_as(&format!("t9.{ext}"));
        let package = ibis_ooxml::Package::open(std::fs::read(&path).expect("the saved file")).expect("a package");
        let want = bytes(PICTURES[0]);
        let parts: Vec<String> = package.names().filter(|n| n.contains("/media/")).map(str::to_string).collect();
        assert!(parts.iter().any(|p| package.read(p).is_ok_and(|d| d[..] == want[..])), "{ext}: the JPEG is not among {parts:?}");
    }
}

/// T10: what is made again of the picture has the converter's colours: the bitmap of a diagram, and the picture a copy puts on the clipboard for other programs.
fn t10_made_again() {
    for name in PICTURES {
        let (made, converted) = crate::shell::shape_items::prepare_vsdx_bitmap(name, bytes(name)).expect("a bitmap");
        assert!(converted, "{name}: an RGB picture of it");
        quadrants_are(&image::load_from_memory(&made.bytes).expect("a picture").to_rgba8(), inks(), &format!("the diagram's {name}"));
    }
    let mut s = blank(Kind::Presentation, "t10.pptx");
    insert(&mut s, Kind::Presentation, PICTURES[0]);
    s.key("secondary-c");
    let copied = s.update(|_, _, cx| cx.read_from_clipboard()).expect("something copied");
    let picture = copied.entries().iter().find_map(|e| if let gpui_kit::ClipboardEntry::Image(i) = e { Some(i.bytes.to_vec()) } else { None }).expect("a picture on the clipboard");
    quadrants_are(&image::load_from_memory(&picture).expect("a picture").to_rgba8(), inks(), "the clipboard's");
}

/// T11: the picture of the report's size (8000 x 5000) is put in without being converted on the window's thread: a worker does it, at the size it is shown at.
fn t11_worker() {
    let here = std::thread::current().id();
    let mut s = blank(Kind::Presentation, "t11.pptx");
    ibis_office_render::preload::clear_decode_log();
    insert(&mut s, Kind::Presentation, "cmyk-450-large.jpg");
    let after = shown(&mut s);
    assert_eq!(wrong(&[], &after, "8000 x 5000"), None);
    let log: Vec<_> = ibis_office_render::preload::decode_log().into_iter().filter(|d| d.natural == Some((8000, 5000))).collect();
    assert!(!log.is_empty() && log.iter().all(|d| d.thread != here), "decoded on the window's thread: {log:?}");
    assert!(log.iter().all(|d| d.target.is_some_and(|(w, h)| w < 8000 && h < 5000)), "decoded at its own size: {log:?}");
}

/// T12: a JPEG cut short is refused or drawn as nothing on each screen; the program goes on.
fn t12_cut() {
    for (kind, ext) in SCREENS {
        for part in [2, 10, 50, 90] {
            let mut data = bytes(PICTURES[0]);
            data.truncate(data.len() * part / 100);
            let mut s = blank(kind, &format!("t12.{ext}"));
            match kind {
                Kind::Document => s.update(move |e, _, cx| e.doc_insert_picture(data, MediaFormat::Jpeg, cx)),
                Kind::Workbook => {
                    s.update(move |e, _, cx| e.insert_sheet_picture("cut.jpg", data, cx));
                }
                _ => {
                    s.update(move |e, _, cx| e.insert_picture("cut.jpg", data, cx));
                }
            }
            s.wait(100);
            s.picture();
        }
    }
}
