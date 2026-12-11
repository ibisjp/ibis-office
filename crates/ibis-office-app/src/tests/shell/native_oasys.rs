// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #375 (`tasks/doc/test-design/issue-375-oasys.md`): OASYS documents opened as a user opens them (the file, the browser's bytes), on files made here
//! (`ibis_formats::oasys::sample`, no third party's bytes). Shown read only, never written, with the notice of what is left out.
use super::Scenario;
use ibis_formats::oasys::sample;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::native_oasys_open_read_only", open_read_only), ("shell::native_oasys_by_the_bytes", by_the_bytes)]
}

/// A two-page `.oas`: 日本　亜 / (page break) ABC and a code no table has.
fn online() -> Vec<u8> {
    sample::online(20, &[
        (vec![[0x46, 0x7c], [0x4b, 0x5c], [0x2f, 0x24], [0x30, 0x21]], true),
        (vec![sample::ascii(b'A', b'B'), sample::ascii(b'C', b'_'), [0x29, 0x49], [0x2f, 0x22], [0x30, 0x21]], false),
    ])
}

fn oa2() -> Vec<u8> {
    let text = sample::oa2_text();
    sample::oa2(&text, 4)
}

fn open(s: &mut Scenario, path: &std::path::Path) {
    let path = path.to_path_buf();
    s.update(|e, w, cx| e.open_path(path.clone(), None, w, cx));
    for _ in 0..200 {
        s.wait(50);
        if s.with(|e, _| e.is_foreign_read_only() && e.path.as_deref() == Some(path.as_path())) { break; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

fn texts(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| e.presentation().flow.as_ref().unwrap().body.iter().filter_map(|block| {
        if let ibis_doc_model::Block::Paragraph(paragraph) = block { Some(paragraph.text()) } else { None }
    }).collect())
}

/// T01 T05 T06 T07 T20 T21 T22 T23 T24 T09 T10 T25: the text, the notice (with the count of `�`), read only, the name kept, saving refused, the original never
/// written, the 一太郎-only views not offered, and the export as a separate .docx and .pdf.
fn open_read_only() {
    let mut s = Scenario::start_view();
    let dir = s.screenshot_path("oasys").with_extension("");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sample.oas");
    let bytes = online();
    std::fs::write(&path, &bytes).unwrap();
    open(&mut s, &path);
    assert!(s.with(|e, _| e.is_foreign_read_only() && e.is_read_only() && !e.is_jtd()), "T20: read only");
    assert_eq!(texts(&mut s), vec!["日本\u{3000}亜".to_string(), "ABC\u{fffd}".into()], "T01 T06");
    assert!(s.with(|e, _| matches!(&e.presentation().flow.as_ref().unwrap().body[1], ibis_doc_model::Block::Paragraph(p) if p.page_break_before)), "T01: the second page");
    let notice = crate::shell::i18n::plural("view.oasys-read-only-notice-unsupported", Some(1), &[("count", &1)]).to_string();
    assert_eq!(s.with(|e, _| e.status.as_deref().map(str::to_string)), Some(notice), "T07 D5");
    assert_eq!(s.with(|e, _| e.file_name.as_deref().map(str::to_string)), Some("sample.oas".into()), "T22");
    s.screenshot("oasys-online");

    // T20: typing, deleting, pasting and undo change nothing.
    let before = texts(&mut s);
    s.type_text("XYZ");
    s.key("backspace");
    s.key("delete");
    s.key("cmd-v");
    s.key("cmd-x");
    s.key("cmd-z");
    assert_eq!(texts(&mut s), before, "T20");

    // T23: saving is refused with OASYS's own words; nothing is written to the original.
    let refusal = crate::shell::i18n::text("file.oasys-read-only").to_string();
    // What the host is given as the file "as it would be saved" is the text as a .docx (as 一太郎's), never the original bytes.
    assert!(s.with(|e, _| e.current_bytes()).is_ok_and(|b| b.starts_with(b"PK") && b != bytes), "T23");
    assert_eq!(s.with(|e, _| e.copy_to(&path)).err(), Some(refusal), "T23");
    s.key("cmd-s");
    s.wait(500);
    assert_eq!(std::fs::read(&path).unwrap(), bytes, "T21: the original is the same");

    // 一太郎's thumbnail and image list are not offered; the export of the text is (D4 A).
    s.with(|e, _| {
        let view = crate::shell::chrome_defaults::view_menu(e);
        assert!(crate::shell::scenario::find_item(&view, "view.show-jtd-thumbnail").is_none());
        assert!(crate::shell::scenario::find_item(&view, "view.show-jtd-images").is_none());
    });
    let docx = dir.join("sample.docx");
    s.with(|e, _| e.export_foreign_docx_to(&docx)).expect("T24: the .docx");
    let saved = ibis_formats::read(&std::fs::read(&docx).unwrap()).unwrap();
    assert!(saved.flow.unwrap().body.iter().any(|b| matches!(b, ibis_doc_model::Block::Paragraph(p) if p.text() == "日本\u{3000}亜")), "T24");
    let pdf = dir.join("sample.pdf");
    let job = s.with(|e, _| e.write_pdf(pdf.clone())).expect("T09: a job");
    job().expect("T09: the PDF");
    assert!(std::fs::metadata(&pdf).unwrap().len() > 1000, "T09");

    // T10: the first page drawn for the export is the window's first page: one line of text (the second line is after the page break), as wide as
    // four full-width characters, and nothing else dark on the page.
    let png = dir.join("page1.png");
    let job = s.with(|e, _| e.write_png(png.clone(), Some(1))).expect("T10: a job");
    let png = job().expect("T10: the PNG");
    let image = image::open(&png).unwrap().to_luma8();
    let dark_rows: Vec<u32> = (0..image.height()).filter(|&y| (0..image.width()).any(|x| image.get_pixel(x, y)[0] < 128)).collect();
    assert!(!dark_rows.is_empty(), "T10: not blank");
    let bands = dark_rows.windows(2).filter(|w| w[1] > w[0] + 1).count() + 1;
    assert_eq!(bands, 1, "T10: one line on the first page ({dark_rows:?})");
    let band_height = (dark_rows.last().unwrap() - dark_rows.first().unwrap() + 1) as f32;
    let columns: Vec<u32> = (0..image.width()).filter(|&x| dark_rows.iter().any(|&y| image.get_pixel(x, y)[0] < 128)).collect();
    let width = (columns.last().unwrap() - columns.first().unwrap() + 1) as f32;
    // 日本　亜: the ink runs from 日 to 亜, three to four character heights.
    assert!(width > 2.5 * band_height && width < 4.5 * band_height, "T10: {width} wide, {band_height} high");

    // T25: the recent list has the file under its own path.
    let canonical = std::fs::canonicalize(&path).unwrap();
    let recent = crate::shell::recent_files::load();
    assert!(recent.iter().any(|r| std::fs::canonicalize(r).is_ok_and(|c| c == canonical)), "T25: {recent:?}");

    // T05: the .oa2's frame, the half-width kana, and the notice.
    let path2 = dir.join("sample.oa2");
    std::fs::write(&path2, oa2()).unwrap();
    open(&mut s, &path2);
    assert_eq!(texts(&mut s), vec!["┌─┐".to_string(), "│日本ｵｱｼｽABC│".into(), "└─┘".into(), "\u{fffd}Z".into()], "T03 T05");
    assert_eq!(s.with(|e, _| e.file_name.as_deref().map(str::to_string)), Some("sample.oa2".into()), "T22");
    s.screenshot("oasys-oa2");
    // T25: opening it again from the recent list shows the same text, read only, under its own name.
    let from_recent = crate::shell::recent_files::load().into_iter().find(|r| std::fs::canonicalize(r).is_ok_and(|c| c == canonical)).expect("T25");
    open(&mut s, &from_recent);
    assert!(s.with(|e, _| e.is_foreign_read_only() && e.file_name.as_deref() == Some("sample.oas")), "T25: read only, its own name");
    assert_eq!(texts(&mut s), vec!["日本\u{3000}亜".to_string(), "ABC\u{fffd}".into()], "T25");
    drop(s);
    std::fs::remove_dir_all(&dir).ok();
}

/// T35 T36 T43 T34: the bytes decide. A `.bin` of OASYS bytes opens as OASYS; a `.bin` of other bytes and an `.oas` of no OASYS bytes do not (a message);
/// an `.oas` holding a .docx opens as the .docx; `.oa3` says the version is not opened. The host's bytes take the same way.
fn by_the_bytes() {
    let mut s = Scenario::start_view();
    let dir = s.screenshot_path("oasys-bytes").with_extension("");
    std::fs::create_dir_all(&dir).unwrap();
    let bin = dir.join("special.bin");
    std::fs::write(&bin, oa2()).unwrap();
    open(&mut s, &bin);
    assert!(s.with(|e, _| e.is_foreign_read_only()), "T36: a .bin of OASYS bytes");
    assert_eq!(texts(&mut s)[0], "┌─┐", "T36");

    let not_oasys = crate::shell::i18n::text("file.oasys-not-oasys").to_string();
    for (name, bytes) in [("random.oas", b"\x01\x02\x03 not an OASYS file".to_vec()), ("v10.oa3", b"\xf1\x10\x80\x01 an unknown version".to_vec())] {
        let path = dir.join(name);
        std::fs::write(&path, &bytes).unwrap();
        s.update(|e, w, cx| e.open_path(path.clone(), None, w, cx));
        s.wait(1000);
        assert!(s.with(|e, _| e.status.as_deref().is_some_and(|t| t.contains(&not_oasys))), "T35 T43: {name}: {:?}", s.with(|e, _| e.status.clone()));
        assert_ne!(s.with(|e, _| e.path.clone()), Some(path.clone()), "T43: no blank document for {name}");
    }
    assert!(crate::shell::foreign::ForeignFormat::detect("random.bin", b"\x01\x02\x03").is_none(), "T36: a .bin of other bytes is not OASYS");
    assert!(crate::shell::foreign::ForeignFormat::detect("x.txt", &online()).is_some(), "T35: OASYS bytes named .txt");

    // An .oas holding a .docx opens as the .docx (D8 A).
    let docx = ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap();
    assert!(crate::shell::foreign::ForeignFormat::detect("letter.oas", &docx).is_none(), "T35: a .docx named .oas");

    // T34: the host's `openFile` (the browser's way in with bytes; the page's own file picker takes `open_web_bytes`, which asks the same
    // `ForeignFormat::detect` and `read`).
    s.update(|e, w, cx| e.host_load("web.oas".into(), online(), "1".into(), None, false, None, false, w, cx)).expect("T34: the host's OASYS file opens");
    assert!(s.with(|e, _| e.is_foreign_read_only() && e.file_name.as_deref() == Some("web.oas")), "T34");
    assert_eq!(texts(&mut s)[0], "日本\u{3000}亜", "T34");
    assert!(s.with(|e, _| e.status.as_deref().is_some_and(|t| t.starts_with(&*crate::shell::i18n::text("view.oasys-read-only-notice")) || t.contains("OASYS"))), "T34 T07");
    drop(s);
    std::fs::remove_dir_all(&dir).ok();
}
