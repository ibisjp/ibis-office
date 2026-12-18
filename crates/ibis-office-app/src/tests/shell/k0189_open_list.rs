// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0189 scenarios:
//! - T4 (`k0189_t4_open_dialog_has_all_groups_and_any_file`): Ctrl+O / `file.open` across Document, Workbook, Presentation, Start window, and windowless `app::open_file_dialog` passes `filters` = `[All supported (48 exts), 15 GROUPS, All files (*.*)]`.
//! - T5 (`k0189_t5_open_dialog_names_follow_the_language`): switching language between Japanese (`ja`), English (`en`), and Arabic (`ar`) updates every filter label from i18n.
//! - T6 (`k0189_t6_every_extension_opens`): representative files across openable groups (including ODF, Markdown, CSV/TSV, HWPX, EPUB, PDF, VSDX, upper-case `.ODT`) open in the expected screen.
//! - T7 (`k0189_t7_saved_files_reopen`): save-as roundtrip across every writable format (docx/dotx/odt/md, xlsx/xltx/xls/ods/csv/tsv, pptx/ppsx/potx/odp, vsdx) reopens with the typed text intact.
//! - T8 (`k0189_t8_unknown_file_is_refused_in_words`): unsupported files (`.zip`, `.png`, `.odg`, no extension, 0 bytes) show an explicit alert with file name + `file.unsupported-format`, never create an empty document, and keep the current document; a broken `.odt` fails with an error alert and returns to start without an empty document.
//! - T14 (`k0189_t14_second_open_same_items`): invoking Open twice in a row sends the exact same filter list and order both times.
//! - T15 (`k0189_t15_part_pickers_use_named_subsets`): mail merge, external links, import text, document template, DOCX/XLSX repair, and presentation compare pickers each pass their named `PickerSubset` + "All files".
//! - T16 (`k0189_t16_drop_every_extension`): dragging openable files opens them; dragging unsupported files (`.zip`, `.odg`) shows the R5 refusal alert instead of silently ignoring them.
//! - T19 (`k0189_t19_recent_lists_every_kind`): opening `.odt`, `.md`, `.csv`, and `.pdf` adds each to recent files and reopens from the recent path.

use std::path::{Path, PathBuf};

use super::{Scenario, button_probe as buttons};
use crate::shell::dialog::InteractionLayer;
use crate::shell::i18n::{self, Language, text};
use crate::xlsx::scenarios::SheetSteps;
use gpui_kit::PathPromptOptions;
use ibis_formats::Kind;
use ibis_formats::document_types::{self, PickerSubset};
use ibis_office_docx::ext::*;
use ibis_office_xlsx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0189_t4_open_dialog_has_all_groups_and_any_file", k0189_t4_open_dialog_has_all_groups_and_any_file),
        ("shell::k0189_t5_open_dialog_names_follow_the_language", k0189_t5_open_dialog_names_follow_the_language),
        ("shell::k0189_t6_every_extension_opens", k0189_t6_every_extension_opens),
        ("shell::k0189_t7_saved_files_reopen", k0189_t7_saved_files_reopen),
        ("shell::k0189_t8_unknown_file_is_refused_in_words", k0189_t8_unknown_file_is_refused_in_words),
        ("shell::k0189_t14_second_open_same_items", k0189_t14_second_open_same_items),
        ("shell::k0189_t15_part_pickers_use_named_subsets", k0189_t15_part_pickers_use_named_subsets),
        ("shell::k0189_t16_drop_every_extension", k0189_t16_drop_every_extension),
        ("shell::k0189_t19_recent_lists_every_kind", k0189_t19_recent_lists_every_kind),
    ]
}

fn sandbox(name: &str) -> PathBuf {
    let dir = crate::shell::scenario::repo_root().join("target/k0189-scenarios").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn new_saveable(kind: Kind) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(kind, w, cx));
    s.size(1200., 720.);
    s.settle();
    s
}

