// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0260 `.eml` UI & end-to-end scenario tests (`tasks/doc/test-design/K0260-eml-import.md`, T22–T30, T33–T35).

use std::cell::RefCell;
use std::io::Cursor;
use std::path::Path;
use std::rc::Rc;

use gpui_kit::*;
use ibis_doc_model::{Block, FlowDocument, FlowRunKind, MediaFormat};
use ibis_formats::Kind;
use ibis_formats::eml_fetch::FetchedImage;

use crate::docx::scenarios::DocSteps;
use crate::shell::actions::{Redo, Save, Undo};
use crate::shell::infobar::InfoBarKind;
use crate::shell::scenario::{Scenario, button_probe};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0260_t22_open_html_eml_shows_infobar_and_zero_fetch", t22_open_html_eml_shows_infobar_and_zero_fetch),
        ("shell::k0260_t23_no_infobar_when_no_external_resources", t23_no_infobar_when_no_external_resources),
        ("shell::k0260_t24_click_load_resources_fetches_and_updates_doc", t24_click_load_resources_fetches_and_updates_doc),
        ("shell::k0260_t25_partial_external_fetch_failure_graceful", t25_partial_external_fetch_failure_graceful),
        ("shell::k0260_t26_load_resources_leaves_untouched_content_and_tabs_intact", t26_load_resources_leaves_untouched_content_and_tabs_intact),
        ("shell::k0260_t27_save_flow_r4_cancel_ok_docx_roundtrip_and_orig_intact", t27_save_flow_r4_cancel_ok_docx_roundtrip_and_orig_intact),
        ("shell::k0260_t28_save_docx_after_loading_external_resources", t28_save_docx_after_loading_external_resources),
        ("shell::k0260_t29_edit_undo_redo_on_opened_eml", t29_edit_undo_redo_on_opened_eml),
        ("shell::k0260_t30_infobar_narrow_390px_zoom_and_dark_theme", t30_infobar_narrow_390px_zoom_and_dark_theme),
        ("shell::k0260_t33_drag_and_drop_eml_opens_document", t33_drag_and_drop_eml_opens_document),
        ("shell::k0260_t34_infobar_follows_active_tab", t34_infobar_follows_active_tab),
        ("shell::k0260_t35_existing_formats_non_regression", t35_existing_formats_non_regression),
    ]
}

// ---------------------------------------------------------------------------
// Synthetic fixture builders (zero PII, self-contained)
// ---------------------------------------------------------------------------

fn make_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .unwrap();
    buf
}

fn eml_with_cid_and_two_externals(cid_png: &[u8]) -> Vec<u8> {
    let cid_b64 = ibis_ooxml::base64::encode(cid_png);
    format!(
        "From: Alice <alice@example.com>\r\n\
         To: Bob <bob@example.com>\r\n\
         Subject: External Image Test\r\n\
         Date: Mon, 14 Dec 2026 10:00:00 +0900\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: multipart/mixed; boundary=\"mix\"\r\n\r\n\
         --mix\r\n\
         Content-Type: multipart/related; boundary=\"rel\"\r\n\r\n\
         --rel\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n\
         <html><body>\
         <p>本文の最初の段落です。</p>\
         <p><img src=\"cid:logo@example.com\" alt=\"Logo\"/></p>\
         <p><img src=\"https://cdn.example.com/banner1.png\" alt=\"Banner1\"/></p>\
         <p><img src=\"https://cdn.example.com/banner2.png\" alt=\"Banner2\"/></p>\
         </body></html>\r\n\
         --rel\r\n\
         Content-Type: image/png\r\n\
         Content-Transfer-Encoding: base64\r\n\
         Content-ID: <logo@example.com>\r\n\r\n\
         {cid_b64}\r\n\
         --rel--\r\n\
         --mix\r\n\
         Content-Type: application/pdf\r\n\
         Content-Disposition: attachment; filename=\"memo.pdf\"\r\n\r\n\
         %PDF-1.4\r\n\
         --mix--\r\n"
    )
    .into_bytes()
}

