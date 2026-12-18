// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0173 scenario tests (`tasks/doc/test-design/K0173-foreign-format-name-save.md`, T01-T13, T20-T23, T25-T28, T30-T32).
//!
//! Covers:
//! - T01/T03: Desktop `open_path` keeps original names and remembers original folders for unwritable imported formats (`origin_folder`), keeps writable paths for `odt`/`xls`/`ods`/`odp`.
//! - T02/T25: Browser `apply_opened` keeps original names for all non-template formats (including `hwpx`/`hwp`/`epub`/`odt`/`xls`/`ods`/`odp`/`doc`/`ppt`/`xlsb`).
//! - T04: Desktop ⌘S on writable foreign formats (`odt`, `xls`, `ods`, `odp`, `md`, `markdown`, `csv`, `tsv`, `tab`) overwrites in place in the original format without any dialog and persists edits on reopen.
//! - T05/T06/T07: Desktop ⌘S on unwritable imported formats (`hwpx`, `hwp`, `epub`, `doc`, `rtf`, `txt`, `text`, `log`, `html`, `htm`, `xml`, `ppt`, `pps`, `xlsb`, `xlk`, `json`) shows R4 notice (`{name}`, `{from}`, `{ext}`), Cancel writes nothing and keeps dirty, OK opens Save As proposing `{stem}.{own_ext}` in the original folder, leaves original file byte-identical, and subsequent ⌘S overwrites the new file directly without notice or dialog.
//! - T08: Desktop ⌘⇧S (Save As) shows no R4 notice (D6), defaults format dropdown to the current format for writable foreign formats (`odt`/`xls`/`ods`/`odp`), and proposes `{stem}.{own_ext}` + original folder for unwritable formats.
//! - T09/T10/T28: Close-save confirmation (`ask_to_save` / `save_then`) for writable (`odt`/`xls`/`ods`/`odp`) and unwritable (`hwpx`/`doc`/`txt`/`html`/`ppt`/`xlsb`) formats, including two-window sequence (odt + hwpx).
//! - T11/T12/T21: Recent files list records the original path on open and keeps it after Save As to a new `.docx` (D7); unchanged regression formats (`pdf`, `jtd`, `docx`, etc.).
//! - T13: Compatibility confirmation (`shell.save-loss`) fires for `odt`, `ods`, `xls`, `odp` when unkept features are present; Cancel aborts, Continue writes and is not asked again.
//! - T30: Host save (`MemoryHost`) overwrites `odt`/`xls`/`ods`/`odp` via `saveFile` in original format bytes, and routes `hwpx`/`epub`/`doc`/`rtf`/`txt`/`html`/`ppt`/`xlsb` through R4 notice -> `saveFileAs` with proposed name.
//! - T31: Browser no-host save (`save_local_download` + `local_save::take_local_downloads`) downloads `odt`/`xls`/`ods`/`odp` directly in original format/name and routes `hwpx`/`doc`/`ppt`/`xlsb` through R4 notice -> `{stem}.{own_ext}` download.
//! - T32: AutoRecover snapshot (`write_autorecover_snapshot`) never writes to original unwritable file and writes a native snapshot in the AutoRecover folder.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use ibis_doc_model::{BorderStyle, CellRange, Command, FlowBorder, FlowRow, FlowRowLine, FlowTable, Rgb, Sparkline, SparklineGroup, SparklineKind, Transition};
use ibis_formats::Kind;

use crate::docx::scenarios::DocSteps;
use crate::shell::actions::{Save, SaveAs};
use crate::shell::host::{self, HostCapabilities, HostOptions, MemoryHost};
use crate::shell::local_save;
use crate::shell::scenario::{Scenario, button_probe, repo_root};
use crate::xlsx::scenarios::SheetSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0173_t01_t02_t03_open_names_and_paths", t01_t02_t03_open_names_and_paths),
        ("shell::k0173_t04_overwrite_foreign_formats", t04_overwrite_foreign_formats),
        ("shell::k0173_t05_t06_t07_ask_save_as_flow", t05_t06_t07_ask_save_as_flow),
        ("shell::k0173_t08_save_as_defaults_and_no_notice", t08_save_as_defaults_and_no_notice),
        ("shell::k0173_t09_t10_t28_close_save_confirmation", t09_t10_t28_close_save_confirmation),
        ("shell::k0173_t11_t12_t21_recent_and_regression", t11_t12_t21_recent_and_regression),
        ("shell::k0173_t13_save_loss_compatibility_confirm", t13_save_loss_compatibility_confirm),
        ("shell::k0173_t30_host_save_unified", t30_host_save_unified),
        ("shell::k0173_t31_browser_local_download", t31_browser_local_download),
        ("shell::k0173_t32_autorecover_leaves_original_intact", t32_autorecover_leaves_original_intact),
    ]
}

// ---------------------------------------------------------------------------
// Synthetic minimal fixture builders (self-contained, no external samples)
// ---------------------------------------------------------------------------

fn read_bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn minimal_hwpx() -> Vec<u8> {
    let package = r#"<package xmlns="http://www.idpf.org/2007/opf/"><manifest><item id="s" href="section0.xml"/></manifest><spine><itemref idref="s"/></spine></package>"#;
    let section = r#"<hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph"><hp:p><hp:run><hp:t>Hancom HWPX sample</hp:t></hp:run></hp:p></hs:sec>"#;
    let mut writer = ibis_formats::ibis_ooxml::zip::Writer::new();
    for (name, bytes) in [
        ("mimetype", b"application/hwp+zip".as_slice()),
        ("Contents/content.hpf", package.as_bytes()),
        ("Contents/section0.xml", section.as_bytes()),
    ] {
        writer.add(name, Default::default(), bytes).unwrap();
    }
    writer.finish().unwrap()
}

/// Minimal HWP 5.0 CFB document with a single paragraph (built from the Hancom HWP 5.0 spec).
fn minimal_hwp() -> Vec<u8> {
    use ibis_formats::ibis_ooxml::cfb::{self, Item};
    let mut header = vec![0u8; 256];
    header[..17].copy_from_slice(b"HWP Document File");
    header[32..36].copy_from_slice(&0x0501_0001u32.to_le_bytes());
    let mut body = Vec::new();
    let push_rec = |out: &mut Vec<u8>, tag: u16, level: u16, data: &[u8]| {
        let head = (data.len() as u32) << 20 | u32::from(level) << 10 | u32::from(tag);
        out.extend(head.to_le_bytes());
        out.extend(data);
    };
    push_rec(&mut body, 66, 0, &[0u8; 24]);
    let mut text: Vec<u8> = "HWP5 sample".encode_utf16().flat_map(u16::to_le_bytes).collect();
    text.extend([13u8, 0]);
    push_rec(&mut body, 67, 1, &text);
    let mut doc_info = Vec::new();
    push_rec(&mut doc_info, 16, 0, &[0u8; 26]);
    cfb::write(&[Item::stream("FileHeader", header), Item::stream("DocInfo", doc_info), Item::storage("BodyText"), Item::stream("BodyText/Section0", body)])
}

