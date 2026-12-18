// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0252 test design: copying / cutting a selected picture in the document screen and pasting it
//! (`tasks/doc/test-design/K0252.md`), plus the remaining scenario gaps from
//! `tasks/doc/test-design/issue-367-copy-and-drag.md` (T18a, T19a, T21a, T22a, T27a).
//! Touch long-press entry (P08) lives in `k0252_picture_copy_paste_touch.rs` (`//! touch:` lint rule).

use super::Scenario;
use crate::docx::ext::*;
use crate::docx::scenarios::DocSteps;
use crate::shell::chrome::MenuEntry;
use crate::shell::scenario::button_probe as buttons;
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;
use gpui_kit::*;
use ibis_doc_model::{Block, Crop, EmuRect, EmuSize, FlowDocument, FlowPos, FlowRunKind, GroupMember, MediaFormat, Presentation, ShapeGroup, ShapeId, ShapeKind};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0252_p01_inline_copy_paste_same_doc", p01_inline_copy_paste_same_doc),
        ("shell::k0252_p02_inline_cut_paste_and_undo", p02_inline_cut_paste_and_undo),
        ("shell::k0252_p03_floating_copy_cut_paste", p03_floating_copy_cut_paste),
        ("shell::k0252_p04_copy_paste_another_docx_window", p04_copy_paste_another_docx_window),
        ("shell::k0252_p05_unchanged_attributes_size_crop_effects_wrap", p05_unchanged_attributes_size_crop_effects_wrap),
        ("shell::k0252_p06_entries_keys_ctrl_cmd_and_edit_menu", p06_entries_keys_ctrl_cmd_and_edit_menu),
        ("shell::k0252_p07_entry_right_click_menu", p07_entry_right_click_menu),
        ("shell::k0252_p09_paste_positions_and_multiple_pastes", p09_paste_positions_and_multiple_pastes),
        ("shell::k0252_p10_selection_states", p10_selection_states),
        ("shell::k0252_p11_edge_empty_doc_and_single_picture", p11_edge_empty_doc_and_single_picture),
        ("shell::k0252_p12_edge_readonly_and_protected", p12_edge_readonly_and_protected),
        ("shell::k0252_p13a_docx_shape_same_and_another_doc", p13a_docx_shape_same_and_another_doc),
        ("shell::k0252_p13b_docx_chart_same_doc", p13b_docx_chart_same_doc),
        ("shell::k0252_p13c_docx_group_same_doc", p13c_docx_group_same_doc),
        ("shell::k0252_p14a_pptx_picture_same_and_another_file", p14a_pptx_picture_same_and_another_file),
        ("shell::k0252_p14b_pptx_shape_same_and_another_file", p14b_pptx_shape_same_and_another_file),
        ("shell::k0252_p14c_pptx_chart_same_and_another_file", p14c_pptx_chart_same_and_another_file),
        ("shell::k0252_p14d_pptx_group_same_and_another_file", p14d_pptx_group_same_and_another_file),
        ("shell::k0252_p15a_xlsx_picture_same_and_another_file", p15a_xlsx_picture_same_and_another_file),
        ("shell::k0252_p15b_xlsx_shape_same_and_another_file", p15b_xlsx_shape_same_and_another_file),
        ("shell::k0252_p15c_xlsx_group_same_and_another_file", p15c_xlsx_group_same_and_another_file),
        ("shell::k0252_o01_real_os_clipboard_roundtrip", o01_real_os_clipboard_roundtrip),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

// ---------------------------------------------------------------------------
// Helpers (shared across scenarios in this file)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
struct DocPictureInfo {
    para_id: u32,
    offset: usize,
    floating: bool,
    wrap: String,
    offset_xy: Option<(i64, i64)>,
    size: EmuSize,
    crop: Crop,
    opacity: Option<i32>,
    saturation: Option<i32>,
    soft_edge: Option<i64>,
    has_stroke: bool,
    media_bytes: Vec<u8>,
}

fn doc_pictures(p: &Presentation) -> Vec<DocPictureInfo> {
    let Some(doc) = p.flow.as_deref() else { return Vec::new() };
    let mut out = Vec::new();
    for block in &doc.body {
        let Block::Paragraph(para) = block else { continue };
        let mut offset = 0usize;
        for run in &para.runs {
            let here = offset;
            offset += run.len();
            match &run.kind {
                FlowRunKind::Picture { media, size, look, .. } => {
                    let bytes = p.media(*media).map(|m| m.data.to_vec()).unwrap_or_default();
                    out.push(DocPictureInfo {
                        para_id: para.id,
                        offset: here,
                        floating: false,
                        wrap: "inline".into(),
                        offset_xy: None,
                        size: *size,
                        crop: look.crop,
                        opacity: look.effects.opacity,
                        saturation: look.effects.saturation,
                        soft_edge: look.soft_edge,
                        has_stroke: look.stroke.is_some(),
                        media_bytes: bytes,
                    });
                }
                FlowRunKind::Shape(shape) => {
                    if let ShapeKind::Picture(pic) = &shape.kind {
                        let bytes = p.media(pic.media).map(|m| m.data.to_vec()).unwrap_or_default();
                        out.push(DocPictureInfo {
                            para_id: para.id,
                            offset: here,
                            floating: shape.floating.is_some(),
                            wrap: shape.floating.as_ref().map(|f| f.wrap.clone()).unwrap_or_else(|| "inline".into()),
                            offset_xy: shape.floating.as_ref().map(|f| (f.offset_x, f.offset_y)),
                            size: EmuSize::new(shape.frame.width, shape.frame.height),
                            crop: pic.crop,
                            opacity: pic.effects.opacity,
                            saturation: pic.effects.saturation,
                            soft_edge: pic.soft_edge,
                            has_stroke: pic.stroke.is_some(),
                            media_bytes: bytes,
                        });
                    }
                }
                _ => {}
            }
        }
    }
    out
}

fn body_texts(doc: &FlowDocument) -> Vec<(u32, String)> {
    doc.body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some((p.id, p.text())),
            _ => None,
        })
        .collect()
}

fn strip_obj_chars(v: &[(u32, String)]) -> Vec<(u32, String)> {
    v.iter().map(|(id, t)| (*id, t.replace('\u{fffc}', ""))).collect()
}

fn sample_png() -> Vec<u8> {
    std::fs::read(super::fixture("test/editing/picture-120x60.png")).expect("fixture picture-120x60.png")
}

/// A fresh document with two plain text paragraphs and zero pre-existing pictures.
fn fresh_doc_with_two_paragraphs() -> (Scenario, u32, u32) {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.size(1200., 800.);
    s.type_text("Alpha beta");
    s.key("enter");
    s.type_text("Gamma delta");
    s.settle();
    let texts = body_texts(&s.document());
    assert_eq!(texts.len(), 2, "two paragraphs created");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 0, "fresh doc has 0 pictures");
    (s, texts[0].0, texts[1].0)
}