fn eml_plain_no_external() -> Vec<u8> {
    concat!(
        "From: Carol <carol@example.com>\r\n",
        "To: Dave <dave@example.com>\r\n",
        "Subject: Plain Mail\r\n",
        "Content-Type: text/plain; charset=utf-8\r\n\r\n",
        "外部リソースのないプレーンテキストメールです。\r\n",
    )
    .as_bytes()
    .to_vec()
}

fn eml_cid_only(cid_png: &[u8]) -> Vec<u8> {
    let cid_b64 = ibis_ooxml::base64::encode(cid_png);
    format!(
        "Subject: CID Only\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: multipart/related; boundary=\"c\"\r\n\r\n\
         --c\r\n\
         Content-Type: text/html; charset=utf-8\r\n\r\n\
         <html><body><p>CID画像のみ</p><img src=\"cid:only@ex\"/></body></html>\r\n\
         --c\r\n\
         Content-Type: image/png\r\n\
         Content-Transfer-Encoding: base64\r\n\
         Content-ID: <only@ex>\r\n\r\n\
         {cid_b64}\r\n\
         --c--\r\n"
    )
    .into_bytes()
}

fn open_desktop_file(s: &mut Scenario, path: &Path) {
    let before = s.with(|e, _| (e.has_document, e.file_name.clone()));
    let p = path.to_path_buf();
    s.update(|e, w, cx| e.open_path(p, None, w, cx));
    for _ in 0..80 {
        s.settle();
        let ready = s.with(|e, _| {
            !e.loading && e.has_document && (!before.0 || e.file_name != before.1 || e.path.as_deref() == Some(path))
        });
        if ready {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    s.settle();
}

fn collect_flow_text(flow: &FlowDocument) -> String {
    let mut out = String::new();
    fn walk(blocks: &[Block], out: &mut String) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    for r in &p.runs {
                        if let FlowRunKind::Text(t) = &r.kind {
                            out.push_str(t);
                        }
                    }
                    out.push('\n');
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            walk(&cell.blocks, out);
                        }
                    }
                }
            }
        }
    }
    walk(&flow.body, &mut out);
    out
}

fn click_infobar_load_button(s: &mut Scenario) {
    let _probe = button_probe::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let bounds = button_probe::bounds("infobar-btn-load-external-resources")
        .expect("infobar-btn-load-external-resources button must be rendered");
    let center = bounds.center();
    s.click((f32::from(center.x), f32::from(center.y)));
    s.settle();
}

// ---------------------------------------------------------------------------
// T22: Open HTML .eml -> InfoBar visible, cid image ready, 0 external fetches
// ---------------------------------------------------------------------------

fn t22_open_html_eml_shows_infobar_and_zero_fetch() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let cid_png = make_png(24, 24, [10, 120, 220, 255]);
    let eml_path = dir.join("t22.eml");
    std::fs::write(&eml_path, eml_with_cid_and_two_externals(&cid_png)).unwrap();

    let fetched = Rc::new(RefCell::new(Vec::<String>::new()));
    let fetched_hook = Rc::clone(&fetched);
    s.update(move |e, _, _| {
        e.external_resource_fetcher = Some(Rc::new(move |url: &str| {
            fetched_hook.borrow_mut().push(url.to_string());
            Err("should not be called on open".into())
        }));
    });

    open_desktop_file(&mut s, &eml_path);

    assert_eq!(s.with(|e, _| e.kind()), Kind::Document);
    assert_eq!(s.with(|e, _| e.infobar_kind()), Some(InfoBarKind::ExternalResources));
    {
        let _probe = button_probe::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        assert!(button_probe::bounds("infobar-btn-load-external-resources").is_some(), "Load button must be painted");
    }
    assert!(fetched.borrow().is_empty(), "Zero external fetches on initial open");

    let (ext_len, media_len, has_cid) = s.with(|e, _| {
        let p = e.presentation();
        (p.external_resources.len(), p.media.len(), p.media.iter().any(|m| m.data.as_ref() == cid_png.as_slice()))
    });
    assert_eq!(ext_len, 2);
    assert_eq!(media_len, 3, "1 cid + 2 placeholder PNGs");
    assert!(has_cid, "cid: inline image must be present immediately");
}

