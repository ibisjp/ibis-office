// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0221 (`tasks/doc/test-design/k0221-compress-ok-cancel.md` T01-T11, T16, T19):
//! - The 図の圧縮 dialog uses typed `ActionBar::ok_cancel` (OK primary + Cancel normal, no 適用).
//! - Document (DOCX) and presentation (PPTX) share one dialog (`shell::compress::compress_dialog`)
//!   and one compressor (`BaseEditor::compress_media`), fixing DOCX compression on Windows/Linux.
//! - OK / Enter compresses in 1 undo step and closes; Cancel / Esc / × changes nothing and resets defaults.
//! - Picture pane behind DOCX dialog is retained (T11); narrow 320px keeps both buttons inside (T16);
//!   saving and reopening preserves compressed media bytes (T19).

use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use crate::shell::compress::Resolution;
use crate::shell::scenario::Scenario;
use crate::shell::scenario::button_probe as buttons;
use ibis_doc_model::{Crop, FlowPos, MediaId, ShapeKind};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0221_compress_t01_t02_buttons", t01_t02_buttons),
        ("shell::k0221_compress_t03_t05_pptx_ok", pptx_ok),
        ("shell::k0221_compress_t03_docx_ok", docx_ok),
        ("shell::k0221_compress_t06_t09_pptx_cancel", pptx_cancel),
        ("shell::k0221_compress_t06_t09_docx_cancel", docx_cancel),
        ("shell::k0221_compress_t11_docx_retains_picture_pane", docx_retains_picture_pane),
        ("shell::k0221_compress_t16_narrow", narrow),
        ("shell::k0221_compress_t19_save_and_reopen", save_and_reopen),
    ]
}

fn noisy(w: u32, h: u32) -> image::RgbImage {
    let mut state = 12345u32;
    image::RgbImage::from_fn(w, h, |x, y| {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        image::Rgb([(x * 255 / w) as u8 ^ (state >> 24) as u8 / 8, (y * 255 / h) as u8, (state >> 16) as u8 / 2])
    })
}

fn noisy_png() -> Vec<u8> {
    use image::ImageEncoder as _;
    let image = noisy(800, 800);
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out).write_image(image.as_raw(), 800, 800, image::ExtendedColorType::Rgb8).unwrap();
    out
}

fn noisy_jpeg() -> Vec<u8> {
    use image::ImageEncoder as _;
    let image = noisy(1600, 800);
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut std::io::Cursor::new(&mut out), 100).write_image(image.as_raw(), 1600, 800, image::ExtendedColorType::Rgb8).unwrap();
    out
}

/// Presentation with one big picture shown 2 inches square, right half cropped off.
fn pptx_scene() -> (Scenario, ibis_doc_model::ShapeId) {
    let bytes = noisy_jpeg();
    let mut s = Scenario::open("test/editing/pptx-plan.pptx");
    let id = s.update(|e, _, cx| e.insert_picture("big.jpg", bytes.clone(), cx)).expect("inserted");
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run(vec![ibis_doc_model::Command::SetFrame { slide, frames: vec![(id, ibis_doc_model::EmuRect::new(0, 0, 2 * 914_400, 2 * 914_400))], with_attached: true }], cx);
        e.crop_selected_pictures(Crop { left: 0, top: 0, right: 50_000, bottom: 0 }, cx);
    });
    (s, id)
}

fn pptx_picture(s: &mut Scenario, id: ibis_doc_model::ShapeId) -> (MediaId, usize, Crop) {
    s.with(|e, _| match &e.slide().shape(id).unwrap().kind {
        ShapeKind::Picture(p) => (p.media, e.presentation().media(p.media).unwrap().data.len(), p.crop),
        _ => unreachable!(),
    })
}

/// Document with one big picture shown 1 inch square, caret positioned on it.
fn docx_scene() -> Scenario {
    let mut s = Scenario::open("test/editing/docx-report.docx");
    let para = s.document().body.iter().find_map(|b| match b {
        ibis_doc_model::Block::Paragraph(p) if p.len() >= 6 => Some(p.id),
        _ => None,
    }).unwrap();
    s.click_text(FlowPos::new(para, 0));
    let png = noisy_png();
    s.update(|e, _, cx| e.doc_insert_picture(png, ibis_doc_model::MediaFormat::Png, cx));
    let (at, ..) = s.with(|e, _| e.picture_at_caret().expect("picture at caret"));
    s.update(|e, _, cx| e.run_flow(vec![ibis_doc_model::FlowCommand::SetPictureSize { at, size: ibis_doc_model::EmuSize::new(914_400, 914_400) }], cx));
    s
}