fn doc_on_screen_emu(s: &mut Scenario, page: usize, x_emu: i64, y_emu: i64) -> (f32, f32) {
    let (origin, k) = s.with(move |e, _| e.page_origin(page)).expect("page origin");
    (f32::from(origin.x) + x_emu as f32 / 12_700.0 * k, f32::from(origin.y) + y_emu as f32 / 12_700.0 * k)
}

fn doc_object_center(s: &mut Scenario, at: FlowPos) -> (f32, f32) {
    s.update(move |e, _, cx| {
        let lines = e.flow_lines();
        if let Some((page, _, y, h)) = e.caret_box(&lines, at) {
            e.scroll_into_view(page, y, h, cx);
        }
    });
    s.settle();
    let (page, (x, y, w, h), _) = s.with(move |e, _| e.floating_text_box_frame_of(at)).expect("picture is laid out on page");
    let (origin, k) = s.with(move |e, _| e.page_origin(page)).expect("page origin");
    (f32::from(origin.x) + (x + w / 2.0) * k, f32::from(origin.y) + (y + h / 2.0) * k)
}

fn doc_text_screen_pos(s: &mut Scenario, pos: FlowPos) -> (f32, f32) {
    let (page, x, y, h) = s.update(move |e, _, cx| {
        let lines = e.flow_lines();
        let (page, x, y, h) = e.caret_box(&lines, pos).expect("text pos is laid out");
        e.scroll_into_view(page, y, h, cx);
        (page, x, y, h)
    });
    s.settle();
    let (origin, k) = s.with(move |e, _| e.page_origin(page)).expect("page origin");
    (f32::from(origin.x) + x * k + 0.5, f32::from(origin.y) + (y + h / 2.0) * k)
}

fn select_doc_picture_by_click(s: &mut Scenario, at: FlowPos) {
    let center = doc_object_center(s, at);
    s.click(center);
    s.settle();
    let picked = s.with(|e, _| {
        e.picture_at_caret()
            .map(|(p, ..)| p)
            .or_else(|| e.all_selected_shapes().first().map(|(_, _, p, _)| *p))
    });
    assert_eq!(picked, Some(at), "clicking picture at {at:?} selects it");
}

fn open_other_window(s: &mut Scenario, fixture_path: &'static str) {
    let other = super::fixture(fixture_path);
    let stem = other.file_name().unwrap().to_owned();
    s.with_app(move |app| crate::open_path_in_app(other, app));
    s.settle();
    assert!(s.use_window_showing(move |e| e.path.as_ref().is_some_and(|p| p.file_name() == Some(stem.as_os_str()))), "{fixture_path}'s window");
    // Finish deferred sheet reading (#418) just as `Scenario::open` does, so before/after counts include every sheet consistently.
    s.update(|e, _, _| {
        e.confirm_rows(None);
    });
    s.size(1200., 800.);
}

fn open_new_empty_doc_window(s: &mut Scenario) {
    let before = s.with_app(|cx| cx.windows());
    s.with_app(|cx| crate::open_window_with(cx, |e, w, cx| e.new_file(Kind::Document, w, cx)));
    let made = s.with_app(|cx| cx.windows()).into_iter().find(|w| !before.contains(w)).expect("a new empty document window");
    s.with_app(|cx| made.update(cx, |_, w, _| w.activate_window()).ok());
    s.settle();
    assert!(
        s.use_window_showing(|e| {
            e.path.is_none()
                && e.flow().is_some_and(|d| d.body.len() == 1 && body_texts(d).first().is_some_and(|(_, t)| t.is_empty()))
                && doc_pictures(e.presentation()).is_empty()
        }),
        "new empty document window"
    );
    s.size(1200., 800.);
}

/// Distinct shapes of `kind` (debug substring like `kind: Auto(`) across slides/sheets/flow.
fn shapes_of(p: &Presentation, kind: &str) -> usize {
    let text = format!("{:?}{:?}", p.slides, p.flow);
    let ids: std::collections::HashSet<&str> = text
        .split("Shape { id: ShapeId(")
        .skip(1)
        .filter(|part| part.split("Shape { id:").next().is_some_and(|own| own.contains(kind)))
        .filter_map(|part| part.split(')').next())
        .collect();
    ids.len()
}

fn slide_kind_count(p: &Presentation, kind: &str) -> usize {
    p.slides
        .iter()
        .flat_map(|sl| sl.shapes.iter())
        .filter(|sh| match kind {
            "picture" => matches!(sh.kind, ShapeKind::Picture(_)),
            "shape" => matches!(sh.kind, ShapeKind::Auto(_)),
            "chart" => matches!(sh.kind, ShapeKind::Chart(_)),
            _ => false,
        })
        .count()
}

fn groups_of(p: &Presentation) -> usize {
    p.slides.iter().map(|s| s.groups.len()).sum::<usize>() + p.flow.as_ref().map_or(0, |d| d.shape_groups.len())
}

fn group_members(g: &ShapeGroup, out: &mut Vec<ShapeId>) {
    for m in &g.children {
        match m {
            GroupMember::Shape(id) => out.push(*id),
            GroupMember::Group(inner) => group_members(inner, out),
        }
    }
}

fn find_popup_item<'a>(entries: &'a [MenuEntry], id: &str) -> Option<&'a crate::shell::chrome::MenuItem> {
    entries.iter().find_map(|e| match e {
        MenuEntry::Item(i) if i.id == id => Some(i),
        MenuEntry::Submenu(sub) => find_popup_item(&sub.items, id),
        _ => None,
    })
}

fn click_popup_item(s: &mut Scenario, id: &str) {
    if let Some(bounds) = buttons::bounds(&format!("menu-item-{id}")) {
        s.click((f32::from(bounds.center().x), f32::from(bounds.center().y)));
        s.settle();
        return;
    }
    let entries = s.with(|e, _| e.doc_body_popup_entries());
    let item = find_popup_item(&entries, id).unwrap_or_else(|| panic!("{id} is not in the opened popup menu"));
    assert!(!item.disabled, "{id} must be enabled in the popup menu");
    let handler = item.handler.clone().expect("popup menu item has handler");
    s.update(|e, w, cx| {
        handler(e, w, cx);
        e.link_popup = None;
    });
    s.settle();
}

// ---------------------------------------------------------------------------
// P01: Inline picture copy -> paste in the same document, undo/redo, save/reopen
// ---------------------------------------------------------------------------

