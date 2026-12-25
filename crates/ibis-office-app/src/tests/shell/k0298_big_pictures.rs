// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0298 (`tasks/doc/test-design/K0298.md`): a picture with a side over 16384 px is shown (read shrunk on the CPU), not the grey box, on every road that asks `image_limit`:
//! the three screens, Markdown (Marp), vsdx, PDF, XPS and OFD here; the PDF the app writes has it where Word, Excel and PowerPoint print it (`*-docx.pdf`, `*-xlsx.pdf`,
//! `*-pptx.pdf` of `test/fixtures/office-truth/k0298-big-pictures`, made by `office_truth_win.ps1` from the samples of `make.py`). A bomb (a size declared that the file
//! cannot fill) is still the grey box. The pictures are eight vertical bands of known colours (horizontal in the tall one).

use crate::shell::scenario::Scenario;
use std::path::PathBuf;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0298_t08_pdf_a_20000px_wide_image_is_shown", t08_pdf as fn()),
        ("shell::k0298_t12_docx_a_bomb_is_still_the_grey_box", t12_bomb),
        ("shell::k0298_t01_docx_a_20000px_wide_png_is_shown", t01_docx_wide),
        ("shell::k0298_t02_docx_a_20000px_tall_png_is_shown", t02_docx_tall),
        ("shell::k0298_t03_docx_a_17000px_wide_jpeg_is_shown", t03_docx_jpeg),
        ("shell::k0298_t04_xlsx_a_20000px_wide_png_is_shown", t04_xlsx),
        ("shell::k0298_t05_pptx_a_20000px_wide_png_is_shown", t05_pptx),
        ("shell::k0298_t06_markdown_a_20000px_wide_png_is_shown", t06_markdown),
        ("shell::k0298_t07_vsdx_a_20000px_wide_png_is_shown", t07_vsdx),
        ("shell::k0298_t09_xps_a_20000px_wide_png_is_shown", t09_xps),
        ("shell::k0298_t10_ofd_a_20000px_wide_png_is_shown", t10_ofd),
        ("shell::k0298_t11_pdf_export_puts_the_picture_where_office_prints_it", t11_export),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0298_t11_tall_docx_export_word_drops_the_space_of_a_text_without_xml_space", t11_export_tall as fn())]
}

const BANDS: [[u8; 3]; 8] = [[230, 30, 30], [30, 160, 40], [40, 60, 220], [240, 200, 20], [150, 40, 170], [20, 190, 200], [250, 130, 20], [90, 90, 90]];

fn fixtures() -> PathBuf {
    crate::shell::scenario::repo_root().join("test/fixtures/office-truth/k0298-big-pictures")
}

fn sample(name: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(name)).expect("the sample (make.py)")
}

/// For each band: how many pixels of `img` have its colour (within 3) and their mean (x, y).
fn bands_in(img: &image::RgbaImage) -> Vec<(usize, f32, f32)> {
    BANDS
        .iter()
        .map(|rgb| {
            let (mut n, mut sx, mut sy) = (0usize, 0f64, 0f64);
            for (x, y, p) in img.enumerate_pixels() {
                if (0..3).all(|c| p[c].abs_diff(rgb[c]) <= 3) {
                    n += 1;
                    sx += f64::from(x);
                    sy += f64::from(y);
                }
            }
            if n == 0 { (0, 0., 0.) } else { (n, (sx / n as f64) as f32, (sy / n as f64) as f32) }
        })
        .collect()
}

/// All eight bands are there (at least `least` pixels each), in their order along x (`vertical`) or y.
fn assert_bands(img: &image::RgbaImage, vertical: bool, least: usize, what: &str) {
    let bands = bands_in(img);
    for (n, &(count, _, _)) in bands.iter().enumerate() {
        assert!(count >= least, "{what}: band {n} {:?} has {count} pixels (at least {least}): the picture is not shown; all bands {bands:?}", BANDS[n]);
    }
    for pair in bands.windows(2) {
        let (a, b) = if vertical { (pair[0].1, pair[1].1) } else { (pair[0].2, pair[1].2) };
        assert!(a < b, "{what}: the bands are in their order: {bands:?}");
    }
}