fn docx_picture(s: &mut Scenario) -> (MediaId, usize) {
    s.with(|e, _| {
        let (_, media, _) = e.picture_at_caret().expect("picture at caret");
        (media, e.presentation().media(media).unwrap().data.len())
    })
}

fn open_docx(s: &mut Scenario) {
    s.update(|e, w, cx| e.open_docx_compress_panel(w, cx));
    s.settle();
}

fn open_pptx(s: &mut Scenario) {
    s.update(|e, w, cx| e.open_compress_panel(w, cx));
    s.settle();
}

fn docx_open_state(s: &mut Scenario) -> Option<crate::shell::compress::CompressPanel> {
    s.with(|e, _| e.doc_state().unwrap().compress_panel.clone())
}

fn pptx_open_state(s: &mut Scenario) -> Option<crate::shell::compress::CompressPanel> {
    s.with(|e, _| e.shape_edit.compress_panel.clone())
}

/// T01, T02: OK (primary) and Cancel (normal), in order, no Apply button.
fn t01_t02_buttons() {
    let _probe = buttons::Probe::new();
    {
        let (mut s, _) = pptx_scene();
        open_pptx(&mut s);
        let ids = buttons::all();
        assert!(ids.contains(&"pptx-compress-ok".to_string()) && ids.contains(&"pptx-compress-cancel".to_string()), "T02 {ids:?}");
        assert!(!ids.iter().any(|i| i.contains("compress-apply")), "T02 {ids:?}");
        let ok_b = buttons::bounds("pptx-compress-ok").expect("pptx-compress-ok bounds");
        let cancel_b = buttons::bounds("pptx-compress-cancel").expect("pptx-compress-cancel bounds");
        assert!(ok_b.origin.x < cancel_b.origin.x, "T02 OK left of Cancel: {ok_b:?} vs {cancel_b:?}");
    }
    let mut d = docx_scene();
    open_docx(&mut d);
    let ids = buttons::all();
    assert!(ids.contains(&"docx-compress-ok".to_string()) && ids.contains(&"docx-compress-cancel".to_string()), "T01 {ids:?}");
    assert!(!ids.iter().any(|i| i.contains("compress-apply")), "T01 {ids:?}");
    let ok_b = buttons::bounds("docx-compress-ok").expect("docx-compress-ok bounds");
    let cancel_b = buttons::bounds("docx-compress-cancel").expect("docx-compress-cancel bounds");
    assert!(ok_b.origin.x < cancel_b.origin.x, "T01 OK left of Cancel: {ok_b:?} vs {cancel_b:?}");
}

/// T03, T04, T05, T08: PPTX OK (button + Enter) compresses in 1 undo step, removes crop, and closes.
fn pptx_ok() {
    let _probe = buttons::Probe::new();
    for by_enter in [false, true] {
        let (mut s, id) = pptx_scene();
        let (before_media, before_len, _) = pptx_picture(&mut s, id);
        open_pptx(&mut s);
        buttons::click(&mut s, "pptx-compress-web");
        assert_eq!(pptx_open_state(&mut s).unwrap().resolution, Resolution::Web);
        if by_enter {
            s.key("enter");
        } else {
            buttons::click(&mut s, "pptx-compress-ok");
        }
        s.settle();
        assert!(pptx_open_state(&mut s).is_none() && !s.with(|e, _| e.dialog.active), "OK closes dialog (enter={by_enter})");
        let (after_media, after_len, crop) = pptx_picture(&mut s, id);
        assert_ne!(before_media, after_media);
        assert!(after_len * 4 < before_len, "PPTX picture shrunk: {after_len} of {before_len}");
        assert_eq!(crop, Crop::default(), "T05 crop removed");
        s.key("cmd-z");
        assert_eq!(pptx_picture(&mut s, id).0, before_media, "1 undo restores picture");
        s.key("cmd-shift-z");
        assert_eq!(pptx_picture(&mut s, id).0, after_media, "redo re-applies compression");
    }
}

