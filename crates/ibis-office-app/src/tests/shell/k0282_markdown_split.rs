// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0282 (`tasks/doc/test-design/K0282.md`): a Markdown file is seen as its source and its preview side by side: the source (the text as written,
//! `# ` and `**` and all) on the left, the preview (the document drawn from it) on the right.
//!
//! What the user sees is read from what the window painted (`ui_painted_runs`): a source line is the Markdown as written, a preview line the same
//! words without the Markdown's marks. The command that shows the source is `SHOW_SOURCE` (`view.show-markdown-source`, named by
//! docs/rule/commandNamingRule.md: `view.` + `show-` + the object, as `view.show-jtd-thumbnail`). If the implementation names it otherwise, change the
//! constant (with the commander's agreement), not the tests.
//!
//! Every test waits for K0282 (`ignored()`), but T14 (a .docx has no such command, as before), which is in `all()`.

use gpui_kit::WindowAppearance;
use ibis_formats::Kind;
use ibis_office_base::touch_mode::{self, Setting};

use crate::shell::i18n::{Language, LanguageSetting};
use crate::shell::scenario::{Scenario, button_probe as buttons};

/// The command that shows (checked) and hides the Markdown source beside the preview.
const SHOW_SOURCE: &str = "view.show-markdown-source";
const SPLIT: &str = "test/editing/k0282/split.md";
const EMPTY: &str = "test/editing/k0282/empty.md";
const LONG: &str = "test/editing/k0282/long.md";
const MARP: &str = "test/editing/issue404-diagrams/fallback-and-regular.md";
const DOCX: &str = "test/editing/docx-report.docx";

/// The Markdown elements of `split.md`: (what the source shows, what the preview shows, a mark the preview must not show on that line).
const ELEMENTS: [(&str, &str, Option<&str>); 16] = [
    ("# K0282 見出し一", "K0282 見出し一", Some("#")),
    ("**太字の語**", "太字の語", Some("**")),
    ("`コードの語`", "コードの語", Some("`")),
    ("- 箇条の項目一", "箇条の項目一", Some("-箇条")),
    ("1. 番号の項目一", "番号の項目一", None),
    ("- [ ] 未完了のタスク", "未完了のタスク", Some("[ ]")),
    ("> 引用の段落", "引用の段落", Some(">")),
    ("[リンクの文字](https://example.com/k0282)", "リンクの文字", Some("](")),
    ("| 表の値一 | 表の値二 |", "表の値一", Some("|")),
    ("fn k0282_code_block() {}", "fn k0282_code_block() {}", Some("```")),
    ("E = mc^2", "", Some("$$")),
    ("~~取り消しの語~~", "取り消しの語", Some("~~")),
    ("==強調表示の語==", "強調表示の語", Some("==")),
    ("ルビの{漢字|かんじ}の段落", "ルビの", Some("{漢字|")),
    ("脚注の付いた段落[^k1]", "脚注の付いた段落", Some("[^")),
    ("### K0282 見出し三", "K0282 見出し三", Some("#")),
];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0282_t01_the_command_shows_the_source_left_and_the_preview_right", t01_left_and_right),
        ("shell::k0282_t02_every_markdown_element_is_raw_left_and_drawn_right", t02_every_element),
        ("shell::k0282_t03_the_view_menu_item_by_a_click_shows_and_hides", t03_menu_by_click),
        ("shell::k0282_t04_hidden_again_the_screen_is_as_before", t04_hidden_again),
        ("shell::k0282_t05_typing_in_the_source_changes_the_preview", t05_typing_changes_preview),
        ("shell::k0282_t06_undo_and_redo_of_a_source_edit", t06_undo_redo),
        ("shell::k0282_t07_saved_untouched_the_file_is_byte_for_byte_the_same", t07_save_untouched),
        ("shell::k0282_t08_saved_after_a_source_edit_the_file_is_the_source", t08_save_edited),
        ("shell::k0282_t09_a_preview_edit_and_the_source_never_disagree", t09_preview_edit_agrees),
        ("shell::k0282_t10_the_two_panes_follow_each_other_when_scrolled", t10_scroll_follows),
        ("shell::k0282_t11_an_empty_markdown_file", t11_empty),
        ("shell::k0282_t12_a_long_markdown_file_to_its_end", t12_long),
        ("shell::k0282_t13_a_marp_deck_shows_its_source_beside_the_slide", t13_marp),
        ("shell::k0282_t14_a_docx_has_no_markdown_source", t14_docx_has_none),
        ("shell::k0282_t15_every_language_names_the_command", t15_languages),
        ("shell::k0282_t16_pairs_of_appearance_width_and_touch", t16_pairs),
        ("shell::k0282_t17_a_source_edit_marks_the_document_changed", t17_dirty),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// What the window shows.

