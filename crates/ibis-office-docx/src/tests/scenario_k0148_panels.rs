// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0148 item 17 (`tasks/doc/test-design/mobile-touch-batch3.md` B3-17-09, 10, 12, 27), the sidebar panes of the document screen on `DocumentValue`s, `DocumentAction`s and `DocumentOperation`s
//! (`document_values.rs`). For each: (a) a change changes the document in one step of the history, (b) one undo gives it back, (c) the value read follows the document (after the undo, after the
//! redo). One test for a group of values of a pane. R21 of `tests/binding_item17_rule.rs` counts the panes that still edit the document by themselves.
use crate::document_values::*;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, DocProperties, FieldMapData, FlowPos};

const REPORT: &str = "test/editing/docx-report.docx";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0148_compress_pane_values", compress_values),
        ("docx::k0148_kinsoku_pane_value_preset_and_lists", kinsoku),
        ("docx::k0148_inspect_pane_removal_is_one_step", inspect),
        ("docx::k0148_merge_pane_type_and_field_map", merge),
        ("docx::k0148_picture_pane_wrap_floating_and_look", picture),
        ("docx::k0148_text_box_pane_insert_is_one_step", text_box),
        ("docx::k0148_a_typed_value_is_one_step_through_the_binding", binding_steps),
    ]
}

/// The steps of the history now.
fn steps(s: &mut Scenario) -> usize {
    s.with(|e, _| e.document.undo_len())
}

/// The 画像の圧縮 pane: the three values the file keeps.
fn compress_values() {
    let mut s = Scenario::open(REPORT);
    let (flag, discard, dpi) = s.with(|e, _| (DO_NOT_COMPRESS_IMAGES.get(e), DISCARD_IMAGE_EDITING_DATA.get(e), DEFAULT_IMAGE_DPI.get(e)));
    let before = steps(&mut s);
    // (a) a change changes the document, in one step.
    s.update(|e, _, cx| DO_NOT_COMPRESS_IMAGES.set(e, !flag, cx));
    assert_eq!(s.with(|e, _| e.flow().unwrap().do_not_compress_images), !flag, "(a) the document has the value");
    assert_eq!(steps(&mut s), before + 1, "(a) one step");
    assert_eq!(s.with(|e, _| (DISCARD_IMAGE_EDITING_DATA.get(e), DEFAULT_IMAGE_DPI.get(e))), (discard, dpi), "(a) the other two values stay");
    // (b) one undo gives it back, (c) the value follows.
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| DO_NOT_COMPRESS_IMAGES.get(e)), flag, "(b) one undo gives it back");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| DO_NOT_COMPRESS_IMAGES.get(e)), !flag, "(c) the value follows a redo");
    // The resolution, and the discarding.
    s.update(|e, _, cx| DEFAULT_IMAGE_DPI.set(e, Some(150), cx));
    assert_eq!(s.with(|e, _| DEFAULT_IMAGE_DPI.get(e)), Some(150), "(a) the resolution");
    s.update(|e, _, cx| DISCARD_IMAGE_EDITING_DATA.set(e, !discard, cx));
    assert_eq!(s.with(|e, _| (DISCARD_IMAGE_EDITING_DATA.get(e), DEFAULT_IMAGE_DPI.get(e), DO_NOT_COMPRESS_IMAGES.get(e))), (!discard, Some(150), !flag), "(a) each value keeps the others");
    s.key("cmd-z");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| (DISCARD_IMAGE_EDITING_DATA.get(e), DEFAULT_IMAGE_DPI.get(e), DO_NOT_COMPRESS_IMAGES.get(e))), (discard, dpi, !flag), "(b) an undo for each change");
}