fn minimal_epub() -> Vec<u8> {
    use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer, crc32};
    let mut zip = Writer::new();
    let mime = b"application/epub+zip";
    zip.add_raw("mimetype", EntryMeta::new(), 0, crc32(mime), mime.len(), mime).unwrap();
    zip.add("META-INF/container.xml", EntryMeta::new(), br#"<container><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#).unwrap();
    zip.add("content.opf", EntryMeta::new(), br#"<package version="3.0"><metadata><title>EPUB</title></metadata><manifest><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#).unwrap();
    zip.add("c1.xhtml", EntryMeta::new(), br#"<html><body><p>EPUB body</p></body></html>"#).unwrap();
    zip.finish().unwrap()
}

fn minimal_odt() -> Vec<u8> {
    let blank = ibis_formats::blank_file(Kind::Document).unwrap();
    let opened = ibis_formats::open(blank).unwrap();
    ibis_odf::export_docx_to_odt(&opened.presentation).unwrap()
}

fn minimal_ods() -> Vec<u8> {
    let blank = ibis_formats::blank_file(Kind::Workbook).unwrap();
    let opened = ibis_formats::open(blank).unwrap();
    ibis_odf::write_ods(&opened.presentation).unwrap()
}

fn minimal_odp() -> Vec<u8> {
    std::fs::read(repo_root().join("test/editing/pptx-plan.odp")).unwrap()
}

fn minimal_xls() -> Vec<u8> {
    let blank = ibis_formats::blank_file(Kind::Workbook).unwrap();
    let opened = ibis_formats::open(blank).unwrap();
    ibis_formats::write_xls(&opened.presentation).unwrap()
}

fn minimal_rtf() -> Vec<u8> {
    br"{\rtf1\ansi{\fonttbl\f0 Arial;}\f0 Hello RTF\par}".to_vec()
}

fn minimal_html() -> Vec<u8> {
    b"<!doctype html><html><body><p>Hello HTML</p></body></html>".to_vec()
}

fn minimal_json_table() -> Vec<u8> {
    br#"[{"name":"Alpha","qty":10},{"name":"Beta","qty":20}]"#.to_vec()
}

fn minimal_xml_view() -> Vec<u8> {
    b"<?xml version=\"1.0\" encoding=\"UTF-8\"?><invoice><item>Pencil</item></invoice>".to_vec()
}

fn minimal_lawtext() -> Vec<u8> {
    "平成元年法律第一号\n第一条　この法律は試験を目的とする。\n".as_bytes().to_vec()
}

fn minimal_doc() -> Vec<u8> {
    std::fs::read(repo_root().join("test/editing/legacy-compat.doc")).unwrap()
}

fn minimal_ppt() -> Vec<u8> {
    std::fs::read(repo_root().join("test/editing/legacy-compat.ppt")).unwrap()
}

fn minimal_xlsb() -> Vec<u8> {
    std::fs::read(repo_root().join("test/editing/xlsb-features.xlsb")).unwrap()
}

fn minimal_pdf() -> Vec<u8> {
    std::fs::read(repo_root().join("test/editing/docx-smartart-word-align.pdf")).unwrap()
}

fn minimal_jtd() -> Vec<u8> {
    std::fs::read(repo_root().join("test/fixtures/jtd/synthetic.jtd")).unwrap()
}

fn minimal_vsdx() -> Vec<u8> {
    let blank = ibis_formats::blank(Kind::Diagram);
    let facts = ibis_formats::save_format::SaveFacts { kind: Kind::Diagram, marp: false, law: false };
    let req = ibis_doc_service::save_bytes::SaveRequest { model: &blank, source: None, name: "native.vsdx", facts, sheet: 0, copy: false };
    ibis_doc_service::save_bytes::bytes(&req).unwrap().bytes
}

fn is_odf_with_mime(bytes: &[u8], expected: &str) -> bool {
    if !bytes.starts_with(b"PK\x03\x04") {
        return false;
    }
    let Some(at) = bytes.windows(8).position(|w| w == b"mimetype") else {
        return false;
    };
    let rest = String::from_utf8_lossy(&bytes[at + 8..(at + 8 + 80).min(bytes.len())]);
    rest.starts_with(expected)
}

/// Open a file on disk through the real desktop `BaseEditor::open_path` (`open_read`).
fn open_desktop_file(s: &mut Scenario, path: &Path) {
    let before_id = s.with(|e, _| (e.has_document, e.file_name.clone()));
    let p = path.to_path_buf();
    s.update(|e, w, cx| e.open_path(p, None, w, cx));
    for _ in 0..80 {
        s.settle();
        let ready = s.with(|e, _| {
            !e.loading
                && e.has_document
                && (!before_id.0 || e.file_name != before_id.1 || e.path.as_deref() == Some(path))
        });
        if ready {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    s.settle();
}

/// Apply one dirty edit matching the open document kind (same gestures as `save_format_by_name`).
fn apply_small_edit(s: &mut Scenario, marker: &str) {
    match s.with(|e, _| e.kind()) {
        Kind::Document => {
            let (id, _) = s.paragraph(0);
            s.click_text(ibis_doc_model::FlowPos::new(id, 0));
            s.type_text(marker);
        }
        Kind::Workbook => {
            s.click_cell("A1");
            s.type_text(marker);
            s.key("enter");
        }
        Kind::Presentation => {
            let has_shape = s.with(|e, _| e.presentation().slide(e.current_slide).is_some_and(|sl| !sl.shapes.is_empty()));
            if has_shape {
                s.double_click_shape(0);
                s.type_text(marker);
                s.key("escape");
            } else {
                let marker = marker.to_string();
                s.update(|e, _, cx| {
                    let slide = e.current_slide;
                    e.run(vec![Command::SetNotes { slide, notes: marker }], cx);
                });
            }
        }
        Kind::Diagram => {
            let marker = marker.to_string();
            s.update(|e, _, cx| {
                let slide = e.current_slide;
                e.run(vec![Command::SetNotes { slide, notes: marker }], cx);
            });
        }
        Kind::Pdf => {}
    }
    s.settle();
}

// ---------------------------------------------------------------------------
// T01 / T02 / T03: Open names, paths, origin_folder on Desktop & Browser
// ---------------------------------------------------------------------------

fn t01_t02_t03_open_names_and_paths() {
    let dir = Scenario::start_view().dir();
    let cases: Vec<(&str, Vec<u8>, bool, bool)> = vec![
        // (filename, bytes, expect_has_path, expect_template)
        ("native.docx", ibis_formats::blank_file(Kind::Document).unwrap(), true, false),
        ("native.xlsx", ibis_formats::blank_file(Kind::Workbook).unwrap(), true, false),
        ("native.pptx", ibis_formats::blank_file(Kind::Presentation).unwrap(), true, false),
        ("native.vsdx", minimal_vsdx(), true, false),
        // Writable foreign formats (R1, R2: original name + path retained)
        ("report.odt", minimal_odt(), true, false),
        ("book.xls", minimal_xls(), true, false),
        ("sheet.ods", minimal_ods(), true, false),
        ("deck.odp", minimal_odp(), true, false),
        ("note.md", b"# Heading\n\nBody\n".to_vec(), true, false),
        ("note.markdown", b"# Heading\n\nBody\n".to_vec(), true, false),
        ("grid.csv", b"a,b\r\n1,2\r\n".to_vec(), true, false),
        ("grid.tsv", b"a\tb\r\n1\t2\r\n".to_vec(), true, false),
        ("grid.tab", b"a\tb\r\n1\t2\r\n".to_vec(), true, false),
        ("statute.lawtext", minimal_lawtext(), true, false),
        // Unwritable imported formats (R1, R4: original name kept, path = None, origin_folder = Some(dir))
        ("hancom-sample.hwpx", minimal_hwpx(), false, false),
        ("hancom-old.hwp", minimal_hwp(), false, false),
        ("ebook.epub", minimal_epub(), false, false),
        ("legacy.doc", minimal_doc(), false, false),
        ("rich.rtf", minimal_rtf(), false, false),
        ("plain.txt", b"Hello TXT\n".to_vec(), false, false),
        ("plain.text", b"Hello TEXT\n".to_vec(), false, false),
        ("app.log", b"2026-12-12 INFO ok\n".to_vec(), false, false),
        ("page.html", minimal_html(), false, false),
        ("page.htm", minimal_html(), false, false),
        ("invoice.xml", minimal_xml_view(), false, false),
        ("legacy.ppt", minimal_ppt(), false, false),
        ("show.pps", minimal_ppt(), false, false),
        ("binary.xlsb", minimal_xlsb(), false, false),
        ("backup.xlk", minimal_xls(), false, false),
        ("table.json", minimal_json_table(), false, false),
        // Templates (D1: open as untitled new document, path = None)
        ("tmpl.dotx", ibis_formats::blank_file(Kind::Document).unwrap(), false, true),
        ("tmpl.xltx", ibis_formats::blank_file(Kind::Workbook).unwrap(), false, true),
        ("tmpl.potx", ibis_formats::blank_file(Kind::Presentation).unwrap(), false, true),
        ("tmpl.dot", minimal_doc(), false, true),
        ("tmpl.pot", minimal_ppt(), false, true),
        ("tmpl.ott", minimal_odt(), false, true),
        ("tmpl.ots", minimal_ods(), false, true),
        ("tmpl.otp", minimal_odp(), false, true),
        // Read-only formats (original name kept)
        ("manual.pdf", minimal_pdf(), true, false),
        ("ichitaro.jtd", minimal_jtd(), true, false),
    ];

    for (name, bytes, expect_has_path, expect_template) in &cases {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        let mut s = Scenario::start_view();
        open_desktop_file(&mut s, &path);

        let (file_name, got_path, dialog_folder, dialog_name) = s.with(|e, _| {
            (
                e.file_name.as_ref().map(|n| n.to_string()),
                e.path.clone(),
                e.save_dialog_folder(),
                e.save_dialog_name().to_string(),
            )
        });
        if *expect_template {
            assert_ne!(file_name.as_deref(), Some(*name), "T01 template {name} must open as untitled, got {file_name:?}");
            assert!(got_path.is_none(), "T03 template {name} must have path = None");
        } else {
            assert_eq!(file_name.as_deref(), Some(*name), "T01 desktop open must keep original name for {name}");
            if *expect_has_path {
                assert_eq!(got_path.as_deref(), Some(path.as_path()), "T03 writable/read-only {name} must retain original path");
            } else {
                assert!(got_path.is_none(), "T03 AskSaveAs {name} must have path = None so original is never overwritten");
                assert_eq!(dialog_folder, dir, "T03 AskSaveAs {name} must remember original folder");
                assert_ne!(dialog_name, *name, "T03 AskSaveAs {name} must propose native extension, got {dialog_name}");
            }
        }
    }

    // T02 & T25: Browser `apply_opened` keeps original names for all non-template formats (no hwpx/hwp/epub rename!).
    let browser_cases: Vec<(&str, Vec<u8>, bool)> = vec![
        ("hancom-sample.hwpx", minimal_hwpx(), false),
        ("hancom-old.hwp", minimal_hwp(), false),
        ("ebook.epub", minimal_epub(), false),
        ("report.odt", minimal_odt(), false),
        ("book.xls", minimal_xls(), false),
        ("sheet.ods", minimal_ods(), false),
        ("deck.odp", minimal_odp(), false),
        ("legacy.doc", minimal_doc(), false),
        ("legacy.ppt", minimal_ppt(), false),
        ("binary.xlsb", minimal_xlsb(), false),
        ("tmpl.dotx", ibis_formats::blank_file(Kind::Document).unwrap(), true),
        ("tmpl.ott", minimal_odt(), true),
    ];
    for (name, bytes, expect_template) in browser_cases {
        let mut s = Scenario::start_view();
        let opened = crate::shell::fixed_layout::open_any(name, bytes).unwrap_or_else(|e| panic!("open_any({name}): {e}"));
        s.update(|e, w, cx| e.apply_opened(name.into(), opened, None, w, cx));
        s.settle();
        let file_name = s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string()));
        if expect_template {
            assert_ne!(file_name.as_deref(), Some(name), "T02 browser template {name} must open as untitled");
        } else {
            assert_eq!(file_name.as_deref(), Some(name), "T02/T25 browser apply_opened must keep original name for {name}");
        }
    }
}

// ---------------------------------------------------------------------------
// T04: Desktop ⌘S on writable foreign formats overwrites in original format
// ---------------------------------------------------------------------------

fn t04_overwrite_foreign_formats() {
    let cases: Vec<(&str, Vec<u8>, &str)> = vec![
        ("t04-doc.odt", minimal_odt(), "odt"),
        ("t04-book.xls", minimal_xls(), "xls"),
        ("t04-sheet.ods", minimal_ods(), "ods"),
        ("t04-deck.odp", minimal_odp(), "odp"),
        ("t04-note.md", b"# Title\n\nInitial\n".to_vec(), "md"),
        ("t04-note.markdown", b"# Title\n\nInitial\n".to_vec(), "md"),
        ("t04-grid.csv", b"a,b\r\n1,2\r\n".to_vec(), "csv"),
        ("t04-grid.tsv", b"a\tb\r\n1\t2\r\n".to_vec(), "tsv"),
        ("t04-grid.tab", b"a\tb\r\n1\t2\r\n".to_vec(), "tsv"),
    ];

    for (name, bytes, check_kind) in cases {
        let mut s = Scenario::start_view();
        let path = s.dir().join(name);
        std::fs::write(&path, &bytes).unwrap();
        open_desktop_file(&mut s, &path);

        let marker = format!("K0173-T04-{check_kind}");
        apply_small_edit(&mut s, &marker);
        assert!(s.with(|e, _| e.is_dirty()), "T04 {name}: must be dirty after edit");

        button_probe::catch_save_as(true);
        s.update(|e, w, cx| e.save(&Save, w, cx));
        for _ in 0..30 {
            s.settle();
            if s.with(|e, _| !e.is_dirty()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        let save_as_asks = button_probe::save_as_asks();
        button_probe::catch_save_as(false);

        assert_eq!(save_as_asks, 0, "T04 {name}: ⌘S must overwrite directly without Save As dialog");
        assert!(s.with(|e, _| e.ask.is_none()), "T04 {name}: ⌘S must not show R4 notice");
        assert!(s.with(|e, _| !e.is_dirty()), "T04 {name}: clean after overwrite");
        assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some(name), "T04 {name}: keeps original name");

        let saved = read_bytes(&path);
        match check_kind {
            "odt" => assert!(is_odf_with_mime(&saved, "application/vnd.oasis.opendocument.text"), "T04 {name} must remain ODT"),
            "ods" => assert!(is_odf_with_mime(&saved, "application/vnd.oasis.opendocument.spreadsheet"), "T04 {name} must remain ODS"),
            "odp" => assert!(is_odf_with_mime(&saved, "application/vnd.oasis.opendocument.presentation"), "T04 {name} must remain ODP"),
            "xls" => assert!(saved.starts_with(b"\xD0\xCF\x11\xE0"), "T04 {name} must remain CFB/BIFF8, not ZIP"),
            "md" => assert!(String::from_utf8_lossy(&saved).contains(&marker), "T04 {name} must contain edited markdown"),
            "csv" | "tsv" => assert!(String::from_utf8_lossy(&saved).contains(&marker), "T04 {name} must contain edited cell"),
            _ => {}
        }

        // Reopen and verify edit persisted (drop `s` first so only one Scenario lives at a time).
        drop(s);
        let mut s2 = Scenario::start_view();
        open_desktop_file(&mut s2, &path);
        let reopened_text = s2.with(|e, _| match e.kind() {
            Kind::Document => e.presentation().flow.as_ref().map(|f| format!("{f:?}")).unwrap_or_default(),
            Kind::Workbook => format!("{:?}", e.presentation().slides),
            Kind::Presentation => format!("{:?}", e.presentation().slides),
            _ => String::new(),
        });
        assert!(reopened_text.contains(&marker), "T04 {name}: marker {marker} missing after reopen");
    }
}

// ---------------------------------------------------------------------------
// T05 / T06 / T07 / T26: Desktop ⌘S on AskSaveAs formats (R4 notice -> Save As -> overwrite new)
// ---------------------------------------------------------------------------

fn t05_t06_t07_ask_save_as_flow() {
    let cases: Vec<(&str, Vec<u8>, &str, &str)> = vec![
        ("hancom-sample.hwpx", minimal_hwpx(), "hancom-sample.docx", ".hwpx"),
        ("hancom-old.hwp", minimal_hwp(), "hancom-old.docx", ".hwp"),
        ("ebook.epub", minimal_epub(), "ebook.docx", ".epub"),
        ("legacy.doc", minimal_doc(), "legacy.docx", ".doc"),
        ("rich.rtf", minimal_rtf(), "rich.docx", ".rtf"),
        ("plain.txt", b"Hello TXT\n".to_vec(), "plain.docx", ".txt"),
        ("plain.text", b"Hello TEXT\n".to_vec(), "plain.docx", ".text"),
        ("app.log", b"INFO line\n".to_vec(), "app.docx", ".log"),
        ("page.html", minimal_html(), "page.docx", ".html"),
        ("page.htm", minimal_html(), "page.docx", ".htm"),
        ("invoice.xml", minimal_xml_view(), "invoice.docx", ".xml"),
        ("legacy.ppt", minimal_ppt(), "legacy.pptx", ".ppt"),
        ("show.pps", minimal_ppt(), "show.pptx", ".pps"),
        ("binary.xlsb", minimal_xlsb(), "binary.xlsx", ".xlsb"),
        ("backup.xlk", minimal_xls(), "backup.xlsx", ".xlk"),
        ("table.json", minimal_json_table(), "table.xlsx", ".json"),
    ];

    for (name, bytes, expected_new_name, expected_from) in cases {
        let mut s = Scenario::start_view();
        let dir = s.dir();
        let orig_path = dir.join(name);
        let target_path = dir.join(expected_new_name);
        let _ = std::fs::remove_file(&target_path);
        std::fs::write(&orig_path, &bytes).unwrap();
        let orig_bytes = read_bytes(&orig_path);

        open_desktop_file(&mut s, &orig_path);
        apply_small_edit(&mut s, "K0173-T05");
        assert!(s.with(|e, _| e.is_dirty()), "T05 {name}: dirty before save");

        // Trigger ⌘S -> R4 notice dialog opens.
        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        let msg = s.with(|e, _| e.ask.as_ref().map(|a| a.message.to_string())).unwrap_or_else(|| panic!("T05 {name}: expected R4 notice ask dialog"));
        let expected_ext = format!(".{}", expected_new_name.rsplit('.').next().unwrap());
        assert!(msg.contains(name), "T05 {name}: notice must contain original name: {msg}");
        assert!(msg.contains(expected_from), "T05 {name}: notice must contain source format {expected_from}: {msg}");
        assert!(msg.contains(&expected_ext), "T05 {name}: notice must contain target ext {expected_ext}: {msg}");

        // T06: Cancel notice -> nothing written, still dirty, original file untouched.
        s.update(|e, _, cx| e.answer_ask(false, cx));
        s.settle();
        assert!(!target_path.exists(), "T06 {name}: cancel must not write {expected_new_name}");
        assert!(s.with(|e, _| e.is_dirty()), "T06 {name}: cancel must keep dirty");
        assert_eq!(read_bytes(&orig_path), orig_bytes, "T06 {name}: original bytes unchanged");

        // T05: Trigger ⌘S again -> check proposed dialog folder & name, answer OK, supply target path.
        assert_eq!(s.with(|e, _| e.save_dialog_name().to_string()), expected_new_name, "T05 {name}: proposed save_dialog_name");
        assert_eq!(s.with(|e, _| e.save_dialog_folder()), dir, "T05 {name}: proposed save_dialog_folder must be original folder");

        button_probe::answer_paths_with(Some(target_path.clone()));
        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.ask.is_some()), "T05 {name}: notice opens on second ⌘S");
        s.update(|e, _, cx| e.answer_ask(true, cx));
        for _ in 0..40 {
            s.settle();
            if target_path.exists() && s.with(|e, _| !e.is_dirty()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        button_probe::answer_paths_with(None);

        assert!(target_path.exists(), "T05 {name}: saved {expected_new_name} must exist");
        assert!(read_bytes(&target_path).starts_with(b"PK"), "T05 {name}: saved file must be OOXML ZIP");
        assert_eq!(read_bytes(&orig_path), orig_bytes, "T05 {name}: original file must remain byte-identical");

        // T07: After Save As, window owns new name & path; next ⌘S overwrites directly with no notice or Save As dialog.
        assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some(expected_new_name), "T07 {name}: window now has new name");
        assert_eq!(s.with(|e, _| e.path.clone()).as_deref(), Some(target_path.as_path()), "T07 {name}: window now has new path");

        apply_small_edit(&mut s, "K0173-T07");
        button_probe::catch_save_as(true);
        s.update(|e, w, cx| e.save(&Save, w, cx));
        for _ in 0..30 {
            s.settle();
            if s.with(|e, _| !e.is_dirty()) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        let asks = button_probe::save_as_asks();
        button_probe::catch_save_as(false);
        assert_eq!(asks, 0, "T07 {name}: subsequent ⌘S must not open Save As");
        assert!(s.with(|e, _| e.ask.is_none()), "T07 {name}: subsequent ⌘S must not show R4 notice");
        assert!(s.with(|e, _| !e.is_dirty()), "T07 {name}: clean after second save");
        assert_eq!(read_bytes(&orig_path), orig_bytes, "T07 {name}: original file still byte-identical");
    }
}

// ---------------------------------------------------------------------------
// T08 / T27: Save As (⌘⇧S) defaults & no R4 notice (D6)
// ---------------------------------------------------------------------------

fn t08_save_as_defaults_and_no_notice() {
    // Writable foreign formats: Save As proposes original name & puts original format first in dropdown.
    for (name, bytes, expected_first_ext) in [
        ("t08.odt", minimal_odt(), "odt"),
        ("t08.xls", minimal_xls(), "xls"),
        ("t08.ods", minimal_ods(), "ods"),
        ("t08.odp", minimal_odp(), "odp"),
    ] {
        let mut s = Scenario::start_view();
        let path = s.dir().join(name);
        std::fs::write(&path, &bytes).unwrap();
        open_desktop_file(&mut s, &path);

        let (dialog_name, first_ext) = s.with(|e, _| {
            let formats = e.save_formats();
            let first = formats.first().and_then(|f| f.extensions.first()).cloned().unwrap_or_default();
            (e.save_dialog_name().to_string(), first)
        });
        assert_eq!(dialog_name, name, "T08 {name}: Save As keeps original name");
        assert_eq!(first_ext, expected_first_ext, "T08 {name}: Save As defaults format dropdown to {expected_first_ext}");
    }

    // Unwritable imported formats: Save As shows NO R4 notice (D6), proposes `{stem}.{own_ext}` in original folder.
    for (name, bytes, expected_name) in [
        ("t08.hwpx", minimal_hwpx(), "t08.docx"),
        ("t08.doc", minimal_doc(), "t08.docx"),
        ("t08.ppt", minimal_ppt(), "t08.pptx"),
        ("t08.xlsb", minimal_xlsb(), "t08.xlsx"),
    ] {
        let mut s = Scenario::start_view();
        let dir = s.dir();
        let path = dir.join(name);
        std::fs::write(&path, &bytes).unwrap();
        open_desktop_file(&mut s, &path);

        button_probe::catch_save_as(true);
        s.update(|e, w, cx| e.save_as(&SaveAs, w, cx));
        s.settle();
        let asks = button_probe::save_as_asks();
        button_probe::catch_save_as(false);

        assert_eq!(asks, 1, "T08/T27 {name}: ⌘⇧S opens Save As directly");
        assert!(s.with(|e, _| e.ask.is_none()), "T08 {name}: ⌘⇧S must NOT show R4 notice (D6)");
        assert_eq!(s.with(|e, _| e.save_dialog_name().to_string()), expected_name, "T08 {name}: proposed name");
        assert_eq!(s.with(|e, _| e.save_dialog_folder()), dir, "T08 {name}: proposed folder");
    }
}

// ---------------------------------------------------------------------------
// T09 / T10 / T28: Close-save confirmation (`ask_to_save` / `save_then`)
// ---------------------------------------------------------------------------

fn t09_t10_t28_close_save_confirmation() {
    // 1. Overwrite formats: `save_then` overwrites original directly and runs continuation.
    for (name, bytes) in [
        ("close-doc.odt", minimal_odt()),
        ("close-book.xls", minimal_xls()),
        ("close-sheet.ods", minimal_ods()),
        ("close-deck.odp", minimal_odp()),
    ] {
        let mut s = Scenario::start_view();
        let path = s.dir().join(name);
        std::fs::write(&path, &bytes).unwrap();
        open_desktop_file(&mut s, &path);
        apply_small_edit(&mut s, "K0173-T09");

        s.update(|e, _, cx| e.ask_to_save(false, cx));
        s.settle();
        assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some(name), "T09 {name}: confirm displays original name");

        let ran = Rc::new(std::cell::Cell::new(false));
        let ran_c = ran.clone();
        s.update(|e, w, cx| {
            e.save_confirm_dialog_open = false;
            e.save_then(w, cx, move |_, _, _| ran_c.set(true));
        });
        for _ in 0..40 {
            s.settle();
            if ran.get() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        assert!(ran.get(), "T09/T28 {name}: save_then completed overwrite and ran continuation");
        assert!(s.with(|e, _| e.ask.is_none() && !e.is_dirty()), "T09 {name}: no R4 notice and clean");
    }

    // 2. AskSaveAs formats (T09 + T10 second window case): `save_then` shows R4 notice -> OK -> Save As -> runs continuation, original unchanged.
    for (name, bytes, new_name) in [
        ("close-hancom.hwpx", minimal_hwpx(), "close-hancom.docx"),
        ("close-legacy.doc", minimal_doc(), "close-legacy.docx"),
        ("close-plain.txt", b"hello\n".to_vec(), "close-plain.docx"),
        ("close-page.html", minimal_html(), "close-page.docx"),
        ("close-deck.ppt", minimal_ppt(), "close-deck.pptx"),
        ("close-book.xlsb", minimal_xlsb(), "close-book.xlsx"),
    ] {
        let mut s = Scenario::start_view();
        let dir = s.dir();
        let orig = dir.join(name);
        let target = dir.join(new_name);
        let _ = std::fs::remove_file(&target);
        std::fs::write(&orig, &bytes).unwrap();
        let orig_bytes = read_bytes(&orig);

        open_desktop_file(&mut s, &orig);
        apply_small_edit(&mut s, "K0173-T09-ASK");
        assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some(name));

        let ran = Rc::new(std::cell::Cell::new(false));
        let ran_c = ran.clone();
        button_probe::answer_paths_with(Some(target.clone()));
        s.update(|e, w, cx| e.save_then(w, cx, move |_, _, _| ran_c.set(true)));
        s.settle();
        assert!(s.with(|e, _| e.ask.is_some()), "T09/T10 {name}: save_then must show R4 notice");
        assert!(!ran.get(), "T09 {name}: continuation must wait for save");
        s.update(|e, _, cx| e.answer_ask(true, cx));
        for _ in 0..40 {
            s.settle();
            if ran.get() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        button_probe::answer_paths_with(None);
        assert!(ran.get(), "T09/T10 {name}: continuation ran after Save As");
        assert!(target.exists(), "T09 {name}: saved {new_name}");
        assert_eq!(read_bytes(&orig), orig_bytes, "T09 {name}: original file unchanged");
    }
}

// ---------------------------------------------------------------------------
// T11 / T12 / T20 / T21 / T22 / T23: Recent files & Regression formats
// ---------------------------------------------------------------------------

fn t11_t12_t21_recent_and_regression() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let hwpx = dir.join("recent-sample.hwpx");
    let docx = dir.join("recent-sample.docx");
    let _ = std::fs::remove_file(&docx);
    std::fs::write(&hwpx, minimal_hwpx()).unwrap();

    // T11/T21: Opening records original path at head of recent_files.
    open_desktop_file(&mut s, &hwpx);
    let recent_after_open: Vec<PathBuf> = s.with(|e, _| e.recent_files.clone());
    assert_eq!(recent_after_open.first(), Some(&hwpx), "T11: recent_files head must be original .hwpx path");

    // Save As to .docx -> new .docx becomes head, original .hwpx remains in recent_files (D7).
    apply_small_edit(&mut s, "K0173-T11");
    button_probe::answer_paths_with(Some(docx.clone()));
    s.update(|e, w, cx| e.save(&Save, w, cx));
    s.settle();
    s.update(|e, _, cx| e.answer_ask(true, cx));
    for _ in 0..40 {
        s.settle();
        if docx.exists() && s.with(|e, _| !e.is_dirty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    button_probe::answer_paths_with(None);

    let recent_after_save: Vec<PathBuf> = s.with(|e, _| e.recent_files.clone());
    assert_eq!(recent_after_save.first(), Some(&docx), "T11: newly saved .docx must be at head");
    assert!(recent_after_save.contains(&hwpx), "T11/D7: original .hwpx entry must remain in recent_files");

    // T21: Reopening from the original path in recent_files opens with original name & AskSaveAs again.
    open_desktop_file(&mut s, &hwpx);
    assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some("recent-sample.hwpx"));
    assert!(s.with(|e, _| e.path.is_none()), "T21: reopened .hwpx from recent stays AskSaveAs");

    // T12: Regression check for unchanged formats (`jtd` read-only, `pdf` stays pdf).
    let jtd = dir.join("reg.jtd");
    std::fs::write(&jtd, minimal_jtd()).unwrap();
    open_desktop_file(&mut s, &jtd);
    assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some("reg.jtd"));
    assert!(s.with(|e, _| e.is_foreign_read_only()), "T12: .jtd remains read-only");

    let pdf = dir.join("reg.pdf");
    std::fs::write(&pdf, minimal_pdf()).unwrap();
    open_desktop_file(&mut s, &pdf);
    assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some("reg.pdf"));
    assert_eq!(s.with(|e, _| e.kind()), Kind::Pdf, "T12: .pdf remains Kind::Pdf");
}

// ---------------------------------------------------------------------------
// T13: Compatibility confirmation (`shell.save-loss`) for odt, ods, xls, odp
// ---------------------------------------------------------------------------

fn t13_save_loss_compatibility_confirm() {
    // 1. ODT: add a table row with `lines` (`odt_unkept` -> `row-lines`).
    {
        let mut s = Scenario::start_view();
        let path = s.dir().join("loss.odt");
        std::fs::write(&path, minimal_odt()).unwrap();
        let before = read_bytes(&path);
        open_desktop_file(&mut s, &path);
        s.update(|e, _, cx| {
            let mut tbl = FlowTable::default();
            let mut row = FlowRow::default();
            let border = FlowBorder { width: 6350, color: Rgb::BLACK, style: BorderStyle::Single, space: 0, art: None, auto: false, theme: None };
            row.lines.push(FlowRowLine { x1: 5_000, y1: 0, x2: 5_000, y2: 5_000, border });
            tbl.rows.push(row);
            let flow = std::sync::Arc::make_mut(e.document.presentation_mut().flow.as_mut().unwrap());
            flow.body.push(ibis_doc_model::Block::Table(tbl));
            cx.notify();
        });
        s.settle();
        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.ask_open()), "T13 .odt: shell.save-loss dialog must open");
        s.update(|e, _, cx| e.answer_ask(false, cx));
        s.settle();
        assert_eq!(read_bytes(&path), before, "T13 .odt: Cancel must not write");

        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        s.update(|e, _, cx| e.answer_ask(true, cx));
        s.wait(300);
        // Second ⌘S is not asked again once acknowledged.
        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        assert!(!s.with(|e, _| e.ask_open()), "T13 .odt: Continue acknowledges and does not ask again");
    }

    // 2. ODS & XLS: add a SparklineGroup (`ods_unkept` / `xls_unkept` -> `sparklines`).
    for (name, bytes) in [("loss.ods", minimal_ods()), ("loss.xls", minimal_xls())] {
        let mut s = Scenario::start_view();
        let path = s.dir().join(name);
        std::fs::write(&path, &bytes).unwrap();
        let before = read_bytes(&path);
        open_desktop_file(&mut s, &path);
        s.update(|e, _, cx| {
            let slide = e.current_slide;
            if let Some(sl) = e.document.presentation_mut().slide_mut(slide) {
                for sh in &mut sl.shapes {
                    if let ibis_doc_model::ShapeKind::Sheet(sheet) = &mut sh.kind {
                        std::sync::Arc::make_mut(sheet).sparklines.push(SparklineGroup {
                            kind: SparklineKind::Line,
                            sparklines: vec![Sparkline {
                                row: 0,
                                column: 1,
                                sheet: None,
                                data: CellRange { first_row: 0, first_column: 0, last_row: 2, last_column: 0 },
                            }],
                            ..Default::default()
                        });
                    }
                }
            }
            cx.notify();
        });
        s.settle();
        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.ask_open()), "T13 {name}: shell.save-loss dialog must open for sparklines");
        s.update(|e, _, cx| e.answer_ask(false, cx));
        s.settle();
        assert_eq!(read_bytes(&path), before, "T13 {name}: Cancel must not write");

        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        s.update(|e, _, cx| e.answer_ask(true, cx));
        s.wait(300);
        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        assert!(!s.with(|e, _| e.ask_open()), "T13 {name}: Continue acknowledges and does not ask again");
    }

    // 3. ODP: add an unsupported slide transition (`morph`, `odp_unkept` -> `transitions`).
    {
        let mut s = Scenario::start_view();
        let path = s.dir().join("loss.odp");
        std::fs::write(&path, minimal_odp()).unwrap();
        let before = read_bytes(&path);
        open_desktop_file(&mut s, &path);
        s.update(|e, _, cx| {
            let slide = e.current_slide;
            e.run(vec![Command::SetTransition { slide, transition: Some(Transition::new("morph")) }], cx);
        });
        s.settle();
        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        assert!(s.with(|e, _| e.ask_open()), "T13 .odp: shell.save-loss dialog must open for morph transition");
        s.update(|e, _, cx| e.answer_ask(false, cx));
        s.settle();
        assert_eq!(read_bytes(&path), before, "T13 .odp: Cancel must not write");

        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        s.update(|e, _, cx| e.answer_ask(true, cx));
        s.wait(300);
        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        assert!(!s.with(|e, _| e.ask_open()), "T13 .odp: Continue acknowledges and does not ask again");
    }
}