// ---------------------------------------------------------------------------
// T23: No InfoBar when .eml has no external resources
// ---------------------------------------------------------------------------

fn t23_no_infobar_when_no_external_resources() {
    let mut s = Scenario::start_view();
    let dir = s.dir();

    let plain_path = dir.join("t23_plain.eml");
    std::fs::write(&plain_path, eml_plain_no_external()).unwrap();
    open_desktop_file(&mut s, &plain_path);
    assert_eq!(s.with(|e, _| e.infobar_kind()), None, "plain .eml must not show InfoBar");

    let cid_path = dir.join("t23_cid.eml");
    let cid_png = make_png(16, 16, [0, 180, 90, 255]);
    std::fs::write(&cid_path, eml_cid_only(&cid_png)).unwrap();
    open_desktop_file(&mut s, &cid_path);
    assert_eq!(s.with(|e, _| e.infobar_kind()), None, "cid-only .eml must not show InfoBar");
}

// ---------------------------------------------------------------------------
// T24: Click "Load Resources" fetches 2 PNGs, swaps placeholders, hides InfoBar
// ---------------------------------------------------------------------------

fn t24_click_load_resources_fetches_and_updates_doc() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let cid_png = make_png(24, 24, [10, 120, 220, 255]);
    let img1 = make_png(80, 40, [200, 30, 30, 255]);
    let img2 = make_png(60, 50, [30, 200, 60, 255]);
    let eml_path = dir.join("t24.eml");
    std::fs::write(&eml_path, eml_with_cid_and_two_externals(&cid_png)).unwrap();

    let calls = Rc::new(RefCell::new(Vec::<String>::new()));
    let calls_hook = Rc::clone(&calls);
    let img1_c = img1.clone();
    let img2_c = img2.clone();
    s.update(move |e, _, _| {
        e.external_resource_fetcher = Some(Rc::new(move |url: &str| {
            calls_hook.borrow_mut().push(url.to_string());
            if url.ends_with("banner1.png") {
                Ok(FetchedImage { format: MediaFormat::Png, bytes: img1_c.clone(), width_px: 80, height_px: 40 })
            } else if url.ends_with("banner2.png") {
                Ok(FetchedImage { format: MediaFormat::Png, bytes: img2_c.clone(), width_px: 60, height_px: 50 })
            } else {
                Err("unexpected url".into())
            }
        }));
    });

    open_desktop_file(&mut s, &eml_path);
    assert_eq!(s.with(|e, _| e.infobar_kind()), Some(InfoBarKind::ExternalResources));
    assert!(calls.borrow().is_empty());

    click_infobar_load_button(&mut s);

    assert_eq!(calls.borrow().len(), 2, "both external images must be fetched");
    assert_eq!(s.with(|e, _| e.infobar_kind()), None, "InfoBar must hide after loading");

    let (has_img1, has_img2, has_cid) = s.with(|e, _| {
        let p = e.presentation();
        (
            p.media.iter().any(|m| m.data.as_ref() == img1.as_slice()),
            p.media.iter().any(|m| m.data.as_ref() == img2.as_slice()),
            p.media.iter().any(|m| m.data.as_ref() == cid_png.as_slice()),
        )
    });
    assert!(has_img1 && has_img2 && has_cid, "all 3 images must be in Presentation::media");
}

// ---------------------------------------------------------------------------
// T25: Partial failure (1 succeeds, 1 fails) -> graceful status + placeholder kept
// ---------------------------------------------------------------------------

