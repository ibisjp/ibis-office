// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #434 (design: `tasks/doc/test-design/issue-434-linux-font-change.md`, T01–T07, T10–T13):
//! changing the font on an empty document / empty paragraph in DOCX must not roll back to `游明朝` (`Yu Mincho`),
//! clicking the same caret must keep the pending font, pressing Enter or deleting all characters to empty must
//! keep the chosen Latin typeface, and `#387` per-script slot behaviour remains unchanged.

use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::shell::chrome::{MenuEntry, ToolItem};
use crate::shell::scenario::Scenario;
use ibis_doc_model::{Block, FlowAlign, FlowPos, FlowRunKind, Rgb, RunChange, flow_command};
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue434_t01_empty_doc_pick_latin_font_no_rollback", t01 as fn()),
        ("docx::issue434_t02_same_caret_click_preserves_pending_font", t02),
        ("docx::issue434_t03_enter_new_empty_paragraph_keeps_latin_font", t03),
        ("docx::issue434_t04_whitespace_or_deleted_to_empty_keeps_latin_font", t04),
        ("docx::issue434_t05_all_entry_points_on_empty_doc", t05),
        ("docx::issue434_t06_save_reopen_and_undo_redo", t06),
        ("docx::issue434_t07_untouched_format_attributes_unchanged", t07),
        ("docx::issue434_t10_edge_empty_table_cell_hf_and_textbox", t10),
        ("docx::issue434_t11_edge_consecutive_picks_missing_font_and_cjk_after_latin", t11),
        ("docx::issue434_t12_edge_select_all_with_trailing_empty_and_cjk_caret", t12),
        ("docx::issue434_t13_field_typeface_empty_unit", t13),
    ]
}

const YU_MINCHO: &str = "游明朝"; // i18n-ok（既定の書体名）
const YU_GOTHIC: &str = "游ゴシック"; // i18n-ok（書体名）

fn new_empty_docx() -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(Kind::Document, window, cx));
    s.settle();
    s
}

fn field(s: &mut Scenario) -> String {
    s.with(|e, _| e.selection_font_label())
}

fn toolbar_checked_fonts(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        let Some(ToolItem::Select { menu, .. }) = e.toolbar_items().into_iter().find(|i| matches!(i, ToolItem::Select { id: "font", .. })) else {
            panic!("no font select item");
        };
        let mut labels: Vec<String> = menu
            .into_iter()
            .filter_map(|m| if let MenuEntry::Item(i) = m { (i.id.ends_with(".font") && i.checked).then(|| i.label.to_string()) } else { None })
            .collect();
        labels.dedup();
        labels
    })
}

fn pick_font(s: &mut Scenario, name: &str) {
    let name = name.to_string();
    s.update(move |e, _, cx| {
        let change = crate::toolbar::picked_font_change(&e.resources, &name);
        e.apply_run_change(change, cx);
    });
    s.settle();
}

/// Choose a Latin typeface guaranteed to be listed in the toolbar font menu on this host.
fn pick_listed_latin(s: &mut Scenario, prefer: &[&str]) -> String {
    let listed: Vec<String> = s.with(|e, _| {
        let Some(ToolItem::Select { menu, .. }) = e.toolbar_items().into_iter().find(|i| matches!(i, ToolItem::Select { id: "font", .. })) else {
            panic!("no font select item");
        };
        menu.into_iter()
            .filter_map(|m| if let MenuEntry::Item(i) = m { i.id.ends_with(".font").then(|| i.label.to_string()) } else { None })
            .collect()
    });
    for cand in prefer {
        if listed.iter().any(|l| l == cand) {
            return (*cand).to_string();
        }
    }
    prefer[0].to_string()
}

fn para_fonts_at(s: &mut Scenario, para_id: u32, offset: usize) -> (Option<String>, Option<String>) {
    let doc = s.document();
    let p = flow_command::paragraph(&doc, para_id).expect("paragraph exists");
    let (_, _, style) = p.format_at(offset + 1);
    (style.font, style.east_asian_font)
}