// ---------------------------------------------------------------------------
// T30: Host save (`MemoryHost`) unified with desktop policy
// ---------------------------------------------------------------------------

fn start_host_with(name: &str, data: &[u8]) -> (Scenario, MemoryHost, String, String) {
    crate::shell::host_file_dialog::forget_last_folder();
    let host = MemoryHost::new();
    let folder = host.add_folder(None, "Docs", true);
    let file = host.add_file(Some(&folder), name, data);
    host::install(Rc::new(host.clone()), HostCapabilities::all(), HostOptions::default());
    host.set_current(Some(&file));
    let mut s = Scenario::start_view();
    let version = host.version_of(&file).expect("version");
    let (n, d, f) = (name.to_string(), data.to_vec(), folder.clone());
    s.update(|e, w, cx| e.host_load(n, d, version, Some(f), false, None, true, w, cx).expect("host_load"));
    s.settle();
    (s, host, folder, file)
}

fn t30_host_save_unified() {
    // 1. Overwrite formats: `saveFile` writes original format bytes directly.
    for (name, bytes, check_kind) in [
        ("host.odt", minimal_odt(), "odt"),
        ("host.xls", minimal_xls(), "xls"),
        ("host.ods", minimal_ods(), "ods"),
        ("host.odp", minimal_odp(), "odp"),
    ] {
        let (mut s, host, _folder, file) = start_host_with(name, &bytes);
        assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some(name));
        apply_small_edit(&mut s, "K0173-T30");
        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        assert!(host.calls().contains(&"saveFile".to_string()), "T30 {name}: must overwrite via saveFile");
        let saved = host.bytes_of(&file).unwrap();
        match check_kind {
            "odt" => assert!(is_odf_with_mime(&saved, "application/vnd.oasis.opendocument.text")),
            "ods" => assert!(is_odf_with_mime(&saved, "application/vnd.oasis.opendocument.spreadsheet")),
            "odp" => assert!(is_odf_with_mime(&saved, "application/vnd.oasis.opendocument.presentation")),
            "xls" => assert!(saved.starts_with(b"\xD0\xCF\x11\xE0")),
            _ => {}
        }
        host::uninstall();
    }

    // 2. AskSaveAs formats: R4 notice -> OK -> host Save As dialog with `{stem}.{own_ext}` -> `saveFileAs`, original untouched.
    for (name, bytes, expected_new) in [
        ("hancom-sample.hwpx", minimal_hwpx(), "hancom-sample.docx"),
        ("ebook.epub", minimal_epub(), "ebook.docx"),
        ("legacy.doc", minimal_doc(), "legacy.docx"),
        ("note.rtf", minimal_rtf(), "note.docx"),
        ("plain.txt", b"Hello\n".to_vec(), "plain.docx"),
        ("page.html", minimal_html(), "page.docx"),
        ("legacy.ppt", minimal_ppt(), "legacy.pptx"),
        ("binary.xlsb", minimal_xlsb(), "binary.xlsx"),
    ] {
        let (mut s, host, folder, file) = start_host_with(name, &bytes);
        assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some(name), "T30 {name}: host keeps original name");
        apply_small_edit(&mut s, "K0173-T30-ASK");
        s.update(|e, w, cx| e.save(&Save, w, cx));
        s.settle();
        assert!(!host.calls().contains(&"saveFile".to_string()), "T30 {name}: must NOT call saveFile");
        assert!(s.with(|e, _| e.ask.is_some()), "T30 {name}: must show R4 notice");
        s.update(|e, _, cx| e.answer_ask(true, cx));
        s.settle();
        assert!(s.with(|e, _| e.host.dialog.is_some()), "T30 {name}: host Save As dialog opens after OK");
        s.update(|e, w, cx| e.host_fd_confirm(w, cx));
        s.settle();
        let saved_id = host.find_file(Some(&folder), expected_new).unwrap_or_else(|| panic!("T30 {name}: expected {expected_new} in host"));
        assert!(host.bytes_of(&saved_id).unwrap().starts_with(b"PK"), "T30 {name}: saved OOXML");
        assert_eq!(host.bytes_of(&file).unwrap(), bytes, "T30 {name}: original host file unchanged");
        host::uninstall();
    }
}

