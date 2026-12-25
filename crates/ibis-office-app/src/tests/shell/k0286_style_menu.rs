// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0286 (`tasks/doc/test-design/K0286.md`): the document screen's style list on the main toolbar starts with a 「スタイルメニュー」 line,
//! whose submenu holds the commands that used to follow the styles (「(name)」を選択箇所に合わせて更新, スタイルの変更…, 新しいスタイル…,
//! 文字スタイルの解除), 文字スタイルの解除 last (the user, K0286: the more styles a document has, the further down the commands went).
//!
//! What the user sees is read from what the window painted (`ui_painted_runs`): the lines of the list are the texts painted in the list's
//! column (the rows' probes), the submenu's are the commands' words painted beside it. The submenu's lines are found by their probes
//! (`menu-item-<id>`), which the shared menu (`PopupMenu` through `chrome::fill_menu`) draws (uiDesignRule.md 0).
//!
//! `all()`: what holds before and after the change (the styles of the list, a read-only document). `ignored()`: waiting for K0286.

use gpui_kit::{Bounds, Pixels, WindowAppearance};
use ibis_doc_model::{Block, FlowAlign, FlowDocument, FlowPos};
use ibis_formats::Kind;
use ibis_office_base::touch_mode::{self, Setting};

use crate::docx::scenarios::DocSteps;
use crate::shell::chrome::ToolItem;
use crate::shell::i18n::{self, Language, LanguageSetting};
use crate::shell::scenario::{Scenario, button_probe as buttons};
use crate::shell::settings::{MultipleFilesMode, set_multiple_files_mode};

const REPORT: &str = "test/editing/docx-report.docx";
/// The commands the submenu holds, in the order the list had them (文字スタイルの解除 is to be last).
const COMMANDS: [&str; 4] = ["docx.style.update", "docx.style.modify", "docx.style.new", "docx.cstyle.clear"];

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0286_t01_the_list_starts_with_the_style_menu", t01_first_line),
        ("shell::k0286_t02_the_commands_are_not_lines_of_the_list", t02_commands_not_in_list),
        ("shell::k0286_t03_the_style_menu_opens_five_ways_and_clear_is_last", t03_open_five_ways),
        ("shell::k0286_t04_each_command_runs_from_the_submenu_by_the_mouse", t04_commands_by_mouse),
        ("shell::k0286_t05_each_command_runs_from_the_submenu_by_the_keys", t05_commands_by_keys),
        ("shell::k0286_t06_escape_closes_the_submenu_then_the_list", t06_escape),
        ("shell::k0286_t07_a_click_outside_closes_the_list_and_the_submenu", t07_outside_clicks),
        ("shell::k0286_t08_the_update_line_names_the_caret_style", t08_update_names_the_style),
        ("shell::k0286_t09_a_new_document_has_the_style_menu", t09_new_document),
        ("shell::k0286_t10_the_styles_of_the_list_stay_as_they_were", t10_styles_stay),
        ("shell::k0286_t11_a_read_only_document_greys_the_style_list", t11_read_only),
        ("shell::k0286_t12_every_language_shows_words", t12_languages),
        ("shell::k0286_t13_pairs_of_way_appearance_and_width", t13_pairs),
        ("shell::k0286_t14_the_style_list_in_the_overflow_row", t14_overflow),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// What the window shows.

/// A line of text the window shows: the painted runs of one line put together (a change of font splits a line into runs).
#[derive(Clone, Debug)]
struct Line {
    text: String,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

impl Line {
    fn center(&self) -> (f32, f32) {
        ((self.left + self.right) / 2., (self.top + self.bottom) / 2.)
    }
}

/// The part of the window the list's rows take.
#[derive(Clone, Copy, Debug)]
struct Column {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

impl Column {
    fn holds(&self, l: &Line) -> bool {
        l.left >= self.left - 1. && l.right <= self.right + 1. && l.top >= self.top - 1. && l.bottom <= self.bottom + 1.
    }
    /// Wholly beside the column (where a submenu opens, on either side).
    fn beside(&self, l: &Line) -> bool {
        l.left >= self.right - 2. || l.right <= self.left + 2.
    }
}

/// `t` without what a menu adds or a script spaces: the access letter `(X)`, `&`, the ellipsis, white space.
fn plain(t: &str) -> String {
    let cs: Vec<char> = t.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '(' && i + 2 < cs.len() && cs[i + 2] == ')' && cs[i + 1].is_ascii_alphanumeric() {
            i += 3;
            continue;
        }
        if !(cs[i] == '…' || cs[i] == '&' || cs[i].is_whitespace()) {
            out.push(cs[i]);
        }
        i += 1;
    }
    out.replace("...", "")
}

/// A key of the language tables shown as it is (`docx.style.menu`): lower case ASCII with a dot.
fn looks_like_key(t: &str) -> bool {
    let t = t.trim();
    !t.is_empty() && t.contains('.') && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c))
}

fn has_kana(t: &str) -> bool {
    t.chars().any(|c| ('\u{3040}'..='\u{30ff}').contains(&c))
}

/// The characters the painted words may be made of: the language's tables and English's.
fn candidates(language: Language) -> String {
    let base = crate::shell::scenario::repo_root().join("crates/ibis-office-base/i18n");
    let mut out: String = ('A'..='Z').chain('a'..='z').chain('0'..='9').collect();
    out.push_str("!:,.()/-_ 　…「」スタイルメニュー");
    for code in [language.code(), "en"] {
        if let Ok(dir) = std::fs::read_dir(base.join(code)) {
            for f in dir.flatten() {
                out.push_str(&std::fs::read_to_string(f.path()).unwrap_or_default());
            }
        }
    }
    out
}