/// T01 (R1): on a brand-new empty DOCX (English UI), the document starts in Calibri (#434 locale
/// defaults), and picking another Latin font keeps the font field on that Latin font (no rollback
/// to Calibri or Yu Mincho), marks it checked in the dropdown, and applies it to typed text.
fn t01() {
    let prev_lang = crate::shell::i18n::language();
    let mut s = Scenario::start_view();
    crate::shell::i18n::show(crate::shell::i18n::Language::English);
    s.update(|e, window, cx| e.new_file(Kind::Document, window, cx));
    s.settle();
    let font = pick_listed_latin(&mut s, &["Arial", "DejaVu Sans", "Liberation Sans", "IBM Plex Sans"]);
    assert_eq!(field(&mut s), "Calibri", "initial empty doc in English UI starts in Calibri (#434 locale defaults)");

    pick_font(&mut s, &font);
    assert_eq!(field(&mut s), font, "T01: font box keeps picked Latin font immediately");
    assert_ne!(field(&mut s), YU_MINCHO, "T01: must not roll back to Yu Mincho");
    assert_ne!(field(&mut s), "Calibri", "T01: must not roll back to default Calibri");
    let checked = toolbar_checked_fonts(&mut s);
    assert!(checked.iter().any(|c| c == &font), "T01: dropdown marks {font} checked, got {checked:?}");

    s.type_text("Hello");
    s.settle();
    let (para, text) = s.paragraph(0);
    assert_eq!(text, "Hello");
    assert_eq!(field(&mut s), font, "T01: font box stays on {font} after typing");
    for i in 0..5 {
        let (latin, _) = para_fonts_at(&mut s, para, i);
        assert_eq!(latin.as_deref(), Some(font.as_str()), "T01: char {i} uses {font}");
    }
    crate::shell::i18n::show(prev_lang);
}

/// T02 (R2): after picking a Latin font on an empty doc, clicking the same caret position preserves
/// pending formatting so typed text uses the chosen font; moving to another position switches format.
fn t02() {
    let mut s = new_empty_docx();
    let (para, _) = s.paragraph(0);
    let start = FlowPos::new(para, 0);

    pick_font(&mut s, "DejaVu Sans");
    assert_eq!(field(&mut s), "DejaVu Sans", "T02: picked font shown");

    // Click the same (0, 0) caret position on the empty page.
    s.click_text(start);
    assert_eq!(s.selection(), Some((start, start)), "T02: caret stayed at (0, 0)");
    assert_eq!(field(&mut s), "DejaVu Sans", "T02: same-caret click preserves pending font");

    s.type_text("Test");
    s.settle();
    assert_eq!(field(&mut s), "DejaVu Sans", "T02: typed text shows DejaVu Sans");
    assert_eq!(para_fonts_at(&mut s, para, 0).0.as_deref(), Some("DejaVu Sans"), "T02: typed 'T' is DejaVu Sans");

    // Add a second word in Arial, then move caret back into "Test" (DejaVu Sans) and verify switching.
    pick_font(&mut s, "Arial");
    s.type_text(" Next");
    s.settle();
    assert_eq!(field(&mut s), "Arial", "T02: after typing in Arial");
    // Set pending font at end, then click a different position (offset 2 in "Test") -> pending clears and switches.
    pick_font(&mut s, "Georgia");
    assert_eq!(field(&mut s), "Georgia");
    s.click_text(FlowPos::new(para, 2));
    assert_eq!(field(&mut s), "DejaVu Sans", "T02: moving caret to a different position clears pending and switches to target font");
}

/// T03 (R3): typing in a Latin font then pressing Enter into a new empty line keeps the Latin font.
fn t03() {
    let mut s = new_empty_docx();
    pick_font(&mut s, "DejaVu Sans");
    s.type_text("Hello");
    s.settle();
    assert_eq!(field(&mut s), "DejaVu Sans");

    s.key("enter");
    s.settle();
    let (p2, t2) = s.paragraph(1);
    assert_eq!(t2, "", "T03: second paragraph is empty right after Enter");
    assert_eq!(field(&mut s), "DejaVu Sans", "T03: empty second paragraph keeps DejaVu Sans");

    s.type_text("World");
    s.settle();
    assert_eq!(field(&mut s), "DejaVu Sans");
    assert_eq!(para_fonts_at(&mut s, p2, 0).0.as_deref(), Some("DejaVu Sans"), "T03: 'World' uses DejaVu Sans");
}