/// Draws until the pictures are made (they are read off the drawing's thread), then the screenshot.
fn shot(s: &mut Scenario, name: &str) -> image::RgbaImage {
    for _ in 0..20 {
        s.wait(100);
        s.settle();
    }
    image::open(s.screenshot(name)).expect("the screenshot").to_rgba8()
}

fn screen(path: &str, name: &str, vertical: bool) {
    screen_in(path, name, vertical, 900.);
}

fn screen_in(path: &str, name: &str, vertical: bool, height: f32) {
    let mut s = Scenario::open(path);
    s.size(1200., height);
    let img = shot(&mut s, name);
    let stats = ibis_office_base::body_picture::frame_stats();
    eprintln!("{name}: {:?}; body pictures of the frame {stats:?}", bands_in(&img));
    assert_eq!(stats.grey, 0, "{name}: no grey box ({stats:?})");
    assert_bands(&img, vertical, 40, name);
}

fn fixture_path(name: &str) -> String {
    fixtures().join(name).to_str().expect("a path").to_string()
}

fn t01_docx_wide() {
    screen(&fixture_path("wide.docx"), "k0298-t01", true);
}

fn t02_docx_tall() {
    // 6 inches of picture at 141% and the bars: higher than a window of 900 shows.
    screen_in(&fixture_path("tall.docx"), "k0298-t02", false, 1400.);
}

fn t03_docx_jpeg() {
    screen(&fixture_path("wide-jpg.docx"), "k0298-t03", true);
}

fn t04_xlsx() {
    screen(&fixture_path("wide.xlsx"), "k0298-t04", true);
}

fn t05_pptx() {
    screen(&fixture_path("wide.pptx"), "k0298-t05", true);
}

/// T06: Marp's road (`marp/build.rs` asks the limit of a picture to tell light from dark) and the Markdown screen's: the picture next to the file.
fn t06_markdown() {
    // The scenario opens a copy of the file in its own folder: the picture goes next to that copy.
    let folder = Scenario::start_view().dir();
    std::fs::copy(fixtures().join("wide-20000x64.png"), folder.join("wide-20000x64.png")).expect("the picture next to the copy");
    screen(&fixture_path("wide.md"), "k0298-t06", true);
}

/// T07: the picture of a Visio drawing (`ibis-vsdx/src/bitmap.rs`).
fn t07_vsdx() {
    screen(&fixture_path("wide.vsdx"), "k0298-t07", true);
}

fn zip_of(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};
    let mut writer = Writer::new();
    for (name, data) in entries {
        writer.add(name, EntryMeta::new(), data).expect("an entry");
    }
    writer.finish().expect("the archive")
}

fn write_temp(name: &str, bytes: &[u8]) -> String {
    let dir = crate::test_support::private_dir("k0298");
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("the file");
    path.to_str().expect("a path").to_string()
}

/// T08 (guard: the PDF screen draws its images by its own road, already shown before K0298): a PDF page with a 20000 x 64 image (RGB, uncompressed: 3.8 MB) drawn 500 x 100 pt.
fn t08_pdf() {
    let (w, h) = (20000usize, 64usize);
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /XObject << /Im0 5 0 R >> >> >>".to_vec(),
    ];
    let content = "q 500 0 0 100 56 600 cm /Im0 Do Q\n";
    objects.push(format!("<< /Length {} >>\nstream\n{content}endstream", content.len()).into_bytes());
    let mut image = format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Length {} >>\nstream\n", w * h * 3).into_bytes();
    for _ in 0..h {
        for x in 0..w {
            image.extend_from_slice(&BANDS[x * 8 / w]);
        }
    }
    image.extend_from_slice(b"\nendstream");
    objects.push(image);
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
    screen(&write_temp("t08.pdf", &out), "k0298-t08", true);
}

