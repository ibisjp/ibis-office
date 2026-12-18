// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0119 T68 (the PDF's structure): one picture put on a slide at five angles (and mirrored) is one image in the PDF, not one a angle; the same picture with five different colour effects is
//! five (the colour is put on its pixels); and a picture with a negative crop (a transparent margin) is one image whose frame is the picture's, not an image of the margin. The PDF is
//! the vector export of the presentation (`crate::export`); the images are counted in its bytes (`/Subtype /Image`).
//! T67, T70, T73 and T74: the PDF's pages drawn by pdftoppm, against the SVG way's PDF (M6) and PowerPoint's PDF (M8, `test/fixtures/pptx-truth/k0119`).
use ibis_doc_model::{Crop, EmuRect, MediaFormat, Picture, Shape, ShapeId, ShapeKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0119t68_one_picture_at_five_angles_is_one_image_in_the_pdf", angles_share_one_image as fn()),
        ("shell::k0119t68_five_colour_effects_are_five_images_in_the_pdf", colour_effects_are_one_image_each),
        ("shell::k0119t_67_exported_pdf_pixels_equal_the_baseline", exported_pdf_pixels_equal_the_baseline),
        // A document's pictures were not made ahead by the export (only the slides' shapes were): a picture drawn by the SVG way (a GIF, which the GPU does not turn) was
        // the grey box of a picture being read in the PDF.
        ("shell::k0119t_67b_a_document_picture_made_by_the_svg_way_is_in_the_pdf", svg_way_picture_in_a_document_pdf),
        ("shell::k0119t_70_pdf_negative_crop", pdf_negative_crop),
        ("shell::k0119t_73_turn_flip_vs_office", turn_flip_vs_office),
        ("shell::k0119t_74_crop_vs_office", crop_vs_office),
        ("shell::k0192_crop_the_pdf_holds_only_the_pixels_that_show", the_pdf_holds_only_the_pixels_that_show),
        ("shell::k0192_crop_many_crops_of_a_picture_do_not_make_a_huge_pdf", many_crops_of_a_picture),
        ("shell::k0192_crop_the_screen_has_no_colour_from_outside_the_crop", the_screen_has_no_colour_from_outside),
    ]
}

/// Run with `--ignored`: writes the files PowerPoint makes the PDFs of T73 and T74 from (`target/k0119/office`, to be copied to `test/fixtures/pptx-truth/k0119`).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0119t_73_74_write_the_files_for_powerpoint", write_office_files as fn())]
}

