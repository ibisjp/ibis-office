// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0068・K0069: the export (`--export pdf`, the Quick Look extensions' first page) draws the pages of a fixed layout file (XPS, OFD): a page with a rectangle on it makes a PDF that is
//! more than the same page left blank. A fixed layout file opens as blank slides carrying its bytes (`shell::fixed_layout::open_fixed_layout`); its pages are painted by
//! `ibis_office_pdf::PdfViewerState::paint_page`, as the window does, and the export has to do the same for the paints it records.
use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0068_xps_pdf_is_drawn", xps_is_drawn), ("shell::k0068_ofd_pdf_is_drawn", ofd_is_drawn), ("shell::ql_all_pages_q01_q03", ql_all_pages), ("shell::ql_all_pages_q04_q05_rules", ql_all_pages_rules)]
}

fn xps_bytes(blank: bool) -> Vec<u8> {
    let mut w = Writer::new();
    let meta = EntryMeta::default();
    w.add("FixedDocSeq.fdseq", meta, br#"<?xml version="1.0" encoding="utf-8"?><FixedDocumentSequence xmlns="http://schemas.microsoft.com/xps/2005/06"><DocumentReference Source="Documents/1/FixedDoc.fdoc"/></FixedDocumentSequence>"#).unwrap();
    w.add("Documents/1/FixedDoc.fdoc", meta, br#"<?xml version="1.0" encoding="utf-8"?><FixedDocument xmlns="http://schemas.microsoft.com/xps/2005/06"><PageContent Source="Pages/1.fpage"/></FixedDocument>"#).unwrap();
    let object = if blank { "" } else { r##"<Path Data="M 50,50 L 300,50 L 300,200 L 50,200 Z" Fill="#FF112233"/>"## };
    let page = format!(r##"<?xml version="1.0" encoding="utf-8"?><FixedPage Width="793.7" Height="1122.5" xmlns="http://schemas.microsoft.com/xps/2005/06" xml:lang="ja-JP">{object}</FixedPage>"##);
    w.add("Documents/1/Pages/1.fpage", meta, page.as_bytes()).unwrap();
    w.finish().unwrap()
}

fn ofd_bytes(blank: bool) -> Vec<u8> {
    let mut w = Writer::new();
    let meta = EntryMeta::default();
    w.add("OFD.xml", meta, br#"<?xml version="1.0" encoding="UTF-8"?><ofd:OFD xmlns:ofd="http://www.ofdspec.org/2016" Version="1.1"><ofd:DocBody><ofd:DocRoot>Doc_0/Document.xml</ofd:DocRoot></ofd:DocBody></ofd:OFD>"#).unwrap();
    w.add("Doc_0/Document.xml", meta, br#"<?xml version="1.0" encoding="UTF-8"?><ofd:Document xmlns:ofd="http://www.ofdspec.org/2016"><ofd:CommonData><ofd:PageArea><ofd:PhysicalBox>0 0 210 297</ofd:PhysicalBox></ofd:PageArea></ofd:CommonData><ofd:Pages><ofd:Page ID="1" BaseLoc="Pages/Page_0/Content.xml"/></ofd:Pages></ofd:Document>"#).unwrap();
    let object = if blank { "" } else { r#"<ofd:PathObject ID="4" Boundary="20 40 100 60" Fill="true"><ofd:FillColor Value="30 60 90"/><ofd:AbbreviatedData>M 0 0 L 100 0 L 100 60 L 0 60 C</ofd:AbbreviatedData></ofd:PathObject>"# };
    let page = format!(r#"<?xml version="1.0" encoding="UTF-8"?><ofd:Page xmlns:ofd="http://www.ofdspec.org/2016"><ofd:Content><ofd:Layer ID="1">{object}</ofd:Layer></ofd:Content></ofd:Page>"#);
    w.add("Doc_0/Pages/Page_0/Content.xml", meta, page.as_bytes()).unwrap();
    w.finish().unwrap()
}

/// The first page's PDF of the file (the export's path, as the extension takes it).
fn first_page_pdf(name: &str, bytes: &[u8]) -> Vec<u8> {
    let dir = crate::shell::scenario::scenario_dir("k0068-fixed-layout");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(format!("{name}.pdf"));
    crate::quicklook_pdf(name, bytes, &out, 1, true).unwrap_or_else(|e| panic!("{name}: {e}"));
    std::fs::read(&out).unwrap()
}

/// The number of fill-colour operations (`rg`) in the page's content streams: the white paper's, and one for each thing painted over it.
fn fills(pdf: &[u8]) -> usize {
    let mut count = 0;
    let mut at = 0;
    while let Some(i) = pdf[at..].windows(6).position(|w| w == b"stream") {
        let start = at + i + 6;
        let Some(end) = pdf[start..].windows(9).position(|w| w == b"endstream") else { break };
        let data = pdf[start..start + end].trim_ascii();
        if let Ok(inflated) = miniz_oxide::inflate::decompress_to_vec_zlib(data) {
            count += inflated.windows(3).filter(|w| w == b" rg").count();
        }
        at = start + end + 9;
    }
    count
}

fn drawn(name: &str, with: Vec<u8>, blank: Vec<u8>) {
    let drawn = first_page_pdf(name, &with);
    let empty = first_page_pdf(&format!("blank-{name}"), &blank);
    assert!(drawn.starts_with(b"%PDF") && empty.starts_with(b"%PDF"));
    let (with_rect, without) = (fills(&drawn), fills(&empty));
    assert!(with_rect > without, "{name}: the page with a rectangle paints more than the blank page ({with_rect} fills against {without}; {} against {} bytes)", drawn.len(), empty.len());
}

/// The first page's PNG of the file (`--export png --range 1`): how many of its pixels are not white.
fn first_page_png_ink(name: &str, bytes: &[u8]) -> usize {
    let dir = crate::shell::scenario::scenario_dir("k0068-fixed-layout-png");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    let args = crate::Args { slides: Some("1".into()), width: Some(400), ..Default::default() };
    let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
    let options = crate::export_options(&args, crate::export::Format::Png, dir.clone(), stem.clone(), Some(name.to_string()), bytes).unwrap();
    crate::export::export(crate::read_file(&path).unwrap().presentation, &options).unwrap();
    let image = image::open(dir.join(format!("{stem}-01.png"))).unwrap().to_rgba8();
    image.pixels().filter(|p| p.0[..3] != [255, 255, 255]).count()
}

fn drawn_png(name: &str, with: Vec<u8>, blank: Vec<u8>) {
    let ink = first_page_png_ink(name, &with);
    let none = first_page_png_ink(&format!("blank-{name}"), &blank);
    assert!(ink > none + 100, "{name}: the PNG of the page with a rectangle has more than the blank page's pixels that are not white ({ink} against {none})");
}

fn xps_is_drawn() {
    drawn("sample.xps", xps_bytes(false), xps_bytes(true));
    drawn_png("sample.xps", xps_bytes(false), xps_bytes(true));
}

fn ofd_is_drawn() {
    drawn("sample.ofd", ofd_bytes(false), ofd_bytes(true));
    drawn_png("sample.ofd", ofd_bytes(false), ofd_bytes(true));
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    vec![("shell::k0068_docuworks_first_page_is_drawn", docuworks_drawn)]
}

/// DocuWorks (XDW) files the user keeps outside the repository (`IBIS_DOCUWORKS_DIR`, else `test/docuworks`: not committed, not published): the first page of each makes a PDF and a PNG with
/// something on it. Run by hand, with the files at hand (`--ignored`); the contents are not copied here.
fn docuworks_drawn() {
    let dir = std::env::var_os("IBIS_DOCUWORKS_DIR").map(std::path::PathBuf::from).unwrap_or_else(|| crate::shell::scenario::repo_root().join("test/docuworks"));
    let mut files: Vec<_> = std::fs::read_dir(&dir).map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "xdw")).collect()).unwrap_or_default();
    files.sort();
    assert!(!files.is_empty(), "no .xdw files in {}", dir.display());
    for file in files {
        let bytes = std::fs::read(&file).unwrap();
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let pdf = first_page_pdf(&name, &bytes);
        let png_ink = first_page_png_ink(&name, &bytes);
        println!("{name}: {} fills, {png_ink} pixels that are not white", fills(&pdf));
        assert!(fills(&pdf) > 2, "{name}: the PDF has more than the paper's fills ({})", fills(&pdf));
        assert!(png_ink > 500, "{name}: the PNG has something on it ({png_ink} pixels)");
    }
}

/// The pages of a PDF written by the export: the page objects (`/Type /Page`, not `/Pages`), looked for in the plain text and in the object streams.
fn page_count(pdf: &[u8]) -> usize {
    let mut text = pdf.to_vec();
    let mut at = 0;
    while let Some(i) = pdf[at..].windows(6).position(|w| w == b"stream") {
        let start = at + i + 6;
        let Some(end) = pdf[start..].windows(9).position(|w| w == b"endstream") else { break };
        if let Ok(inflated) = miniz_oxide::inflate::decompress_to_vec_zlib(pdf[start..start + end].trim_ascii()) {
            text.extend_from_slice(&inflated);
        }
        at = start + end + 9;
    }
    let mut count = 0;
    for needle in [&b"/Type/Page"[..], &b"/Type /Page"[..]] {
        let mut rest = &text[..];
        while let Some(i) = rest.windows(needle.len()).position(|w| w == needle) {
            if rest.get(i + needle.len()) != Some(&b's') {
                count += 1;
            }
            rest = &rest[i + needle.len()..];
        }
    }
    count
}

fn pdf_with(name: &str, bytes: &[u8], max_pages: u32) -> Vec<u8> {
    let dir = crate::shell::scenario::scenario_dir("ql-all-pages");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join(format!("{name}-{max_pages}.pdf"));
    crate::quicklook_pdf(name, bytes, &out, max_pages, true).unwrap_or_else(|e| panic!("{name}: {e}"));
    std::fs::read(&out).unwrap()
}

/// ql-all-pages Q01, Q03 (and the cap of Q09's provisional iPhone preview): the preview (0) draws every page of a docx, a pptx and an xlsx, the thumbnail (1) the first only, and a cap of
/// N the first N. The count of every page is what `--export pdf` writes (checked by hand with `pdfinfo` against the same file: see the report).
fn ql_all_pages() {
    let root = crate::shell::scenario::repo_root().join("test/benchmark");
    for name in ["securities-registration-statement.docx", "earnings-presentation.pptx", "coffee-chain-sales-report.xlsx"] {
        let bytes = std::fs::read(root.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let all = page_count(&pdf_with(name, &bytes, 0));
        let first = page_count(&pdf_with(name, &bytes, 1));
        let three = page_count(&pdf_with(name, &bytes, 3));
        println!("{name}: all {all}, first {first}, cap 3 -> {three}");
        assert_eq!(first, 1, "{name}: the thumbnail's path is one page");
        assert!(all > 3, "{name}: the preview has every page ({all})");
        assert_eq!(three, 3, "{name}: a cap of 3 is three pages in all");
    }
}

/// ql-all-pages Q04, Q05: only the thumbnail asks for one page, only `quicklook_pdf` turns a count into a range, and the old name is nowhere.
fn ql_all_pages_rules() {
    let root = crate::shell::scenario::repo_root();
    // The Quick Look extensions' code is in apps/, which the public tree leaves out: there only the crate's own file is checked.
    let apps = ibis_doc_model::test_fixture::apps_present("apps/macos/quicklook, apps/ios/quicklook");
    let read = |p: &str| match p.strip_prefix("apps/") {
        Some(_) => ibis_doc_model::test_fixture::app_text(p).expect("apps/ is here"),
        None => std::fs::read_to_string(root.join(p)).unwrap_or_else(|e| panic!("{p}: {e}")),
    };
    if !apps {
        let text = read("crates/ibis-quicklook/src/lib.rs");
        assert!(!text.contains("render_first_page_pdf") && !text.contains("IbisQLRenderFirstPage"), "the name that said one page is still here");
        return;
    }
    for dir in ["apps/macos/quicklook", "apps/ios/quicklook"] {
        assert!(read(&format!("{dir}/ThumbnailProvider.m")).contains("IbisQLRenderPdf(file, 1, &status)"), "{dir}: the thumbnail draws one page");
        let preview = read(&format!("{dir}/PreviewProvider.m"));
        assert!(!preview.contains("IbisQLRenderPdf(file, 1,"), "{dir}: the preview does not ask for one page");
    }
    assert!(read("apps/macos/quicklook/PreviewProvider.m").contains("IbisQLRenderPdf(file, 0, &status)"), "macOS preview: every page");
    assert!(read("apps/ios/quicklook/PreviewProvider.m").contains("kIbisQLPreviewPages"), "iOS preview: the cap is a named, provisional constant");
    for file in ["crates/ibis-quicklook/src/lib.rs", "apps/macos/quicklook/PreviewProvider.m", "apps/macos/quicklook/IbisQLCommon.m", "apps/ios/quicklook/IbisQLCommon.m", "apps/macos/quicklook/ThumbnailProvider.m", "apps/ios/quicklook/PreviewProvider.m"] {
        let text = read(file);
        assert!(!text.contains("render_first_page_pdf") && !text.contains("IbisQLRenderFirstPage"), "{file}: the name that said one page is still here");
    }
    let lib = read("crates/ibis-office-app/src/lib.rs");
    assert_eq!(lib.matches("export::set_slide_cap(max_pages as usize)").count(), 1, "the cap from the page count is made in one place");
    assert!(!lib.contains("slides: (max_pages > 0)"), "no range `1-N` from the cap: it fails on a file of fewer than N slides");
    assert!(!lib.contains("slides: Some(\"1\".into())"), "no fixed first page in the app's Quick Look path");
}