#[derive(Clone, Debug)]
struct Line {
    text: String,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    font_size: f32,
}

impl Line {
    fn center(&self) -> (f32, f32) {
        ((self.left + self.right) / 2., (self.top + self.bottom) / 2.)
    }
}

/// `t` without white space (the source pane and the preview space words differently).
fn plain(t: &str) -> String {
    t.chars().filter(|c| !c.is_whitespace()).collect()
}

fn candidates(language: Language) -> String {
    let base = crate::shell::scenario::repo_root();
    let mut out: String = ('A'..='Z').chain('a'..='z').chain('0'..='9').collect();
    out.push_str("!:,.()/-_ 　…「」#*`[]|>{}^=~$•");
    for code in [language.code(), "en"] {
        if let Ok(dir) = std::fs::read_dir(base.join("crates/ibis-office-base/i18n").join(code)) {
            for f in dir.flatten() {
                out.push_str(&std::fs::read_to_string(f.path()).unwrap_or_default());
            }
        }
    }
    for f in [SPLIT, LONG, MARP] {
        out.push_str(&std::fs::read_to_string(base.join(f)).unwrap_or_default());
    }
    out
}

/// The lines the windows show now (runs of one line put together; not hidden, not covered).
fn lines(s: &mut Scenario, language: Language) -> Vec<Line> {
    s.settle();
    let words = candidates(language);
    let mut runs: Vec<Line> = s
        .ui_painted_runs(&words)
        .into_iter()
        .filter(|r| !r.hidden && !r.covered)
        .map(|r| Line { text: r.text, left: r.left, right: r.right, top: r.top, bottom: r.bottom, font_size: r.font_size })
        .collect();
    // Sort by `left` first so runs on the same visual line always arrive left-to-right even on
    // Windows DirectWrite where CJK fallback and Latin glyphs differ by 0.5-1.5 px in vertical
    // midpoint (on macOS CoreText midpoints coincide, producing identical merged lines).
    runs.sort_by(|a, b| a.left.total_cmp(&b.left).then((a.top + a.bottom).total_cmp(&(b.top + b.bottom))));
    let mut out: Vec<Line> = Vec::new();
    for r in runs {
        let r_cy = (r.top + r.bottom) / 2.;
        if let Some(last) = out
            .iter_mut()
            .filter(|last| {
                let same_line = ((last.top + last.bottom) / 2. - r_cy).abs() < 4.;
                let max_gap = 16.0f32.max(last.font_size.max(r.font_size));
                same_line && r.left >= last.right - 2. && r.left - last.right < max_gap
            })
            .min_by(|a, b| {
                (((a.top + a.bottom) / 2. - r_cy).abs())
                    .total_cmp(&(((b.top + b.bottom) / 2. - r_cy).abs()))
            })
        {
            last.text.push_str(&r.text);
            last.right = last.right.max(r.right);
            last.top = last.top.min(r.top);
            last.bottom = last.bottom.max(r.bottom);
            last.font_size = last.font_size.max(r.font_size);
            continue;
        }
        out.push(r);
    }
    out.sort_by(|a, b| (a.top + a.bottom).total_cmp(&(b.top + b.bottom)).then(a.left.total_cmp(&b.left)));
    out
}

/// The two panes, found from the first heading: the source's line (`# K0282 見出し一`) and the preview's (the words alone).
#[derive(Clone, Copy, Debug)]
struct Panes {
    /// The x between the source's right end and the preview's left end.
    divider: f32,
}

fn find_line<'a>(shown: &'a [Line], words: &str, side: Option<(Panes, bool)>) -> Option<&'a Line> {
    let w = plain(words);
    shown.iter().find(|l| {
        plain(&l.text).contains(&w)
            && match side {
                None => true,
                Some((p, left)) => if left { l.right <= p.divider + 1. } else { l.left >= p.divider - 1. },
            }
    })
}