/// The 禁則処理 pane: the method, the preset (the method and the lists in one step) and the lists.
fn kinsoku() {
    let mut s = Scenario::open(REPORT);
    let strict = s.with(|e, _| STRICT_KINSOKU.get(e));
    let before = steps(&mut s);
    s.update(|e, _, cx| STRICT_KINSOKU.set(e, !strict, cx));
    assert_eq!(s.with(|e, _| STRICT_KINSOKU.get(e)), !strict, "(a) the method");
    assert_eq!(steps(&mut s), before + 1, "(a) one step");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| STRICT_KINSOKU.get(e)), strict, "(b) one undo gives it back");
    // The lists, then the preset: the preset puts the lists back to the standard in one step.
    s.update(|e, _, cx| KINSOKU_LISTS.run(e, (Some("、。".to_string()), Some("（".to_string())), cx));
    let (start, end) = s.with(|e, _| (e.flow().unwrap().no_line_start.clone(), e.flow().unwrap().no_line_end.clone()));
    assert_eq!((start.as_deref(), end.as_deref()), (Some("、。"), Some("（")), "(a) the lists the document keeps");
    let steps_now = steps(&mut s);
    s.update(|e, _, cx| APPLY_KINSOKU_PRESET.run(e, true, cx));
    assert_eq!(steps(&mut s), steps_now + 1, "(a) the preset is one step");
    assert_eq!(s.with(|e, _| (e.flow().unwrap().no_line_start.clone(), e.flow().unwrap().no_line_end.clone(), STRICT_KINSOKU.get(e))), (None, None, true), "(a) the lists are the standard ones again");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| e.flow().unwrap().no_line_start.clone()).as_deref(), Some("、。"), "(b) one undo gives the lists back");
}

/// The 検査 pane: the personal information removed in one step, and an undo gives it back.
fn inspect() {
    let mut s = Scenario::open(REPORT);
    s.update(|e, _, cx| {
        let properties = DocProperties { title: Some("K0148".into()), creator: Some("someone".into()), ..DocProperties::default() };
        e.run_flow(vec![ibis_doc_model::FlowCommand::SetDocumentProperties(properties)], cx);
    });
    let before = steps(&mut s);
    s.update(|e, _, cx| CLEAR_DOCUMENT_PROPERTIES.run(e, (), cx));
    assert_eq!(s.with(|e, _| e.flow().unwrap().properties.clone()), DocProperties::default(), "(a) the properties are gone");
    assert_eq!(steps(&mut s), before + 1, "(a) one step");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| e.flow().unwrap().properties.title.clone()).as_deref(), Some("K0148"), "(b) one undo gives them back");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| e.flow().unwrap().properties.title.clone()), None, "(c) the redo takes them away again");
}

/// The 差し込み印刷 pane: the kind of the main document and the mapping of the fields.
fn merge() {
    let mut s = Scenario::open(REPORT);
    let before = steps(&mut s);
    s.update(|e, _, cx| e.set_mail_merge_type(Some("formLetters"), cx));
    assert_eq!(s.with(|e, _| MAIL_MERGE_TYPE.get(e)).as_deref(), Some("formLetters"), "(a) the kind");
    assert_eq!(steps(&mut s), before + 1, "(a) one step");
    s.update(|e, _, cx| e.set_mail_merge_type(Some("formLetters"), cx));
    assert_eq!(steps(&mut s), before + 1, "the same kind again is no step");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| MAIL_MERGE_TYPE.get(e)), None, "(b) one undo gives it back");
    let map = vec![FieldMapData { name: "氏名".into(), mapped_name: "Last Name".into(), column: 0 }];
    s.update(|e, _, cx| MAIL_MERGE_FIELD_MAP.set(e, map.clone(), cx));
    assert_eq!(s.with(|e, _| MAIL_MERGE_FIELD_MAP.get(e)).len(), 1, "(a) the mapping");
    s.key("cmd-z");
    assert!(s.with(|e, _| MAIL_MERGE_FIELD_MAP.get(e)).is_empty(), "(b) one undo gives it back");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| MAIL_MERGE_FIELD_MAP.get(e)), map, "(c) the value follows a redo");
}

/// A picture of the report's own put in at a paragraph, with the caret on it.
fn picture_selected(s: &mut Scenario) -> FlowPos {
    let data: Vec<u8> = s.with(|e, _| e.presentation().media.iter().find(|m| m.format == ibis_doc_model::MediaFormat::Png).map(|m| m.data.to_vec())).expect("a PNG in the report");
    let id = s.with(|e, _| {
        let doc = e.presentation().flow.as_deref().expect("a document");
        doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).filter(|p| p.text().chars().count() >= 6).nth(6).map(|p| p.id)
    }).expect("a text paragraph");
    let at = FlowPos::new(id, 2);
    s.update(|e, _, cx| e.set_caret(at, false, cx));
    s.update(|e, _, cx| e.doc_insert_picture(data, ibis_doc_model::MediaFormat::Png, cx));
    s.update(|e, _, cx| e.set_caret(at, false, cx));
    assert!(s.with(|e, _| e.picture_at_caret().is_some()), "the picture is at the caret");
    at
}