fn p01_inline_copy_paste_same_doc() {
    let (mut s, src_para, dst_para) = fresh_doc_with_two_paragraphs();
    let png = sample_png();

    s.update(move |e, _, cx| e.set_caret(FlowPos::new(src_para, 0), false, cx));
    s.update({
        let png = png.clone();
        move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx)
    });
    s.settle();

    let pics_initial = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(pics_initial.len(), 1, "one inline picture inserted");
    let orig = pics_initial[0].clone();
    assert!(!orig.floating);
    let text_with_orig = strip_obj_chars(&body_texts(&s.document()));

    select_doc_picture_by_click(&mut s, FlowPos::new(orig.para_id, orig.offset));
    s.key("cmd-c");
    s.update(move |e, _, cx| e.set_caret(FlowPos::new(dst_para, 0), false, cx));
    s.settle();
    s.key("cmd-v");

    let pics_after = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(pics_after.len(), 2, "copy + paste adds a second inline picture");
    assert_eq!(pics_after[0].para_id, src_para, "original picture remains in source paragraph");
    assert_eq!(pics_after[0].size, orig.size, "original picture size unchanged");
    assert_eq!(pics_after[1].para_id, dst_para, "pasted picture is in destination paragraph");
    assert_eq!(pics_after[1].size, orig.size, "pasted picture keeps source size");
    assert_eq!(pics_after[1].media_bytes, png, "pasted picture keeps image bytes");
    assert_eq!(strip_obj_chars(&body_texts(&s.document())), text_with_orig, "body text unchanged");

    // Undo 1 step removes only the pasted picture; redo restores it.
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 1, "undo removes pasted picture");
    s.menu("edit.redo");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 2, "redo restores pasted picture");

    let path = s.save_as("k0252-p01-inline-copy.docx");
    let opened = s.reopen();
    let saved = doc_pictures(&opened);
    assert_eq!(saved.len(), 2, "saved document keeps both inline pictures ({})", path.display());
    assert_eq!(saved[0].size, orig.size);
    assert_eq!(saved[1].size, orig.size);
    assert_eq!(saved[1].media_bytes, png);
}

// ---------------------------------------------------------------------------
// P02: Inline picture cut -> paste, 2-step undo, redo, save/reopen
// ---------------------------------------------------------------------------

fn p02_inline_cut_paste_and_undo() {
    let (mut s, src_para, dst_para) = fresh_doc_with_two_paragraphs();
    let png = sample_png();

    s.update(move |e, _, cx| e.set_caret(FlowPos::new(src_para, 0), false, cx));
    s.update({
        let png = png.clone();
        move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx)
    });
    s.settle();
    let orig = s.with(|e, _| doc_pictures(e.presentation()))[0].clone();

    select_doc_picture_by_click(&mut s, FlowPos::new(orig.para_id, orig.offset));
    s.key("cmd-x");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 0, "cut removes the original picture");

    s.update(move |e, _, cx| e.set_caret(FlowPos::new(dst_para, 0), false, cx));
    s.settle();
    s.key("cmd-v");
    let pasted = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(pasted.len(), 1, "paste places the cut picture");
    assert_eq!(pasted[0].para_id, dst_para, "pasted into destination paragraph");
    assert_eq!(pasted[0].size, orig.size);
    assert_eq!(pasted[0].media_bytes, png);

    // Undo 1: paste is undone (0 pictures). Undo 2: cut is undone (picture back in src_para).
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 0, "1st undo removes pasted picture");
    s.key("cmd-z");
    let restored = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(restored.len(), 1, "2nd undo restores cut picture");
    assert_eq!(restored[0].para_id, src_para, "cut picture returns to original paragraph");

    s.menu("edit.redo");
    s.menu("edit.redo");
    let after_redo = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(after_redo.len(), 1);
    assert_eq!(after_redo[0].para_id, dst_para);
    let path = s.save_as("k0252-p02-inline-cut.docx");
    let opened = s.reopen();
    let saved = doc_pictures(&opened);
    assert_eq!(saved.len(), 1, "saved cut+paste picture persists ({})", path.display());
    assert_eq!(saved[0].para_id, dst_para);
}

// ---------------------------------------------------------------------------
// P03: Floating picture (Tight & InFrontOfText) copy / cut / paste
// ---------------------------------------------------------------------------

fn p03_floating_copy_cut_paste() {
    for (menu_id, label) in [("docx.picture.wrap.tight", "tight"), ("docx.picture.wrap.in-front-of-text", "in-front")] {
        let (mut s, para, _) = fresh_doc_with_two_paragraphs();
        let png = sample_png();

        s.update(move |e, _, cx| e.set_caret(FlowPos::new(para, 0), false, cx));
        s.update({
            let png = png.clone();
            move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx)
        });
        s.menu(menu_id);
        s.settle();

        let initial = s.with(|e, _| doc_pictures(e.presentation()));
        assert_eq!(initial.len(), 1, "{label}: one floating picture inserted");
        let orig = initial[0].clone();
        assert!(orig.floating, "{label}: picture is floating (wrap={})", orig.wrap);

        // Copy & paste floating picture.
        select_doc_picture_by_click(&mut s, FlowPos::new(orig.para_id, orig.offset));
        s.key("cmd-c");
        s.key("cmd-v");

        let after_copy = s.with(|e, _| doc_pictures(e.presentation()));
        assert_eq!(after_copy.len(), 2, "{label}: copy+paste creates 2nd floating picture");
        let pasted = after_copy.iter().find(|p| p.offset != orig.offset || p.offset_xy != orig.offset_xy).expect("pasted floating picture");
        assert!(pasted.floating && pasted.wrap == orig.wrap, "{label}: pasted keeps wrap type ({} vs {})", pasted.wrap, orig.wrap);
        assert_eq!(pasted.size, orig.size, "{label}: pasted keeps size");
        assert_eq!(pasted.media_bytes, png, "{label}: pasted keeps media");

        let path = s.save_as(&format!("k0252-p03-float-{label}.docx"));
        let opened = s.reopen();
        let saved = doc_pictures(&opened);
        assert_eq!(saved.len(), 2, "{label}: saved keeps both floating pictures ({})", path.display());
        assert!(saved.iter().all(|p| p.floating && p.wrap == orig.wrap), "{label}: saved keeps wrap");

        // Cut & paste floating picture.
        let target = s.with(|e, _| doc_pictures(e.presentation()))[1].clone();
        select_doc_picture_by_click(&mut s, FlowPos::new(target.para_id, target.offset));
        s.key("cmd-x");
        assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 1, "{label}: cut removes one floating picture");
        s.key("cmd-v");
        assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 2, "{label}: paste restores floating picture");
        s.key("cmd-z");
        assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 1, "{label}: 1st undo removes paste");
        s.key("cmd-z");
        assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 2, "{label}: 2nd undo restores cut");
    }
}

// ---------------------------------------------------------------------------
// P04: Copy from one docx window and paste into another docx window
// ---------------------------------------------------------------------------

