// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #387 (design: `tasks/doc/test-design/issue-387.md`): the toolbar's font box of a document of a Chinese Word stayed 新宋体 (NSimSun in an
//! English window) whatever the caret was on and whatever was picked: the box showed the run's East Asian typeface first, and a Chinese typeface with an
//! ASCII name (Microsoft YaHei, SimSun, Malgun Gothic) was taken for a Latin one and set on the Latin slots only.
//!
//! The documents are made by `scripts/test-data/make-issue387-docs.py` (`test/editing/issue387/`): one paragraph "中文测试 ABC 123", `eastAsia` 新宋体 (or the
//! theme's 等线, or ＭＳ 明朝) and `ascii`/`hAnsi` Times New Roman. The box's value is read as the editor gives it to the toolbar
//! (`selection_font_label`, before the UI's language names it: T7's English names are `font_label`'s).
//! Word's own box (the design's 3.1 and 3.2) is read only on its screen; where it could not be, the expectation is Word's rule of the slots
//! ([MS-OI29500] 2.1.88, `ibis_doc_model::font_slot`): Latin letters in the `ascii` typeface, ideographs in the `eastAsia` one.

use super::scenarios::DocSteps as _;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_doc_model::FlowPos;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue387_t1_caret_in_chinese_text", t1 as fn()),
        ("docx::issue387_t2_caret_in_latin_text_shows_the_latin_face", t2),
        ("docx::issue387_t3_picked_latin_face_shows", t3),
        ("docx::issue387_t4_latin_face_on_chinese_text", t4),
        ("docx::issue387_t5_chinese_face_with_an_ascii_name", t5),
        ("docx::issue387_t6_theme_east_asian_face", t6),
        ("docx::issue387_t8_field_follows_the_caret", t8),
        ("docx::issue387_t9_selection_across_scripts", t9),
        ("docx::issue387_t11_which_slot_a_face_goes_to", t11),
        ("docx::issue387_t12_undo_redo", t12),
        ("docx::issue387_t13_save_and_reopen", t13),
        ("docx::issue387_t14_japanese_documents_unchanged", t14),
        ("docx::issue387_t18_the_field_asks_one_function", t18),
    ]
}

const ZH: &str = "test/editing/issue387/d-zh.docx";
const ZH_THEME: &str = "test/editing/issue387/d-zh-theme.docx";
const JA: &str = "test/editing/issue387/d-ja.docx";
const NSIMSUN: &str = "新宋体"; // i18n-ok（フォント名。訳さない）
const MINCHO: &str = "ＭＳ 明朝"; // i18n-ok（フォント名。訳さない）
const TNR: &str = "Times New Roman";

/// The place `offset` characters into the document's one paragraph ("中文测试 ABC 123": 中 0, A 5, B 6, C 7, 1 9).
fn at(s: &mut Scenario, offset: usize) -> FlowPos {
    let (para, _) = s.paragraph(0);
    FlowPos { para, offset }
}

/// The caret at `offset`.
fn caret(s: &mut Scenario, offset: usize) {
    let pos = at(s, offset);
    s.click_text(pos);
    assert_eq!(s.selection(), Some((pos, pos)), "the caret is at {offset}");
}

/// Select the characters `from..to`.
fn select(s: &mut Scenario, from: usize, to: usize) {
    caret(s, from);
    for _ in from..to {
        s.key("shift-right");
    }
    let (a, b) = (at(s, from), at(s, to));
    assert_eq!(s.selection().map(|(x, y)| if x.offset <= y.offset { (x, y) } else { (y, x) }), Some((a, b)), "{from}..{to} is selected");
}

/// The value of the font box.
fn field(s: &mut Scenario) -> String {
    s.with(|e, _| e.selection_font_label())
}

/// Pick `name` as the font box's list does.
fn pick(s: &mut Scenario, name: &str) {
    let name = name.to_string();
    s.update(move |e, _, cx| {
        let change = crate::toolbar::picked_font_change(&e.resources, &name);
        e.apply_run_change(change, cx);
    });
}

/// The `(ascii, eastAsia)` typefaces the document's run at `offset` has.
fn fonts_at(s: &mut Scenario, offset: usize) -> (Option<String>, Option<String>) {
    let (para, _) = s.paragraph(0);
    let doc = s.document();
    let p = ibis_doc_model::flow_command::paragraph(&doc, para).expect("the paragraph");
    let (_, _, style) = p.format_at(offset + 1);
    (style.font, style.east_asian_font)
}