fn png() -> Vec<u8> {
    let image = image::RgbaImage::from_fn(120, 60, |x, y| if x < 60 { image::Rgba([220, 40, 40, 255]) } else if y < 30 { image::Rgba([40, 40, 220, 255]) } else { image::Rgba([40, 180, 220, 255]) });
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(image).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

/// How many images the PDF of the pictures of `png` holds (`pdf_of_pictures`).
fn images_in_pdf(pictures: &[(i32, bool, fn(&mut Picture))]) -> usize {
    image_sizes(&pdf_of_pictures(png(), pictures)).len()
}

/// The width and height of each image in a PDF's bytes, in order.
fn image_sizes(pdf: &[u8]) -> Vec<(u32, u32)> {
    let text = String::from_utf8_lossy(pdf);
    let mut out = Vec::new();
    for object in text.split("endobj") {
        let head = object.split("stream").next().unwrap_or_default();
        if !(head.contains("/Subtype /Image") || head.contains("/Subtype/Image")) {
            continue;
        }
        let number = |key: &str| head.split(key).nth(1).and_then(|t| t.trim_start().split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse().ok()).unwrap_or(0);
        out.push((number("/Width"), number("/Height")));
    }
    out
}

/// The PDF of a presentation of the template's first slide with `pictures` of the file `png` (each: the angle in degrees, what is done to the picture) on it.
fn pdf_of_pictures<F: Fn(&mut Picture)>(png: Vec<u8>, pictures: &[(i32, bool, F)]) -> Vec<u8> {
    use crate::export::{Format, Options, export};
    let root = crate::shell::scenario::repo_root();
    let mut presentation = ibis_formats::read(&std::fs::read(crate::shell::scenario::fixture("test/editing/pptx-plan.pptx")).unwrap()).expect("the template");
    let media = presentation.add_media(MediaFormat::Png, png);
    let ids: Vec<ShapeId> = pictures.iter().map(|_| presentation.new_shape_id()).collect();
    let slide = &mut presentation.slides[0];
    slide.shapes.clear();
    for (n, ((angle, flip, edit), id)) in pictures.iter().zip(ids).enumerate() {
        let mut picture = Picture::new(media);
        edit(&mut picture);
        slide.shapes.push(Shape {
            id,
            // (A picture off the slide is not in the PDF: many are small.)
            frame: match pictures.len() {
                0..=6 => EmuRect::new(600_000 + (n as i64 % 3) * 3_400_000, 600_000 + (n as i64 / 3) * 2_400_000, 3_000_000, 1_500_000),
                _ => EmuRect::new(600_000 + (n as i64 % 6) * 1_800_000, 600_000 + (n as i64 / 6) * 1_400_000, 1_500_000, 750_000),
            },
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
        pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    };
    export(presentation, &options).expect("the PDF");
    let bytes = std::fs::read(out_dir.join("t68.pdf")).expect("the PDF");
    let _ = std::fs::remove_dir_all(&out_dir);
    bytes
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
    // A negative crop changes where the picture is, not the pixels: still the one image. A crop has its own pixels, as PowerPoint's and Word's PDFs have them (K0192; the page of
    // each crop of `t74.pdf` has a picture of its size: 400 x 200 cropped by a fifth at the left is 320 x 200).
    let crop: fn(&mut Picture) = |p| p.crop = Crop { left: 20_000, top: 0, right: 0, bottom: 10_000 };
    let cropped = images_added(&[(0, false, none), (20, false, crop), (0, true, crop), (0, false, |p| p.crop = Crop { left: -25_000, top: -25_000, right: -25_000, bottom: -25_000 })]);
    assert_eq!(cropped, 2, "the picture and its crop ({cropped} images)");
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

// ---- T67, T70, T73, T74: the exported PDF's pixels (pdftoppm), against the SVG way's PDF (M6) and PowerPoint's PDF (M8) ----

/// The dots per inch the pages are drawn at (a 13.33 x 7.5 inch slide is 1280 x 720 pixels).
const DPI: u32 = 96;

/// A channel differs by more than this: a pixel that is not the same colour (as `k0119_screens`).
const DIFFER: u32 = 48;

fn have_pdftoppm() -> bool {
    std::process::Command::new("pdftoppm").arg("-v").output().is_ok()
}

/// The pages of `pdf` drawn by pdftoppm at `DPI`.
fn pages(pdf: &std::path::Path) -> Vec<image::RgbImage> {
    pages_at(pdf, DPI)
}

fn pages_at(pdf: &std::path::Path, dpi: u32) -> Vec<image::RgbImage> {
    let dir = pdf.with_extension("pages");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ok = std::process::Command::new("pdftoppm").args(["-r", &dpi.to_string(), "-png"]).arg(pdf).arg(dir.join("p")).status().expect("pdftoppm").success();
    assert!(ok, "pdftoppm drew {}", pdf.display());
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "png")).collect();
    files.sort();
    files.iter().map(|p| image::open(p).unwrap().to_rgb8()).collect()
}

fn pdf_options(out_dir: std::path::PathBuf, file_name: &str) -> crate::export::Options {
    crate::export::Options {
        format: crate::export::Format::Pdf,
        out_dir,
        name: "k0119".into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some(file_name.into()),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None, handout_marks: Default::default(), markup_view: Default::default(),
    }
}

/// Our PDF of `presentation` (read from a file named `file_name`), drawn by the GPU's way or, `svg`, by the SVG way (M6): the file.
fn our_pdf(presentation: ibis_doc_model::Presentation, file_name: &str, svg: bool, tag: &str) -> std::path::PathBuf {
    let dir = crate::test_support::private_dir(&format!("k0119-pdf-{tag}-{}", if svg { "svg" } else { "gpu" }));
    crate::export::EXPORT_FORCE_DERIVED.with(|on| on.set(svg));
    let done = crate::export::export(presentation, &pdf_options(dir.clone(), file_name));
    crate::export::EXPORT_FORCE_DERIVED.with(|on| on.set(false));
    done.unwrap_or_else(|e| panic!("{tag}: the PDF: {e}"));
    dir.join("k0119.pdf")
}

/// How two pages differ: the pixels with a channel more than `DIFFER` apart, those of them more than 2 pixels from any edge (a pixel with a neighbour more than `DIFFER`
/// apart) of either page (where the two ways smooth or sample an edge differently, a picture's or its colours' boundary, they may differ), and the most a channel differs.
#[derive(Clone, Copy, Debug, Default)]
struct Diff {
    differing: usize,
    off_edge: usize,
    max: u32,
}

fn far(p: &image::Rgb<u8>, q: &image::Rgb<u8>) -> u32 {
    (0..3).map(|i| (p[i] as i32 - q[i] as i32).unsigned_abs()).max().unwrap_or(0)
}

fn diff(a: &image::RgbImage, b: &image::RgbImage) -> Diff {
    let (w, h) = (a.width().min(b.width()), a.height().min(b.height()));
    let at = |x: u32, y: u32| (y * w + x) as usize;
    let mut edge = vec![false; (w * h) as usize];
    for page in [a, b] {
        for y in 0..h {
            for x in 0..w {
                let p = page.get_pixel(x, y);
                if x + 1 < w && far(p, page.get_pixel(x + 1, y)) > DIFFER {
                    edge[at(x, y)] = true;
                    edge[at(x + 1, y)] = true;
                }
                if y + 1 < h && far(p, page.get_pixel(x, y + 1)) > DIFFER {
                    edge[at(x, y)] = true;
                    edge[at(x, y + 1)] = true;
                }
            }
        }
    }
    let mut near = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            if edge[at(x, y)] {
                for ny in y.saturating_sub(2)..(y + 3).min(h) {
                    for nx in x.saturating_sub(2)..(x + 3).min(w) {
                        near[at(nx, ny)] = true;
                    }
                }
            }
        }
    }
    let mut out = Diff::default();
    for y in 0..h {
        for x in 0..w {
            let d = far(a.get_pixel(x, y), b.get_pixel(x, y));
            out.max = out.max.max(d);
            if d > DIFFER {
                out.differing += 1;
                if !near[at(x, y)] {
                    out.off_edge += 1;
                }
            }
        }
    }
    out
}

/// The box (left, top, right, bottom; pixels, the right and bottom past the last) of the page's pixels of the picture's colours (saturated: the page, its margin, the text
/// and grey are not).
fn picture_box(page: &image::RgbImage) -> Option<(u32, u32, u32, u32)> {
    let mut b: Option<(u32, u32, u32, u32)> = None;
    for (x, y, p) in page.enumerate_pixels() {
        let (hi, lo) = (p.0.iter().max().copied().unwrap_or(0), p.0.iter().min().copied().unwrap_or(0));
        if hi as i32 - lo as i32 > 100 {
            b = Some(b.map_or((x, y, x + 1, y + 1), |(l, t, r, bt)| (l.min(x), t.min(y), r.max(x + 1), bt.max(y + 1))));
        }
    }
    b
}

/// The grey box drawn where a picture is being read (`body_picture::reading`), as pdftoppm draws it.
const READING_GREY: image::Rgb<u8> = image::Rgb([200, 200, 200]);