fn p04_copy_paste_another_docx_window() {
    for floating in [false, true] {
        let (mut s, para, _) = fresh_doc_with_two_paragraphs();
        let png = sample_png();

        s.update(move |e, _, cx| e.set_caret(FlowPos::new(para, 0), false, cx));
        s.update({
            let png = png.clone();
            move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx)
        });
        if floating {
            s.menu("docx.picture.wrap.tight");
        }
        s.settle();

        let src_pic = s.with(|e, _| doc_pictures(e.presentation()))[0].clone();
        select_doc_picture_by_click(&mut s, FlowPos::new(src_pic.para_id, src_pic.offset));
        s.key("cmd-c");

        open_new_empty_doc_window(&mut s);
        let dst_before = s.with(|e, _| doc_pictures(e.presentation())).len();
        assert_eq!(dst_before, 0);
        s.key("cmd-v");
        let dst_after = s.with(|e, _| doc_pictures(e.presentation()));
        assert_eq!(dst_after.len(), 1, "floating={floating}: pasted into another docx window");
        let pasted = &dst_after[0];
        assert_eq!(pasted.media_bytes, png, "floating={floating}: media preserved across windows");
        assert_eq!(pasted.size, src_pic.size, "floating={floating}: size preserved across windows");
        assert_eq!(pasted.wrap, src_pic.wrap, "floating={floating}: wrap preserved across windows");

        let path = s.save_as(&format!("k0252-p04-other-window-{floating}.docx"));
        let opened = s.reopen();
        assert_eq!(doc_pictures(&opened).len(), 1, "floating={floating}: saved in other window ({})", path.display());
    }
}

// ---------------------------------------------------------------------------
// P05: Unchanged attributes (size, crop, effects, border, wrap) and untouched original/text
// ---------------------------------------------------------------------------

fn p05_unchanged_attributes_size_crop_effects_wrap() {
    for floating in [false, true] {
        let (mut s, src_para, dst_para) = fresh_doc_with_two_paragraphs();
        let png = sample_png();

        s.update(move |e, _, cx| e.set_caret(FlowPos::new(src_para, 1), false, cx));
        s.update({
            let png = png.clone();
            move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx)
        });
        if floating {
            s.menu("docx.picture.wrap.tight");
        }
        s.update(|e, w, cx| e.set_picture_opacity_shown(Some(50_000), w, cx));
        s.menu("docx.picture.saturation.200");
        s.menu("docx.picture.soft-edge.2pt5");
        s.menu("docx.picture.border.w150");
        s.menu("docx.picture.border.color.red");
        let at_before_crop = s.with(|e, _| doc_pictures(e.presentation()))[0].clone();
        let at_pos = FlowPos::new(at_before_crop.para_id, at_before_crop.offset);
        s.update(move |e, _, cx| e.set_caret(at_pos, false, cx));
        s.menu("docx.picture.crop-mode");
        s.settle();
        let page = s.with(move |e, _| e.floating_text_box_frame_of(at_pos)).expect("laid out").0;
        let kept = s.with(|e, _| e.crop_mode_kept()).expect("crop mode active");
        let from = doc_on_screen_emu(&mut s, page, kept.x, kept.y + kept.height / 2);
        let to = doc_on_screen_emu(&mut s, page, kept.x + kept.width / 10, kept.y + kept.height / 2);
        s.drag(from, to);
        s.key("enter");
        s.settle();

        let orig = s.with(|e, _| doc_pictures(e.presentation()))[0].clone();
        assert_eq!(orig.opacity, Some(50_000), "precondition: opacity set");
        assert_eq!(orig.saturation, Some(200_000), "precondition: saturation set");
        assert_eq!(orig.soft_edge, Some(31_750), "precondition: soft edge set");
        assert!(orig.has_stroke, "precondition: border stroke set");
        assert!(orig.crop.left > 0, "precondition: crop set ({:?})", orig.crop);
        let texts_snapshot = strip_obj_chars(&body_texts(&s.document()));

        select_doc_picture_by_click(&mut s, FlowPos::new(orig.para_id, orig.offset));
        s.key("cmd-c");
        s.update(move |e, _, cx| e.set_caret(FlowPos::new(dst_para, 0), false, cx));
        s.settle();
        s.key("cmd-v");

        let pics = s.with(|e, _| doc_pictures(e.presentation()));
        assert_eq!(pics.len(), 2, "floating={floating}: pasted picture exists");
        let after_orig = &pics[0];
        let pasted = &pics[1];

        assert_eq!(after_orig.size, orig.size, "floating={floating}: original size unchanged");
        assert_eq!(after_orig.crop, orig.crop, "floating={floating}: original crop unchanged");
        assert_eq!(after_orig.opacity, orig.opacity, "floating={floating}: original opacity unchanged");
        assert_eq!(after_orig.saturation, orig.saturation, "floating={floating}: original saturation unchanged");
        assert_eq!(after_orig.soft_edge, orig.soft_edge, "floating={floating}: original soft edge unchanged");
        assert_eq!(after_orig.has_stroke, orig.has_stroke, "floating={floating}: original border unchanged");
        assert_eq!(after_orig.wrap, orig.wrap, "floating={floating}: original wrap unchanged");

        assert_eq!(pasted.size, orig.size, "floating={floating}: pasted size preserved");
        assert_eq!(pasted.crop, orig.crop, "floating={floating}: pasted crop preserved");
        assert_eq!(pasted.opacity, orig.opacity, "floating={floating}: pasted opacity preserved");
        assert_eq!(pasted.saturation, orig.saturation, "floating={floating}: pasted saturation preserved");
        assert_eq!(pasted.soft_edge, orig.soft_edge, "floating={floating}: pasted soft edge preserved");
        assert_eq!(pasted.has_stroke, orig.has_stroke, "floating={floating}: pasted border preserved");
        assert_eq!(pasted.wrap, orig.wrap, "floating={floating}: pasted wrap preserved");
        assert_eq!(pasted.media_bytes, png, "floating={floating}: pasted media preserved");

        assert_eq!(strip_obj_chars(&body_texts(&s.document())), texts_snapshot, "floating={floating}: body text unchanged");

        let path = s.save_as(&format!("k0252-p05-attrs-{floating}.docx"));
        let opened = s.reopen();
        let saved = doc_pictures(&opened);
        assert_eq!(saved.len(), 2, "floating={floating}: saved keeps both ({})", path.display());
        for pic in &saved {
            assert_eq!(pic.size, orig.size);
            assert_eq!(pic.crop, orig.crop);
            assert_eq!(pic.opacity, orig.opacity);
            assert_eq!(pic.saturation, orig.saturation);
            assert_eq!(pic.soft_edge, orig.soft_edge);
            assert_eq!(pic.has_stroke, orig.has_stroke);
            assert_eq!(pic.wrap, orig.wrap);
        }
    }
}

// ---------------------------------------------------------------------------
// P06: Entries — shortcut keys (Ctrl on Win/Linux, Cmd on macOS) and Edit menu
// ---------------------------------------------------------------------------