/// T04 (R4): deleting all typed characters with Backspace back to an empty paragraph, or picking a Latin font
/// on a whitespace-only paragraph, keeps the chosen Latin font.
fn t04() {
    // Part 1: Backspace x5 back to empty paragraph.
    {
        let mut s = new_empty_docx();
        pick_font(&mut s, "DejaVu Sans");
        s.type_text("Hello");
        s.settle();
        for _ in 0..5 {
            s.key("backspace");
        }
        s.settle();
        let (para, text) = s.paragraph(0);
        assert_eq!(text, "", "T04a: paragraph is empty after 5 backspaces");
        assert_eq!(field(&mut s), "DejaVu Sans", "T04a: font box keeps DejaVu Sans after deleting back to empty");
        s.type_text("A");
        s.settle();
        assert_eq!(para_fonts_at(&mut s, para, 0).0.as_deref(), Some("DejaVu Sans"), "T04a: newly typed 'A' is DejaVu Sans");
    }

    // Part 2: Whitespace-only paragraph ("   ").
    {
        let mut s2 = new_empty_docx();
        s2.type_text("   ");
        s2.settle();
        pick_font(&mut s2, "Arial");
        assert_eq!(field(&mut s2), "Arial", "T04b: whitespace-only paragraph shows picked Arial");
        s2.type_text("A");
        s2.settle();
        let (p0, _) = s2.paragraph(0);
        assert_eq!(para_fonts_at(&mut s2, p0, 3).0.as_deref(), Some("Arial"), "T04b: 'A' after spaces is Arial");
    }
}

/// T05 (R5): toolbar pick, Format > Font dialog (Latin-only edit), and East Asian font pick all work on empty doc.
fn t05() {
    // (1) Toolbar pick.
    {
        let mut s1 = new_empty_docx();
        pick_font(&mut s1, "Arial");
        assert_eq!(field(&mut s1), "Arial", "T05(1): toolbar pick");
        s1.type_text("One");
        s1.settle();
        let (p1, _) = s1.paragraph(0);
        assert_eq!(para_fonts_at(&mut s1, p1, 0).0.as_deref(), Some("Arial"));
    }

    // (2) Format > Font dialog (`font_panel.rs`): change only Latin field (index 0) and apply.
    {
        let mut s2 = new_empty_docx();
        s2.update(|e, w, cx| e.open_font_edit(w, cx));
        s2.settle();
        s2.update(|e, w, cx| {
            let field0 = e.doc_state().unwrap().font_edit.as_ref().unwrap().fields[0].clone();
            field0.update(cx, |i, cx| i.set_value("Liberation Sans".to_string(), w, cx));
        });
        s2.update(|e, w, cx| e.apply_font_edit(w, cx));
        s2.settle();
        assert_eq!(field(&mut s2), "Liberation Sans", "T05(2): font dialog Latin-only edit shows Liberation Sans");
        s2.type_text("Two");
        s2.settle();
        let (p2, _) = s2.paragraph(0);
        assert_eq!(para_fonts_at(&mut s2, p2, 0), (Some("Liberation Sans".to_string()), Some(YU_MINCHO.to_string())));
    }

    // (3) East Asian font pick sets both Latin and East Asian slots.
    {
        let mut s3 = new_empty_docx();
        pick_font(&mut s3, YU_GOTHIC);
        assert_eq!(field(&mut s3), YU_GOTHIC, "T05(3): East Asian pick shows {YU_GOTHIC}");
        s3.type_text("A");
        s3.settle();
        let (p3, _) = s3.paragraph(0);
        assert_eq!(para_fonts_at(&mut s3, p3, 0), (Some(YU_GOTHIC.to_string()), Some(YU_GOTHIC.to_string())));
    }
}