/// The box (as `picture_box`) of the page's ink: the pixels more than `DIFFER` from white in a channel (a picture in grey too), but the grey of a picture being read.
fn ink_box(page: &image::RgbImage) -> Option<(u32, u32, u32, u32)> {
    let mut b: Option<(u32, u32, u32, u32)> = None;
    for (x, y, p) in page.enumerate_pixels() {
        if far(p, &image::Rgb([255, 255, 255])) > DIFFER && far(p, &READING_GREY) > 2 {
            b = Some(b.map_or((x, y, x + 1, y + 1), |(l, t, r, bt)| (l.min(x), t.min(y), r.max(x + 1), bt.max(y + 1))));
        }
    }
    b
}

/// The picture of T67 to T74: 400 x 200, the left half red, the right half blue over cyan, and a yellow square in its top left corner (a mirror or a turn moves it): no white
/// and no grey, so its pixels are told from the page's.
fn office_png() -> Vec<u8> {
    let image = image::RgbaImage::from_fn(400, 200, |x, y| {
        if x < 40 && y < 40 {
            image::Rgba([230, 200, 20, 255])
        } else if x < 200 {
            image::Rgba([220, 40, 40, 255])
        } else if y < 100 {
            image::Rgba([40, 40, 220, 255])
        } else {
            image::Rgba([40, 180, 220, 255])
        }
    });
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(image).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

/// One slide of the files for PowerPoint: the picture turned (60 000ths of a degree), mirrored and cropped (1 000ths of a percent).
struct Case {
    name: String,
    rotation: i32,
    flip_h: bool,
    flip_v: bool,
    crop: Crop,
}

/// T73: the angles of T1 (0, 1, 45, 90, 180, 270, 330, 359.99, 360, 720 and -30 degrees) each with no mirror, a mirror left to right, upside down and both.
fn t73_cases() -> Vec<Case> {
    let angles = [("0", 0), ("1", 60_000), ("45", 2_700_000), ("90", 5_400_000), ("180", 10_800_000), ("270", 16_200_000), ("330", 19_800_000), ("359.99", 21_599_400), ("360", 21_600_000), ("720", 43_200_000), ("-30", -1_800_000)];
    let flips = [("", false, false), (" flipH", true, false), (" flipV", false, true), (" flipH flipV", true, true)];
    angles.iter().flat_map(|(a, rotation)| flips.iter().map(move |(f, flip_h, flip_v)| Case { name: format!("rot {a}{f}"), rotation: *rotation, flip_h: *flip_h, flip_v: *flip_v, crop: Crop::default() })).collect()
}

/// T74: crops positive, negative (a transparent margin) and mixed, one side and four, and two of them turned and mirrored.
fn t74_cases() -> Vec<Case> {
    let crop = |left, top, right, bottom| Crop { left, top, right, bottom };
    let mut out: Vec<Case> = [
        ("none", crop(0, 0, 0, 0)),
        ("left 20", crop(20_000, 0, 0, 0)),
        ("top 20", crop(0, 20_000, 0, 0)),
        ("right 20", crop(0, 0, 20_000, 0)),
        ("bottom 20", crop(0, 0, 0, 20_000)),
        ("four 10", crop(10_000, 10_000, 10_000, 10_000)),
        ("left 45 right 45", crop(45_000, 0, 45_000, 0)),
        ("left -20", crop(-20_000, 0, 0, 0)),
        ("top -20", crop(0, -20_000, 0, 0)),
        ("right -20", crop(0, 0, -20_000, 0)),
        ("bottom -20", crop(0, 0, 0, -20_000)),
        ("four -25", crop(-25_000, -25_000, -25_000, -25_000)),
        ("left -100", crop(-100_000, 0, 0, 0)),
        ("left 20 right -20", crop(20_000, 0, -20_000, 0)),
        ("top -30 bottom 10", crop(0, -30_000, 0, 10_000)),
        ("mixed four", crop(-10_000, 15_000, 25_000, -5_000)),
    ]
    .into_iter()
    .map(|(name, crop)| Case { name: name.into(), rotation: 0, flip_h: false, flip_v: false, crop })
    .collect();
    out.push(Case { name: "four -25 rot 30 flipH".into(), rotation: 1_800_000, flip_h: true, flip_v: false, crop: crop(-25_000, -25_000, -25_000, -25_000) });
    out.push(Case { name: "mixed four rot 120 flipV".into(), rotation: 7_200_000, flip_h: false, flip_v: true, crop: crop(-10_000, 15_000, 25_000, -5_000) });
    out
}

/// The picture's frame on each slide: 3 000 000 x 1 500 000 EMU (the picture's 2 : 1) in the middle of the 16 : 9 slide.
const OFFICE_FRAME: ibis_doc_model::EmuRect = ibis_doc_model::EmuRect { x: 4_596_000, y: 2_679_000, width: 3_000_000, height: 1_500_000 };

/// The file for PowerPoint: the plan's first slide's layout, one white slide (the layout's shapes hidden) a case with the picture, its name in the slide's name.
fn office_file(cases: &[Case]) -> Vec<u8> {
    let opened = ibis_formats::open(std::fs::read(crate::shell::scenario::fixture("test/editing/pptx-plan.pptx")).unwrap()).expect("the template");
    let mut presentation = opened.presentation.clone();
    let media = presentation.add_media(MediaFormat::Png, office_png());
    let layout = presentation.slides[0].layout.and_then(|id| presentation.layouts.iter().find(|l| l.id == id)).cloned().expect("the first slide's layout");
    let mut slides = Vec::new();
    for case in cases {
        let id = presentation.new_slide_id();
        let shape_id = presentation.new_shape_id();
        let mut picture = Picture::new(media);
        picture.crop = case.crop;
        let mut slide = ibis_doc_model::Slide { hide_backdrop: true, ..ibis_doc_model::Slide::from_layout(id, &layout) };
        slide.shapes.push(Shape { id: shape_id, frame: OFFICE_FRAME, rotation: case.rotation, flip_h: case.flip_h, flip_v: case.flip_v, kind: ShapeKind::Picture(picture), floating: None });
        slide.shape_names.insert(shape_id, case.name.clone());
        slides.push(slide);
    }
    presentation.slides = slides;
    opened.source.save(&presentation, ibis_formats::SaveOptions::default()).expect("saved")
}

/// Where the files for PowerPoint and PowerPoint's PDFs of them are kept.
fn office_dir() -> std::path::PathBuf {
    crate::shell::scenario::repo_root().join("test/fixtures/pptx-truth/k0119")
}

/// Writes `t73.pptx` and `t74.pptx` for PowerPoint to `target/k0119/office` (run with `--ignored`; a test does not change the tree's test files): they are copied to
/// `test/fixtures/pptx-truth/k0119` and PowerPoint's PDFs made of them there (`scripts/corpus/office_truth_win.ps1 -Format pptx -InDir test/fixtures/pptx-truth/k0119
/// -OutDir test/fixtures/pptx-truth/k0119` on a Windows PC with PowerPoint).
fn write_office_files() {
    let dir = crate::shell::scenario::repo_root().join("target/k0119/office");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, cases) in [("t73", t73_cases()), ("t74", t74_cases())] {
        let bytes = office_file(&cases);
        let back = ibis_formats::read(&bytes).expect("read back");
        assert_eq!(back.slides.len(), cases.len(), "{name}: a slide a case");
        std::fs::write(dir.join(format!("{name}.pptx")), bytes).unwrap();
    }
}