/// The lines the window shows now (not hidden by their clip, not covered).
fn lines(s: &mut Scenario, language: Language) -> Vec<Line> {
    s.settle();
    let words = candidates(language);
    let runs: Vec<Line> = s
        .ui_painted_runs(&words)
        .into_iter()
        .filter(|r| !r.hidden && !r.covered)
        .map(|r| Line { text: r.text, left: r.left, right: r.right, top: r.top, bottom: r.bottom })
        .collect();
    // Group runs on the same visual line (center Y within 4 px) before sorting left-to-right so fallback-font
    // sub-pixel baseline differences (e.g. Yu Gothic UI vs Microsoft YaHei in zh-Hans) do not scramble characters.
    let mut rows: Vec<(f32, Vec<Line>)> = Vec::new();
    for r in runs {
        let cy = (r.top + r.bottom) / 2.;
        if let Some((_, group)) = rows.iter_mut().find(|(y, _)| (*y - cy).abs() < 4.) {
            group.push(r);
        } else {
            rows.push((cy, vec![r]));
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Line> = Vec::new();
    for (_, mut group) in rows {
        group.sort_by(|a, b| a.left.total_cmp(&b.left));
        for r in group {
            if let Some(last) = out.last_mut() {
                let same_line = ((last.top + last.bottom) / 2. - (r.top + r.bottom) / 2.).abs() < 4.;
                if same_line && r.left >= last.right - 2. && r.left - last.right < 16. {
                    last.text.push_str(&r.text);
                    last.right = r.right;
                    last.top = last.top.min(r.top);
                    last.bottom = last.bottom.max(r.bottom);
                    continue;
                }
            }
            out.push(r);
        }
    }
    out
}

/// Probes measured on a frame drawn now (the old ones forgotten).
fn redraw(s: &mut Scenario) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

/// The words of command `id` in the language shown (what a line of it contains, `plain`).
fn words_of(id: &str) -> Vec<String> {
    match id {
        "docx.style.update" => {
            let named = i18n::text("docx.toolbar.update-name-match-selection").to_string();
            let longest = named.split("{name}").map(plain).max_by_key(|p| p.chars().count()).unwrap_or_default();
            vec![longest, plain(&i18n::text("docx.toolbar.update-style-match-selection"))]
        }
        other => vec![plain(&i18n::text(other))],
    }
}

fn is_line_of(line: &Line, id: &str) -> bool {
    let p = plain(&line.text);
    let rev: String = p.chars().rev().collect();
    words_of(id).iter().any(|w| !w.is_empty() && (p.contains(w.as_str()) || rev.contains(w.as_str())))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The list and its submenu.

/// Touch mode back to automatic when a test ends (T03, T13 set it).
struct ResetTouch;
impl Drop for ResetTouch {
    fn drop(&mut self) {
        crate::shell::settings::set(touch_mode::SETTING_KEY, Setting::Auto.value());
    }
}

/// The report, Japanese, a window where every line of the list shows, the caret in the first paragraph of text.
fn start(width: f32, height: f32) -> Scenario {
    let mut s = Scenario::open_sized(REPORT, width);
    s.size(width, height);
    s.update(|_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(Language::Japanese), cx));
    s.settle();
    let a = plain_paragraph(&s.document());
    s.click_text(FlowPos::new(a, 1));
    s
}

fn body(doc: &FlowDocument) -> Vec<&ibis_doc_model::FlowParagraph> {
    doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).collect()
}

/// A paragraph of plain text (no heading, no list, no object).
fn plain_paragraph(doc: &FlowDocument) -> u32 {
    body(doc).into_iter().find(|p| p.len() >= 12 && !p.text().contains('\u{fffc}') && p.list.is_none() && p.style.as_deref() != Some("2")).expect("a paragraph of text").id
}

/// Two paragraphs of the report in 見出し 2.
fn two_headings(doc: &FlowDocument) -> (u32, u32) {
    let h: Vec<u32> = body(doc).into_iter().filter(|p| p.style.as_deref() == Some("2") && p.len() >= 2).map(|p| p.id).collect();
    assert!(h.len() >= 2, "the report has two paragraphs in heading 2: {h:?}");
    (h[0], h[1])
}

fn paragraph(doc: &FlowDocument, id: u32) -> ibis_doc_model::FlowParagraph {
    body(doc).into_iter().find(|p| p.id == id).cloned().unwrap_or_else(|| panic!("paragraph {id}"))
}

/// The style list's button, as drawn: in the toolbar, else in the row of ︙ (opened for it).
fn style_button(s: &mut Scenario) -> String {
    redraw(s);
    let find = || buttons::all().into_iter().find(|id| id.starts_with("style-") && id[6..].parse::<usize>().is_ok());
    if let Some(id) = find() {
        return id;
    }
    if buttons::bounds("toolbar-more-button").is_some() {
        buttons::click(s, "toolbar-more-button");
        s.settle();
    }
    find().unwrap_or_else(|| panic!("the style list is not drawn, nor in ︙: {:?}", buttons::all()))
}

fn list_open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.toolbar_search_open == Some("style"))
}

