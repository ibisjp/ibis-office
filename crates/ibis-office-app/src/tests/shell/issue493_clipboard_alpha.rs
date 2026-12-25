// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #493 (`tasks/doc/test-design/issue-493.md`): a picture with transparent parts, copied from the three screens, is put on the clipboard for
//! other programs with its transparency: the picture's own transparent pixels stay transparent (not white), the half transparent ones half, the opaque
//! ones as they are; the space around shapes copied together is transparent too. The picture is made here (no file): 200 x 100, the left quarter
//! transparent, a stripe at half (alpha 128, blue), the right half opaque red.

use ibis_doc_model::{EmuRect, MediaFormat, Shape};
use ibis_formats::Kind;

use crate::docx::ext::*;
use crate::shell::scenario::Scenario;
use crate::xlsx::ext::*;

const SCREENS: [(Kind, &str); 3] = [(Kind::Document, "docx"), (Kind::Workbook, "xlsx"), (Kind::Presentation, "pptx")];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue493_t01_a_copied_picture_keeps_its_transparency_on_the_three_screens", t01_picture),
        ("shell::issue493_t02_shapes_copied_together_have_a_transparent_background", t02_together),
        ("shell::issue493_t03_a_cut_picture_keeps_its_transparency", t03_cut),
        ("shell::issue493_t04_copy_as_picture_of_a_sheet_s_picture_keeps_its_transparency", t04_copy_as_picture),
        ("shell::issue493_t05_ibisoffice_to_ibisoffice_keeps_the_transparency", t05_inside),
    ]
}