/// T03, T08 + Windows/Linux no-op fix: DOCX OK (button + Enter) actually shrinks media bytes on Windows/Linux too.
fn docx_ok() {
    let _probe = buttons::Probe::new();
    for by_enter in [false, true] {
        let mut s = docx_scene();
        let (before_media, before_len) = docx_picture(&mut s);
        open_docx(&mut s);
        assert!(docx_open_state(&mut s).unwrap().selected_only);
        buttons::click(&mut s, "docx-compress-email");
        if by_enter {
            s.key("enter");
        } else {
            buttons::click(&mut s, "docx-compress-ok");
        }
        s.settle();
        assert!(docx_open_state(&mut s).is_none() && !s.with(|e, _| e.dialog.active), "OK closes dialog (enter={by_enter})");
        let (after_media, after_len) = docx_picture(&mut s);
        assert_ne!(before_media, after_media, "DOCX compression must work on Windows/Linux (no longer macOS-only no-op)");
        assert!(after_len < before_len, "DOCX picture shrunk: {after_len} of {before_len}");
        s.key("cmd-z");
        assert_eq!(docx_picture(&mut s).0, before_media, "1 undo restores picture");
        s.key("cmd-shift-z");
        assert_eq!(docx_picture(&mut s).0, after_media, "redo re-applies compression");
    }
}

/// T06, T07, T09: Cancel, Esc, and × leave picture and document unchanged and reset choices next time.
fn pptx_cancel() {
    let _probe = buttons::Probe::new();
    for how in ["button", "escape", "cross"] {
        let (mut s, id) = pptx_scene();
        let before = pptx_picture(&mut s, id);
        let document = s.with(|e, _| e.presentation().clone());
        open_pptx(&mut s);
        buttons::click(&mut s, "pptx-compress-email");
        match how {
            "button" => buttons::click(&mut s, "pptx-compress-cancel"),
            "escape" => s.key("escape"),
            _ => {
                let b = s.with(|e, _| e.dialog.bounds.expect("dialog geometry"));
                s.click((f32::from(b.origin.x + b.size.width) - 26., f32::from(b.origin.y) + 22.));
            }
        }
        s.settle();
        assert!(pptx_open_state(&mut s).is_none() && !s.with(|e, _| e.dialog.active), "{how} closes dialog");
        assert_eq!(pptx_picture(&mut s, id), before, "{how} compresses nothing");
        assert!(s.with(|e, _| e.presentation() == &document), "{how} changes nothing");
        open_pptx(&mut s);
        assert_eq!(pptx_open_state(&mut s).unwrap().resolution, Resolution::Print, "choices reset to defaults");
    }
}

fn docx_cancel() {
    let _probe = buttons::Probe::new();
    for how in ["button", "escape", "cross"] {
        let mut s = docx_scene();
        let before = docx_picture(&mut s);
        let document = s.document();
        open_docx(&mut s);
        let default = docx_open_state(&mut s).unwrap().resolution;
        buttons::click(&mut s, "docx-compress-email");
        match how {
            "button" => buttons::click(&mut s, "docx-compress-cancel"),
            "escape" => s.key("escape"),
            _ => {
                let b = s.with(|e, _| e.dialog.bounds.expect("dialog geometry"));
                s.click((f32::from(b.origin.x + b.size.width) - 26., f32::from(b.origin.y) + 22.));
            }
        }
        s.settle();
        assert!(docx_open_state(&mut s).is_none() && !s.with(|e, _| e.dialog.active), "{how} closes dialog");
        assert_eq!(docx_picture(&mut s), before, "{how} compresses nothing");
        assert!(s.document() == document, "{how} changes nothing");
        open_docx(&mut s);
        assert_eq!(docx_open_state(&mut s).unwrap().resolution, default, "choices reset to defaults");
    }
}

