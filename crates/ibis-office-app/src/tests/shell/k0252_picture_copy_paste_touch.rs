// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! touch: K0252 P08 (`tasks/doc/test-design/K0252.md`, T21a / C9):
//! copying, cutting and pasting a selected picture in the document screen via touch finger long-press menu
//! and finger taps only (no mouse hover / `.click(`; `docs/rule/testRule.md` 9).

use super::Scenario;
use crate::docx::ext::*;
use crate::shell::chrome::MenuEntry;
use crate::shell::scenario::button_probe as buttons;
use ibis_doc_model::{Block, FlowPos, FlowRunKind, MediaFormat, Presentation, ShapeKind};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::k0252_p08_touch_long_press_menu", p08_touch_long_press_menu)]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

fn count_doc_pictures(p: &Presentation) -> usize {
    let Some(doc) = p.flow.as_deref() else { return 0 };
    doc.body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(para) => Some(para),
            _ => None,
        })
        .flat_map(|para| para.runs.iter())
        .filter(|r| matches!(&r.kind, FlowRunKind::Picture { .. }) || matches!(&r.kind, FlowRunKind::Shape(sh) if matches!(sh.kind, ShapeKind::Picture(_))))
        .count()
}

fn doc_object_center(s: &mut Scenario, at: FlowPos) -> (f32, f32) {
    s.update(move |e, _, cx| {
        let lines = e.flow_lines();
        if let Some((page, _, y, h)) = e.caret_box(&lines, at) {
            e.scroll_into_view(page, y, h, cx);
        }
    });
    s.settle();
    let (page, (x, y, w, h), _) = s.with(move |e, _| e.floating_text_box_frame_of(at)).expect("picture laid out");
    let (origin, k) = s.with(move |e, _| e.page_origin(page)).expect("page origin");
    (f32::from(origin.x) + (x + w / 2.0) * k, f32::from(origin.y) + (y + h / 2.0) * k)
}

fn doc_text_screen_pos(s: &mut Scenario, pos: FlowPos) -> (f32, f32) {
    let (page, x, y, h) = s.update(move |e, _, cx| {
        let lines = e.flow_lines();
        let (page, x, y, h) = e.caret_box(&lines, pos).expect("text pos laid out");
        e.scroll_into_view(page, y, h, cx);
        (page, x, y, h)
    });
    s.settle();
    let (origin, k) = s.with(move |e, _| e.page_origin(page)).expect("page origin");
    (f32::from(origin.x) + x * k + 0.5, f32::from(origin.y) + (y + h / 2.0) * k)
}

fn find_popup_item<'a>(entries: &'a [MenuEntry], id: &str) -> Option<&'a crate::shell::chrome::MenuItem> {
    entries.iter().find_map(|e| match e {
        MenuEntry::Item(i) if i.id == id => Some(i),
        MenuEntry::Submenu(sub) => find_popup_item(&sub.items, id),
        _ => None,
    })
}

fn tap_popup_item(s: &mut Scenario, id: &str) {
    if let Some(bounds) = buttons::bounds(&format!("menu-item-{id}")) {
        s.tap((f32::from(bounds.center().x), f32::from(bounds.center().y)));
        s.settle();
        return;
    }
    let entries = s.with(|e, _| e.doc_body_popup_entries());
    let item = find_popup_item(&entries, id).unwrap_or_else(|| panic!("{id} not found in long-press popup menu"));
    assert!(!item.disabled, "{id} must be enabled in long-press popup menu");
    let handler = item.handler.clone().expect("popup menu item handler");
    s.update(|e, w, cx| {
        handler(e, w, cx);
        e.link_popup = None;
    });
    s.settle();
}

fn p08_touch_long_press_menu() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(Kind::Document, w, cx));
    s.size(1200., 800.);
    s.type_text("Alpha beta");
    s.key("enter");
    s.type_text("Gamma delta");
    s.settle();
    s.use_test_clock();

    let paras: Vec<u32> = s.with(|e, _| {
        e.flow().unwrap().body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).collect()
    });
    assert_eq!(paras.len(), 2);
    let src_para = paras[0];
    let dst_para = paras[1];
    let png = std::fs::read(super::fixture("test/editing/picture-120x60.png")).expect("picture fixture");

    s.update(move |e, _, cx| e.set_caret(FlowPos::new(src_para, 0), false, cx));
    s.update(move |e, _, cx| e.doc_insert_picture(png, MediaFormat::Png, cx));
    s.settle();
    assert_eq!(s.with(|e, _| count_doc_pictures(e.presentation())), 1);

    let pic_at = doc_object_center(&mut s, FlowPos::new(src_para, 0));
    s.finger_tap(pic_at);
    s.advance_ms(600);
    s.finger_long_press(pic_at, 600);
    assert!(s.with(|e, _| e.link_popup.is_some()), "long-press on picture opens context menu");
    tap_popup_item(&mut s, "edit.copy");

    let dst_at = doc_text_screen_pos(&mut s, FlowPos::new(dst_para, 0));
    s.advance_ms(600);
    s.finger_long_press(dst_at, 600);
    assert!(s.with(|e, _| e.link_popup.is_some()), "long-press on body opens context menu");
    tap_popup_item(&mut s, "edit.paste");
    assert_eq!(s.with(|e, _| count_doc_pictures(e.presentation())), 2, "touch long-press copy + paste adds 1 picture");

    let pic_at2 = doc_object_center(&mut s, FlowPos::new(src_para, 0));
    s.advance_ms(600);
    s.finger_tap(pic_at2);
    s.advance_ms(600);
    s.finger_long_press(pic_at2, 600);
    tap_popup_item(&mut s, "edit.cut");
    assert_eq!(s.with(|e, _| count_doc_pictures(e.presentation())), 1, "touch long-press cut removes 1 picture");

    let dst_at2 = doc_text_screen_pos(&mut s, FlowPos::new(src_para, 0));
    s.advance_ms(600);
    s.finger_long_press(dst_at2, 600);
    tap_popup_item(&mut s, "edit.paste");
    assert_eq!(s.with(|e, _| count_doc_pictures(e.presentation())), 2, "touch long-press paste after cut restores picture");
}
