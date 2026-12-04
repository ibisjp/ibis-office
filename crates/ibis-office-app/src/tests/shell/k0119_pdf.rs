// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0119 T68 (the PDF's structure): one picture put on a slide at five angles (and mirrored) is one image in the PDF, not one a angle; the same picture with five different colour effects is
//! five (the colour is put on its pixels); and a picture with a negative crop (a transparent margin) is one image whose frame is the picture's, not an image of the margin. The PDF is
//! the vector export of the presentation (`crate::export`); the images are counted in its bytes (`/Subtype /Image`).
use ibis_doc_model::{Crop, EmuRect, MediaFormat, Picture, Shape, ShapeId, ShapeKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0119t68_one_picture_at_five_angles_is_one_image_in_the_pdf", angles_share_one_image as fn()),
        ("shell::k0119t68_five_colour_effects_are_five_images_in_the_pdf", colour_effects_are_one_image_each),
    ]
}

fn png() -> Vec<u8> {
    let image = image::RgbaImage::from_fn(120, 60, |x, y| if x < 60 { image::Rgba([220, 40, 40, 255]) } else if y < 30 { image::Rgba([40, 40, 220, 255]) } else { image::Rgba([40, 180, 220, 255]) });
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(image).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

/// The PDF of a presentation of the template's first slide with `pictures` (each: the angle in degrees, what is done to the picture) on it, and how many images the PDF holds.
fn images_in_pdf(pictures: &[(i32, bool, fn(&mut Picture))]) -> usize {
    use crate::export::{Format, Options, export};
    let root = crate::shell::scenario::repo_root();
    let mut presentation = ibis_formats::read(&std::fs::read(crate::shell::scenario::fixture("test/editing/pptx-plan.pptx")).unwrap()).expect("the template");
    let media = presentation.add_media(MediaFormat::Png, png());
    let ids: Vec<ShapeId> = pictures.iter().map(|_| presentation.new_shape_id()).collect();
    let slide = &mut presentation.slides[0];
    slide.shapes.clear();
    for (n, ((angle, flip, edit), id)) in pictures.iter().zip(ids).enumerate() {
        let mut picture = Picture::new(media);
        edit(&mut picture);
        slide.shapes.push(Shape {
            id,
            frame: EmuRect::new(600_000 + (n as i64 % 3) * 3_400_000, 600_000 + (n as i64 / 3) * 2_400_000, 3_000_000, 1_500_000),
            rotation: angle * 60_000,
            flip_h: *flip,
            flip_v: false,
            kind: ShapeKind::Picture(picture),
            floating: None,
        });
    }
    let out_dir = root.join("target").join(format!("k0119-pdf-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out_dir);
    std::fs::create_dir_all(&out_dir).unwrap();
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: "t68".into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some("t68.pptx".into()),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false, dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        handout_marks: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    let bytes = std::fs::read(out_dir.join("t68.pdf")).expect("the PDF");
    let _ = std::fs::remove_dir_all(&out_dir);
    let text = String::from_utf8_lossy(&bytes);
    text.matches("/Subtype /Image").count() + text.matches("/Subtype/Image").count()
}

/// The images the pictures add: the PDF of the slide with them less the PDF of the slide with none (the template's own pictures, its background, are in both).
fn images_added(pictures: &[(i32, bool, fn(&mut Picture))]) -> usize {
    images_in_pdf(pictures).saturating_sub(images_in_pdf(&[]))
}

fn angles_share_one_image() {
    let none: fn(&mut Picture) = |_| {};
    let one = images_added(&[(0, false, none)]);
    let five = images_added(&[(0, false, none), (15, false, none), (30, false, none), (45, true, none), (60, false, none)]);
    assert_eq!(one, 1, "one picture is one image");
    assert_eq!(five, one, "the same picture at five angles and mirrored is the same image ({five} images)");
    // A crop and a negative crop change what is cut, not the pixels: still the one image.
    let cropped = images_added(&[(0, false, none), (20, false, |p| p.crop = Crop { left: 20_000, top: 0, right: 0, bottom: 10_000 }), (0, false, |p| p.crop = Crop { left: -25_000, top: -25_000, right: -25_000, bottom: -25_000 })]);
    assert_eq!(cropped, one, "crops are clips of the one image ({cropped} images)");
}

fn colour_effects_are_one_image_each() {
    let none: fn(&mut Picture) = |_| {};
    let effects: [fn(&mut Picture); 4] = [
        |p| p.effects.grayscale = true,
        |p| p.effects.saturation = Some(150_000),
        |p| p.duotone = Some((ibis_doc_model::Rgb(0x0000ff), ibis_doc_model::Rgb(0xffff00))),
        |p| p.effects.change = Some((ibis_doc_model::Rgb(0xdc2828), ibis_doc_model::Rgb(0x00aa00))),
    ];
    let mut all = vec![(0, false, none)];
    all.extend(effects.iter().map(|e| (0, false, *e)));
    let n = images_added(&all);
    assert_eq!(n, 5, "the plain picture and four colour effects are five images (the colours are put on the pixels): {n}");
}