/// The pages of PowerPoint's PDF of `name` and of ours of the same file, by the GPU's way and by the SVG way; `None` where pdftoppm or the files are not there.
fn office_and_ours(name: &str, cases: usize) -> Option<(Vec<image::RgbImage>, Vec<image::RgbImage>, Vec<image::RgbImage>)> {
    let dir = office_dir();
    if !have_pdftoppm() || !dir.join(format!("{name}.pdf")).exists() {
        eprintln!("{name}: no pdftoppm or no PowerPoint PDF: not run");
        return None;
    }
    let bytes = std::fs::read(dir.join(format!("{name}.pptx"))).unwrap();
    let office_copy = crate::test_support::private_dir(&format!("k0119-office-{name}")).join("office.pdf");
    std::fs::copy(dir.join(format!("{name}.pdf")), &office_copy).unwrap();
    let office = pages(&office_copy);
    let gpu = pages(&our_pdf(ibis_formats::read(&bytes).unwrap(), &format!("{name}.pptx"), false, name));
    let svg = pages(&our_pdf(ibis_formats::read(&bytes).unwrap(), &format!("{name}.pptx"), true, name));
    assert_eq!(office.len(), cases, "{name}: PowerPoint's pages");
    assert_eq!(gpu.len(), cases, "{name}: our pages");
    assert_eq!(svg.len(), cases, "{name}: our pages by the SVG way");
    Some((office, gpu, svg))
}

fn write_table(name: &str, table: &str) {
    let dir = crate::shell::scenario::repo_root().join("target/k0119");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(name), table).unwrap();
}

/// Each case's page against PowerPoint's: the GPU's way differs from PowerPoint's no more than the SVG way did (the way before the GPU took it), but on the edges (`off_edge`
/// is the gate: the two ways' pictures are sampled differently on their edges), and the picture is where PowerPoint puts it (its box, to 1 pixel at 96 dpi). The table is
/// `target/k0119/<table>`.
fn vs_office(name: &str, cases: &[Case], table: &str) {
    let Some((office, gpu, svg)) = office_and_ours(name, cases.len()) else { return };
    let mut report = String::from("case\tgpu differing\tgpu off edge\tgpu max\tsvg differing\tsvg off edge\tsvg max\tpowerpoint box\tgpu box\tsvg box\n");
    let mut bad = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let (g, s) = (diff(&office[i], &gpu[i]), diff(&office[i], &svg[i]));
        let (ob, gb, sb) = (picture_box(&office[i]), picture_box(&gpu[i]), picture_box(&svg[i]));
        report.push_str(&format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{ob:?}\t{gb:?}\t{sb:?}\n", case.name, g.differing, g.off_edge, g.max, s.differing, s.off_edge, s.max));
        if g.off_edge > s.off_edge {
            bad.push(format!("{}: the GPU's way differs from PowerPoint in {} pixels off the edges, the SVG way in {}", case.name, g.off_edge, s.off_edge));
        }
        let near = |a: Option<(u32, u32, u32, u32)>, b: Option<(u32, u32, u32, u32)>| match (a, b) {
            (Some(a), Some(b)) => [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)].iter().all(|(p, q)| p.abs_diff(*q) <= 1),
            _ => false,
        };
        if !near(ob, gb) {
            bad.push(format!("{}: the picture is at {gb:?}, PowerPoint's at {ob:?}", case.name));
        }
    }
    write_table(table, &report);
    assert!(bad.is_empty(), "{name}:\n{}", bad.join("\n"));
}

/// K0119 T73: the picture turned at every angle of T1 and mirrored every way, written to PDF by us and by PowerPoint (`test/fixtures/pptx-truth/k0119/t73.*`).
fn turn_flip_vs_office() {
    vs_office("t73", &t73_cases(), "t73-pptx.tsv");
}

/// K0119 T74: the picture cropped (positive, negative: a transparent margin, mixed; one side and four; two turned and mirrored), written to PDF by us and by PowerPoint
/// (`test/fixtures/pptx-truth/k0119/t74.*`).
fn crop_vs_office() {
    vs_office("t74", &t74_cases(), "t74-pptx.tsv");
}