fn installed(s: &mut Scenario, name: &str) -> bool {
    let name = name.to_string();
    s.with(move |e, _| e.resources.has_typeface(&name))
}

/// T1: the caret in the Chinese text shows the East Asian typeface.
fn t1() {
    let mut s = Scenario::open(ZH);
    caret(&mut s, 2);
    assert_eq!(field(&mut s), NSIMSUN);
}

/// T2: after a Latin letter the box shows the Latin typeface (it showed 新宋体).
fn t2() {
    let mut s = Scenario::open(ZH);
    caret(&mut s, 7);
    assert_eq!(field(&mut s), TNR);
}

/// T3: Arial picked on "ABC" shows in the box, and the letters are set in it.
fn t3() {
    let mut s = Scenario::open(ZH);
    select(&mut s, 5, 8);
    pick(&mut s, "Arial");
    assert_eq!(field(&mut s), "Arial", "the selection");
    assert_eq!(fonts_at(&mut s, 6).0.as_deref(), Some("Arial"), "the letters' Latin typeface");
    caret(&mut s, 7);
    assert_eq!(field(&mut s), "Arial", "the caret after B");
}

/// T4: Arial on the Chinese text goes to its Latin slots only (a Latin typeface has no ideographs); the box keeps the East Asian one there.
fn t4() {
    let mut s = Scenario::open(ZH);
    select(&mut s, 0, 4);
    pick(&mut s, "Arial");
    let (latin, east) = fonts_at(&mut s, 1);
    assert_eq!((latin.as_deref(), east.as_deref()), (Some("Arial"), Some(NSIMSUN)), "the slots");
    assert_eq!(field(&mut s), NSIMSUN, "the ideographs are still drawn in 新宋体");
}

/// T5: a Chinese (or Korean) typeface whose name is ASCII goes to the East Asian slot too, and shows in the box.
fn t5() {
    let mut s = Scenario::open(ZH);
    let mut tried = 0;
    for name in s.east_asian_typefaces() {
        let name = name.as_str();
        tried += 1;
        select(&mut s, 0, 4);
        pick(&mut s, name);
        assert_eq!(field(&mut s), name, "{name}: the box");
        assert_eq!(fonts_at(&mut s, 1), (Some(name.to_string()), Some(name.to_string())), "{name}: both slots, as Word sets an East Asian typeface");
    }
    assert!(tried > 0, "none of the Chinese and Korean typefaces is installed");
}

/// T6: the East Asian typeface from the theme (minorEastAsia, 等线) shows on the ideographs, the Latin one on the letters.
fn t6() {
    let mut s = Scenario::open(ZH_THEME);
    caret(&mut s, 2);
    let east = field(&mut s);
    assert_eq!(east, "等线", "the theme's a:ea"); // i18n-ok（フォント名。訳さない）
    caret(&mut s, 7);
    assert_eq!(field(&mut s), TNR);
}

/// T8: moving the caret changes the box each time (中 → B → 1 → 文).
fn t8() {
    let mut s = Scenario::open(ZH);
    for (offset, want) in [(1, NSIMSUN), (7, TNR), (10, TNR), (2, NSIMSUN)] {
        caret(&mut s, offset);
        assert_eq!(field(&mut s), want, "the caret at {offset}");
    }
    // By the keys too.
    caret(&mut s, 3);
    for _ in 0..4 {
        s.key("right");
    }
    assert_eq!(field(&mut s), TNR, "→ to after B");
    for _ in 0..4 {
        s.key("left");
    }
    assert_eq!(field(&mut s), NSIMSUN, "← back into the ideographs");
}

/// T9: a selection of ideographs and letters in two typefaces shows an empty box, as a selection of two typefaces does; one of ideographs and a space shows the one.
fn t9() {
    let mut s = Scenario::open(ZH);
    select(&mut s, 2, 8);
    assert_eq!(field(&mut s), "", "中文 and ABC");
    select(&mut s, 0, 5);
    assert_eq!(field(&mut s), NSIMSUN, "the ideographs and the space after them");
    s.key("cmd-a");
    assert_eq!(field(&mut s), "", "everything");
}