/// T10/T11: Opening from the DOCX picture format pane (`picture-compress`) retains the picture pane behind the dialog.
fn docx_retains_picture_pane() {
    let _probe = buttons::Probe::new();
    let mut s = docx_scene();
    s.update(|e, w, cx| e.open_picture_edit(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.right_pane.shown), "picture pane open");
    assert!(buttons::bounds("picture-compress").is_some(), "picture-compress button drawn in picture pane");
    buttons::click(&mut s, "picture-compress");
    s.settle();
    assert!(docx_open_state(&mut s).is_some(), "T10 picture-compress button opens compress dialog");
    assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some("docx_compress_panel") && e.sidebar_open && e.right_pane.shown), "T11 picture pane retained behind dialog");
    buttons::click(&mut s, "docx-compress-cancel");
    s.settle();
    assert!(docx_open_state(&mut s).is_none());
    assert!(s.with(|e, _| e.right_pane.shown && !e.dialog.active), "T11 picture pane remains after Cancel");
    assert!(buttons::bounds("picture-compress").is_some(), "T11 picture pane controls remain after Cancel");
}

/// T16: At 320px width, OK and Cancel are inside dialog bounds for both DOCX and PPTX.
fn narrow() {
    let _probe = buttons::Probe::new();
    {
        let mut s = docx_scene();
        open_docx(&mut s);
        let d = s.with(|e, _| e.dialog.bounds.expect("dialog geometry"));
        assert_eq!(d.size.width, gpui_kit::px(320.));
        for id in ["docx-compress-ok", "docx-compress-cancel"] {
            let b = buttons::bounds(id).unwrap_or_else(|| panic!("{id} not drawn"));
            assert!(b.origin.x >= d.origin.x && b.origin.x + b.size.width <= d.origin.x + d.size.width, "{id} horizontally inside");
            assert!(b.origin.y >= d.origin.y && b.origin.y + b.size.height <= d.origin.y + d.size.height, "{id} vertically inside");
        }
        buttons::click(&mut s, "docx-compress-cancel");
        assert!(!s.with(|e, _| e.dialog.active));
    }
    let (mut p, _) = pptx_scene();
    open_pptx(&mut p);
    let d = p.with(|e, _| e.dialog.bounds.expect("dialog geometry"));
    assert_eq!(d.size.width, gpui_kit::px(320.));
    for id in ["pptx-compress-ok", "pptx-compress-cancel"] {
        let b = buttons::bounds(id).unwrap_or_else(|| panic!("{id} not drawn"));
        assert!(b.origin.x >= d.origin.x && b.origin.x + b.size.width <= d.origin.x + d.size.width, "{id} horizontally inside");
        assert!(b.origin.y >= d.origin.y && b.origin.y + b.size.height <= d.origin.y + d.size.height, "{id} vertically inside");
    }
}

/// T19: Saving and reopening preserves the smaller compressed picture in both DOCX and PPTX.
fn save_and_reopen() {
    let _probe = buttons::Probe::new();
    // DOCX
    let (docx_saved, docx_after_len) = {
        let mut s = docx_scene();
        let (_, before_len) = docx_picture(&mut s);
        open_docx(&mut s);
        buttons::click(&mut s, "docx-compress-email");
        buttons::click(&mut s, "docx-compress-ok");
        s.settle();
        let (_, after_len) = docx_picture(&mut s);
        assert!(after_len < before_len);
        (s.save_as("k0221-t19-compressed.docx"), after_len)
    };
    let reopened = ibis_formats::open(std::fs::read(&docx_saved).unwrap()).expect("reopen compressed docx");
    assert!(reopened.presentation.media.iter().any(|m| m.data.len() == docx_after_len), "T19 DOCX saved media matches compressed size {docx_after_len}");

    // PPTX
    let (pptx_saved, pptx_after_len) = {
        let (mut s, id) = pptx_scene();
        let (_, before_len, _) = pptx_picture(&mut s, id);
        open_pptx(&mut s);
        buttons::click(&mut s, "pptx-compress-web");
        buttons::click(&mut s, "pptx-compress-ok");
        s.settle();
        let (_, after_len, _) = pptx_picture(&mut s, id);
        assert!(after_len < before_len);
        (s.save_as("k0221-t19-compressed.pptx"), after_len)
    };
    let reopened = ibis_formats::open(std::fs::read(&pptx_saved).unwrap()).expect("reopen compressed pptx");
    assert!(reopened.presentation.media.iter().any(|m| m.data.len() == pptx_after_len), "T19 PPTX saved media matches compressed size {pptx_after_len}");
}