/// T06 (R6): save to `.docx` -> inspect `word/document.xml` `w:rFonts` -> reopen, and Undo/Redo consistency.
fn t06() {
    let mut s = new_empty_docx();
    pick_font(&mut s, "DejaVu Sans");
    s.type_text("Hello");
    s.key("enter");
    s.type_text("World");
    s.settle();

    let path = s.save_as("issue434-t06.docx");
    let xml = {
        let package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&path).unwrap()).unwrap();
        String::from_utf8(package.read("word/document.xml").unwrap()).unwrap()
    };
    assert!(xml.contains("w:ascii=\"DejaVu Sans\""), "T06: w:ascii saved in document.xml: {xml}");
    assert!(xml.contains("w:hAnsi=\"DejaVu Sans\""), "T06: w:hAnsi saved in document.xml: {xml}");

    // Undo/Redo consistency (`type_text("World")` creates one undo step per character).
    for _ in 0..5 {
        s.key("cmd-z");
    }
    s.settle();
    assert_eq!(s.paragraph(1).1, "", "T06: undo removed 'World'");
    assert_eq!(field(&mut s), "DejaVu Sans", "T06: font box still DejaVu Sans on empty 2nd paragraph after undo");
    for _ in 0..5 {
        s.key("cmd-shift-z");
    }
    s.settle();
    assert_eq!(s.paragraph(1).1, "World", "T06: redo restored 'World'");
    assert_eq!(field(&mut s), "DejaVu Sans", "T06: font box DejaVu Sans after redo");
    drop(s);

    // Reopen saved file.
    let mut reopened = Scenario::open(path.to_str().unwrap());
    let (p0, t0) = reopened.paragraph(0);
    let (p1, t1) = reopened.paragraph(1);
    assert_eq!((t0.as_str(), t1.as_str()), ("Hello", "World"));
    reopened.click_text(FlowPos::new(p0, 3));
    assert_eq!(field(&mut reopened), "DejaVu Sans", "T06: reopened p0 field");
    reopened.click_text(FlowPos::new(p1, 3));
    assert_eq!(field(&mut reopened), "DejaVu Sans", "T06: reopened p1 field");
}

/// T07 (R7): untouched formatting attributes (bold, italic, underline, size 16pt, red color, center align)
/// stay unchanged when only the font is changed, and East Asian text keeps its `eastAsia` slot.
fn t07() {
    let mut s = new_empty_docx();
    s.update(|e, _, cx| {
        e.apply_run_change(RunChange::Bold(true), cx);
        e.apply_run_change(RunChange::Italic(true), cx);
        e.apply_run_change(RunChange::Underline(true), cx);
        e.apply_run_change(RunChange::Size(1600), cx);
        e.apply_run_change(RunChange::Color(Rgb::from_rgb(200, 10, 20)), cx);
        e.apply_para_change(ibis_doc_model::ParaChange::Alignment(FlowAlign::Center), cx);
    });
    s.settle();

    pick_font(&mut s, "DejaVu Sans");
    assert_eq!(field(&mut s), "DejaVu Sans", "T07: empty paragraph shows DejaVu Sans");
    let (_, style_before_type) = s.with(|e, _| e.current_format().expect("current_format"));
    assert!(style_before_type.bold && style_before_type.italic && style_before_type.underline, "T07: pending B/I/U preserved");
    assert_eq!(style_before_type.size, 1600, "T07: pending size 16pt preserved");
    assert_eq!(style_before_type.color, Rgb::from_rgb(200, 10, 20), "T07: pending red color preserved");

    s.type_text("Styled");
    s.settle();
    let (para, _) = s.paragraph(0);
    let doc = s.document();
    let p = flow_command::paragraph(&doc, para).unwrap();
    assert_eq!(p.align, FlowAlign::Center, "T07: paragraph alignment preserved");
    let (_, _, st) = p.format_at(1);
    assert_eq!(st.font.as_deref(), Some("DejaVu Sans"));
    assert!(st.bold && st.italic && st.underline && st.size == 1600 && st.color == Rgb::from_rgb(200, 10, 20), "T07: all run attributes preserved");
    drop(s);

    // Selected Japanese text: picking a Latin font must preserve `east_asian_font`.
    let mut s_ja = new_empty_docx();
    pick_font(&mut s_ja, YU_GOTHIC);
    s_ja.type_text("日本語");
    s_ja.settle();
    s_ja.key("cmd-a");
    pick_font(&mut s_ja, "Arial");
    let (p_ja, _) = s_ja.paragraph(0);
    assert_eq!(para_fonts_at(&mut s_ja, p_ja, 0), (Some("Arial".to_string()), Some(YU_GOTHIC.to_string())), "T07: eastAsia slot untouched");
    assert_eq!(field(&mut s_ja), YU_GOTHIC, "T07: selected CJK still displays eastAsia font");
}