/// T11: which slots a picked typeface goes to, by its font's code pages: East Asian ones to both, Latin ones to the Latin slots.
fn t11() {
    let mut s = Scenario::open(ZH);
    let cases = [
        ("SimSun", true), ("NSimSun", true), ("Microsoft YaHei", true), ("DengXian", true), ("SimHei", true), ("PMingLiU", true), ("Malgun Gothic", true),
        ("Meiryo", true), ("Yu Gothic", true), ("Arial", false), ("Times New Roman", false), ("Calibri", false),
    ];
    let mut seen = 0;
    for (name, east) in cases {
        if !installed(&mut s, name) {
            continue;
        }
        seen += 1;
        let both = s.with(|e, _| matches!(crate::toolbar::picked_font_change(&e.resources, name), ibis_doc_model::RunChange::AllFonts(_)));
        assert_eq!(both, east, "{name}");
    }
    assert!(seen >= 4, "too few of the typefaces are installed ({seen})");
    // Not installed: by the name (a name in East Asian characters, or one of the Japanese typefaces' names).
    let missing = |s: &mut Scenario, n: &'static str| s.with(move |e, _| matches!(crate::toolbar::picked_font_change(&e.resources, n), ibis_doc_model::RunChange::AllFonts(_)));
    assert!(missing(&mut s, "华文细黑 387"), "a name in ideographs"); // i18n-ok（フォント名。訳さない）
    assert!(!missing(&mut s, "No Such Latin Face 387"), "an ASCII name");
}

/// T12: undo and redo take the box with the text.
fn t12() {
    let mut s = Scenario::open(ZH);
    let name = s.east_asian_typefaces().into_iter().next().expect("an East Asian typeface");
    let name = name.as_str();
    select(&mut s, 0, 4);
    pick(&mut s, name);
    assert_eq!(field(&mut s), name);
    s.key("cmd-z");
    select(&mut s, 0, 4);
    assert_eq!(field(&mut s), NSIMSUN, "undone");
    s.key("cmd-shift-z");
    select(&mut s, 0, 4);
    assert_eq!(field(&mut s), name, "redone");
}

/// T13: saved and opened again, the box shows what was picked (and the file has it in both slots).
fn t13() {
    let mut s = Scenario::open(ZH);
    let name = s.east_asian_typefaces().into_iter().next().expect("an East Asian typeface");
    let name = name.as_str();
    select(&mut s, 0, 4);
    pick(&mut s, name);
    select(&mut s, 5, 8);
    pick(&mut s, "Arial");
    let path = s.save_as("issue387-t13.docx");
    let xml = {
        let package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&path).unwrap()).unwrap();
        String::from_utf8(package.read("word/document.xml").unwrap()).unwrap()
    };
    assert!(xml.contains(&format!("w:eastAsia=\"{name}\"")), "the East Asian slot is saved: {xml}");
    drop(s);
    let mut s = Scenario::open(path.to_str().unwrap());
    select(&mut s, 0, 4);
    assert_eq!(field(&mut s), name, "the ideographs");
    select(&mut s, 5, 8);
    assert_eq!(field(&mut s), "Arial", "the letters");
}

/// T14: a Japanese document: kanji show ＭＳ 明朝, Latin letters the Latin typeface; a Japanese typeface picked goes to both slots, as before.
fn t14() {
    let mut s = Scenario::open(JA);
    caret(&mut s, 2);
    assert_eq!(field(&mut s), MINCHO);
    caret(&mut s, 7);
    assert_eq!(field(&mut s), TNR);
    select(&mut s, 0, 4);
    pick(&mut s, "ＭＳ ゴシック"); // i18n-ok（フォント名。訳さない）
    assert_eq!(fonts_at(&mut s, 1), (Some("ＭＳ ゴシック".to_string()), Some("ＭＳ ゴシック".to_string()))); // i18n-ok（フォント名。訳さない）
}

/// T18: the box's value and the picked typeface's slots are decided in one place each (`FlowRunStyle::slot_typeface`, `toolbar::picked_font_change`): no
/// East-Asian-first choice and no list of names is left in the document's toolbar and editing.
fn t18() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let editing = std::fs::read_to_string(src.join("editing.rs")).unwrap();
    let toolbar = std::fs::read_to_string(src.join("toolbar.rs")).unwrap();
    for old in [concat!("east_asian_font.or(", "s.font)"), concat!("east_asian_font.clone().or_else(|| ", "style.font.clone())")] {
        assert!(!editing.contains(old), "editing.rs still shows the East Asian typeface first ({old})");
    }
    assert!(!toolbar.contains(concat!("is_east_asian_", "typeface(f)")), "toolbar.rs decides the slots by a list of names");
    assert_eq!(toolbar.matches("picked_font_change(").count(), 2, "one definition and the font box's one use");
}