/// T09: an XPS page with the 20000 x 64 PNG as the `ImageBrush` of a 700 x 140 path.
fn t09_xps() {
    let page = "<FixedPage xmlns=\"http://schemas.microsoft.com/xps/2005/06\" Width=\"816\" Height=\"1056\" xml:lang=\"en-US\"><Path Data=\"M 40,40 L 740,40 740,180 40,180 Z\"><Path.Fill><ImageBrush ImageSource=\"/Resources/wide.png\" Viewbox=\"0,0,20000,64\" ViewboxUnits=\"Absolute\" Viewport=\"40,40,700,140\" ViewportUnits=\"Absolute\"/></Path.Fill></Path></FixedPage>";
    let rels = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"R0\" Type=\"http://schemas.microsoft.com/xps/2005/06/fixedrepresentation\" Target=\"FixedDocumentSequence.fdseq\"/></Relationships>";
    let seq = "<FixedDocumentSequence xmlns=\"http://schemas.microsoft.com/xps/2005/06\"><DocumentReference Source=\"Documents/1/FixedDocument.fdoc\"/></FixedDocumentSequence>";
    let doc = "<FixedDocument xmlns=\"http://schemas.microsoft.com/xps/2005/06\"><PageContent Source=\"Pages/1.fpage\"/></FixedDocument>";
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Override PartName=\"/FixedDocumentSequence.fdseq\" ContentType=\"application/vnd.ms-package.xps-fixeddocumentsequence+xml\"/><Override PartName=\"/Documents/1/FixedDocument.fdoc\" ContentType=\"application/vnd.ms-package.xps-fixeddocument+xml\"/><Override PartName=\"/Documents/1/Pages/1.fpage\" ContentType=\"application/vnd.ms-package.xps-fixedpage+xml\"/></Types>";
    let entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", types.as_bytes().to_vec()),
        ("_rels/.rels", rels.as_bytes().to_vec()),
        ("FixedDocumentSequence.fdseq", seq.as_bytes().to_vec()),
        ("Documents/1/FixedDocument.fdoc", doc.as_bytes().to_vec()),
        ("Documents/1/Pages/1.fpage", page.as_bytes().to_vec()),
        ("Resources/wide.png", sample("wide-20000x64.png")),
    ];
    screen(&write_temp("t09.xps", &zip_of(&entries)), "k0298-t09", true);
}

/// T10: an OFD page with the 20000 x 64 PNG as an `ImageObject` of 180 x 40 mm.
fn t10_ofd() {
    let ofd = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ofd:OFD xmlns:ofd=\"http://www.ofdspec.org/2016\" Version=\"1.1\"><ofd:DocBody><ofd:DocRoot>Doc_0/Document.xml</ofd:DocRoot></ofd:DocBody></ofd:OFD>";
    let document = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ofd:Document xmlns:ofd=\"http://www.ofdspec.org/2016\"><ofd:CommonData><ofd:PageArea><ofd:PhysicalBox>0 0 210 297</ofd:PhysicalBox></ofd:PageArea><ofd:PublicRes>PublicRes.xml</ofd:PublicRes></ofd:CommonData><ofd:Pages><ofd:Page ID=\"1\" BaseLoc=\"Pages/Page_0/Content.xml\"/></ofd:Pages></ofd:Document>";
    let res = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ofd:Res xmlns:ofd=\"http://www.ofdspec.org/2016\" BaseLoc=\"Res\"><ofd:MultiMedias><ofd:MultiMedia ID=\"10\" Type=\"Image\"><ofd:MediaFile>wide.png</ofd:MediaFile></ofd:MultiMedia></ofd:MultiMedias></ofd:Res>";
    let page = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><ofd:Page xmlns:ofd=\"http://www.ofdspec.org/2016\"><ofd:Content><ofd:Layer ID=\"1\"><ofd:ImageObject ID=\"100\" Boundary=\"15 20 180 40\" ResourceID=\"10\"/></ofd:Layer></ofd:Content></ofd:Page>";
    let entries: Vec<(&str, Vec<u8>)> = vec![
        ("OFD.xml", ofd.as_bytes().to_vec()),
        ("Doc_0/Document.xml", document.as_bytes().to_vec()),
        ("Doc_0/PublicRes.xml", res.as_bytes().to_vec()),
        ("Doc_0/Pages/Page_0/Content.xml", page.as_bytes().to_vec()),
        ("Doc_0/Res/wide.png", sample("wide-20000x64.png")),
    ];
    screen(&write_temp("t10.ofd", &zip_of(&entries)), "k0298-t10", true);
}