fn t25_partial_external_fetch_failure_graceful() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let cid_png = make_png(20, 20, [10, 120, 220, 255]);
    let img1 = make_png(64, 32, [200, 100, 20, 255]);
    let eml_path = dir.join("t25.eml");
    std::fs::write(&eml_path, eml_with_cid_and_two_externals(&cid_png)).unwrap();

    let img1_c = img1.clone();
    s.update(move |e, _, _| {
        e.external_resource_fetcher = Some(Rc::new(move |url: &str| {
            if url.ends_with("banner1.png") {
                Ok(FetchedImage { format: MediaFormat::Png, bytes: img1_c.clone(), width_px: 64, height_px: 32 })
            } else {
                Err("HTTP 404 Not Found".into())
            }
        }));
    });

    open_desktop_file(&mut s, &eml_path);
    let placeholder2_before = s.with(|e, _| {
        let id = e.presentation().external_resources[1].placeholder_media.unwrap();
        e.presentation().media.iter().find(|m| m.id == id).unwrap().data.clone()
    });

    click_infobar_load_button(&mut s);

    let (has_img1, has_placeholder2, status) = s.with(|e, _| {
        let p = e.presentation();
        (
            p.media.iter().any(|m| m.data.as_ref() == img1.as_slice()),
            p.media.iter().any(|m| m.data == placeholder2_before),
            e.status.as_ref().map(|st| st.to_string()),
        )
    });
    assert!(has_img1, "succeeded image must be loaded");
    assert!(has_placeholder2, "failed image must retain its placeholder");
    let expected_partial = crate::shell::i18n::text("shell.infobar.external-resources.partial-failed").to_string();
    assert_eq!(status.as_deref(), Some(expected_partial.as_str()), "partial failure status expected");
}

// ---------------------------------------------------------------------------
// T26: Untouched content, print settings, dirty/undo, and other tabs remain intact
// ---------------------------------------------------------------------------

fn t26_load_resources_leaves_untouched_content_and_tabs_intact() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let cid_png = make_png(20, 20, [10, 120, 220, 255]);
    let img1 = make_png(50, 30, [255, 0, 128, 255]);
    let eml_path = dir.join("t26.eml");
    let orig_eml = eml_with_cid_and_two_externals(&cid_png);
    std::fs::write(&eml_path, &orig_eml).unwrap();

    // Tab 0: a separate DOCX document
    let docx_path = dir.join("other.docx");
    std::fs::write(&docx_path, ibis_formats::blank_file(Kind::Document).unwrap()).unwrap();
    open_desktop_file(&mut s, &docx_path);

    // Tab 1: open `.eml` in a new tab
    let eml_p = eml_path.clone();
    s.update(|e, w, cx| {
        e.open_path_in_new_tab(eml_p, None, w, cx);
    });
    for _ in 0..80 {
        s.settle();
        if s.with(|e, _| !e.loading && e.file_name.as_deref() == Some("t26.eml")) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    s.settle();

    let img1_c = img1.clone();
    s.update(move |e, _, _| {
        e.external_resource_fetcher = Some(Rc::new(move |_| {
            Ok(FetchedImage { format: MediaFormat::Png, bytes: img1_c.clone(), width_px: 50, height_px: 30 })
        }));
    });

    // Snapshot untouched state before clicking Load Resources.
    let before = s.with(|e, _| {
        let p = e.presentation();
        let flow = p.flow.as_deref().unwrap();
        let text = collect_flow_text(flow);
        let page = flow.page.clone();
        let cid_bytes = p.media.iter().find(|m| m.data.as_ref() == cid_png.as_slice()).unwrap().data.clone();
        let dirty = e.is_dirty();
        let can_undo = e.document.can_undo();
        let tab0_name = e.tabs[0].file_name.as_ref().map(|n| n.to_string());
        let tab0_dirty = e.tabs[0].document.is_dirty();
        (text, page, cid_bytes, dirty, can_undo, tab0_name, tab0_dirty)
    });

    click_infobar_load_button(&mut s);

    let after = s.with(|e, _| {
        let p = e.presentation();
        let flow = p.flow.as_deref().unwrap();
        let text = collect_flow_text(flow);
        let page = flow.page.clone();
        let cid_bytes = p.media.iter().find(|m| m.data.as_ref() == cid_png.as_slice()).unwrap().data.clone();
        let dirty = e.is_dirty();
        let can_undo = e.document.can_undo();
        let tab0_name = e.tabs[0].file_name.as_ref().map(|n| n.to_string());
        let tab0_dirty = e.tabs[0].document.is_dirty();
        (text, page, cid_bytes, dirty, can_undo, tab0_name, tab0_dirty)
    });

    assert_eq!(after.0, before.0, "header/body/attachment text must be identical");
    assert_eq!(after.1, before.1, "print/section settings (w:sectPr) must be identical");
    assert_eq!(after.2, before.2, "cid: image bytes must be identical");
    assert_eq!(after.3, before.3, "D4-A: dirty flag must remain unchanged");
    assert_eq!(after.4, before.4, "D4-A: Undo stack must remain unchanged");
    assert_eq!(after.5, before.5, "other tab name must remain untouched");
    assert_eq!(after.6, before.6, "other tab dirty state must remain untouched");
    assert_eq!(std::fs::read(&eml_path).unwrap(), orig_eml, "original .eml file on disk must be byte-identical");
}