/// The 図の書式 pane: the wrap, the floating anchor and the look of the picture at the caret.
fn picture() {
    let mut s = Scenario::open(REPORT);
    picture_selected(&mut s);
    let before = steps(&mut s);
    // The wrap.
    s.update(|e, _, cx| e.set_picture_wrap(ibis_doc_model::PictureWrapType::Square, cx));
    assert_eq!(s.with(|e, _| PICTURE_WRAP.get(e)), ibis_doc_model::PictureWrapType::Square, "(a) the wrap");
    assert_eq!(steps(&mut s), before + 1, "(a) one step");
    // The floating anchor: a change of one field keeps the others.
    s.update(|e, _, cx| e.set_picture_floating_align_h(Some("center"), cx));
    assert_eq!(s.with(|e, _| PICTURE_FLOATING.get(e)).and_then(|a| a.align_h).as_deref(), Some("center"), "(a) the horizontal alignment");
    assert_eq!(steps(&mut s), before + 2, "(a) one step for it");
    s.update(|e, _, cx| e.toggle_picture_locked(cx));
    let anchor = s.with(|e, _| PICTURE_FLOATING.get(e)).expect("an anchor");
    assert!(anchor.locked && anchor.align_h.as_deref() == Some("center"), "(a) the lock is on and the alignment stays");
    // The look.
    s.update(|e, _, cx| e.change_picture_look(|look| look.flip_h = !look.flip_h, cx));
    assert!(s.with(|e, _| PICTURE_LOOK.get(e)).unwrap().flip_h, "(a) the look");
    // (b) one undo for each change, (c) the value follows.
    s.key("cmd-z");
    assert!(!s.with(|e, _| PICTURE_LOOK.get(e)).unwrap().flip_h, "(b) one undo gives the look back");
    s.key("cmd-z");
    assert!(!s.with(|e, _| PICTURE_FLOATING.get(e)).unwrap().locked, "(b) one undo gives the lock back");
    s.key("cmd-z");
    assert_eq!(s.with(|e, _| PICTURE_FLOATING.get(e)).and_then(|a| a.align_h), None, "(b) one undo gives the alignment back");
    s.key("cmd-shift-z");
    assert_eq!(s.with(|e, _| PICTURE_FLOATING.get(e)).and_then(|a| a.align_h).as_deref(), Some("center"), "(c) the value follows a redo");
}

/// The shapes a paragraph holds.
fn boxes(s: &mut Scenario, para: u32) -> usize {
    s.with(|e, _| e.paragraph_of(para).map_or(0, |p| p.runs.iter().filter(|r| matches!(r.kind, ibis_doc_model::FlowRunKind::Shape(_))).count()))
}

/// The 図形 pane: a text box put in is one step, and an undo takes it away.
fn text_box() {
    let mut s = Scenario::open(REPORT);
    let at = s.with(|e, _| {
        let doc = e.presentation().flow.as_deref().expect("a document");
        doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).find(|p| p.text().chars().count() >= 6).map(|p| p.id)
    }).expect("a text paragraph");
    s.update(|e, _, cx| e.set_caret(FlowPos::new(at, 1), false, cx));
    let before = steps(&mut s);
    let shapes = boxes(&mut s, at);
    s.update(|e, w, cx| e.insert_text_box_at_caret(None, Some(w), cx));
    assert_eq!(steps(&mut s), before + 1, "(a) one step");
    assert_eq!(boxes(&mut s, at), shapes + 1, "(a) the document has the text box");
    s.key("cmd-z");
    assert_eq!(steps(&mut s), before, "(b) one undo takes it away");
    assert_eq!(boxes(&mut s, at), shapes, "(b) the box is gone");
}

/// B3-17-10: values typed one after another through a binding are each a step of the history unless the pane groups them: here each `set` is one step, and the pane that types
/// (a gesture) makes one. The binding writes the same way the value does.
fn binding_steps() {
    let mut s = Scenario::open(REPORT);
    let weak = s.update(|_, _, cx| cx.weak_entity());
    let binding = STRICT_KINSOKU.binding(&weak);
    let now = s.with_app(|cx| binding.get(cx));
    let before = steps(&mut s);
    s.with_app(|cx| binding.set(!now, cx));
    assert_eq!(steps(&mut s), before + 1, "(a) a change through the binding is one step");
    assert_eq!(s.with(|e, _| STRICT_KINSOKU.get(e)), !now, "(a) the document has it");
    s.key("cmd-z");
    assert_eq!(s.with_app(|cx| binding.get(cx)), now, "(b) (c) one undo, and the binding reads the document");
}