/// Open the style list by a click (or a tap); its button's bounds.
fn open_list(s: &mut Scenario, tap: bool) -> Bounds<Pixels> {
    let id = style_button(s);
    let b = buttons::bounds(&id).expect("the style list's button");
    if tap {
        s.tap((f32::from(b.center().x), f32::from(b.center().y)));
    } else {
        buttons::click(s, &id);
    }
    s.settle();
    assert!(list_open(s), "pressing the style list ({id}) opens it");
    b
}

/// Where the list's rows are (the styles' rows: a searchable list's, or a menu's).
fn column(s: &mut Scenario, button: Bounds<Pixels>) -> Column {
    redraw(s);
    let rows: Vec<Bounds<Pixels>> = buttons::all()
        .into_iter()
        .filter(|id| id.contains("\"searchable-item-style\"") || id.starts_with("menu-item-docx.style.normal") || id.starts_with("menu-item-docx.style.heading"))
        .filter_map(|id| buttons::bounds(&id))
        .collect();
    assert!(!rows.is_empty(), "the list's rows are drawn: {:?}", buttons::all());
    Column {
        left: rows.iter().map(|b| f32::from(b.left())).fold(f32::MAX, f32::min),
        right: rows.iter().map(|b| f32::from(b.right())).fold(f32::MIN, f32::max),
        top: rows.iter().map(|b| f32::from(b.top())).fold(f32::MAX, f32::min).max(f32::from(button.bottom())),
        bottom: rows.iter().map(|b| f32::from(b.bottom())).fold(f32::MIN, f32::max),
    }
}

/// The list's first line (under the search field, if it has one).
fn first_line(s: &mut Scenario, language: Language, col: Column) -> Option<Line> {
    let placeholder = plain(&i18n::text("fix.menu.search-placeholder"));
    let shown: Vec<Line> = lines(s, language).into_iter().filter(|l| col.holds(l) && plain(&l.text) != placeholder && !plain(&l.text).is_empty()).collect();
    let top = shown.iter().map(|l| l.top).fold(f32::MAX, f32::min);
    let mut row: Vec<Line> = shown.into_iter().filter(|l| (l.top - top).abs() < 4.).collect();
    row.sort_by(|a, b| a.left.total_cmp(&b.left));
    let first = row.first()?.clone();
    Some(Line { text: row.iter().map(|l| l.text.as_str()).collect(), right: row.last().map_or(first.right, |l| l.right), ..first })
}

#[derive(Clone, Copy, Debug)]
enum Open {
    Hover,
    Click,
    Right,
    Enter,
    Tap,
}

/// Open the 「スタイルメニュー」 line's submenu `how` (the list open).
fn open_submenu(s: &mut Scenario, language: Language, col: Column, how: Open) {
    let row = match how {
        Open::Right | Open::Enter => None,
        _ => Some(first_line(s, language, col).expect("the list has a first line")),
    };
    match (how, row) {
        (Open::Hover, Some(r)) => {
            s.hover((r.left + 4., r.center().1));
            s.hover(r.center());
            for _ in 0..12 {
                s.advance_ms(50);
            }
        }
        (Open::Click, Some(r)) => s.click(r.center()),
        (Open::Tap, Some(r)) => s.tap(r.center()),
        (Open::Right | Open::Enter, _) => {
            // The first line, by the keys: Page Up to the top of the list (it stops at the first line).
            for _ in 0..4 {
                s.key("pageup");
            }
            s.key(if matches!(how, Open::Right) { "right" } else { "enter" });
        }
        _ => unreachable!(),
    }
    s.settle();
}

/// The submenu's lines: the commands' words painted beside the list, with their probes (`menu-item-<id>`), top to bottom.
fn submenu(s: &mut Scenario, language: Language, col: Column) -> Vec<(&'static str, Line)> {
    redraw(s);
    let shown = lines(s, language);
    let mut out: Vec<(&'static str, Line)> = COMMANDS
        .iter()
        .filter_map(|&id| shown.iter().find(|l| col.beside(l) && is_line_of(l, id)).map(|l| (id, l.clone())))
        .collect();
    out.sort_by(|a, b| a.1.top.total_cmp(&b.1.top));
    out
}

/// The submenu's lines drawn by the shared menu (their probes), top to bottom.
fn submenu_probes(col: Column) -> Vec<(String, Bounds<Pixels>)> {
    let mut out: Vec<(String, Bounds<Pixels>)> = buttons::all()
        .into_iter()
        .filter(|id| id.starts_with("menu-item-"))
        .filter_map(|id| buttons::bounds(&id).map(|b| (id, b)))
        .filter(|(_, b)| f32::from(b.left()) >= col.right - 2. || f32::from(b.right()) <= col.left + 2.)
        .collect();
    out.sort_by(|a, b| f32::from(a.1.top()).total_cmp(&f32::from(b.1.top())));
    out
}

/// The submenu shows the four commands (in the list's order), 文字スタイルの解除 last, drawn by the shared menu.
fn assert_submenu(s: &mut Scenario, language: Language, col: Column, at: &str) {
    let found = submenu(s, language, col);
    let ids: Vec<&str> = found.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, COMMANDS, "{at}: the submenu shows the four commands in this order: {found:?}");
    let probes = submenu_probes(col);
    for id in COMMANDS {
        assert!(probes.iter().any(|(p, _)| p == &format!("menu-item-{id}")), "{at}: {id} is a line of the shared menu (menu-item-{id}): {probes:?}");
    }
    assert_eq!(probes.last().map(|(p, _)| p.as_str()), Some("menu-item-docx.cstyle.clear"), "{at}: 文字スタイルの解除 is the submenu's last line: {probes:?}");
}