// ---------------------------------------------------------------------------
// T27: Save flow (R4 notice -> Esc cancel -> OK -> sample.docx -> orig .eml intact -> reopen)
// ---------------------------------------------------------------------------

fn t27_save_flow_r4_cancel_ok_docx_roundtrip_and_orig_intact() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let cid_png = make_png(20, 20, [10, 120, 220, 255]);
    let orig_bytes = eml_cid_only(&cid_png);
    let eml_path = dir.join("sample.eml");
    let docx_path = dir.join("sample.docx");
    let _ = std::fs::remove_file(&docx_path);
    std::fs::write(&eml_path, &orig_bytes).unwrap();

    open_desktop_file(&mut s, &eml_path);
    assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some("sample.eml"));

    // Edit body paragraph
    let (id, _) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(id, 0));
    s.type_text("K0260-EDITED ");
    s.settle();
    assert!(s.with(|e, _| e.is_dirty()));

    // Ctrl+S -> R4 notice
    s.update(|e, w, cx| e.save(&Save, w, cx));
    s.settle();
    let msg = s.with(|e, _| e.ask.as_ref().map(|a| a.message.to_string())).expect("R4 ask dialog must open");
    assert!(msg.contains("sample.eml"), "R4 message must mention sample.eml: {msg}");
    assert!(msg.contains(".eml"), "R4 message must mention .eml: {msg}");
    assert!(msg.contains(".docx"), "R4 message must mention .docx: {msg}");

    // Escape cancels without writing
    s.key("escape");
    s.settle();
    assert!(s.with(|e, _| e.ask.is_none()));
    assert!(!docx_path.exists());
    assert!(s.with(|e, _| e.is_dirty()));
    assert_eq!(std::fs::read(&eml_path).unwrap(), orig_bytes);

    // Ctrl+S again -> OK -> saves sample.docx in original folder
    assert_eq!(s.with(|e, _| e.save_dialog_name().to_string()), "sample.docx");
    assert_eq!(s.with(|e, _| e.save_dialog_folder()), dir);
    button_probe::answer_paths_with(Some(docx_path.clone()));
    s.update(|e, w, cx| e.save(&Save, w, cx));
    s.settle();
    s.update(|e, _, cx| e.answer_ask(true, cx));
    for _ in 0..50 {
        s.settle();
        if docx_path.exists() && s.with(|e, _| !e.is_dirty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    button_probe::answer_paths_with(None);

    assert!(docx_path.exists(), "sample.docx must be written");
    assert_eq!(std::fs::read(&eml_path).unwrap(), orig_bytes, "original .eml must remain byte-identical");

    // Reopen saved .docx and confirm edited text and cid image survived roundtrip
    drop(s);
    let mut s2 = Scenario::start_view();
    open_desktop_file(&mut s2, &docx_path);
    let (reopened_text, media_count) = s2.with(|e, _| {
        let p = e.presentation();
        (collect_flow_text(p.flow.as_deref().unwrap()), p.media.len())
    });
    assert!(reopened_text.contains("K0260-EDITED"), "edited text must survive .docx roundtrip");
    assert!(media_count >= 1, "embedded cid image must survive .docx roundtrip");
}

// ---------------------------------------------------------------------------
// T28: Save .docx after loading external resources -> images embedded, no InfoBar on reopen
// ---------------------------------------------------------------------------

fn t28_save_docx_after_loading_external_resources() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let cid_png = make_png(16, 16, [10, 120, 220, 255]);
    let ext_png = make_png(48, 24, [240, 80, 10, 255]);
    let eml_path = dir.join("t28.eml");
    let docx_path = dir.join("t28.docx");
    let _ = std::fs::remove_file(&docx_path);
    std::fs::write(&eml_path, eml_with_cid_and_two_externals(&cid_png)).unwrap();

    let ext_c = ext_png.clone();
    s.update(move |e, _, _| {
        e.external_resource_fetcher = Some(Rc::new(move |_| {
            Ok(FetchedImage { format: MediaFormat::Png, bytes: ext_c.clone(), width_px: 48, height_px: 24 })
        }));
    });

    open_desktop_file(&mut s, &eml_path);
    click_infobar_load_button(&mut s);

    // Save as .docx
    button_probe::answer_paths_with(Some(docx_path.clone()));
    s.update(|e, w, cx| e.save(&Save, w, cx));
    s.settle();
    s.update(|e, _, cx| e.answer_ask(true, cx));
    for _ in 0..50 {
        s.settle();
        if docx_path.exists() && s.with(|e, _| !e.is_dirty()) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    button_probe::answer_paths_with(None);
    assert!(docx_path.exists(), "t28.docx must be written");

    // Reopen saved .docx: external images are now embedded in word/media/ and no InfoBar appears
    drop(s);
    let mut s2 = Scenario::start_view();
    open_desktop_file(&mut s2, &docx_path);
    assert_eq!(s2.with(|e, _| e.infobar_kind()), None, "reopened .docx must have no InfoBar");
    let has_ext_embedded = s2.with(|e, _| e.presentation().media.iter().any(|m| m.data.as_ref() == ext_png.as_slice()));
    assert!(has_ext_embedded, "fetched external PNG must be embedded in saved .docx");
}

// ---------------------------------------------------------------------------
// T29: Edit + Undo + Redo on opened .eml
// ---------------------------------------------------------------------------

fn t29_edit_undo_redo_on_opened_eml() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let eml_path = dir.join("t29.eml");
    std::fs::write(&eml_path, eml_plain_no_external()).unwrap();
    open_desktop_file(&mut s, &eml_path);

    let before = s.with(|e, _| collect_flow_text(e.presentation().flow.as_deref().unwrap()));
    let marker = "UNDO_MARKER";
    let (id, _) = s.paragraph(0);
    s.click_text(ibis_doc_model::FlowPos::new(id, 0));
    s.type_text(marker);
    s.settle();

    let edited = s.with(|e, _| collect_flow_text(e.presentation().flow.as_deref().unwrap()));
    assert!(edited.contains(marker));

    for _ in 0..marker.len() {
        s.update(|e, w, cx| e.undo(&Undo, w, cx));
    }
    s.settle();
    let undone = s.with(|e, _| collect_flow_text(e.presentation().flow.as_deref().unwrap()));
    assert_eq!(undone, before, "Undo must restore original .eml text");

    for _ in 0..marker.len() {
        s.update(|e, w, cx| e.redo(&Redo, w, cx));
    }
    s.settle();
    let redone = s.with(|e, _| collect_flow_text(e.presentation().flow.as_deref().unwrap()));
    assert_eq!(redone, edited, "Redo must reapply edit");
}