/// T67's pictures (a representative of each thing of T1): (name, what is given).
type Look = fn(&mut ibis_doc_model::PictureLook);
fn t67_looks() -> Vec<(&'static str, Look)> {
    vec![
        ("plain", |_| {}),
        ("rot 30", |l| l.rotation = 1_800_000),
        ("rot 120 flipH", |l| (l.rotation, l.flip_h) = (7_200_000, true)),
        ("flipV", |l| l.flip_v = true),
        ("crop", |l| l.crop = Crop { left: 20_000, top: 10_000, right: 10_000, bottom: 25_000 }),
        ("negative crop", |l| l.crop = Crop { left: -20_000, top: -20_000, right: -20_000, bottom: -20_000 }),
        ("mixed crop rot 45", |l| (l.crop, l.rotation) = (Crop { left: 20_000, top: 0, right: -20_000, bottom: 0 }, 2_700_000)),
        ("grey", |l| l.effects.grayscale = true),
        ("duotone", |l| l.duotone = Some((ibis_doc_model::Rgb(0x0000ff), ibis_doc_model::Rgb(0xffff00)))),
        ("bright", |l| l.luminance = Some((20_000, 0))),
        ("ellipse rot 30", |l| (l.geometry, l.rotation) = (Some(ibis_doc_model::Geometry::Ellipse), 1_800_000)),
        ("ellipse crop", |l| (l.geometry, l.crop) = (Some(ibis_doc_model::Geometry::Ellipse), Crop { left: 30_000, top: 0, right: 10_000, bottom: 20_000 })),
        ("grey rot 60 crop", |l| (l.effects.grayscale, l.rotation, l.crop) = (true, 3_600_000, Crop { left: 10_000, top: 10_000, right: 0, bottom: 0 })),
    ]
}

/// A new file of `kind` with the picture put in as the screen puts one in and given `look`, saved: the file.
fn file_with_look(kind: ibis_formats::Kind, ext: &str, look: Look, tag: &str) -> std::path::PathBuf {
    file_with_picture(kind, ext, (office_png(), MediaFormat::Png), look, tag)
}

/// `file_with_look` with the picture `picture` (its bytes and format).
fn file_with_picture(kind: ibis_formats::Kind, ext: &str, picture: (Vec<u8>, MediaFormat), look: Look, tag: &str) -> std::path::PathBuf {
    use crate::shell::scenario::Scenario;
    let mut s = Scenario::start_view();
    s.size(1200., 900.);
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    s.settle();
    let mut wanted = ibis_doc_model::PictureLook::default();
    look(&mut wanted);
    if kind == ibis_formats::Kind::Document {
        use crate::docx::ext::*;
        use crate::docx::scenarios::DocSteps;
        use ibis_doc_model::{FlowCommand, FlowPos};
        let p = s.paragraph(0).0;
        let at = FlowPos::new(p, 0);
        s.update(move |e, _, cx| {
            e.set_caret(at, false, cx);
            e.doc_insert_picture(picture.0, picture.1, cx);
            e.run_flow(vec![FlowCommand::SetPictureSize { at, size: ibis_doc_model::EmuSize::new(2_400_000, 1_200_000) }, FlowCommand::SetPictureLook { at, look: wanted }], cx);
            e.set_selection(Vec::new());
        });
    } else {
        s.update(move |e, _, cx| {
            let name = if picture.1 == MediaFormat::Gif { "k0119-t67.gif" } else { "k0119-t67.png" };
            let id = e.insert_picture(name, picture.0, cx).expect("the picture goes in");
            let slide = e.current_slide;
            let mut shape = e.slide().shape(id).unwrap().clone();
            shape.frame = EmuRect::new(1_000_000, 1_000_000, 2_400_000, 1_200_000);
            (shape.rotation, shape.flip_h, shape.flip_v) = (wanted.rotation, wanted.flip_h, wanted.flip_v);
            if let ShapeKind::Picture(p) = &mut shape.kind {
                p.crop = wanted.crop;
                p.luminance = wanted.luminance;
                p.duotone = wanted.duotone;
                p.effects = wanted.effects.clone();
                p.geometry = wanted.geometry.clone();
            }
            let index = e.slide().shapes.len() - 1;
            e.run(vec![ibis_doc_model::Command::DeleteShape { slide, shapes: vec![id], with_attached: false }, ibis_doc_model::Command::InsertShape { slide, shapes: vec![(index, shape)] }], cx);
            e.set_selection(Vec::new());
        });
    }
    s.settle();
    let path = crate::test_support::private_dir(&format!("k0119-t67-file-{tag}")).join(format!("t67.{ext}"));
    s.save_as(&path.display().to_string())
}