fn submenu_shown(s: &mut Scenario, language: Language, col: Column) -> bool {
    !submenu(s, language, col).is_empty()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// What a command does.

/// Before a command: the state it changes. After: that it did.
fn prepare(s: &mut Scenario, id: &str) -> (u32, u32) {
    match id {
        "docx.style.update" => {
            let (a, b) = two_headings(&s.document());
            s.click_text(FlowPos::new(a, 1));
            s.key("cmd-e");
            let doc = s.document();
            assert_eq!(paragraph(&doc, a).align, FlowAlign::Center);
            assert_ne!(paragraph(&doc, b).align, FlowAlign::Center, "the other heading 2 is not centred before");
            (a, b)
        }
        "docx.cstyle.clear" => {
            let a = plain_paragraph(&s.document());
            s.click_text(FlowPos::new(a, 1));
            for _ in 0..3 {
                s.key("shift-right");
            }
            // (The setup: a character style on three characters.)
            s.toolbar_menu("style", "docx.cstyle.1");
            assert!(paragraph(&s.document(), a).runs.iter().any(|r| r.char_style.is_some()), "a character style on the selection");
            (a, a)
        }
        _ => {
            let a = plain_paragraph(&s.document());
            s.click_text(FlowPos::new(a, 1));
            (a, a)
        }
    }
}

fn assert_done(s: &mut Scenario, id: &str, (a, b): (u32, u32), at: &str) {
    match id {
        "docx.style.update" => assert_eq!(paragraph(&s.document(), b).align, FlowAlign::Center, "{at}: the other heading 2 follows the style ({a})"),
        "docx.style.modify" => {
            assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some("style_panel")), "{at}: スタイルの変更 opened");
            s.update(|e, w, cx| e.close_dialog(w, cx));
            s.settle();
        }
        "docx.style.new" => {
            assert!(s.with(|e, _| e.dialog.active && e.dialog.key == Some("new_style_panel")), "{at}: 新しいスタイル opened");
            s.update(|e, w, cx| e.close_dialog(w, cx));
            s.settle();
        }
        "docx.cstyle.clear" => assert!(!paragraph(&s.document(), a).runs.iter().any(|r| r.char_style.is_some()), "{at}: the character style is taken off"),
        _ => unreachable!(),
    }
    assert!(!list_open(s), "{at}: the list closed after the command");
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The tests.

/// T01 (R1): the list's first line is 「スタイルメニュー」.
fn t01_first_line() {
    let _probe = buttons::Probe::new();
    let _reset = ResetTouch;
    let mut s = start(1200., 1000.);
    let button = open_list(&mut s, false);
    let col = column(&mut s, button);
    let first = first_line(&mut s, Language::Japanese, col).expect("the list shows a line");
    s.screenshot("t01-list");
    assert!(plain(&first.text).contains("スタイルメニュー"), "the list's first line is 「スタイルメニュー」, not {:?}", first.text);
    assert!(!is_line_of(&first, "docx.style.update") && !is_line_of(&first, "docx.cstyle.clear"), "the first line is the menu itself: {first:?}");
}

/// T02 (R2): the four commands are not lines of the list, at its top nor at its end (Page Down to the last line).
fn t02_commands_not_in_list() {
    let _probe = buttons::Probe::new();
    let _reset = ResetTouch;
    let mut s = start(1200., 1000.);
    let button = open_list(&mut s, false);
    let col = column(&mut s, button);
    for at in ["opened", "at its end"] {
        if at == "at its end" {
            for _ in 0..8 {
                s.key("pagedown");
            }
        }
        let shown: Vec<Line> = lines(&mut s, Language::Japanese).into_iter().filter(|l| col.holds(l)).collect();
        for id in COMMANDS {
            let found: Vec<&Line> = shown.iter().filter(|l| is_line_of(l, id)).collect();
            assert!(found.is_empty(), "{at}: {id} is not a line of the list (it is in the style menu): {found:?}");
        }
    }
}

/// T03 (R3, R4, popup ④): 「スタイルメニュー」 opens its submenu by the pointer resting on it, a click, →, Enter and a tap (touch mode); the submenu
/// shows the four commands, 文字スタイルの解除 last, drawn by the shared menu.
fn t03_open_five_ways() {
    let _reset = ResetTouch;
    for how in [Open::Hover, Open::Click, Open::Right, Open::Enter, Open::Tap] {
        let _probe = buttons::Probe::new();
        let touch = matches!(how, Open::Tap);
        crate::shell::settings::set(touch_mode::SETTING_KEY, if touch { Setting::Touch.value() } else { Setting::Auto.value() });
        let mut s = start(1200., 1000.);
        let button = open_list(&mut s, touch);
        let col = column(&mut s, button);
        open_submenu(&mut s, Language::Japanese, col, how);
        s.screenshot(&format!("t03-{how:?}"));
        assert!(list_open(&mut s), "{how:?}: the list stays open while its submenu shows");
        assert_submenu(&mut s, Language::Japanese, col, &format!("{how:?}"));
    }
}