/// The panes as shown: the source heading wholly left of the preview heading. Panics when the window does not show both.
fn panes(s: &mut Scenario, source: &str, drawn: &str, at: &str) -> Panes {
    let shown = lines(s, Language::Japanese);
    let src = shown.iter().find(|l| plain(&l.text).contains(&plain(source))).cloned();
    let pre = shown.iter().find(|l| {
        let p = plain(&l.text);
        p.contains(&plain(drawn)) && !p.contains(&plain(source))
    });
    let (Some(src), Some(pre)) = (src, pre.cloned()) else {
        panic!("{at}: the window shows the source line {source:?} and the preview line {drawn:?}; it shows {:?}", shown.iter().map(|l| &l.text).collect::<Vec<_>>());
    };
    assert!(src.right <= pre.left, "{at}: the source ({src:?}) is left of the preview ({pre:?})");
    Panes { divider: (src.right + pre.left) / 2. }
}

fn source_shown(s: &mut Scenario) -> bool {
    lines(s, Language::Japanese).iter().any(|l| plain(&l.text).contains(&plain("# K0282 見出し一")))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Steps.

struct ResetTouch;
impl Drop for ResetTouch {
    fn drop(&mut self) {
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

fn open(path: &str, width: f32, height: f32) -> Scenario {
    let mut s = Scenario::open_sized(path, width);
    s.size(width, height);
    s.update(|_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(Language::Japanese), cx));
    s.settle();
    s
}

/// The command's (enabled, checked), or `None` when no menu has it.
fn state(s: &mut Scenario) -> Option<(bool, bool)> {
    s.menu_state(SHOW_SOURCE)
}

/// Show the source (the command, which must be there, enabled and not checked).
fn show(s: &mut Scenario) {
    assert_eq!(state(s), Some((true, false)), "{SHOW_SOURCE} is there, available and off");
    s.menu(SHOW_SOURCE);
    s.settle();
    assert_eq!(state(s), Some((true, true)), "{SHOW_SOURCE} is checked once the source shows");
}

fn file_text(s: &mut Scenario) -> String {
    let path = s.with(|e, _| e.path.clone()).expect("the file's path");
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn repo_text(path: &str) -> String {
    std::fs::read_to_string(crate::shell::scenario::repo_root().join(path)).expect("the test file")
}

/// Put the caret at the end of the source line `words` (a click just right of its last character).
fn click_source_end(s: &mut Scenario, words: &str, p: Panes) {
    let shown = lines(s, Language::Japanese);
    let line = find_line(&shown, words, Some((p, true))).unwrap_or_else(|| panic!("the source line {words:?}")).clone();
    s.click((line.right - 1., line.center().1));
    s.key("end");
}

fn save(s: &mut Scenario) {
    s.update(|e, w, cx| e.save(&crate::shell::actions::Save, w, cx));
    s.settle();
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The tests.

/// T01 (R1, R2): the command shows the source on the left and the preview on the right; both show the first heading.
fn t01_left_and_right() {
    let mut s = open(SPLIT, 1400., 1600.);
    assert!(!source_shown(&mut s), "before the command, the source is not shown");
    show(&mut s);
    s.screenshot("t01-split");
    panes(&mut s, "# K0282 見出し一", "K0282 見出し一", "T01");
}

/// T02 (R2, all the elements): every Markdown element of split.md is as written on the left and drawn without its marks on the right.
fn t02_every_element() {
    let mut s = open(SPLIT, 1400., 1600.);
    show(&mut s);
    let p = panes(&mut s, "# K0282 見出し一", "K0282 見出し一", "T02");
    let shown = lines(&mut s, Language::Japanese);
    let mut failures = Vec::new();
    for (source, drawn, mark) in ELEMENTS {
        if find_line(&shown, source, Some((p, true))).is_none() {
            failures.push(format!("the source does not show {source:?}"));
        }
        if !drawn.is_empty() && find_line(&shown, drawn, Some((p, false))).is_none() {
            failures.push(format!("the preview does not show {drawn:?}"));
        }
        if let Some(mark) = mark {
            let right: Vec<&Line> = shown.iter().filter(|l| l.left >= p.divider - 1.).collect();
            let with_mark: Vec<&&Line> = right.iter().filter(|l| (drawn.is_empty() || plain(&l.text).contains(&plain(drawn))) && plain(&l.text).contains(&plain(mark))).collect();
            if !with_mark.is_empty() {
                failures.push(format!("the preview shows the mark {mark:?} of {source:?}: {with_mark:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// T03 (R1, the menu bar): 表示 > the command by clicks shows the source; clicked again, it hides it.
fn t03_menu_by_click() {
    let _probe = buttons::Probe::new();
    let mut s = open(SPLIT, 1400., 1600.);
    for (n, want) in [(1, true), (2, false)] {
        buttons::clear();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        buttons::click(&mut s, "menu-button-menu.view");
        s.settle();
        let item = format!("menu-item-{SHOW_SOURCE}");
        assert!(buttons::bounds(&item).is_some(), "click {n}: 表示 shows {item}: {:?}", buttons::all());
        buttons::click(&mut s, &item);
        s.settle();
        assert_eq!(source_shown(&mut s), want, "click {n}: the source is {}", if want { "shown" } else { "hidden" });
    }
}

/// T04 (R3): hidden again, no source line shows and the preview is where it was before the command.
fn t04_hidden_again() {
    let mut s = open(SPLIT, 1400., 1600.);
    let before = lines(&mut s, Language::Japanese).into_iter().find(|l| plain(&l.text) == plain("K0282 見出し一")).expect("the heading before");
    show(&mut s);
    s.menu(SHOW_SOURCE);
    s.settle();
    assert_eq!(state(&mut s), Some((true, false)), "unchecked");
    assert!(!source_shown(&mut s), "no source line shows");
    let after = lines(&mut s, Language::Japanese).into_iter().find(|l| plain(&l.text) == plain("K0282 見出し一")).expect("the heading after");
    assert!((after.left - before.left).abs() < 1. && (after.top - before.top).abs() < 1., "the preview is back where it was: {before:?} -> {after:?}");
}

/// T05 (R4): a word typed in the source shows in the preview; a new heading typed in the source is a heading in the preview (no `#`).
fn t05_typing_changes_preview() {
    let mut s = open(SPLIT, 1400., 1600.);
    show(&mut s);
    let p = panes(&mut s, "# K0282 見出し一", "K0282 見出し一", "T05");
    click_source_end(&mut s, "最後の段落。", p);
    s.type_text("追記");
    s.key("enter");
    s.key("enter");
    s.type_text("# K0282 新しい見出し");
    s.settle();
    let shown = lines(&mut s, Language::Japanese);
    assert!(find_line(&shown, "最後の段落。追記", Some((p, false))).is_some(), "the preview shows the typed word");
    let heading = shown.iter().find(|l| l.left >= p.divider - 1. && plain(&l.text) == plain("K0282 新しい見出し"));
    assert!(heading.is_some(), "the preview shows the new heading without its #: {:?}", shown.iter().filter(|l| l.left >= p.divider).map(|l| &l.text).collect::<Vec<_>>());
}

/// T06 (R4, undo): ⌘Z takes a source edit back in both panes; ⇧⌘Z does it again.
fn t06_undo_redo() {
    let mut s = open(SPLIT, 1400., 1600.);
    show(&mut s);
    let p = panes(&mut s, "# K0282 見出し一", "K0282 見出し一", "T06");
    click_source_end(&mut s, "# K0282 見出し一", p);
    s.type_text("X");
    let has = |s: &mut Scenario, left: bool| find_line(&lines(s, Language::Japanese), "K0282 見出し一X", Some((p, left))).is_some();
    assert!(has(&mut s, true) && has(&mut s, false), "typed: both panes show it");
    s.key("cmd-z");
    assert!(!has(&mut s, true) && !has(&mut s, false), "undone: neither pane shows it");
    s.key("cmd-shift-z");
    assert!(has(&mut s, true) && has(&mut s, false), "redone: both panes show it");
}

/// T07 (R5): saved with nothing changed, the file is the same bytes as before (the source is the file).
fn t07_save_untouched() {
    let mut s = open(SPLIT, 1400., 1600.);
    show(&mut s);
    save(&mut s);
    assert_eq!(file_text(&mut s), repo_text(SPLIT), "the saved file is the file as it was");
}

/// T08 (R5): saved after a word typed in the source, the file is the original with that word, nothing else changed.
fn t08_save_edited() {
    let mut s = open(SPLIT, 1400., 1600.);
    show(&mut s);
    let p = panes(&mut s, "# K0282 見出し一", "K0282 見出し一", "T08");
    click_source_end(&mut s, "最後の段落。", p);
    s.type_text("追記");
    save(&mut s);
    let expected = repo_text(SPLIT).replacen("最後の段落。", "最後の段落。追記", 1);
    assert_eq!(file_text(&mut s), expected, "the saved file is the source as edited");
}

/// T09 (R6): typed in the preview, the word is either refused or also in the source; the saved file says what the preview says.
fn t09_preview_edit_agrees() {
    let mut s = open(SPLIT, 1400., 1600.);
    show(&mut s);
    let p = panes(&mut s, "# K0282 見出し一", "K0282 見出し一", "T09");
    let shown = lines(&mut s, Language::Japanese);
    let last = find_line(&shown, "最後の段落。", Some((p, false))).expect("the preview's last paragraph").clone();
    s.click((last.right - 1., last.center().1));
    s.key("end");
    s.type_text("Q");
    let shown = lines(&mut s, Language::Japanese);
    let in_preview = find_line(&shown, "最後の段落。Q", Some((p, false))).is_some();
    let in_source = find_line(&shown, "最後の段落。Q", Some((p, true))).is_some();
    assert_eq!(in_preview, in_source, "the preview ({in_preview}) and the source ({in_source}) agree");
    save(&mut s);
    assert_eq!(file_text(&mut s).contains("最後の段落。Q"), in_preview, "the saved file agrees with the preview");
}

/// T10 (R7): scrolled to the end, each pane brings the other to the end too (the last heading shows in both).
fn t10_scroll_follows() {
    for (pane, left) in [("source", true), ("preview", false)] {
        let mut s = open(LONG, 1400., 900.);
        show(&mut s);
        let p = panes(&mut s, "# K0282 長い文書の先頭", "K0282 長い文書の先頭", "T10");
        let x = if left { p.divider - 200. } else { p.divider + 300. };
        for _ in 0..200 {
            s.wheel((x, 500.), -400.);
        }
        s.settle();
        let shown = lines(&mut s, Language::Japanese);
        assert!(find_line(&shown, "# K0282 長い文書の末尾", Some((p, true))).is_some(), "{pane} scrolled: the source shows the end");
        assert!(shown.iter().any(|l| l.left >= p.divider - 1. && plain(&l.text) == plain("K0282 長い文書の末尾")), "{pane} scrolled: the preview shows the end");
    }
}

/// T11 (edge: empty): an empty Markdown file shows an empty source and an empty preview; `# K0282 空から` typed in the source is a heading in the preview.
fn t11_empty() {
    let mut s = open(EMPTY, 1400., 1000.);
    show(&mut s);
    let w = s.update(|_, w, _| f32::from(w.viewport_size().width));
    // The source pane takes the keys once clicked: its left quarter.
    s.click((w * 0.25, 300.));
    s.type_text("# K0282 空から");
    s.settle();
    let p = panes(&mut s, "# K0282 空から", "K0282 空から", "T11");
    let shown = lines(&mut s, Language::Japanese);
    assert!(shown.iter().any(|l| l.left >= p.divider - 1. && plain(&l.text) == plain("K0282 空から")), "the preview shows the heading");
}

/// T12 (edge: long): a file of 400 sections opens split; its first heading shows in both panes, and its end is reached (T10 scrolls it).
fn t12_long() {
    let mut s = open(LONG, 1400., 900.);
    show(&mut s);
    panes(&mut s, "# K0282 長い文書の先頭", "K0282 長い文書の先頭", "T12");
    save(&mut s);
    assert_eq!(file_text(&mut s), repo_text(LONG), "the long file is saved as it was");
}

/// T13 (R8): a Marp deck (the presentation screen) shows its source beside the slide.
fn t13_marp() {
    let mut s = open(MARP, 1400., 1000.);
    assert_eq!(s.with(|e, _| e.kind()), Kind::Presentation, "a Marp deck opens on the presentation screen");
    show(&mut s);
    let shown = lines(&mut s, Language::Japanese);
    let source = shown.iter().find(|l| plain(&l.text) == plain("marp: true")).cloned().expect("the source shows `marp: true`");
    let title = shown.iter().find(|l| plain(&l.text) == plain("有効な前スライド") && l.left > source.right).cloned();
    assert!(title.is_some(), "the slide's title shows right of the source: {:?}", shown.iter().map(|l| &l.text).collect::<Vec<_>>());
}

/// T14 (R9, what is not touched): a .docx has no such command (or it is grey), as before.
fn t14_docx_has_none() {
    let mut s = open(DOCX, 1400., 1000.);
    let st = state(&mut s);
    assert!(st.is_none_or(|(enabled, _)| !enabled), "a .docx: {SHOW_SOURCE} is not offered ({st:?})");
}

/// T15 (R10): the command has words in each of the 20 languages (not its key, not Japanese in another language).
fn t15_languages() {
    let mut failures = Vec::new();
    let mut s = open(SPLIT, 1400., 1000.);
    for language in Language::ALL {
        s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(language), cx));
        s.settle();
        // The words the menu shows for it (its label as the menus draw it).
        let label = s.with(|e, _| {
            let mut menus = e.menus();
            menus.find_mut(SHOW_SOURCE).map(|i| crate::shell::chrome::menu_item_display_label(i).to_string())
        });
        let Some(label) = label else {
            failures.push(format!("{}: no menu has {SHOW_SOURCE}", language.code()));
            continue;
        };
        if label.trim().is_empty() || label == SHOW_SOURCE || label.contains(SHOW_SOURCE) {
            failures.push(format!("{}: {label:?}", language.code()));
        }
        if language != Language::Japanese && label.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c)) {
            failures.push(format!("{}: Japanese {label:?}", language.code()));
        }
    }
    s.update(|_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(Language::Japanese), cx));
    assert!(state(&mut s).is_some(), "the command is in a menu");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// T16 (pairs): light or dark × a wide or a narrow window × mouse or touch (the 4 rows of an orthogonal array): both panes show, inside the window.
fn t16_pairs() {
    let _reset = ResetTouch;
    const PAIRS: [(bool, f32, bool); 4] = [(false, 1400., false), (false, 720., true), (true, 1400., true), (true, 720., false)];
    for (dark, width, touch) in PAIRS {
        crate::shell::settings::set(touch_mode::SETTING_KEY, if touch { Setting::Touch.value() } else { Setting::Auto.value() });
        let mut s = open(SPLIT, width, 1000.);
        let appearance = if dark { WindowAppearance::Dark } else { WindowAppearance::Light };
        s.with_app(move |app| crate::shell::palette::follow(appearance, None, app));
        s.update(|_, _, cx| cx.notify());
        s.settle();
        show(&mut s);
        let at = format!("{} {width} {}", if dark { "dark" } else { "light" }, if touch { "touch" } else { "mouse" });
        s.screenshot(&format!("t16-{}", at.replace(' ', "-")));
        let p = panes(&mut s, "# K0282 見出し一", "K0282 見出し一", &at);
        let shown = lines(&mut s, Language::Japanese);
        for (words, left) in [("# K0282 見出し一", true), ("K0282 見出し一", false)] {
            let l = find_line(&shown, words, Some((p, left))).unwrap_or_else(|| panic!("{at}: {words:?}"));
            assert!(l.left >= 0. && l.right <= width + 0.5, "{at}: {words:?} is inside the window: {l:?}");
        }
        s.with_app(|app| crate::shell::palette::follow(WindowAppearance::Light, None, app));
    }
}

/// T17 (R4): a source edit marks the document changed; undone, it is unchanged again.
fn t17_dirty() {
    let mut s = open(SPLIT, 1400., 1600.);
    show(&mut s);
    assert!(!s.with(|e, _| e.is_dirty()), "showing the source changes nothing");
    let p = panes(&mut s, "# K0282 見出し一", "K0282 見出し一", "T17");
    click_source_end(&mut s, "最後の段落。", p);
    s.type_text("Z");
    assert!(s.with(|e, _| e.is_dirty()), "a source edit marks it changed");
    s.key("cmd-z");
    assert!(!s.with(|e, _| e.is_dirty()), "undone: unchanged again");
}