fn p06_entries_keys_ctrl_cmd_and_edit_menu() {
    let copy_key = if cfg!(target_os = "macos") { "cmd-c" } else { "ctrl-c" };
    let cut_key = if cfg!(target_os = "macos") { "cmd-x" } else { "ctrl-x" };
    let paste_key = if cfg!(target_os = "macos") { "cmd-v" } else { "ctrl-v" };

    for way in ["shortcut-keys", "edit-menu"] {
        let (mut s, src_para, dst_para) = fresh_doc_with_two_paragraphs();
        let png = sample_png();

        s.update(move |e, _, cx| e.set_caret(FlowPos::new(src_para, 0), false, cx));
        s.update({
            let png = png.clone();
            move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx)
        });
        s.settle();
        let orig = s.with(|e, _| doc_pictures(e.presentation()))[0].clone();

        select_doc_picture_by_click(&mut s, FlowPos::new(orig.para_id, orig.offset));
        if way == "shortcut-keys" {
            s.key(copy_key);
        } else {
            assert_eq!(s.menu_state("edit.copy").map(|m| m.0), Some(true), "{way}: edit.copy enabled for selected picture");
            s.menu("edit.copy");
        }
        s.update(move |e, _, cx| e.set_caret(FlowPos::new(dst_para, 0), false, cx));
        s.settle();
        if way == "shortcut-keys" {
            s.key(paste_key);
        } else {
            assert_eq!(s.menu_state("edit.paste").map(|m| m.0), Some(true), "{way}: edit.paste enabled after picture copy");
            s.menu("edit.paste");
        }
        let after_copy = s.with(|e, _| doc_pictures(e.presentation()));
        assert_eq!(after_copy.len(), 2, "{way}: copy + paste adds 1 picture");
        assert_eq!(after_copy[1].size, orig.size, "{way}: size matches");

        select_doc_picture_by_click(&mut s, FlowPos::new(after_copy[0].para_id, after_copy[0].offset));
        if way == "shortcut-keys" {
            s.key(cut_key);
        } else {
            assert_eq!(s.menu_state("edit.cut").map(|m| m.0), Some(true), "{way}: edit.cut enabled for selected picture");
            s.menu("edit.cut");
        }
        assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 1, "{way}: cut removes selected picture");
        s.update(move |e, _, cx| e.set_caret(FlowPos::new(src_para, 0), false, cx));
        s.settle();
        if way == "shortcut-keys" {
            s.key(paste_key);
        } else {
            s.menu("edit.paste");
        }
        assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 2, "{way}: paste after cut restores 2 pictures");
    }
}

// ---------------------------------------------------------------------------
// P07: Entry — right-click context menu on picture and destination paragraph
// ---------------------------------------------------------------------------

fn p07_entry_right_click_menu() {
    let _probe = buttons::Probe::new();
    let (mut s, src_para, dst_para) = fresh_doc_with_two_paragraphs();
    let png = sample_png();

    s.update(move |e, _, cx| e.set_caret(FlowPos::new(src_para, 0), false, cx));
    s.update({
        let png = png.clone();
        move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx)
    });
    s.settle();
    let orig = s.with(|e, _| doc_pictures(e.presentation()))[0].clone();

    let pic_at = doc_object_center(&mut s, FlowPos::new(orig.para_id, orig.offset));
    s.click(pic_at);
    s.right_click(pic_at);
    assert!(s.with(|e, _| e.link_popup.is_some()), "right click on picture opens context menu");
    click_popup_item(&mut s, "edit.copy");

    let dst_at = doc_text_screen_pos(&mut s, FlowPos::new(dst_para, 0));
    s.right_click(dst_at);
    assert!(s.with(|e, _| e.link_popup.is_some()), "right click on body opens context menu");
    click_popup_item(&mut s, "edit.paste");

    let after_copy = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(after_copy.len(), 2, "right-click copy + paste adds a picture");
    assert_eq!(after_copy[1].size, orig.size);

    let orig_now = after_copy[0].clone();
    let pic_at2 = doc_object_center(&mut s, FlowPos::new(orig_now.para_id, orig_now.offset));
    s.click(pic_at2);
    s.right_click(pic_at2);
    click_popup_item(&mut s, "edit.cut");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 1, "right-click cut removes original picture");

    let dst_at2 = doc_text_screen_pos(&mut s, FlowPos::new(src_para, 0));
    s.right_click(dst_at2);
    click_popup_item(&mut s, "edit.paste");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 2, "right-click paste after cut restores picture");
}

// ---------------------------------------------------------------------------
// P09: Paste positions (start / middle / end of paragraph) and multiple pastes
// ---------------------------------------------------------------------------

fn p09_paste_positions_and_multiple_pastes() {
    let (mut s, src_para, dst_para) = fresh_doc_with_two_paragraphs();
    let dst_orig_text = body_texts(&s.document()).into_iter().find(|(id, _)| *id == dst_para).unwrap().1;
    let png = sample_png();

    s.update(move |e, _, cx| e.set_caret(FlowPos::new(src_para, 0), false, cx));
    s.update({
        let png = png.clone();
        move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx)
    });
    s.settle();
    let orig = s.with(|e, _| doc_pictures(e.presentation()))[0].clone();

    select_doc_picture_by_click(&mut s, FlowPos::new(orig.para_id, orig.offset));
    s.key("cmd-c");

    // 1) Start of paragraph (offset 0)
    s.update(move |e, _, cx| e.set_caret(FlowPos::new(dst_para, 0), false, cx));
    s.settle();
    s.key("cmd-v");
    let pics = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(pics.len(), 2, "pasted at start of paragraph");
    assert!(pics.iter().any(|p| p.para_id == dst_para && p.offset == 0), "picture at offset 0");

    // 2) Middle of paragraph (after pasted picture + 2 chars = offset 3)
    s.update(move |e, _, cx| e.set_caret(FlowPos::new(dst_para, 3), false, cx));
    s.settle();
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 3, "pasted in middle of paragraph");

    // 3) End of paragraph + consecutive second paste
    let end_offset = s.with(move |e, _| {
        e.flow().unwrap().body.iter().find_map(|b| match b {
            Block::Paragraph(p) if p.id == dst_para => Some(p.runs.iter().map(|r| r.len()).sum::<usize>()),
            _ => None,
        }).unwrap()
    });
    s.update(move |e, _, cx| e.set_caret(FlowPos::new(dst_para, end_offset), false, cx));
    s.settle();
    s.key("cmd-v");
    s.key("cmd-v");
    let pics_final = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(pics_final.len(), 5, "start + middle + 2 consecutive pastes at end = 5 pictures total");
    let dst_text_now = body_texts(&s.document()).into_iter().find(|(id, _)| *id == dst_para).unwrap().1.replace('\u{fffc}', "");
    assert_eq!(dst_text_now, dst_orig_text, "surrounding text preserved across all paste positions");
}

// ---------------------------------------------------------------------------
// P10: Selection states (T27a) — text selection vs picture vs text-box edit
// ---------------------------------------------------------------------------