/// T10 (R8): empty table cell, empty header paragraph, and empty text box all keep picked Latin font.
fn t10() {
    // 1. Empty table cell.
    {
        let mut s_tbl = new_empty_docx();
        s_tbl.update(|e, _, cx| e.insert_table(2, 2, cx));
        s_tbl.settle();
        let cell_para = s_tbl.with(|e, _| {
            let doc = e.presentation().flow.as_ref().unwrap();
            doc.body.iter().find_map(|b| match b {
                Block::Table(t) => t.rows.first().and_then(|r| r.cells.first()).and_then(|c| c.blocks.first()).and_then(|blk| match blk {
                    Block::Paragraph(p) => Some(p.id),
                    _ => None,
                }),
                _ => None,
            })
        }).expect("table cell paragraph");
        s_tbl.update(move |e, _, cx| e.set_caret(FlowPos::new(cell_para, 0), false, cx));
        s_tbl.settle();
        pick_font(&mut s_tbl, "DejaVu Sans");
        assert_eq!(field(&mut s_tbl), "DejaVu Sans", "T10: empty table cell keeps DejaVu Sans");
        s_tbl.type_text("Cell");
        s_tbl.settle();
        assert_eq!(para_fonts_at(&mut s_tbl, cell_para, 0).0.as_deref(), Some("DejaVu Sans"), "T10: typed cell text uses DejaVu Sans");
    }

    // 2. Empty header paragraph.
    {
        let mut s_hf = new_empty_docx();
        s_hf.update(|e, _, cx| e.edit_header(false, cx));
        s_hf.settle();
        let hf_para = s_hf.with(|e, _| e.text_selection().map(|(_, c)| c.para)).expect("caret in header");
        pick_font(&mut s_hf, "Arial");
        assert_eq!(field(&mut s_hf), "Arial", "T10: empty header keeps Arial");
        s_hf.type_text("Hdr");
        s_hf.settle();
        assert_eq!(para_fonts_at(&mut s_hf, hf_para, 0).0.as_deref(), Some("Arial"), "T10: typed header text uses Arial");
    }

    // 3. Empty text box paragraph.
    {
        let mut s_tb = new_empty_docx();
        s_tb.update(|e, w, cx| e.insert_text_box_at_caret(None, Some(w), cx));
        s_tb.settle();
        if !s_tb.with(|e, _| e.doc_state().is_some_and(|st| st.box_edit.is_some())) {
            let shape_pos = s_tb.with(|e, _| {
                let doc = e.presentation().flow.as_ref().unwrap();
                for b in &doc.body {
                    if let Block::Paragraph(p) = b {
                        let mut off = 0;
                        for r in &p.runs {
                            if matches!(r.kind, FlowRunKind::Shape(_)) {
                                return Some(FlowPos::new(p.id, off));
                            }
                            off += r.len();
                        }
                    }
                }
                None
            }).expect("inserted text box");
            s_tb.update(move |e, w, cx| assert!(e.start_box_edit_at(shape_pos, None, w, cx)));
            s_tb.settle();
        }
        // Clear any default placeholder text inside the text box so it is truly empty.
        s_tb.key("cmd-a");
        s_tb.key("backspace");
        s_tb.settle();
        pick_font(&mut s_tb, "DejaVu Sans");
        assert_eq!(field(&mut s_tb), "DejaVu Sans", "T10: empty text box keeps DejaVu Sans");
        s_tb.type_text("Box");
        s_tb.settle();
        assert_eq!(field(&mut s_tb), "DejaVu Sans", "T10: typed text box text shows DejaVu Sans");
    }
}