/// K0119 T67: a representative of each thing given to a picture (a turn, a mirror, a crop, a negative crop, a colour, a shape, together) on each of the three screens, written
/// to PDF: its pages drawn by the GPU's way are the SVG way's (M6, the way before the GPU took them) but on the edges (no pixel more than 2 pixels from an edge differs by
/// more than 48), neither is the grey of a picture being read, and the picture is in the same place (its ink's box, to 2 pixels). The table is `target/k0119/t67.tsv`.
fn exported_pdf_pixels_equal_the_baseline() {
    if !have_pdftoppm() {
        eprintln!("T67: no pdftoppm: not run");
        return;
    }
    let mut report = String::from("kind\tcase\tpages\tdiffering\toff edge\tmax\tgpu box\tsvg box\n");
    let mut bad = Vec::new();
    for (kind, ext) in [(ibis_formats::Kind::Presentation, "pptx"), (ibis_formats::Kind::Workbook, "xlsx"), (ibis_formats::Kind::Document, "docx")] {
        for (n, (name, look)) in t67_looks().into_iter().enumerate() {
            let tag = format!("t67-{ext}-{n}");
            let file = file_with_look(kind, ext, look, &tag);
            let bytes = std::fs::read(&file).unwrap();
            let gpu = pages(&our_pdf(ibis_formats::read(&bytes).unwrap(), &format!("t67.{ext}"), false, &tag));
            let svg = pages(&our_pdf(ibis_formats::read(&bytes).unwrap(), &format!("t67.{ext}"), true, &tag));
            if gpu.len() != svg.len() || gpu.is_empty() {
                bad.push(format!("{ext} {name}: {} pages by the GPU's way, {} by the SVG way", gpu.len(), svg.len()));
                continue;
            }
            let d = diff(&svg[0], &gpu[0]);
            let (gb, sb) = (ink_box(&gpu[0]), ink_box(&svg[0]));
            for (way, page) in [("GPU's", &gpu[0]), ("SVG", &svg[0])] {
                let grey = page.pixels().filter(|p| far(p, &READING_GREY) <= 2).count();
                if grey > 100 {
                    bad.push(format!("{ext} {name}: the {way} way's page has {grey} pixels of the grey of a picture being read"));
                }
            }
            report.push_str(&format!("{ext}\t{name}\t{}\t{}\t{}\t{}\t{gb:?}\t{sb:?}\n", gpu.len(), d.differing, d.off_edge, d.max));
            if d.off_edge > 0 {
                bad.push(format!("{ext} {name}: {} pixels differ off the edges ({} in all)", d.off_edge, d.differing));
            }
            let same_place = match (gb, sb) {
                (Some(a), Some(b)) => [(a.0, b.0), (a.1, b.1), (a.2, b.2), (a.3, b.3)].iter().all(|(p, q)| p.abs_diff(*q) <= 2),
                _ => false,
            };
            if !same_place {
                bad.push(format!("{ext} {name}: the picture is at {gb:?} by the GPU's way, {sb:?} by the SVG way"));
            }
        }
    }
    write_table("t67.tsv", &report);
    assert!(bad.is_empty(), "T67:\n{}", bad.join("\n"));
}

/// K0119 T70: a picture with a negative crop (25 % on every side: a transparent margin) on a slide with a green background, written to PDF, by the GPU's way and by the SVG
/// way: the margin shows the background (green, not white nor the picture), the picture is the frame's middle part (its box is the frame less a sixth of it on each side, to
/// 2 pixels), and it is the one image of the picture (T68). Upright and turned 30 degrees (the margin turns with it: the frame's corners are green).
fn pdf_negative_crop() {
    if !have_pdftoppm() {
        eprintln!("T70: no pdftoppm: not run");
        return;
    }
    let green = image::Rgb([0u8, 160, 0]);
    for (rotation, turned) in [(0, "upright"), (1_800_000, "turned 30")] {
        let opened = ibis_formats::open(std::fs::read(crate::shell::scenario::fixture("test/editing/pptx-plan.pptx")).unwrap()).expect("the template");
        let mut presentation = opened.presentation.clone();
        let media = presentation.add_media(MediaFormat::Png, office_png());
        let (id, shape_id) = (presentation.new_slide_id(), presentation.new_shape_id());
        let mut picture = Picture::new(media);
        picture.crop = Crop { left: -25_000, top: -25_000, right: -25_000, bottom: -25_000 };
        let mut slide = ibis_doc_model::Slide { layout: presentation.slides[0].layout, hide_backdrop: true, background: ibis_doc_model::Fill::Solid(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb(0x00a000))), ..ibis_doc_model::Slide::new(id) };
        slide.shapes.push(Shape { id: shape_id, frame: OFFICE_FRAME, rotation, flip_h: false, flip_v: false, kind: ShapeKind::Picture(picture), floating: None });
        presentation.slides = vec![slide];
        let px = |emu: i64| emu as f64 * DPI as f64 / 914_400.0;
        let (fx, fy, fw, fh) = (px(OFFICE_FRAME.x), px(OFFICE_FRAME.y), px(OFFICE_FRAME.width), px(OFFICE_FRAME.height));
        for svg in [false, true] {
            let way = if svg { "the SVG way" } else { "the GPU's way" };
            let tag = format!("t70-{rotation}");
            let pdf = our_pdf(presentation.clone(), "t70.pptx", svg, &tag);
            let text = String::from_utf8_lossy(&std::fs::read(&pdf).unwrap()).to_string();
            let images = text.matches("/Subtype /Image").count() + text.matches("/Subtype/Image").count();
            let page = &pages(&pdf)[0];
            // The frame's centre and its corners (a twelfth of the frame in from them, in the margin), turned about the centre.
            let (cx, cy) = (fx + fw / 2.0, fy + fh / 2.0);
            let (sin, cos) = (rotation as f64 / 60_000.0).to_radians().sin_cos();
            let turn = |dx: f64, dy: f64| ((cx + dx * cos - dy * sin).round() as u32, (cy + dx * sin + dy * cos).round() as u32);
            let margin: Vec<_> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].iter().map(|(sx, sy)| turn(sx * (fw / 2.0 - fw / 12.0), sy * (fh / 2.0 - fh / 12.0))).collect();
            for (x, y) in &margin {
                let p = page.get_pixel(*x, *y);
                assert!(far(p, &green) <= 8, "T70 {turned}, {way}: the margin at {x},{y} is {p:?}, not the background's green");
            }
            // The middle shows the picture (the frame's middle is the picture's: blue or red where its halves meet).
            let (x, y) = turn(-fw / 8.0, 0.0);
            assert!(far(page.get_pixel(x, y), &image::Rgb([220, 40, 40])) <= 24, "T70 {turned}, {way}: the picture's red at {x},{y} is {:?}", page.get_pixel(x, y));
            if rotation == 0 {
                // the picture (not green: saturated but for the background) is the frame less a sixth of it on each side
                let mut b: Option<(u32, u32, u32, u32)> = None;
                for (x, y, p) in page.enumerate_pixels() {
                    if far(p, &green) > 60 && p.0.iter().max().unwrap() - p.0.iter().min().unwrap() > 100 {
                        b = Some(b.map_or((x, y, x + 1, y + 1), |(l, t, r, bt)| (l.min(x), t.min(y), r.max(x + 1), bt.max(y + 1))));
                    }
                }
                let want = ((fx + fw / 6.0).round() as u32, (fy + fh / 6.0).round() as u32, (fx + fw * 5.0 / 6.0).round() as u32, (fy + fh * 5.0 / 6.0).round() as u32);
                let b = b.expect("the picture is drawn");
                assert!([(b.0, want.0), (b.1, want.1), (b.2, want.2), (b.3, want.3)].iter().all(|(p, q)| p.abs_diff(*q) <= 2), "T70 {way}: the picture is at {b:?}, the frame's middle {want:?}");
            }
            eprintln!("T70 {turned}, {way}: {images} images in the PDF");
            if !svg {
                // The GPU's way: the picture is put once, its own pixels (the margin is not an image of the picture made bigger); the template's background picture is not drawn (hidden).
                assert!(images <= 1, "T70 {turned}: {images} images in the PDF");
            }
        }
    }
}