fn p10_selection_states() {
    let (mut s, p0, p1) = fresh_doc_with_two_paragraphs();
    let p1_text = body_texts(&s.document()).into_iter().find(|(id, _)| *id == p1).unwrap().1;
    let png = sample_png();

    s.update(move |e, _, cx| e.set_caret(FlowPos::new(p0, 0), false, cx));
    s.update({
        let png = png.clone();
        move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx)
    });
    s.settle();
    let orig = s.with(|e, _| doc_pictures(e.presentation()))[0].clone();

    // 1) Text selected (no picture selected): copy + paste pastes text only, picture count unchanged.
    s.update(move |e, _, cx| {
        e.set_caret(FlowPos::new(p1, 0), false, cx);
        e.set_caret(FlowPos::new(p1, 2), true, cx);
    });
    s.settle();
    s.key("cmd-c");
    s.update(move |e, _, cx| e.set_caret(FlowPos::new(p1, 0), false, cx));
    s.settle();
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 1, "text copy does not paste a picture");

    // 2) Picture copied, then text copied: clipboard switches back to text, pasting does NOT paste old picture.
    select_doc_picture_by_click(&mut s, FlowPos::new(orig.para_id, orig.offset));
    s.key("cmd-c");
    s.update(move |e, _, cx| {
        e.set_caret(FlowPos::new(p1, 0), false, cx);
        e.set_caret(FlowPos::new(p1, 2), true, cx);
    });
    s.settle();
    s.key("cmd-c");
    s.update(move |e, _, cx| e.set_caret(FlowPos::new(p1, 0), false, cx));
    s.settle();
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 1, "subsequent text copy overwrites picture clipboard");
    let expected_prefix: String = p1_text.chars().take(2).collect();
    let p1_now = body_texts(&s.document()).into_iter().find(|(id, _)| *id == p1).unwrap().1;
    assert!(p1_now.starts_with(&expected_prefix), "text was pasted after overwriting picture clipboard: {p1_now}");

    // 3) Editing text inside a text box: copy + paste copies the text inside, not a new shape.
    s.menu("insert.text-box");
    s.place_armed_here();
    s.type_text("ABC");
    assert!(s.with(|e, _| e.doc_state().unwrap().box_edit.is_some()), "editing inside text box");
    let shapes_before = s.with(|e, _| shapes_of(e.presentation(), "kind: Auto("));
    s.key("cmd-a");
    s.key("cmd-c");
    s.key("right");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| shapes_of(e.presentation(), "kind: Auto(")), shapes_before, "copying inside text box does not duplicate the box");
    let box_text = s.with(|e, _| {
        let edit = e.doc_state().unwrap().box_edit.as_ref().unwrap();
        let at = edit.at;
        e.flow().unwrap().body.iter().find_map(|b| match b {
            Block::Paragraph(p) if p.id == at.para => p.runs.iter().find_map(|r| match &r.kind {
                FlowRunKind::Shape(sh) => sh.text_body().map(|tb| tb.text()),
                _ => None,
            }),
            _ => None,
        }).unwrap_or_default()
    });
    assert!(box_text.contains("ABCABC"), "text inside text box was copied and pasted: {box_text:?}");
}

// ---------------------------------------------------------------------------
// P11: Edge cases — empty doc, single-picture-only doc, start & end of doc
// ---------------------------------------------------------------------------

fn p11_edge_empty_doc_and_single_picture() {
    let png = sample_png();

    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.size(1200., 800.);
    s.settle();
    s.update({
        let png = png.clone();
        move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx)
    });
    s.settle();
    let only = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(only.len(), 1, "single picture in new doc");
    let pic = only[0].clone();

    // Cut the sole picture in the document.
    select_doc_picture_by_click(&mut s, FlowPos::new(pic.para_id, pic.offset));
    s.key("cmd-x");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 0, "cutting sole picture leaves 0 pictures");
    assert!(!s.document().body.is_empty(), "document still has a valid paragraph after cutting sole picture");

    // Paste it back into the empty document.
    s.key("cmd-v");
    let restored = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(restored.len(), 1, "pasting back into empty doc restores the picture");
    assert_eq!(restored[0].media_bytes, png);

    // Copy and paste at document start (offset 0) and document end.
    select_doc_picture_by_click(&mut s, FlowPos::new(restored[0].para_id, restored[0].offset));
    s.key("cmd-c");
    let para_id = restored[0].para_id;
    s.update(move |e, _, cx| e.set_caret(FlowPos::new(para_id, 0), false, cx));
    s.settle();
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 2, "pasted at document start");
    let end_off = s.with(move |e, _| {
        e.flow().unwrap().body.iter().find_map(|b| match b {
            Block::Paragraph(p) if p.id == para_id => Some(p.runs.iter().map(|r| r.len()).sum::<usize>()),
            _ => None,
        }).unwrap()
    });
    s.update(move |e, _, cx| e.set_caret(FlowPos::new(para_id, end_off), false, cx));
    s.settle();
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 3, "pasted at document end");

    let path = s.save_as("k0252-p11-empty-single.docx");
    assert_eq!(doc_pictures(&s.reopen()).len(), 3, "saved empty-doc pictures persist ({})", path.display());

    // Paste into another completely empty new document window.
    open_new_empty_doc_window(&mut s);
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 0);
    s.key("cmd-v");
    let in_empty = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(in_empty.len(), 1, "pasted into brand-new empty document window");
    assert_eq!(in_empty[0].media_bytes, png);
    let path2 = s.save_as("k0252-p11-into-empty.docx");
    assert_eq!(doc_pictures(&s.reopen()).len(), 1, "saved into-empty persists ({})", path2.display());
}

// ---------------------------------------------------------------------------
// P12: Edge case — read-only document refuses cut & paste, allows copy to another window
// ---------------------------------------------------------------------------

fn p12_edge_readonly_and_protected() {
    let mut s = Scenario::open("test/editing/picture-only-line.docx");
    s.size(1200., 800.);
    let initial = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(initial.len(), 1, "picture-only-line.docx has 1 picture");
    let pic = initial[0].clone();

    s.update(|e, _, cx| {
        e.read_only = true;
        cx.notify();
    });
    s.settle();

    select_doc_picture_by_click(&mut s, FlowPos::new(pic.para_id, pic.offset));
    s.key("cmd-x");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 1, "read-only refuses cut");

    s.key("cmd-c");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 1, "read-only refuses paste");

    open_new_empty_doc_window(&mut s);
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| doc_pictures(e.presentation())).len(), 1, "copy from read-only pastes into writable document");
}

// ---------------------------------------------------------------------------
// P13a / P13b / P13c: #367 T18a/T19a gap — docx shape, chart, group
// ---------------------------------------------------------------------------

fn p13a_docx_shape_same_and_another_doc() {
    let (mut s, _, _) = fresh_doc_with_two_paragraphs();
    let texts_before = strip_obj_chars(&body_texts(&s.document()));
    s.update(|e, _, cx| e.doc_insert_shape("rect", cx));
    s.settle();
    let before = s.with(|e, _| shapes_of(e.presentation(), "kind: Auto("));
    assert_eq!(before, 1);
    s.key("cmd-c");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| shapes_of(e.presentation(), "kind: Auto(")), 2, "docx rect: copy+paste in same doc");
    s.key("cmd-x");
    assert_eq!(s.with(|e, _| shapes_of(e.presentation(), "kind: Auto(")), 1, "docx rect: cut removes pasted rect");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| shapes_of(e.presentation(), "kind: Auto(")), 2, "docx rect: paste restores cut rect");
    assert_eq!(strip_obj_chars(&body_texts(&s.document())), texts_before, "docx rect: body text unchanged");
    let path = s.save_as("k0252-p13a-rect.docx");
    assert_eq!(shapes_of(&s.reopen(), "kind: Auto("), 2, "docx rect saved ({})", path.display());

    open_new_empty_doc_window(&mut s);
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| shapes_of(e.presentation(), "kind: Auto(")), 1, "docx rect: paste into another docx window");
}