/// T04 (R3, R5): each command, clicked in the submenu, does what it did in the list; 更新 and 解除 are one undo each; 更新 is saved.
fn t04_commands_by_mouse() {
    let _reset = ResetTouch;
    for id in COMMANDS {
        let _probe = buttons::Probe::new();
        let mut s = start(1200., 1000.);
        let ctx = prepare(&mut s, id);
        let before = s.document();
        let button = open_list(&mut s, false);
        let col = column(&mut s, button);
        open_submenu(&mut s, Language::Japanese, col, Open::Click);
        redraw(&mut s);
        let item = format!("menu-item-{id}");
        assert!(buttons::bounds(&item).is_some(), "{id}: the submenu shows it ({item})");
        buttons::click(&mut s, &item);
        s.settle();
        assert_done(&mut s, id, ctx, &format!("{id} by the mouse"));
        match id {
            "docx.style.update" => {
                s.key("cmd-z");
                let doc = s.document();
                assert_eq!(paragraph(&doc, ctx.1).align, paragraph(&before, ctx.1).align, "one undo takes the update back");
                assert_eq!(paragraph(&doc, ctx.0).align, FlowAlign::Center, "the heading's own centring stays after the undo");
                s.key("cmd-shift-z");
                assert_eq!(paragraph(&s.document(), ctx.1).align, FlowAlign::Center, "redo");
                let texts = (paragraph(&s.document(), ctx.0).text(), paragraph(&s.document(), ctx.1).text());
                s.save_as("k0286-update.docx");
                let saved = s.reopen();
                let doc = saved.flow.as_deref().expect("a document");
                for t in [&texts.0, &texts.1] {
                    let p = body(doc).into_iter().find(|p| &p.text() == t).unwrap_or_else(|| panic!("{t} read back"));
                    assert_eq!(p.align, FlowAlign::Center, "{t}: centred after saving and reading back");
                }
            }
            "docx.cstyle.clear" => {
                s.key("cmd-z");
                assert!(paragraph(&s.document(), ctx.0).runs.iter().any(|r| r.char_style.is_some()), "one undo puts the character style back");
            }
            _ => {}
        }
    }
}

/// T05 (R3, R5, popup ③): by the keys alone: Page Up to 「スタイルメニュー」, → opens the submenu with its first line chosen, ↓ to the
/// command, Enter runs it. ← closes the submenu and keeps the list.
fn t05_commands_by_keys() {
    let _reset = ResetTouch;
    for id in COMMANDS {
        let _probe = buttons::Probe::new();
        let mut s = start(1200., 1000.);
        let ctx = prepare(&mut s, id);
        let button = open_list(&mut s, false);
        let col = column(&mut s, button);
        open_submenu(&mut s, Language::Japanese, col, Open::Right);
        let order: Vec<String> = {
            redraw(&mut s);
            submenu_probes(col).into_iter().map(|(p, _)| p).collect()
        };
        let k = order.iter().position(|p| p == &format!("menu-item-{id}")).unwrap_or_else(|| panic!("{id}: the submenu has it: {order:?}"));
        for _ in 0..k {
            s.key("down");
        }
        s.key("enter");
        s.settle();
        assert_done(&mut s, id, ctx, &format!("{id} by the keys (→, ↓ {k}, Enter)"));
    }
    // ←: the submenu closes, the list stays.
    let _probe = buttons::Probe::new();
    let mut s = start(1200., 1000.);
    let button = open_list(&mut s, false);
    let col = column(&mut s, button);
    open_submenu(&mut s, Language::Japanese, col, Open::Right);
    assert!(submenu_shown(&mut s, Language::Japanese, col), "→ opened the submenu");
    s.key("left");
    s.settle();
    assert!(!submenu_shown(&mut s, Language::Japanese, col), "← closed the submenu");
    assert!(list_open(&mut s), "← kept the list open");
    s.key("escape");
}

/// T06 (popup ②): Escape closes the submenu first, then the list; then the keys go to the document.
fn t06_escape() {
    let _probe = buttons::Probe::new();
    let _reset = ResetTouch;
    let mut s = start(1200., 1000.);
    let button = open_list(&mut s, false);
    let col = column(&mut s, button);
    open_submenu(&mut s, Language::Japanese, col, Open::Click);
    assert!(submenu_shown(&mut s, Language::Japanese, col), "the submenu opened");
    s.key("escape");
    s.settle();
    assert!(!submenu_shown(&mut s, Language::Japanese, col), "the first Escape closes the submenu");
    assert!(list_open(&mut s), "the first Escape keeps the list");
    s.key("escape");
    s.settle();
    assert!(!list_open(&mut s), "the second Escape closes the list");
    assert!(!s.with(|e, _| e.is_dirty()));
    s.type_text("K");
    assert!(s.with(|e, _| e.is_dirty()), "the keys go to the document again");
}