// ---------------------------------------------------------------------------
// T31: Browser no-host save (local download via `save_local_download` / `download_gated`)
// ---------------------------------------------------------------------------

fn t31_browser_local_download() {
    host::uninstall();
    let _ = local_save::take_local_downloads();

    // 1. Overwrite formats: downloads directly under original name & original format (no R4 notice).
    for (name, bytes, check_kind) in [
        ("dl.odt", minimal_odt(), "odt"),
        ("dl.xls", minimal_xls(), "xls"),
        ("dl.ods", minimal_ods(), "ods"),
        ("dl.odp", minimal_odp(), "odp"),
    ] {
        let mut s = Scenario::start_view();
        let opened = crate::shell::fixed_layout::open_any(name, bytes).unwrap();
        s.update(|e, w, cx| e.apply_opened(name.into(), opened, None, w, cx));
        s.settle();
        apply_small_edit(&mut s, "K0173-T31");

        s.update(|e, w, cx| e.save_local_download(true, w, cx, None));
        s.settle();
        assert!(s.with(|e, _| e.ask.is_none()), "T31 {name}: Overwrite download has no R4 notice");
        let downloads = local_save::take_local_downloads();
        assert_eq!(downloads.len(), 1, "T31 {name}: expected 1 download");
        assert_eq!(downloads[0].0, name, "T31 {name}: downloaded with original name");
        match check_kind {
            "odt" => assert!(is_odf_with_mime(&downloads[0].2, "application/vnd.oasis.opendocument.text")),
            "ods" => assert!(is_odf_with_mime(&downloads[0].2, "application/vnd.oasis.opendocument.spreadsheet")),
            "odp" => assert!(is_odf_with_mime(&downloads[0].2, "application/vnd.oasis.opendocument.presentation")),
            "xls" => assert!(downloads[0].2.starts_with(b"\xD0\xCF\x11\xE0")),
            _ => {}
        }
    }

    // 2. AskSaveAs formats: R4 notice -> Cancel downloads 0; OK downloads `{stem}.{own_ext}` as OOXML.
    for (name, bytes, expected_name) in [
        ("hancom-sample.hwpx", minimal_hwpx(), "hancom-sample.docx"),
        ("legacy.doc", minimal_doc(), "legacy.docx"),
        ("legacy.ppt", minimal_ppt(), "legacy.pptx"),
        ("binary.xlsb", minimal_xlsb(), "binary.xlsx"),
    ] {
        let mut s = Scenario::start_view();
        let opened = crate::shell::fixed_layout::open_any(name, bytes).unwrap();
        s.update(|e, w, cx| e.apply_opened(name.into(), opened, None, w, cx));
        s.settle();
        apply_small_edit(&mut s, "K0173-T31-ASK");

        s.update(|e, w, cx| e.save_local_download(true, w, cx, None));
        s.settle();
        assert!(s.with(|e, _| e.ask.is_some()), "T31 {name}: R4 notice must open");
        s.update(|e, _, cx| e.answer_ask(false, cx));
        s.settle();
        assert!(local_save::take_local_downloads().is_empty(), "T31 {name}: Cancel must download nothing");

        s.update(|e, w, cx| e.save_local_download(true, w, cx, None));
        s.settle();
        s.update(|e, _, cx| e.answer_ask(true, cx));
        s.settle();
        let downloads = local_save::take_local_downloads();
        assert_eq!(downloads.len(), 1, "T31 {name}: OK triggers 1 download");
        assert_eq!(downloads[0].0, expected_name, "T31 {name}: downloaded as {expected_name}");
        assert!(downloads[0].2.starts_with(b"PK"), "T31 {name}: downloaded OOXML");
    }
}