fn p13b_docx_chart_same_doc() {
    let mut s = Scenario::open("test/editing/docx-chart.docx");
    s.size(1200., 800.);
    let before = s.with(|e, _| shapes_of(e.presentation(), "kind: Chart("));
    assert!(before >= 1, "docx-chart.docx has a chart");
    let chart_at = s.with(|e, _| {
        e.flow().unwrap().body.iter().find_map(|b| match b {
            Block::Paragraph(p) => {
                let mut off = 0;
                p.runs.iter().find_map(|r| {
                    let here = off;
                    off += r.len();
                    matches!(&r.kind, FlowRunKind::Shape(sh) if matches!(sh.kind, ShapeKind::Chart(_))).then_some(FlowPos::new(p.id, here))
                })
            }
            _ => None,
        })
    }).expect("chart anchor");
    let center = doc_object_center(&mut s, chart_at);
    s.click(center);
    s.settle();
    s.key("cmd-c");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| shapes_of(e.presentation(), "kind: Chart(")), before + 1, "docx chart: copy+paste in same doc");
    s.key("cmd-x");
    assert_eq!(s.with(|e, _| shapes_of(e.presentation(), "kind: Chart(")), before, "docx chart: cut removes chart");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| shapes_of(e.presentation(), "kind: Chart(")), before + 1, "docx chart: paste restores chart");
    let path = s.save_as("k0252-p13b-chart.docx");
    assert_eq!(shapes_of(&s.reopen(), "kind: Chart("), before + 1, "docx chart saved ({})", path.display());
}

fn p13c_docx_group_same_doc() {
    let mut s = Scenario::open("test/editing/pptx-nested-groups.pptx");
    s.size(1200., 800.);
    let ids: Vec<ShapeId> = s.with(|e, _| {
        let mut out = Vec::new();
        group_members(&e.slide().groups[0], &mut out);
        out
    });
    s.update(move |e, _, cx| {
        e.set_selection(ids.clone());
        cx.notify();
    });
    s.key("cmd-c");
    open_new_empty_doc_window(&mut s);
    s.key("cmd-v");
    s.settle();
    let before = s.with(|e, _| groups_of(e.presentation()));
    assert_eq!(before, 1, "group placed in docx");
    s.key("cmd-c");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| groups_of(e.presentation())), before + 1, "docx group: copy+paste in same doc");
    s.key("cmd-x");
    assert_eq!(s.with(|e, _| groups_of(e.presentation())), before, "docx group: cut removes group");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| groups_of(e.presentation())), before + 1, "docx group: paste restores group");
    let path = s.save_as("k0252-p13c-group.docx");
    assert_eq!(groups_of(&s.reopen()), before + 1, "docx group saved ({})", path.display());
}

// ---------------------------------------------------------------------------
// P14a..P14d: #367 T18a/T19a/T22a gap — pptx picture, shape, chart, group
// ---------------------------------------------------------------------------

fn run_pptx_object_case(label: &'static str, file: &'static str) {
    let mut s = Scenario::open(file);
    s.size(1200., 800.);
    let ids: Vec<ShapeId> = s.with(move |e, _| {
        let sl = e.slide();
        match label {
            "picture" => sl.shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Picture(_))).map(|x| x.id).take(1).collect(),
            "shape" => sl.shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Auto(_))).map(|x| x.id).take(1).collect(),
            "chart" => sl.shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Chart(_))).map(|x| x.id).take(1).collect(),
            _ => {
                let mut out = Vec::new();
                group_members(&sl.groups[0], &mut out);
                out
            }
        }
    });
    assert!(!ids.is_empty(), "pptx {label}: found object in {file}");
    let orig_frame: Option<EmuRect> = s.with({
        let first = ids[0];
        move |e, _| e.slide().shape(first).map(|sh| sh.frame)
    });
    s.update(move |e, _, cx| {
        e.set_selection(ids.clone());
        cx.notify();
    });

    let count = |p: &Presentation| if label == "group" { groups_of(p) } else { slide_kind_count(p, label) };
    let before = s.with(|e, _| count(e.presentation()));

    // Same slide copy + paste
    s.key("cmd-c");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| count(e.presentation())), before + 1, "pptx {label}: same-slide copy+paste");
    if label != "group"
        && let Some(f0) = orig_frame
    {
        let pasted_id = s.with(|e, _| e.selected_ids().first().copied()).expect("pasted selected");
        let f1 = s.with(move |e, _| e.slide().shape(pasted_id).unwrap().frame);
        assert_eq!((f1.width, f1.height), (f0.width, f0.height), "pptx {label}: pasted keeps size");
    }

    // Cut + paste + 2-step undo
    s.key("cmd-x");
    assert_eq!(s.with(|e, _| count(e.presentation())), before, "pptx {label}: cut removes object");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| count(e.presentation())), before + 1, "pptx {label}: paste restores cut object");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| count(e.presentation())), before, "pptx {label}: 1st undo removes paste");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| count(e.presentation())), before + 1, "pptx {label}: 2nd undo restores cut");

    let path = s.save_as(&format!("k0252-p14-pptx-{label}.pptx"));
    assert_eq!(count(&s.reopen()), before + 1, "pptx {label}: saved persists ({})", path.display());

    // Another pptx window
    s.key("cmd-c");
    open_other_window(&mut s, "test/editing/k0066-emoji.pptx");
    let other_before = s.with(|e, _| count(e.presentation()));
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| count(e.presentation())), other_before + 1, "pptx {label}: pasted into another pptx window");
    let path2 = s.save_as(&format!("k0252-p14-pptx-{label}-other.pptx"));
    assert_eq!(count(&s.reopen()), other_before + 1, "pptx {label}: other window saved ({})", path2.display());
}

fn p14a_pptx_picture_same_and_another_file() {
    run_pptx_object_case("picture", "test/editing/pptx-picture-color-effects.pptx");
}

fn p14b_pptx_shape_same_and_another_file() {
    run_pptx_object_case("shape", "test/editing/issue389-shapes.pptx");
}

fn p14c_pptx_chart_same_and_another_file() {
    run_pptx_object_case("chart", "test/editing/pptx-chart-inserted-by-powerpoint.pptx");
}

fn p14d_pptx_group_same_and_another_file() {
    run_pptx_object_case("group", "test/editing/pptx-nested-groups.pptx");
}

// ---------------------------------------------------------------------------
// P15a..P15c: #367 T18a/T19a gap — xlsx picture, shape, group
// ---------------------------------------------------------------------------