// ---------------------------------------------------------------------------
// T30: Narrow 390px, 150% zoom, and light/dark theme InfoBar layout check
// ---------------------------------------------------------------------------

fn t30_infobar_narrow_390px_zoom_and_dark_theme() {
    crate::shell::palette::keep_appearance(|| {
        let mut s = Scenario::start_view();
        let dir = s.dir();
        let cid_png = make_png(16, 16, [10, 120, 220, 255]);
        let eml_path = dir.join("t30.eml");
        std::fs::write(&eml_path, eml_with_cid_and_two_externals(&cid_png)).unwrap();
        open_desktop_file(&mut s, &eml_path);

        for dark in [false, true] {
            let _probe = button_probe::Probe::new();
            s.size(390.0, 700.0);
            s.update(move |e, w, cx| {
                e.zoom = Some(1.5);
                crate::shell::palette::force(dark, cx);
                crate::shell::palette::apply_theme(Some(w), cx);
                cx.notify();
            });
            s.settle();

            let btn = button_probe::bounds("infobar-btn-load-external-resources")
                .expect("InfoBar button must stay visible at 390px / 150% zoom");
            assert!(
                f32::from(btn.origin.x) >= -0.5 && f32::from(btn.right()) <= 390.5,
                "dark={dark}: InfoBar button out of 390px viewport: {btn:?}"
            );
            assert!(f32::from(btn.size.width) > 20.0 && f32::from(btn.size.height) > 12.0);
        }
    });
}