/// The picture: x < 50 transparent, 50 <= x < 100 blue at alpha 128, x >= 100 opaque red.
fn picture() -> Vec<u8> {
    let image = image::RgbaImage::from_fn(200, 100, |x, _| match x {
        0..50 => image::Rgba([0, 0, 0, 0]),
        50..100 => image::Rgba([0, 0, 255, 128]),
        _ => image::Rgba([255, 0, 0, 255]),
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

fn blank(kind: Kind, name: &str) -> Scenario {
    let dir = crate::test_support::private_dir(&format!("issue493_{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, ibis_formats::blank_file(kind).unwrap()).unwrap();
    let mut s = Scenario::open(path.to_str().unwrap());
    s.size(1400., 1000.);
    if kind == Kind::Document {
        s.key("cmd-end");
    }
    s
}

/// The picture put in and selected (in a document, the character of the inline picture selected).
fn insert(s: &mut Scenario, kind: Kind) {
    let data = picture();
    match kind {
        Kind::Document => {
            s.update(move |e, _, cx| e.doc_insert_picture(data, MediaFormat::Png, cx));
            s.key("shift-left");
        }
        Kind::Workbook => {
            s.update(move |e, _, cx| e.insert_sheet_picture("alpha.png", data, cx)).expect("a picture");
        }
        _ => {
            s.update(move |e, _, cx| e.insert_picture("alpha.png", data, cx)).expect("a picture");
        }
    }
    s.settle();
}

/// The picture other programs get: the clipboard's image entry, decoded.
fn clipboard_picture(s: &mut Scenario) -> Option<image::RgbaImage> {
    let copied = s.update(|_, _, cx| cx.read_from_clipboard())?;
    let bytes = copied.entries().iter().find_map(|e| if let gpui_kit::ClipboardEntry::Image(i) = e { Some(i.bytes.to_vec()) } else { None })?;
    Some(image::load_from_memory(&bytes).ok()?.to_rgba8())
}

/// What is wrong with `image` as the picture (scaled to any size): the middle of each band, away from its edges.
fn wrong_bands(image: &image::RgbaImage, what: &str) -> Option<String> {
    let (w, h) = image.dimensions();
    let at = |fx: f32| image.get_pixel(((w as f32 * fx) as u32).min(w - 1), h / 2).0;
    let (clear, half, red) = (at(0.125), at(0.375), at(0.75));
    let mut bad = Vec::new();
    if clear[3] > 8 {
        bad.push(format!("the transparent quarter is {clear:?}"));
    }
    if !(112..=144).contains(&half[3]) || half[2] < 200 {
        bad.push(format!("the half transparent stripe is {half:?}"));
    }
    if red[3] < 250 || red[0] < 240 || red[1] > 16 || red[2] > 16 {
        bad.push(format!("the opaque half is {red:?}"));
    }
    (!bad.is_empty()).then(|| format!("{what} ({w} x {h}): {}", bad.join("; ")))
}

/// T01 (R1, R3): the picture alone, copied with the keyboard on each of the three screens.
fn t01_picture() {
    let mut wrong = Vec::new();
    for (kind, ext) in SCREENS {
        let mut s = blank(kind, &format!("t1.{ext}"));
        insert(&mut s, kind);
        s.key("secondary-c");
        match clipboard_picture(&mut s) {
            None => wrong.push(format!("{ext}: no picture on the clipboard")),
            Some(image) => wrong.extend(wrong_bands(&image, ext)),
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T02 (R2): the picture and a text box without a fill, copied together (the picture of the shapes is drawn): the space the shapes do not cover is
/// transparent, and the picture's own transparent part too.
fn t02_together() {
    let mut s = blank(Kind::Presentation, "t2.pptx");
    insert(&mut s, Kind::Presentation);
    let shapes = s.with(|e, _| {
        let mut shapes: Vec<Shape> = e.slide().shapes.clone();
        let mut p = e.presentation().clone();
        let picture = shapes[0].frame;
        // A text box beside the picture, below it: the box around both has a corner neither covers.
        let mut text = Shape::text_box(p.new_shape_id(), EmuRect::new(picture.x + picture.width + 914_400, picture.y + picture.height + 914_400, 1_828_800, 457_200), "Text");
        text.text_body_mut().unwrap().style.font_size = 1800;
        shapes.push(text);
        shapes
    });
    assert!(s.update(move |e, _, cx| e.copy_office_shapes(&shapes, cx)));
    let image = clipboard_picture(&mut s).expect("a picture on the clipboard");
    let (w, h) = image.dimensions();
    let mut bad = Vec::new();
    // The bottom left and the top right corners: neither shape is there.
    for (x, y) in [(2, h - 3), (w - 3, 2)] {
        let p = image.get_pixel(x, y).0;
        if p[3] > 8 {
            bad.push(format!("({x}, {y}) is {p:?}"));
        }
    }
    // The picture's transparent quarter, at the top left of the box.
    let p = image.get_pixel(w / 40, h / 8).0;
    if p[3] > 8 {
        bad.push(format!("the picture's transparent part is {p:?}"));
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// T03 (R3): cut (secondary-x) puts the same picture on the clipboard as copy.
fn t03_cut() {
    let mut wrong = Vec::new();
    for (kind, ext) in SCREENS {
        let mut s = blank(kind, &format!("t3.{ext}"));
        insert(&mut s, kind);
        s.key("secondary-x");
        match clipboard_picture(&mut s) {
            None => wrong.push(format!("{ext}: no picture on the clipboard")),
            Some(image) => wrong.extend(wrong_bands(&image, ext)),
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T04 (R3): the sheet's 図としてコピー (copy as picture) of the picture: the picture's transparent part is transparent.
fn t04_copy_as_picture() {
    let mut s = blank(Kind::Workbook, "t4.xlsx");
    insert(&mut s, Kind::Workbook);
    // 図としてコピー (the command of the toolbar's and the context menu's item).
    s.menu("xlsx.copy-as-picture");
    s.settle();
    let image = clipboard_picture(&mut s).expect("a picture on the clipboard");
    let w = image.width();
    let p = image.get_pixel(w / 16, image.height() / 2).0;
    assert!(p[3] <= 8, "the transparent part is {p:?}");
}

/// T05 (R4, a guard): pasted back into ibisOffice (the issue: this kept the transparency), the picture's data is the PNG that was put in.
fn t05_inside() {
    let mut s = blank(Kind::Presentation, "t5.pptx");
    insert(&mut s, Kind::Presentation);
    s.key("secondary-c");
    s.key("secondary-v");
    s.settle();
    let pictures = s.with(|e, _| e.presentation().media.iter().filter(|m| m.format == MediaFormat::Png).count());
    assert!(pictures >= 1, "the PNG is there");
    let same = s.with(|e, _| e.presentation().media.iter().any(|m| m.data[..] == picture()[..]));
    assert!(same, "the pasted picture is the PNG as it was (with its transparency)");
}