// ---------------------------------------------------------------------------
// T32: AutoRecover snapshot leaves original unwritable file untouched (R9)
// ---------------------------------------------------------------------------

fn t32_autorecover_leaves_original_intact() {
    for (name, bytes, expected_ext) in [
        ("auto-hancom.hwpx", minimal_hwpx(), "docx"),
        ("auto-legacy.ppt", minimal_ppt(), "pptx"),
    ] {
        let mut s = Scenario::start_view();
        let orig = s.dir().join(name);
        std::fs::write(&orig, &bytes).unwrap();
        let orig_bytes = read_bytes(&orig);

        open_desktop_file(&mut s, &orig);
        apply_small_edit(&mut s, "K0173-T32");

        let snap = s.update(|e, _, _| e.write_autorecover_snapshot()).unwrap_or_else(|e| panic!("T32 {name}: snapshot failed: {e}"));
        assert!(snap.exists(), "T32 {name}: autorecover snapshot created");
        assert_eq!(snap.extension().and_then(|e| e.to_str()), Some(expected_ext), "T32 {name}: snapshot uses native extension .{expected_ext}");
        assert_eq!(read_bytes(&orig), orig_bytes, "T32 {name}: original file must remain byte-identical");
        s.update(|e, _, _| e.cleanup_active_autorecover_file());
    }
}