/// K0119 T67b: a picture the GPU does not draw (a GIF: turned, it is drawn by the SVG way, K8) turned 30 degrees, on each of the three screens, written to PDF: the picture is
/// drawn (its red, blue and cyan are on the page), not the grey box of a picture being read.
fn svg_way_picture_in_a_document_pdf() {
    if !have_pdftoppm() {
        eprintln!("T67b: no pdftoppm: not run");
        return;
    }
    let mut gif = Vec::new();
    image::load_from_memory(&office_png()).unwrap().write_to(&mut std::io::Cursor::new(&mut gif), image::ImageFormat::Gif).unwrap();
    let mut bad = Vec::new();
    for (kind, ext) in [(ibis_formats::Kind::Presentation, "pptx"), (ibis_formats::Kind::Workbook, "xlsx"), (ibis_formats::Kind::Document, "docx")] {
        let tag = format!("t67b-{ext}");
        let file = file_with_picture(kind, ext, (gif.clone(), MediaFormat::Gif), |l| l.rotation = 1_800_000, &tag);
        let bytes = std::fs::read(&file).unwrap();
        let page = &pages(&our_pdf(ibis_formats::read(&bytes).unwrap(), &format!("t67b.{ext}"), false, &tag))[0];
        let count = |c: [u8; 3]| page.pixels().filter(|p| far(p, &image::Rgb(c)) <= 24).count();
        let (red, blue, cyan) = (count([220, 40, 40]), count([40, 40, 220]), count([40, 180, 220]));
        eprintln!("T67b {ext}: {red} red, {blue} blue, {cyan} cyan pixels");
        if red < 1000 || blue < 500 || cyan < 500 {
            bad.push(format!("{ext}: the turned GIF is not drawn in the PDF ({red} red, {blue} blue, {cyan} cyan pixels)"));
        }
    }
    assert!(bad.is_empty(), "T67b:
{}", bad.join("
"));
}

// ---- K0192: a cropped picture shows, and holds in a PDF, only the part that is not cut away. `docx::k0192_pc_t13b` found a pixel of blue at the corner (2026-12-16). Word 365's and
// PowerPoint's PDFs hold the shown pixels alone; Word's screen has them mixed with a trace of the colours outside (a fifth at an edge), ours has none. ----

/// 200 x 200: purple in the middle 100 x 100 (the crop of 25 % on every side), another colour in each quarter outside it; `alpha` is the middle's.
fn bordered_png(alpha: u8) -> Vec<u8> {
    let image = image::RgbaImage::from_fn(200, 200, |x, y| match (x, y) {
        _ if (50..150).contains(&x) && (50..150).contains(&y) => image::Rgba([150, 0, 200, alpha]),
        _ if x < 100 && y < 100 => image::Rgba([0, 0, 220, 255]),
        _ if y < 100 => image::Rgba([220, 0, 0, 255]),
        _ if x < 100 => image::Rgba([230, 210, 0, 255]),
        _ => image::Rgba([0, 180, 0, 255]),
    });
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(image).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

const MIDDLE: Crop = Crop { left: 25_000, top: 25_000, right: 25_000, bottom: 25_000 };

const SCREENS: [(ibis_formats::Kind, &str); 3] = [(ibis_formats::Kind::Presentation, "pptx"), (ibis_formats::Kind::Workbook, "xlsx"), (ibis_formats::Kind::Document, "docx")];

/// The picture upright, turned, mirrored, both, in grey and half transparent, cropped to its middle, from each of the three screens: the PDF holds only the middle's pixels, and
/// drawn at four resolutions it has no colour but the middle's (mixed with the page's white at the edges).
fn the_pdf_holds_only_the_pixels_that_show() {
    let looks: [(&str, u8, Look); 6] = [
        ("upright", 255, |l| l.crop = MIDDLE),
        ("turned", 255, |l| (l.crop, l.rotation) = (MIDDLE, 1_800_000)),
        ("mirrored", 255, |l| (l.crop, l.flip_h) = (MIDDLE, true)),
        ("turned and upside down", 255, |l| (l.crop, l.rotation, l.flip_v) = (MIDDLE, 7_200_000, true)),
        ("grey", 255, |l| (l.crop, l.effects.grayscale) = (MIDDLE, true)),
        ("half transparent", 128, |l| l.crop = MIDDLE),
    ];
    let mut bad = Vec::new();
    for (kind, ext) in SCREENS {
        for (n, (name, alpha, look)) in looks.iter().enumerate() {
            let tag = format!("k0192-crop-{ext}-{n}");
            let file = file_with_picture(kind, ext, (bordered_png(*alpha), MediaFormat::Png), *look, &tag);
            let pdf = our_pdf(ibis_formats::read(&std::fs::read(&file).unwrap()).unwrap(), &format!("t.{ext}"), false, &tag);
            let sizes = image_sizes(&std::fs::read(&pdf).unwrap());
            // (A transparent picture is two images, its colours and its mask.)
            if sizes != vec![(100, 100); if *alpha < 255 { 2 } else { 1 }] {
                bad.push(format!("{ext} {name}: the PDF's images are {sizes:?}"));
            }
            if !have_pdftoppm() {
                continue;
            }
            for dpi in [72, 96, 150, 300] {
                let page = &pages_at(&pdf, dpi)[0];
                let Some((l, t, r, b)) = ink_box(page) else {
                    bad.push(format!("{ext} {name}: nothing on the page"));
                    continue;
                };
                let middle = *page.get_pixel((l + r) / 2, (t + b) / 2);
                let strange = page.pixels().filter(|p| off_the_way_to_white(p, &middle) > 24.0).count();
                if strange > 0 {
                    bad.push(format!("{ext} {name} at {dpi} dpi: {strange} pixels of another colour than {middle:?}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// How far `p` is from the colours between `of` and white.
fn off_the_way_to_white(p: &image::Rgb<u8>, of: &image::Rgb<u8>) -> f32 {
    let way: [f32; 3] = std::array::from_fn(|i| 255.0 - of[i] as f32);
    let from: [f32; 3] = std::array::from_fn(|i| 255.0 - p[i] as f32);
    let t = (0..3).map(|i| way[i] * from[i]).sum::<f32>() / way.iter().map(|v| v * v).sum::<f32>().max(1.0);
    (0..3).map(|i| (from[i] - t.clamp(0.0, 1.0) * way[i]).powi(2)).sum::<f32>().sqrt()
}

/// One picture cropped in many ways: each crop is its own pixels, once, while they come to no more than a small file or twice the picture; a large picture cropped in more ways
/// than that is put in whole, once, for the rest.
fn many_crops_of_a_picture() {
    let noise = |w: u32, h: u32| {
        let image = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 7 + y * 13) as u8, (x * 31 ^ y * 17) as u8, (x * y) as u8]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(image).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    };
    let crops = |crop: fn(i32) -> Crop, n: i32| -> Vec<_> { (0..n).map(|i| (0, false, move |p: &mut Picture| p.crop = crop(i))).collect() };
    let base = image_sizes(&pdf_of_pictures::<fn(&mut Picture)>(noise(8, 8), &[])).len();
    let added = |png: Vec<u8>, pictures: &[(i32, bool, _)]| {
        let mut sizes = image_sizes(&pdf_of_pictures(png, pictures));
        assert!(sizes.len() >= base);
        sizes.sort_unstable();
        sizes
    };
    let of_width = |sizes: &[(u32, u32)], h: u32| sizes.iter().filter(|s| s.1 == h).map(|s| s.0).collect::<Vec<_>>();
    // Word's PDF of this has 20 images (`many20.docx`, 2026-12-16), and one for twenty times the same crop.
    let twenty = added(noise(200, 121), &crops(|i| Crop { left: 1_000 * i, top: 0, right: 5_000, bottom: 0 }, 20));
    assert_eq!(of_width(&twenty, 121), (0..20).map(|i| 152 + 2 * i).collect::<Vec<_>>());
    let same = added(noise(200, 121), &crops(|_| Crop { left: 10_000, top: 0, right: 5_000, bottom: 0 }, 20));
    assert_eq!(of_width(&same, 121), [170]);
    // 3000 x 2001 cropped in 12 ways to some nine tenths of its width: two of them, and the whole once for the ten others.
    let large = added(noise(3000, 2001), &crops(|i| Crop { left: 100 * i, top: 0, right: 10_000, bottom: 0 }, 12));
    assert_eq!(of_width(&large, 2001), [2697, 2700, 3000]);
}

/// The same crop on the three screens, made smaller and larger than its pixels: the picture has its own colour up to its edge.
fn the_screen_has_no_colour_from_outside() {
    use crate::shell::scenario::Scenario;
    let mut bad = Vec::new();
    for (kind, ext) in SCREENS {
        let tag = format!("k0192-crop-screen-{ext}");
        let file = file_with_picture(kind, ext, (bordered_png(255), MediaFormat::Png), |l| l.crop = MIDDLE, &tag);
        for zoom in [0.5f32, 0.7, 0.9] {
            let mut s = Scenario::open(&file.display().to_string());
            // (The caret beside a document's picture would cover its corner.)
            crate::shell::caret::hold(Some(false));
            s.size(1200., 900.);
            s.update(|e, w, cx| e.set_zoom(Some(zoom), w, cx));
            s.settle();
            s.wait(300);
            let shot = image::open(s.screenshot(&format!("{tag}-{}", (zoom * 100.0) as u32))).expect("the screenshot").to_rgb8();
            // The picture's box is its colour's (not the one in the slides' panel at the left).
            let panel = if ext == "pptx" { 230 } else { 0 };
            let purple = image::Rgb([150, 0, 200]);
            let (mut l, mut t, mut r, mut b, mut n) = (u32::MAX, u32::MAX, 0, 0, 0u32);
            for (x, y, p) in shot.enumerate_pixels() {
                if x >= panel && far(p, &purple) <= 3 {
                    (l, t, r, b, n) = (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1), n + 1);
                }
            }
            if n < 400 || (r - l) * (b - t) != n {
                bad.push(format!("{ext} at {zoom}: {n} pixels of the picture's colour in a box of {} x {}", r.saturating_sub(l), b.saturating_sub(t)));
                continue;
            }
            // A pixel of another colour round it would be what was cut away mixed in.
            let round = (l - 1..=r).flat_map(|x| [(x, t - 1), (x, b)]).chain((t - 1..=b).flat_map(|y| [(l - 1, y), (r, y)]));
            for (x, y) in round.filter(|(x, y)| *x < shot.width() && *y < shot.height()) {
                let p = shot.get_pixel(x, y);
                if p.0.iter().max().unwrap() - p.0.iter().min().unwrap() > 24 {
                    bad.push(format!("{ext} at {zoom}: {p:?} at {x},{y}, beside the picture"));
                }
            }
            crate::shell::caret::hold(None);
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