fn run_xlsx_object_case(label: &'static str, file: &'static str) {
    let mut s = Scenario::open(file);
    s.size(1200., 800.);
    let ids: Vec<ShapeId> = match label {
        "picture" => s.with(|e, _| e.slide().shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Picture(_))).map(|x| x.id).take(1).collect()),
        "shape" => vec![s.update(|e, _, cx| e.insert_sheet_shape("rect", cx))],
        _ => s.with(|e, _| {
            let mut out = Vec::new();
            group_members(&e.slide().groups[0], &mut out);
            out
        }),
    };
    assert!(!ids.is_empty(), "xlsx {label}: found object in {file}");
    s.update(move |e, _, cx| {
        e.set_selection(ids.clone());
        cx.notify();
    });

    let count = |p: &Presentation| if label == "group" { groups_of(p) } else { slide_kind_count(p, label) };
    let before = s.with(|e, _| count(e.presentation()));

    // Same sheet copy + paste
    s.key("cmd-c");
    s.click_cell("H10");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| count(e.presentation())), before + 1, "xlsx {label}: same-sheet copy+paste");

    // Cut + paste + 2-step undo
    s.key("cmd-x");
    assert_eq!(s.with(|e, _| count(e.presentation())), before, "xlsx {label}: cut removes object");
    s.click_cell("I12");
    s.key("cmd-v");
    assert_eq!(s.with(|e, _| count(e.presentation())), before + 1, "xlsx {label}: paste restores cut object");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| count(e.presentation())), before, "xlsx {label}: 1st undo removes paste");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| count(e.presentation())), before + 1, "xlsx {label}: 2nd undo restores cut");

    let path = s.save_as(&format!("k0252-p15-xlsx-{label}.xlsx"));
    assert_eq!(count(&s.reopen()), before + 1, "xlsx {label}: saved persists ({})", path.display());

    // Another workbook window: re-select one target object explicitly before copying.
    let copy_ids: Vec<ShapeId> = s.with(move |e, _| {
        let sl = e.slide();
        match label {
            "picture" => sl.shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Picture(_))).map(|x| x.id).take(1).collect(),
            "shape" => sl.shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Auto(_))).map(|x| x.id).take(1).collect(),
            _ => {
                let mut out = Vec::new();
                group_members(&sl.groups[0], &mut out);
                out
            }
        }
    });
    s.update(move |e, _, cx| {
        e.set_selection(copy_ids.clone());
        cx.notify();
    });
    s.key("cmd-c");
    open_other_window(&mut s, "test/editing/xlsx-sales.xlsx");
    let other_before = s.with(|e, _| count(e.presentation()));
    s.click_cell("F8");
    s.key("cmd-v");
    let other_after = s.with(|e, _| count(e.presentation()));
    assert_eq!(other_after, other_before + 1, "xlsx {label}: pasted into another workbook (before={other_before}, after={other_after})");
    let path2 = s.save_as(&format!("k0252-p15-xlsx-{label}-other.xlsx"));
    assert_eq!(count(&s.reopen()), other_before + 1, "xlsx {label}: other workbook saved ({})", path2.display());
}

fn p15a_xlsx_picture_same_and_another_file() {
    run_xlsx_object_case("picture", "test/editing/xlsx-emf-picture.xlsx");
}

fn p15b_xlsx_shape_same_and_another_file() {
    run_xlsx_object_case("shape", "test/editing/dup-row-control.xlsx");
}

fn p15c_xlsx_group_same_and_another_file() {
    run_xlsx_object_case("group", "test/editing/issue372/f16-groups.xlsx");
}

// ---------------------------------------------------------------------------
// O01: OS-layer verification — passes through the real OS clipboard
// ---------------------------------------------------------------------------

struct ClipboardRestore {
    previous: Option<ClipboardItem>,
}

impl ClipboardRestore {
    fn capture() -> Self {
        let previous = gpui_kit::platform::current_platform(false).read_from_clipboard();
        Self { previous }
    }
}

impl Drop for ClipboardRestore {
    fn drop(&mut self) {
        if let Some(item) = self.previous.take() {
            gpui_kit::platform::current_platform(false).write_to_clipboard(item);
        }
    }
}

fn o01_real_os_clipboard_roundtrip() {
    let (mut s, para, _) = fresh_doc_with_two_paragraphs();
    let png = sample_png();

    s.update(move |e, _, cx| e.set_caret(FlowPos::new(para, 0), false, cx));
    s.update({
        let png = png.clone();
        move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx)
    });
    s.settle();
    let orig = s.with(|e, _| doc_pictures(e.presentation()))[0].clone();

    select_doc_picture_by_click(&mut s, FlowPos::new(orig.para_id, orig.offset));
    s.key("cmd-c");

    // Step 1: Verify the copy placed an image (or native shape clipboard payload) on the clipboard.
    let copied_item = s.update(|_, _, cx| cx.read_from_clipboard());
    let copied_native = crate::native_shape_clipboard::read();
    let has_image = copied_item.as_ref().is_some_and(|item| item.entries().iter().any(|e| matches!(e, ClipboardEntry::Image(_))));
    assert!(has_image || copied_native.is_some(), "copying a selected docx picture must write an image or native Office payload to the clipboard (item={copied_item:?}, native={})", copied_native.is_some());

    // Step 2: Round-trip through the real OS clipboard (NSPasteboard on macOS, Win32 clipboard on Windows), restoring previous user content on Drop.
    let _restore = ClipboardRestore::capture();
    let os_platform = gpui_kit::platform::current_platform(false);
    #[cfg(target_os = "macos")]
    if let (Some(native), Some(item)) = (copied_native.as_deref(), copied_item.as_ref()) {
        if let Some(ClipboardEntry::Image(img)) = item.entries().iter().find(|e| matches!(e, ClipboardEntry::Image(_))) {
            // Verify that macOS pasteboard accepts PNG + plain text + GVML simultaneously.
            crate::native_shape_clipboard::verify_system_formats(img, native);
        }
    }
    // Write the actual copied picture item (image without dummy text, matching real copy_office_shapes) and read it back from the OS clipboard.
    if let Some(item) = copied_item.clone() {
        os_platform.write_to_clipboard(item);
    }
    let from_os = os_platform.read_from_clipboard().expect("real OS clipboard returned the copied picture item");
    let os_has_image = from_os.entries().iter().any(|e| matches!(e, ClipboardEntry::Image(_)));
    assert!(os_has_image, "real OS clipboard retained the image entry");

    // Step 3: Paste the payload read back from the real OS clipboard into a fresh empty document window.
    open_new_empty_doc_window(&mut s);
    s.update(move |_, _, cx| cx.write_to_clipboard(from_os));
    s.key("cmd-v");
    let pasted = s.with(|e, _| doc_pictures(e.presentation()));
    assert_eq!(pasted.len(), 1, "picture read back from real OS clipboard pastes into a new document");
    let path = s.save_as("k0252-o01-os-clipboard.docx");
    assert_eq!(doc_pictures(&s.reopen()).len(), 1, "saved OS-clipboard picture persists ({})", path.display());
}