/// T07 (popup ①): with the submenu open, a click on the document, a toolbar button, another tab, the empty title bar or the menu bar
/// closes the list and the submenu.
fn t07_outside_clicks() {
    let _reset = ResetTouch;
    struct Mode(MultipleFilesMode);
    impl Drop for Mode {
        fn drop(&mut self) {
            set_multiple_files_mode(self.0);
        }
    }
    let _mode = Mode(crate::shell::settings::multiple_files_mode());
    set_multiple_files_mode(MultipleFilesMode::Tab);
    let targets = ["document", "toolbar button", "another tab", "title bar", "menu bar"];
    for target in targets {
        let _probe = buttons::Probe::new();
        let mut s = start(1200., 1000.);
        s.update(|e, w, cx| {
            e.new_tab_of_kind(Kind::Document, w, cx);
            e.select_tab(0, w, cx);
        });
        s.settle();
        let a = plain_paragraph(&s.document());
        s.click_text(FlowPos::new(a, 1));
        let button = open_list(&mut s, false);
        let col = column(&mut s, button);
        open_submenu(&mut s, Language::Japanese, col, Open::Click);
        assert!(submenu_shown(&mut s, Language::Japanese, col), "{target}: the submenu opened");
        let probe_center = |id: &str| buttons::bounds(id).map(|b| (f32::from(b.center().x), f32::from(b.center().y)));
        let at = match target {
            "document" => Some((1200. - 80., 1000. - 140.)),
            "toolbar button" => buttons::all().into_iter().find(|id| id.starts_with("bold-")).and_then(|id| probe_center(&id)),
            "another tab" => probe_center("doc-tab-1"),
            "title bar" => buttons::bounds("document-tab-bar").map(|b| (f32::from(b.right()) - 24., f32::from(b.center().y))),
            _ => probe_center("menu-button-menu.file"),
        };
        let at = at.unwrap_or_else(|| panic!("{target}: where to click is drawn: {:?}", buttons::all()));
        s.click(at);
        s.settle();
        assert!(!list_open(&mut s), "{target}: a click at {at:?} closes the list");
        assert!(!submenu_shown(&mut s, Language::Japanese, col), "{target}: and the submenu");
        if target == "menu bar" {
            s.key("escape");
        }
    }
}

/// T08 (R6): the update line names the caret's paragraph style: 標準, 見出し 2, and 見出し 2 with three characters selected.
fn t08_update_names_the_style() {
    let _reset = ResetTouch;
    for case in ["標準", "見出し 2", "見出し 2 selected"] {
        let _probe = buttons::Probe::new();
        let mut s = start(1200., 1000.);
        let doc = s.document();
        let at = if case == "標準" { plain_paragraph(&doc) } else { two_headings(&doc).0 };
        s.click_text(FlowPos::new(at, 1));
        if case.ends_with("selected") {
            for _ in 0..3 {
                s.key("shift-right");
            }
        }
        // The name from the language table, not from what the product shows (the toolbar's own label would pass whatever it said).
        let name = i18n::text(if case == "標準" { "_shell.normal" } else { "docx.toolbar.heading-2" }).to_string();
        let expected = plain(&i18n::format("docx.toolbar.update-name-match-selection", &[("name", &name)]));
        let button = open_list(&mut s, false);
        let col = column(&mut s, button);
        open_submenu(&mut s, Language::Japanese, col, Open::Click);
        let found = submenu(&mut s, Language::Japanese, col);
        let update = found.iter().find(|(id, _)| *id == "docx.style.update").map(|(_, l)| plain(&l.text)).unwrap_or_else(|| panic!("{case}: the update line: {found:?}"));
        assert!(update.contains(&expected), "{case}: the update line reads {expected:?}, not {update:?}");
    }
}

/// T09 (R1, R4, edge: a new document): a new document's list starts with 「スタイルメニュー」 too, and its submenu has the four commands.
fn t09_new_document() {
    let _probe = buttons::Probe::new();
    let _reset = ResetTouch;
    let mut s = Scenario::new_document(Kind::Document);
    s.size(1200., 1000.);
    s.update(|_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(Language::Japanese), cx));
    // Match ファイル > 新規作成 > 文書 (`file_actions.rs`: `blank_file_for_locale` + `open`) so the blank document has its initial paragraph and Normal style.
    let opened = ibis_formats::blank_file_for_locale(Kind::Document, "ja")
        .and_then(ibis_formats::open)
        .expect("blank Japanese document");
    s.update(|e, w, cx| e.load(opened.presentation, "Untitled".into(), w, cx));
    s.settle();
    s.type_text("新しい文書");
    let button = open_list(&mut s, false);
    let col = column(&mut s, button);
    let first = first_line(&mut s, Language::Japanese, col).expect("a line");
    assert!(plain(&first.text).contains("スタイルメニュー"), "a new document's list starts with 「スタイルメニュー」: {first:?}");
    open_submenu(&mut s, Language::Japanese, col, Open::Click);
    assert_submenu(&mut s, Language::Japanese, col, "a new document");
}