// ---------------------------------------------------------------------------
// T33: Drag & drop `sample.eml` and `MAIL.EML` opens Document screen
// ---------------------------------------------------------------------------

fn t33_drag_and_drop_eml_opens_document() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    for name in ["sample.eml", "MAIL.EML"] {
        let path = dir.join(name);
        std::fs::write(&path, eml_plain_no_external()).unwrap();
        let p = path.clone();
        s.update(move |e, w, cx| {
            e.handle_external_drop(&[p], Point::new(px(300.0), px(300.0)), w, cx);
        });
        for _ in 0..80 {
            s.settle();
            if s.with(|e, _| !e.loading && e.file_name.as_deref() == Some(name)) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        s.settle();
        assert_eq!(s.with(|e, _| e.kind()), Kind::Document, "D&D {name} must open Document screen");
        assert_eq!(s.with(|e, _| e.file_name.as_ref().map(|n| n.to_string())).as_deref(), Some(name));
    }
}

// ---------------------------------------------------------------------------
// T34: InfoBar follows active tab (.eml vs .docx)
// ---------------------------------------------------------------------------

fn t34_infobar_follows_active_tab() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let cid_png = make_png(16, 16, [10, 120, 220, 255]);
    let eml_path = dir.join("t34.eml");
    let docx_path = dir.join("t34.docx");
    std::fs::write(&eml_path, eml_with_cid_and_two_externals(&cid_png)).unwrap();
    std::fs::write(&docx_path, ibis_formats::blank_file(Kind::Document).unwrap()).unwrap();

    // Tab 0: .eml (InfoBar visible)
    open_desktop_file(&mut s, &eml_path);
    assert_eq!(s.with(|e, _| e.infobar_kind()), Some(InfoBarKind::ExternalResources));

    // Tab 1: .docx (InfoBar disappears)
    let dp = docx_path.clone();
    s.update(|e, w, cx| {
        e.open_path_in_new_tab(dp, None, w, cx);
    });
    for _ in 0..80 {
        s.settle();
        if s.with(|e, _| !e.loading && e.file_name.as_deref() == Some("t34.docx")) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    s.settle();
    assert_eq!(s.with(|e, _| e.infobar_kind()), None, "InfoBar must hide on .docx tab");

    // Switch back to Tab 0 (.eml): InfoBar reappears
    s.update(|e, w, cx| e.select_tab(0, w, cx));
    s.settle();
    assert_eq!(s.with(|e, _| e.infobar_kind()), Some(InfoBarKind::ExternalResources), "InfoBar must reappear on .eml tab");
}

// ---------------------------------------------------------------------------
// T35: Non-regression for existing .html / .md / .txt / .docx / .odt formats
// ---------------------------------------------------------------------------

fn t35_existing_formats_non_regression() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let docx_bytes = ibis_formats::blank_file(Kind::Document).unwrap();
    let odt_bytes = {
        let opened = ibis_formats::open(docx_bytes.clone()).unwrap();
        ibis_odf::export_docx_to_odt(&opened.presentation).unwrap()
    };
    let cases: [(&str, Vec<u8>); 5] = [
        ("reg.html", b"<html><body><p>HTML OK</p></body></html>".to_vec()),
        ("reg.md", b"# Markdown OK\n\nBody\n".to_vec()),
        ("reg.txt", b"Plain TXT OK\n".to_vec()),
        ("reg.docx", docx_bytes),
        ("reg.odt", odt_bytes),
    ];
    for (name, bytes) in cases {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        open_desktop_file(&mut s, &path);
        assert_eq!(s.with(|e, _| e.kind()), Kind::Document, "{name} must open as Document");
        assert_eq!(s.with(|e, _| e.infobar_kind()), None, "{name} must not trigger ExternalResources InfoBar");
    }
}