/// The first page of `pdf` at 72 dpi (a pixel is a point).
fn page_one(pdf: &std::path::Path, out: &std::path::Path) -> image::RgbaImage {
    let status = std::process::Command::new("pdftoppm").args(["-r", "72", "-png", "-f", "1", "-l", "1", "-singlefile"]).arg(pdf).arg(out).status().expect("pdftoppm");
    assert!(status.success(), "pdftoppm {}", pdf.display());
    image::open(out.with_extension("png")).expect("the page").to_rgba8()
}

/// The box (left, top, right, bottom, in points) of the pixels of the first seven bands (the eighth is a grey that the soft edges of black text have too: the slide's title is not the
/// picture; `assert_bands` checks the eighth).
fn bands_box(img: &image::RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let mut b: Option<(u32, u32, u32, u32)> = None;
    for (x, y, p) in img.enumerate_pixels() {
        if BANDS[..7].iter().any(|rgb| (0..3).all(|c| p[c].abs_diff(rgb[c]) <= 3)) {
            b = Some(b.map_or((x, y, x, y), |(l, t, r, bt)| (l.min(x), t.min(y), r.max(x), bt.max(y))));
        }
    }
    b
}

/// T11: the PDF the app writes (as `--export pdf`) of each Office sample has the eight bands, and their box is where Word, Excel and PowerPoint print it, within 2 pt.
fn t11_export() {
    exported(&[("wide.docx", "wide-docx.pdf", true), ("wide-jpg.docx", "wide-jpg-docx.pdf", true), ("wide.xlsx", "wide-xlsx.pdf", true), ("wide.pptx", "wide-pptx.pdf", true)]);
}

/// T11, tall.docx: the picture comes after " LINK" of a `w:t` with no `xml:space="preserve"`: Word drops the leading space ("SOURCELINK" in its PDF), the reader here keeps it, so the
/// picture is 3.2 pt (the space) to the right. The picture itself is there; the difference is the text's, not K0298's.
fn t11_export_tall() {
    exported(&[("tall.docx", "tall-docx.pdf", false)]);
}

fn exported(samples: &[(&str, &str, bool)]) {
    for &(file, truth, vertical) in samples {
        let dir = crate::test_support::private_dir(&format!("k0298-t11-{}", file.replace('.', "-")));
        let path = fixtures().join(file);
        let rel = format!("test/fixtures/office-truth/k0298-big-pictures/{file}");
        let bytes = std::fs::read(&path).expect("the sample");
        let name = path.file_stem().and_then(|n| n.to_str()).expect("a name").to_string();
        let args = crate::parse_args_from(vec!["--export".into(), "pdf".into(), rel.clone()]).expect("arguments");
        let options = crate::export_options(&args, crate::export::Format::Pdf, dir.clone(), name.clone(), Some(rel.into()), &bytes).expect("options");
        let presentation = ibis_formats::read(&bytes).expect("a file");
        std::thread::Builder::new().stack_size(32 << 20).spawn(move || crate::export::export(presentation, &options)).expect("a thread").join().expect("the export").expect("a PDF");
        let ours = page_one(&dir.join(format!("{name}.pdf")), &dir.join("ours"));
        let office = page_one(&fixtures().join(truth), &dir.join("office"));
        assert_bands(&office, vertical, 20, &format!("T11 {truth} (the truth itself)"));
        assert_bands(&ours, vertical, 20, &format!("T11 {file}: ibisOffice's PDF"));
        let (a, b) = (bands_box(&ours).expect("ours"), bands_box(&office).expect("Office's"));
        let off = [a.0.abs_diff(b.0), a.1.abs_diff(b.1), a.2.abs_diff(b.2), a.3.abs_diff(b.3)];
        assert!(off.iter().all(|&d| d <= 2), "T11 {file}: the picture's box {a:?} is not Office's {b:?} (pt)");
    }
}

/// T12 (guard): the bomb (a PNG that says 1000000 x 1000000 and holds two rows) in a document is still the grey box, and the app goes on.
fn t12_bomb() {
    let mut s = Scenario::open(&fixture_path("bomb.docx"));
    s.size(1200., 900.);
    let img = shot(&mut s, "k0298-t12");
    // (The frame's counts are of the frame being drawn, not of the screenshot's: the picture's own colour is what is judged.)
    assert!(bands_in(&img)[..7].iter().all(|&(n, _, _)| n < 40), "T12: nothing of it is drawn");
    s.type_text("x");
}