/// T10 (R7, what is not touched): the paragraph styles keep their order before the document's own and the character styles; Enter at once
/// keeps the caret's style (the list opens with the caret's style chosen, not 「スタイルメニュー」); a style row and a character style row apply.
fn t10_styles_stay() {
    let _probe = buttons::Probe::new();
    let _reset = ResetTouch;
    let mut s = start(1200., 1000.);
    let ids = |s: &mut Scenario| -> Vec<String> { s.with(|e, _| e.toolbar_search_popup_items.as_ref().map(|(_, items)| items.iter().map(|i| i.id.to_string()).collect()).unwrap_or_default()) };
    open_list(&mut s, false);
    let items = ids(&mut s);
    let at = |id: &str| items.iter().position(|i| i == id).unwrap_or_else(|| panic!("{id} in the list: {items:?}"));
    let order = ["docx.style.normal", "docx.style.title", "docx.style.subtitle", "docx.style.heading1", "docx.style.heading2", "docx.style.heading3"].map(at);
    assert!(order.windows(2).all(|w| w[0] < w[1]), "the paragraph styles keep their order: {items:?}");
    let last_paragraph_style = order[5];
    for (i, id) in items.iter().enumerate() {
        if id.starts_with("docx.style.doc.") || (id.starts_with("docx.cstyle.") && id[12..].parse::<usize>().is_ok()) {
            assert!(i > last_paragraph_style, "{id} follows the paragraph styles: {items:?}");
        }
    }
    // Enter at once: the caret's style again, the list closed, no submenu.
    // The style the paragraph shows: no pStyle is the document's default paragraph style (標準, "a" in this report), so Enter that writes
    // it as the paragraph's own style keeps the style (as before K0286).
    let shown = |s: &mut Scenario, a: u32| { let d = s.document(); paragraph(&d, a).style.clone().or_else(|| d.styles.default_paragraph.clone()) };
    let a = plain_paragraph(&s.document());
    let style = shown(&mut s, a);
    assert!(style.is_some(), "the report has a default paragraph style");
    s.key("enter");
    s.settle();
    assert!(!list_open(&mut s), "Enter closed the list");
    assert_eq!(shown(&mut s, a), style, "Enter on the chosen row (the caret's style) kept the style");
    // A row of the list applies its style: 見出し 1.
    open_list(&mut s, false);
    redraw(&mut s);
    let items = ids(&mut s);
    let click_row = |s: &mut Scenario, id: &str, items: &[String]| {
        let n = items.iter().position(|i| i == id).unwrap_or_else(|| panic!("{id} in the list"));
        let row = buttons::all().into_iter().find(|p| p.contains("\"searchable-item-style\"") && p.ends_with(&format!(", {n})"))).unwrap_or_else(|| panic!("the row of {id} ({n}) is drawn"));
        buttons::click(s, &row);
        s.settle();
    };
    click_row(&mut s, "docx.style.heading1", &items);
    let heading1 = i18n::text("docx.toolbar.heading-1").to_string();
    match s.toolbar_part("style") {
        Some(ToolItem::Select { value, .. }) => assert_eq!(value.to_string(), heading1, "the row applied 見出し 1"),
        _ => panic!("the style list"),
    }
    let doc = s.document();
    let heading1_id = doc.styles.paragraph_style_named("heading 1").map(str::to_string);
    assert!(heading1_id.is_some() && paragraph(&doc, a).style == heading1_id, "the paragraph is in heading 1 ({heading1_id:?})");
    s.key("cmd-z");
    // A character style's row: on three characters.
    s.click_text(FlowPos::new(a, 1));
    for _ in 0..3 {
        s.key("shift-right");
    }
    open_list(&mut s, false);
    redraw(&mut s);
    let items = ids(&mut s);
    click_row(&mut s, "docx.cstyle.1", &items);
    assert!(paragraph(&s.document(), a).runs.iter().any(|r| r.char_style.is_some()), "the character style's row applied it");
}

/// T11 (edge: read only): a document that cannot be edited greys the whole style list, as before; editable again, it is available.
fn t11_read_only() {
    let _probe = buttons::Probe::new();
    let _reset = ResetTouch;
    let mut s = start(1200., 1000.);
    assert!(s.toolbar_state("style").is_some_and(|t| t.enabled), "editable: the list is available");
    s.update(|e, w, cx| e.host_set_read_only(true, None, w, cx));
    s.settle();
    assert!(s.toolbar_state("style").is_some_and(|t| !t.enabled), "read only: the list is grey");
    s.update(|e, w, cx| e.host_set_read_only(false, None, w, cx));
    s.settle();
    assert!(s.toolbar_state("style").is_some_and(|t| t.enabled), "editable again");
}