/// T11 (R8): consecutive font picks without typing, missing/uninstalled font name, and CJK + Latin typed
/// after picking a Latin font on an empty paragraph.
fn t11() {
    // (1) Consecutive picks A -> B without typing.
    {
        let mut s = new_empty_docx();
        pick_font(&mut s, "Arial");
        assert_eq!(field(&mut s), "Arial");
        pick_font(&mut s, "DejaVu Sans");
        assert_eq!(field(&mut s), "DejaVu Sans", "T11(1): second pick B replaces A");
        s.type_text("B");
        s.settle();
        let (p0, _) = s.paragraph(0);
        assert_eq!(para_fonts_at(&mut s, p0, 0).0.as_deref(), Some("DejaVu Sans"));
    }

    // (2) Uninstalled font name does not panic and keeps specified name.
    {
        let mut s2 = new_empty_docx();
        pick_font(&mut s2, "NoSuchFont434");
        assert_eq!(field(&mut s2), "NoSuchFont434", "T11(2): missing font name kept without rollback");
        s2.type_text("X");
        s2.settle();
        let (p2, _) = s2.paragraph(0);
        assert_eq!(para_fonts_at(&mut s2, p2, 0).0.as_deref(), Some("NoSuchFont434"));
    }

    // (3) Pick Latin font on empty paragraph, then type CJK "あ" followed by Latin "A".
    {
        let mut s3 = new_empty_docx();
        pick_font(&mut s3, "DejaVu Sans");
        assert_eq!(field(&mut s3), "DejaVu Sans");
        s3.type_text("あA");
        s3.settle();
        let (p3, _) = s3.paragraph(0);
        let (latin_0, ea_0) = para_fonts_at(&mut s3, p3, 0);
        let (latin_1, _) = para_fonts_at(&mut s3, p3, 1);
        assert_eq!(ea_0.as_deref(), Some(YU_MINCHO), "T11(3): CJK 'あ' keeps eastAsia slot");
        assert_eq!(latin_0.as_deref(), Some("DejaVu Sans"), "T11(3): run keeps Latin slot");
        assert_eq!(latin_1.as_deref(), Some("DejaVu Sans"), "T11(3): 'A' uses picked DejaVu Sans");
        assert_eq!(field(&mut s3), "DejaVu Sans", "T11(3): caret after 'A' shows DejaVu Sans");
    }
}

/// T12 (R8): (1) Ctrl+A on Latin text + trailing empty paragraph keeps the Latin font (not empty / Yu Mincho);
/// (2) picking a Latin font after existing CJK text applies that Latin font to subsequently typed Latin text.
fn t12() {
    // (1) "Hello" (DejaVu Sans) + Enter (empty 2nd paragraph) -> Select All.
    {
        let mut s = new_empty_docx();
        pick_font(&mut s, "DejaVu Sans");
        s.type_text("Hello");
        s.key("enter");
        s.settle();
        s.key("cmd-a");
        s.settle();
        assert_eq!(field(&mut s), "DejaVu Sans", "T12(1): Select All with trailing empty paragraph keeps DejaVu Sans");
    }

    // (2) Caret right after CJK text -> pick Latin font -> type Latin "A".
    {
        let mut s2 = new_empty_docx();
        s2.type_text("漢字");
        s2.settle();
        pick_font(&mut s2, "Arial");
        s2.type_text("A");
        s2.settle();
        let (p0, _) = s2.paragraph(0);
        assert_eq!(para_fonts_at(&mut s2, p0, 2).0.as_deref(), Some("Arial"), "T12(2): Latin 'A' typed after CJK uses Arial");
        assert_eq!(field(&mut s2), "Arial", "T12(2): caret after 'A' shows Arial");
    }
}

/// T13 (R1, R7): `field_typeface` empty-caret (`None`) contract and alignment with `#387` T18.
fn t13() {
    let mk = |font: Option<&str>, ea: Option<&str>| ibis_doc_model::FlowRunStyle {
        font: font.map(str::to_string),
        east_asian_font: ea.map(str::to_string),
        ..Default::default()
    };
    assert_eq!(crate::editing::field_typeface(&mk(Some(YU_MINCHO), Some(YU_MINCHO)), None), YU_MINCHO);
    assert_eq!(crate::editing::field_typeface(&mk(Some("DejaVu Sans"), Some(YU_MINCHO)), None), "DejaVu Sans");
    assert_eq!(crate::editing::field_typeface(&mk(Some("DejaVu Sans"), Some(YU_MINCHO)), Some('A')), "DejaVu Sans");
    assert_eq!(crate::editing::field_typeface(&mk(Some("DejaVu Sans"), Some(YU_MINCHO)), Some('漢')), YU_MINCHO);
    assert_eq!(crate::editing::field_typeface(&mk(None, Some(YU_GOTHIC)), None), YU_GOTHIC);
    assert_eq!(crate::editing::field_typeface(&mk(None, None), None), YU_MINCHO);
}