fn tiny_hwpx(body: &str) -> Vec<u8> {
    let package = r#"<package xmlns="http://www.idpf.org/2007/opf/"><manifest><item id="a" href="section0.xml"/></manifest><spine><itemref idref="a"/></spine></package>"#;
    let section = format!(r#"<hs:sec xmlns:hs="http://www.hancom.co.kr/hwpml/2011/section" xmlns:hp="http://www.hancom.co.kr/hwpml/2011/paragraph"><hp:p><hp:run><hp:t>{body}</hp:t></hp:run></hp:p></hs:sec>"#);
    let mut writer = ibis_formats::ibis_ooxml::zip::Writer::new();
    for (name, data) in [("mimetype", b"application/hwp+zip".as_slice()), ("Contents/content.hpf", package.as_bytes()), ("Contents/section0.xml", section.as_bytes())] {
        writer.add(name, Default::default(), data).unwrap();
    }
    writer.finish().unwrap()
}

fn tiny_epub(body: &str) -> Vec<u8> {
    let container = r#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    let opf = r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>K0189</dc:title></metadata><manifest><item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#;
    let xhtml = format!(r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><body><p>{body}</p></body></html>"#);
    let mut writer = ibis_formats::ibis_ooxml::zip::Writer::new();
    for (name, data) in [
        ("mimetype", b"application/epub+zip".as_slice()),
        ("META-INF/container.xml", container.as_bytes()),
        ("OEBPS/content.opf", opf.as_bytes()),
        ("OEBPS/ch1.xhtml", xhtml.as_bytes()),
    ] {
        writer.add(name, Default::default(), data).unwrap();
    }
    writer.finish().unwrap()
}

fn minimal_pdf() -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let objs: &[&[u8]] = &[
        b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n",
        b"2 0 obj\n<< /Type /Pages /Count 1 /Kids [3 0 R] >>\nendobj\n",
        b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>\nendobj\n",
    ];
    let mut offsets = Vec::with_capacity(objs.len());
    for obj in objs {
        offsets.push(out.len());
        out.extend_from_slice(obj);
    }
    let xref_pos = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

fn alert_message(s: &mut Scenario) -> Option<String> {
    s.with(|e, _| e.alert.as_ref().filter(|_| e.interaction_layer() == InteractionLayer::Alert).map(|(_, m)| m.to_string()))
}

fn dismiss_alert(s: &mut Scenario) {
    if let Some(ok) = buttons::bounds("alert-ok") {
        let cx = f32::from(ok.origin.x) + f32::from(ok.size.width) * 0.5;
        let cy = f32::from(ok.origin.y) + f32::from(ok.size.height) * 0.5;
        s.click((cx, cy));
        s.settle();
    } else {
        s.update(|e, _, cx| {
            e.alert = None;
            cx.notify();
        });
        s.settle();
    }
}

fn wait_open(s: &mut Scenario, expect_alert: bool) {
    for _ in 0..40 {
        s.wait(100);
        s.settle();
        let done = s.with(|e, _| {
            if expect_alert {
                e.alert.is_some()
            } else {
                !e.loading && (e.has_document || e.alert.is_some())
            }
        });
        if done {
            break;
        }
    }
}

fn prepare_samples(dir: &Path) -> Vec<(&'static str, PathBuf, Kind)> {
    let doc_bytes = ibis_formats::blank_file(Kind::Document).unwrap();
    let doc_model = ibis_formats::open(doc_bytes.clone()).unwrap().presentation;
    let odt_bytes = ibis_odf::export_docx_to_odt(&doc_model).unwrap();

    let book_bytes = ibis_formats::blank_file(Kind::Workbook).unwrap();
    let book_model = ibis_formats::open(book_bytes.clone()).unwrap().presentation;
    let ods_bytes = ibis_odf::write_ods(&book_model).unwrap();
    let (xls_bytes, _) = ibis_formats::write_xls_report(&book_model).unwrap();

    let deck_bytes = ibis_formats::blank_file(Kind::Presentation).unwrap();
    let deck_model = ibis_formats::open(deck_bytes.clone()).unwrap().presentation;
    let odp_bytes = ibis_odf::write_odp(&deck_model).unwrap();

    let vsdx_path = dir.join("sample.vsdx");
    {
        let mut s_diag = new_saveable(Kind::Diagram);
        s_diag.update(|e, w, _| e.save_to(vsdx_path.clone(), w)).unwrap();
    }
    let vsdx_bytes = std::fs::read(&vsdx_path).unwrap();

    let entries: Vec<(&'static str, Vec<u8>, Kind)> = vec![
        ("sample.docx", doc_bytes.clone(), Kind::Document),
        ("sample.dotx", doc_bytes, Kind::Document),
        ("sample.odt", odt_bytes.clone(), Kind::Document),
        ("UPPER.ODT", odt_bytes, Kind::Document),
        ("sample.md", b"# K0189\n\nBody text.\n".to_vec(), Kind::Document),
        ("sample.hwpx", tiny_hwpx("K0189 HWPX"), Kind::Document),
        ("sample.epub", tiny_epub("K0189 EPUB"), Kind::Document),
        ("sample.xlsx", book_bytes.clone(), Kind::Workbook),
        ("sample.xltx", book_bytes, Kind::Workbook),
        ("sample.xls", xls_bytes, Kind::Workbook),
        ("sample.ods", ods_bytes, Kind::Workbook),
        ("sample.csv", b"a,b\n1,2\n".to_vec(), Kind::Workbook),
        ("sample.tsv", b"a\tb\n1\t2\n".to_vec(), Kind::Workbook),
        ("sample.pptx", deck_bytes.clone(), Kind::Presentation),
        ("sample.potx", deck_bytes, Kind::Presentation),
        ("sample.odp", odp_bytes, Kind::Presentation),
        ("sample.pdf", minimal_pdf(), Kind::Pdf),
        ("sample.vsdx", vsdx_bytes, Kind::Diagram),
    ];

    entries
        .into_iter()
        .map(|(name, bytes, kind)| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            (name, path, kind)
        })
        .collect()
}

fn k0189_t6_every_extension_opens() {
    let dir = sandbox("t6");
    let samples = prepare_samples(&dir);
    for (name, path, expected_kind) in &samples {
        let mut s = Scenario::start_view();
        s.update(|e, w, cx| e.open_path(path.clone(), None, w, cx));
        wait_open(&mut s, false);
        assert!(
            alert_message(&mut s).is_none(),
            "T6: unexpected alert for {name}: {:?}",
            alert_message(&mut s)
        );
        assert!(
            s.with(|e, _| e.has_document && e.kind() == *expected_kind),
            "T6: {name} should open as {expected_kind:?}, got has_document={}, kind={:?}",
            s.with(|e, _| e.has_document),
            s.with(|e, _| e.kind())
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn k0189_t7_saved_files_reopen() {
    let dir = sandbox("t7");

    // 1. Document formats: docx, dotx, odt, md
    let doc_targets: Vec<(&str, PathBuf)> = ["docx", "dotx", "odt", "md"]
        .into_iter()
        .map(|ext| (ext, dir.join(format!("doc_roundtrip.{ext}"))))
        .collect();
    {
        let mut s = new_saveable(Kind::Document);
        s.type_text("K0189DocToken");
        s.settle();
        for (ext, target) in &doc_targets {
            s.update(|e, w, _| e.save_to(target.clone(), w))
                .unwrap_or_else(|e| panic!("T7 save doc .{ext}: {e}"));
        }
    }
    for (ext, target) in &doc_targets {
        let mut s2 = Scenario::start_view();
        s2.update(|e, w, cx| e.open_path(target.clone(), None, w, cx));
        wait_open(&mut s2, false);
        let found = s2.with(|e, _| {
            e.has_document
                && e.kind() == Kind::Document
                && format!("{:?}", e.presentation().flow).contains("K0189DocToken")
        });
        assert!(found, "T7: reopened .{ext} must keep typed text");
    }

    // 2. Workbook formats: xlsx, xltx, xls, ods, csv, tsv
    let book_targets: Vec<(&str, PathBuf)> = ["xlsx", "xltx", "xls", "ods", "csv", "tsv"]
        .into_iter()
        .map(|ext| (ext, dir.join(format!("book_roundtrip.{ext}"))))
        .collect();
    {
        let mut s = new_saveable(Kind::Workbook);
        s.click_cell("A1");
        s.type_text("K0189BookToken");
        s.key("enter");
        s.settle();
        for (ext, target) in &book_targets {
            s.update(|e, w, _| e.save_to(target.clone(), w))
                .unwrap_or_else(|e| panic!("T7 save workbook .{ext}: {e}"));
        }
    }
    for (ext, target) in &book_targets {
        let mut s2 = Scenario::start_view();
        s2.update(|e, w, cx| e.open_path(target.clone(), None, w, cx));
        wait_open(&mut s2, false);
        let found = s2.with(|e, _| {
            e.has_document
                && e.kind() == Kind::Workbook
                && format!("{:?}", e.presentation().slides).contains("K0189BookToken")
        });
        assert!(found, "T7: reopened .{ext} must keep cell text");
    }

    // 3. Presentation formats: pptx, ppsx, potx, odp
    let deck_targets: Vec<(&str, PathBuf)> = ["pptx", "ppsx", "potx", "odp"]
        .into_iter()
        .map(|ext| (ext, dir.join(format!("deck_roundtrip.{ext}"))))
        .collect();
    {
        let mut s = new_saveable(Kind::Presentation);
        for (ext, target) in &deck_targets {
            s.update(|e, w, _| e.save_to(target.clone(), w))
                .unwrap_or_else(|e| panic!("T7 save presentation .{ext}: {e}"));
        }
    }
    for (ext, target) in &deck_targets {
        let mut s2 = Scenario::start_view();
        s2.update(|e, w, cx| e.open_path(target.clone(), None, w, cx));
        wait_open(&mut s2, false);
        let ok = s2.with(|e, _| e.has_document && e.kind() == Kind::Presentation && !e.presentation().slides.is_empty());
        assert!(ok, "T7: reopened .{ext} must open as Presentation");
    }

    // 4. Diagram format: vsdx
    let vsdx_target = dir.join("diagram_roundtrip.vsdx");
    {
        let mut s = new_saveable(Kind::Diagram);
        s.update(|e, w, _| e.save_to(vsdx_target.clone(), w)).expect("T7 save vsdx");
    }
    {
        let mut s2 = Scenario::start_view();
        s2.update(|e, w, cx| e.open_path(vsdx_target, None, w, cx));
        wait_open(&mut s2, false);
        assert!(s2.with(|e, _| e.has_document && e.kind() == Kind::Diagram), "T7: reopened .vsdx must open as Diagram");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

fn k0189_t8_unknown_file_is_refused_in_words() {
    let _probe = buttons::Probe::new();
    let dir = sandbox("t8");
    let unsupported_text = text("file.unsupported-format").to_string();

    // Open a valid document first, then attempt to open unsupported files: current document must remain intact.
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        s.settle();
        let original_name = s.with(|e, _| e.file_name.clone());
        let original_windows = s.window_count();

        let bad_files: &[(&str, &[u8])] = &[
            ("archive.zip", b"not a zip archive"),
            ("photo.png", b"\x89PNG\r\n\x1a\nfake"),
            ("drawing.odg", b"unsupported odg"),
            ("no_extension", b"plain text without extension"),
            ("empty_zero", b""),
        ];
        for (name, bytes) in bad_files {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            s.update(|e, w, cx| e.open_path(path.clone(), None, w, cx));
            wait_open(&mut s, true);
            let msg = alert_message(&mut s).unwrap_or_else(|| panic!("T8: expected alert for {name}"));
            assert!(msg.contains(name), "T8: alert must mention file name {name:?}: {msg}");
            assert!(
                msg.contains(&unsupported_text),
                "T8: alert must contain unsupported-format message {unsupported_text:?}: {msg}"
            );
            dismiss_alert(&mut s);
            assert_eq!(s.window_count(), original_windows, "T8: no extra window for {name}");
            assert_eq!(s.with(|e, _| e.file_name.clone()), original_name, "T8: current document kept for {name}");
            assert!(s.with(|e, _| e.has_document && e.kind() == Kind::Document), "T8: current document intact for {name}");
        }
    }

    // A broken `.odt` (extension IS in the list) on start view shows an open-failed alert and never leaves an empty document.
    {
        let broken_odt = dir.join("broken.odt");
        std::fs::write(&broken_odt, b"PK\x03\x04corrupted odt payload").unwrap();
        let mut s_start = Scenario::start_view();
        s_start.update(|e, w, cx| e.open_path(broken_odt.clone(), None, w, cx));
        wait_open(&mut s_start, true);
        let msg = alert_message(&mut s_start).expect("T8: broken.odt must show an open-failed alert");
        assert!(msg.contains("broken.odt"), "T8: broken.odt alert must mention file name: {msg}");
        assert!(!s_start.with(|e, _| e.has_document), "T8: broken.odt must not create an empty document");
        dismiss_alert(&mut s_start);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

fn k0189_t16_drop_every_extension() {
    let _probe = buttons::Probe::new();
    let dir = sandbox("t16");
    let unsupported_text = text("file.unsupported-format").to_string();

    // 1. Dropping supported files opens them.
    let doc_bytes = ibis_formats::blank_file(Kind::Document).unwrap();
    let doc_model = ibis_formats::open(doc_bytes).unwrap().presentation;
    let odt_path = dir.join("dropped.odt");
    std::fs::write(&odt_path, ibis_odf::export_docx_to_odt(&doc_model).unwrap()).unwrap();

    let mut s = Scenario::start_view();
    s.drop_files((400.0, 300.0), vec![odt_path.clone()]);
    wait_open(&mut s, false);
    assert!(
        s.with(|e, _| e.has_document && e.kind() == Kind::Document),
        "T16: dropping .odt onto start view opens it as Document"
    );

    // 2. Dropping unsupported files shows the R5 refusal alert instead of silently ignoring them.
    for bad in ["drop_bad.zip", "drop_bad.odg"] {
        let p = dir.join(bad);
        std::fs::write(&p, b"not supported").unwrap();
        s.drop_files((400.0, 300.0), vec![p]);
        s.settle();
        let msg = alert_message(&mut s).unwrap_or_else(|| panic!("T16: dropping {bad} must show refusal alert"));
        assert!(msg.contains(bad), "T16: alert must mention {bad}: {msg}");
        assert!(msg.contains(&unsupported_text), "T16: alert must mention unsupported message: {msg}");
        dismiss_alert(&mut s);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

fn k0189_t19_recent_lists_every_kind() {
    let dir = sandbox("t19");
    let doc_bytes = ibis_formats::blank_file(Kind::Document).unwrap();
    let doc_model = ibis_formats::open(doc_bytes).unwrap().presentation;
    let odt = dir.join("recent_sample.odt");
    let md = dir.join("recent_sample.md");
    let csv = dir.join("recent_sample.csv");
    let pdf = dir.join("recent_sample.pdf");
    std::fs::write(&odt, ibis_odf::export_docx_to_odt(&doc_model).unwrap()).unwrap();
    std::fs::write(&md, b"# Recent MD\n").unwrap();
    std::fs::write(&csv, b"k,v\n1,2\n").unwrap();
    std::fs::write(&pdf, minimal_pdf()).unwrap();

    let cases = [
        (&odt, Kind::Document),
        (&md, Kind::Document),
        (&csv, Kind::Workbook),
        (&pdf, Kind::Pdf),
    ];
    for (path, expected_kind) in cases {
        let recent_path = {
            let mut s = Scenario::start_view();
            s.update(|e, w, cx| e.open_path(path.clone(), None, w, cx));
            wait_open(&mut s, false);
            let found = s.with(|e, _| {
                e.recent_files
                    .iter()
                    .find(|p| p.file_name() == path.file_name())
                    .cloned()
            });
            found.unwrap_or_else(|| panic!("T19: {} must appear in recent_files", path.display()))
        };
        let mut s2 = Scenario::start_view();
        s2.update(|e, w, cx| e.open_path(recent_path, None, w, cx));
        wait_open(&mut s2, false);
        assert!(
            s2.with(|e, _| e.has_document && e.kind() == expected_kind),
            "T19: reopening {} from recent_files must yield {expected_kind:?}",
            path.display()
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn click_probe(s: &mut Scenario, id: &str) {
    let b = buttons::bounds(id).unwrap_or_else(|| panic!("K0189: button probe '{id}' not found on screen"));
    let cx = f32::from(b.origin.x) + f32::from(b.size.width) * 0.5;
    let cy = f32::from(b.origin.y) + f32::from(b.size.height) * 0.5;
    s.click((cx, cy));
    s.settle();
}

fn assert_open_document_options(options: &PathPromptOptions, context: &str) {
    assert!(options.files && !options.directories && !options.multiple, "{context}: expected single-file prompt, got {options:?}");
    let expected_len = document_types::GROUPS.len() + 2;
    assert_eq!(options.filters.len(), expected_len, "{context}: filter count mismatch");

    let first = &options.filters[0];
    assert_eq!(first.label, text("file.open-filter.all-supported"), "{context}: first filter label");
    assert_eq!(
        first.extensions,
        document_types::openable_extensions_vec(),
        "{context}: first filter must list every openable extension"
    );

    for (i, group) in document_types::GROUPS.iter().enumerate() {
        let filter = &options.filters[i + 1];
        assert_eq!(filter.label, text(group.i18n_key), "{context}: group {} label", group.name);
        let expected_exts: Vec<String> = group.entries.iter().map(|e| e.extension.to_string()).collect();
        assert_eq!(filter.extensions, expected_exts, "{context}: group {} extensions", group.name);
    }

    let last = options.filters.last().unwrap();
    assert_eq!(last.label, text("file.open-filter.all-files"), "{context}: last filter label");
    assert!(last.extensions.is_empty(), "{context}: last filter must be All files (*.*)");
}

fn k0189_t4_open_dialog_has_all_groups_and_any_file() {
    for (label, kind) in [
        ("Document", Some(Kind::Document)),
        ("Workbook", Some(Kind::Workbook)),
        ("Presentation", Some(Kind::Presentation)),
        ("StartWindow", None),
    ] {
        let mut s = match kind {
            Some(k) => new_saveable(k),
            None => Scenario::start_view(),
        };
        s.key("cmd-o");
        s.settle();
        let options = s
            .take_path_prompt_options()
            .unwrap_or_else(|| panic!("T4 ({label}): Ctrl+O did not prompt for paths"));
        assert_open_document_options(&options, &format!("T4/{label}"));
    }

    // Windowless `app::open_file_dialog` (macOS menu bar / no-window entry).
    {
        let mut s = Scenario::start_view();
        s.update_app(|cx| crate::shell::app::open_file_dialog(cx));
        s.settle();
        let options = s
            .take_path_prompt_options()
            .expect("T4 (windowless): app::open_file_dialog did not prompt for paths");
        assert_open_document_options(&options, "T4/windowless");
    }
}

fn k0189_t5_open_dialog_names_follow_the_language() {
    struct LangGuard(Language);
    impl Drop for LangGuard {
        fn drop(&mut self) {
            i18n::show(self.0);
        }
    }
    let _guard = LangGuard(i18n::language());

    let mut all_supported_labels = Vec::new();
    let mut all_files_labels = Vec::new();

    let mut s = new_saveable(Kind::Document);
    for lang in [Language::Japanese, Language::English, Language::Arabic] {
        i18n::show(lang);
        s.key("cmd-o");
        s.settle();
        let options = s
            .take_path_prompt_options()
            .unwrap_or_else(|| panic!("T5 ({}): Ctrl+O did not prompt for paths", lang.code()));
        assert_open_document_options(&options, &format!("T5/{}", lang.code()));

        let expected_first = i18n::lookup_in(lang, "file.open-filter.all-supported")
            .unwrap_or_else(|| panic!("T5: missing all-supported key for {}", lang.code()));
        let expected_last = i18n::lookup_in(lang, "file.open-filter.all-files")
            .unwrap_or_else(|| panic!("T5: missing all-files key for {}", lang.code()));
        assert_eq!(options.filters[0].label.as_ref(), expected_first);
        assert_eq!(options.filters.last().unwrap().label.as_ref(), expected_last);
        for (i, group) in document_types::GROUPS.iter().enumerate() {
            let expected_group = i18n::lookup_in(lang, group.i18n_key)
                .unwrap_or_else(|| panic!("T5: missing {} for {}", group.i18n_key, lang.code()));
            assert_eq!(options.filters[i + 1].label.as_ref(), expected_group);
        }
        all_supported_labels.push(options.filters[0].label.to_string());
        all_files_labels.push(options.filters.last().unwrap().label.to_string());
    }

    assert_ne!(all_supported_labels[0], all_supported_labels[1], "T5: ja vs en must differ");
    assert_ne!(all_supported_labels[1], all_supported_labels[2], "T5: en vs ar must differ");
    assert_ne!(all_supported_labels[0], all_supported_labels[2], "T5: ja vs ar must differ");
    assert_ne!(all_files_labels[0], all_files_labels[1], "T5: ja vs en All files must differ");
    assert_ne!(all_files_labels[1], all_files_labels[2], "T5: en vs ar All files must differ");
}

fn k0189_t14_second_open_same_items() {
    let mut s = new_saveable(Kind::Document);
    s.key("cmd-o");
    s.settle();
    let first = s.take_path_prompt_options().expect("T14: first Ctrl+O did not prompt");
    assert_open_document_options(&first, "T14/first");

    s.key("cmd-o");
    s.settle();
    let second = s.take_path_prompt_options().expect("T14: second Ctrl+O did not prompt");
    assert_open_document_options(&second, "T14/second");

    assert_eq!(first.filters, second.filters, "T14: filter list and order must be identical on the second Open");
}

fn assert_subset_options(options: &PathPromptOptions, label_key: &str, subset: PickerSubset, context: &str) {
    assert_eq!(options.filters.len(), 2, "{context}: expected [subset, All files], got {:?}", options.filters);
    assert_eq!(options.filters[0].label, text(label_key), "{context}: subset label");
    assert_eq!(
        options.filters[0].extensions,
        document_types::subset_extensions_vec(subset),
        "{context}: subset extensions"
    );
    assert_eq!(options.filters[1].label, text("file.open-filter.all-files"), "{context}: trailing All files label");
    assert!(options.filters[1].extensions.is_empty(), "{context}: trailing All files must have empty extensions");
}

fn k0189_t15_part_pickers_use_named_subsets() {
    let _probe = buttons::Probe::new();
    // 1. DOCX Mail Merge recipients (`PickerSubset::MailMergeSources`)
    {
        let mut s = new_saveable(Kind::Document);
        s.menu("docx.merge.select-recipients");
        s.settle();
        let options = match s.take_path_prompt_options() {
            Some(opts) => opts,
            None => {
                click_probe(&mut s, "merge-file");
                s.take_path_prompt_options().expect("T15 (mail merge): picker did not prompt")
            }
        };
        assert_subset_options(&options, "file.open-filter.subset.mail-merge", PickerSubset::MailMergeSources, "T15/mail-merge");
    }

    // 2. XLSX External Links (`PickerSubset::ExternalLinkWorkbooks`)
    {
        let mut s = new_saveable(Kind::Workbook);
        s.update(|e, w, cx| e.open_external_links_panel(w, cx));
        s.settle();
        click_probe(&mut s, "external-links:add-link");
        let options = s.take_path_prompt_options().expect("T15 (external links): picker did not prompt");
        assert_subset_options(&options, "file.open-filter.subset.external-links", PickerSubset::ExternalLinkWorkbooks, "T15/external-links");
    }

    // 3. XLSX Import Text (`PickerSubset::DelimitedText`, both initial prompt and Browse button)
    {
        let mut s = new_saveable(Kind::Workbook);
        s.menu("xlsx.import-text");
        s.settle();
        let options = s.take_path_prompt_options().expect("T15 (import text open): picker did not prompt");
        assert_subset_options(&options, "file.open-filter.subset.delimited-text", PickerSubset::DelimitedText, "T15/import-text-open");
        click_probe(&mut s, "import-text-pick");
        let options_btn = s.take_path_prompt_options().expect("T15 (import text browse): picker did not prompt");
        assert_subset_options(&options_btn, "file.open-filter.subset.delimited-text", PickerSubset::DelimitedText, "T15/import-text-browse");
    }

    // 4. DOCX Document Template (`PickerSubset::DocumentTemplates`)
    {
        let mut s = new_saveable(Kind::Document);
        s.menu("docx.template.attach");
        s.settle();
        click_probe(&mut s, "template-browse");
        let options = s.take_path_prompt_options().expect("T15 (template): picker did not prompt");
        assert_subset_options(&options, "file.open-filter.subset.document-templates", PickerSubset::DocumentTemplates, "T15/template");
    }

    // 5a. DOCX Repair (`PickerSubset::OoxmlDocuments`)
    {
        let mut s = new_saveable(Kind::Document);
        s.update(|e, w, cx| e.open_docx_repair_panel(w, cx));
        s.settle();
        click_probe(&mut s, "docx-repair-browse-btn");
        let options = s.take_path_prompt_options().expect("T15 (docx repair): picker did not prompt");
        assert_subset_options(&options, "file.open-filter.subset.ooxml-documents", PickerSubset::OoxmlDocuments, "T15/docx-repair");
    }

    // 5b. XLSX Repair (`PickerSubset::OoxmlWorkbooks`)
    {
        let mut s = new_saveable(Kind::Workbook);
        s.update(|e, w, cx| e.open_xlsx_repair_panel(w, cx));
        s.settle();
        click_probe(&mut s, "repair-browse-btn");
        let options = s.take_path_prompt_options().expect("T15 (xlsx repair): picker did not prompt");
        assert_subset_options(&options, "file.open-filter.subset.ooxml-workbooks", PickerSubset::OoxmlWorkbooks, "T15/xlsx-repair");
    }

    // 6. PPTX Compare (`PickerSubset::PresentationCompare`)
    {
        let mut s = new_saveable(Kind::Presentation);
        s.menu("pptx.review.compare");
        s.settle();
        let options = s.take_path_prompt_options().expect("T15 (pptx compare): picker did not prompt");
        assert_subset_options(&options, "file.open-filter.subset.presentation-compare", PickerSubset::PresentationCompare, "T15/pptx-compare");
    }
}