/// T12 (R8): in each of the 20 languages, the first line is a word (not a key of the tables, not Japanese in another language) and the
/// submenu shows the four commands in that language.
fn t12_languages() {
    let _reset = ResetTouch;
    let mut failures = Vec::new();
    let _probe = buttons::Probe::new();
    let mut s = start(1200., 1000.);
    for language in Language::ALL {
        s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(language), cx));
        s.settle();
        let a = plain_paragraph(&s.document());
        s.click_text(FlowPos::new(a, 1));
        let button = open_list(&mut s, false);
        let col = column(&mut s, button);
        match first_line(&mut s, language, col) {
            None => failures.push(format!("{}: the list shows no line", language.code())),
            Some(first) => {
                if looks_like_key(&first.text) {
                    failures.push(format!("{}: the first line is a key: {:?}", language.code(), first.text));
                }
                if language == Language::Japanese && !plain(&first.text).contains("スタイルメニュー") {
                    failures.push(format!("ja: the first line is {:?}, not 「スタイルメニュー」", first.text));
                }
                if language != Language::Japanese && has_kana(&first.text) {
                    failures.push(format!("{}: the first line is Japanese: {:?}", language.code(), first.text));
                }
                if COMMANDS.iter().any(|id| is_line_of(&first, id)) {
                    failures.push(format!("{}: the first line is a command: {:?}", language.code(), first.text));
                }
            }
        }
        open_submenu(&mut s, language, col, Open::Click);
        let found: Vec<&str> = submenu(&mut s, language, col).into_iter().map(|(id, _)| id).collect();
        let probes = submenu_probes(col);
        let probe_ids: Vec<&str> = probes.iter().filter_map(|(p, _)| p.strip_prefix("menu-item-")).collect();
        if probe_ids != COMMANDS {
            failures.push(format!("{}: submenu probes are {probe_ids:?}", language.code()));
        }
        // On Windows DirectWrite, contextual/shaping scripts (Arabic, Devanagari, Thai) map ligated/joined glyphs to U+FFFD
        // in single-char glyph decoding (`ui_text_probe`); verify painted runs in each probe row + non-key/non-kana translations.
        let complex_script = matches!(language, Language::Arabic | Language::Hindi | Language::Thai);
        if complex_script {
            let shown = lines(&mut s, language);
            for (idx, &id) in COMMANDS.iter().enumerate() {
                if let Some((_, b)) = probes.get(idx) {
                    let row_lines: Vec<&Line> = shown
                        .iter()
                        .filter(|l| l.left >= f32::from(b.left()) - 2. && l.right <= f32::from(b.right()) + 2. && l.top >= f32::from(b.top()) - 2. && l.bottom <= f32::from(b.bottom()) + 2.)
                        .collect();
                    if row_lines.is_empty() {
                        failures.push(format!("{}: {id} painted no text inside probe {b:?}", language.code()));
                    }
                    for l in row_lines {
                        if looks_like_key(&l.text) || has_kana(&l.text) {
                            failures.push(format!("{}: {id} painted bad text {:?}", language.code(), l.text));
                        }
                    }
                }
                for w in words_of(id) {
                    if w.is_empty() || looks_like_key(&w) || has_kana(&w) {
                        failures.push(format!("{}: i18n word for {id} invalid: {w:?}", language.code()));
                    }
                }
            }
        } else if found != COMMANDS {
            failures.push(format!("{}: the submenu shows {found:?}", language.code()));
        }
        s.key("escape");
        s.key("escape");
        s.settle();
    }
    s.update(|_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(Language::Japanese), cx));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// T13 (pairs): every pair of the way it opens (5), light or dark, a wide or a narrow window: the submenu shows its four commands inside
/// the window, 文字スタイルの解除 last.
fn t13_pairs() {
    let _reset = ResetTouch;
    const PAIRS: [(Open, bool, f32); 10] = [
        (Open::Hover, false, 1200.),
        (Open::Hover, true, 720.),
        (Open::Click, false, 720.),
        (Open::Click, true, 1200.),
        (Open::Right, false, 1200.),
        (Open::Right, true, 720.),
        (Open::Enter, false, 720.),
        (Open::Enter, true, 1200.),
        (Open::Tap, false, 1200.),
        (Open::Tap, true, 720.),
    ];
    let height = 860.;
    for (how, dark, width) in PAIRS {
        let _probe = buttons::Probe::new();
        let touch = matches!(how, Open::Tap);
        crate::shell::settings::set(touch_mode::SETTING_KEY, if touch { Setting::Touch.value() } else { Setting::Auto.value() });
        let mut s = start(width, height);
        let appearance = if dark { WindowAppearance::Dark } else { WindowAppearance::Light };
        s.with_app(move |app| crate::shell::palette::follow(appearance, None, app));
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let at = format!("{how:?}, {}, {width}", if dark { "dark" } else { "light" });
        let button = open_list(&mut s, touch);
        let col = column(&mut s, button);
        open_submenu(&mut s, Language::Japanese, col, how);
        s.screenshot(&format!("t13-{how:?}-{}-{width}", if dark { "dark" } else { "light" }));
        assert_submenu(&mut s, Language::Japanese, col, &at);
        for (id, line) in submenu(&mut s, Language::Japanese, col) {
            assert!(line.left >= 0. && line.right <= width + 0.5 && line.bottom <= height + 0.5, "{at}: {id} is inside the window: {line:?}");
        }
        s.with_app(|app| crate::shell::palette::follow(WindowAppearance::Light, None, app));
    }
}

/// T14 (entrance: ︙): when the style list is folded into the row of ︙, the list opened from there starts with
/// 「スタイルメニュー」 and its submenu works.
fn t14_overflow() {
    let _probe = buttons::Probe::new();
    let _reset = ResetTouch;
    struct ResetLayout;
    impl Drop for ResetLayout {
        fn drop(&mut self) {
            crate::shell::toolbar_layout::reset("docx", "none");
        }
    }
    let _reset_layout = ResetLayout;
    // In a 560 px window, placing `style` at the end of the docx toolbar folds it into ︙ on every platform
    // while leaving enough room beside the list for the full submenu labels without ellipsis truncation.
    let mut keys = crate::shell::toolbar_layout::seen_default("docx", "none").expect("default docx toolbar keys");
    keys.retain(|k| k != "style");
    keys.push("style".to_string());
    crate::shell::toolbar_layout::save("docx", "none", &keys);
    let mut s = start(560., 860.);
    let id = style_button(&mut s);
    assert!(id[6..].parse::<usize>().is_ok_and(|n| n >= 1000), "at 560 px the style list is in the row of ︙ ({id})");
    let button = open_list(&mut s, false);
    let col = column(&mut s, button);
    let first = first_line(&mut s, Language::Japanese, col).expect("a line");
    assert!(plain(&first.text).contains("スタイルメニュー"), "from ︙: the first line is 「スタイルメニュー」: {first:?}");
    open_submenu(&mut s, Language::Japanese, col, Open::Click);
    s.screenshot("t14-overflow");
    assert_submenu(&mut s, Language::Japanese, col, "from ︙");
}
