// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #473 (macOS 27, 0.8.13): (1) with ページの色 > 黒 the text of the automatic colour stays black and cannot be read; the font colour's
//! 自動 says 自動（黒） even where the background is dark; (2) with 表示 > ダークモード（ページ） on a 原稿用紙 document, the half-width letters (直接入力, F10, the
//! consonant the romaji input shows while composing) are black, the Japanese (and F9's full-width letters) white.
//! Design: `tasks/doc/test-design/issue-473.md` (the numbers T1... are that document's). Written by the test designer, not the implementer: they read
//! the window's pixels (what the user sees), the saved XML and the PDF, not the code that picks the colour.
//!
//! "Readable" is WCAG 2.1 1.4.3 (text contrast 4.5:1) between a text pixel and the background under it. Two ways of counting the text's pixels:
//! - `ink`: the pixels of a line's box whose contrast with the box's commonest colour (the background) is at least 4.5:1 (for text that is in a file);
//! - `ink_gain`: the pixels of a line's box that changed by at least 4.5:1 between a picture before the text was put in and one after (typed or composed text;
//!   the 原稿用紙's grid lines and the shading are in both pictures, so they do not count). The caret is kept out: it is put in another paragraph for the
//!   pictures, or (while composing) the strip where it stands is not counted.
//! Each case is compared with the same case on the white page (`control`): the text must have at least half the readable pixels it has there.
use super::Scenario;
use crate::docx::ext::*;
use crate::shell::palette;
use ibis_doc_model::{Block, FlowPos, Rgb};

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue473_t4_explicit_colours_are_kept_on_a_black_page_colour", t4_explicit_colours as fn()),
        ("docx::issue473_t8_page_colour_and_dark_page_leave_the_text_formatting_alone", t8_untouched),
        ("docx::issue473_t13_dark_page_without_genko_every_input_is_readable", t13_dark_page_no_genko),
        ("docx::issue473_t1_black_page_colour_from_the_menu_makes_typed_auto_text_readable", t1_black_page_menu),
        ("docx::issue473_t2_every_page_colour_of_the_palette_keeps_auto_text_readable", t2_every_page_colour),
        ("docx::issue473_t3_auto_text_of_a_file_with_a_dark_page_colour_is_readable_and_after_save_and_reopen", t3_file_dark_page_colour),
        ("docx::issue473_t5_auto_text_on_paragraph_shading_follows_the_shading", t5_shading),
        ("docx::issue473_t7_undo_and_redo_of_the_page_colour", t7_undo_redo),
        ("docx::issue473_t9a_the_automatic_entries_do_not_say_black", t9a_auto_label),
        ("docx::issue473_t9b_choosing_automatic_makes_the_text_automatic", t9b_choose_automatic),
        ("docx::issue473_t10_genko_dark_page_half_width_and_composing_letters_are_readable", t10_genko_dark_page),
        ("docx::issue473_t11_genko_black_page_colour_every_input_is_readable", t11_genko_black_page_colour),
        ("docx::issue473_t12_vertical_genko_dark_page_half_width_letters_are_readable", t12_vertical_genko),
        ("docx::issue473_t14_table_cell_header_text_box_and_one_letter_on_a_black_page_colour", t14_parts),
        ("docx::issue473_t15_pdf_auto_text_with_and_without_the_page_colour_printed", t15_pdf),
        ("docx::issue473_t16_automatic_colour_is_saved_as_auto", t16_auto_saved_as_auto),
        ("docx::issue473_t17_automatic_colour_turns_where_word_turns_pdf", t17_boundary_pdf),
        ("docx::issue473_t18_automatic_colour_turns_where_word_turns_screen", t18_boundary_screen),
        ("docx::issue473_t19_every_item_kind_on_the_dark_page", t19_every_item_kind_on_the_dark_page),
        ("docx::issue473_t6_dark_page_still_makes_auto_text_light", t6_dark_page_regression),
    ]
}

/// WCAG 2.1 1.4.3: the contrast text needs.
const TEXT_CONTRAST: f64 = 4.5;

fn luminance(p: [u8; 3]) -> f64 {
    let c = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * c(p[0]) + 0.7152 * c(p[1]) + 0.0722 * c(p[2])
}

fn ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

/// A box in window points.
#[derive(Clone, Copy, Debug)]
struct Area {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

impl Area {
    fn holds(&self, x: f32, y: f32) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
}

/// The window's pixels and how many of them a point is.
struct Pic {
    w: u32,
    h: u32,
    k: f32,
    px: Vec<u8>,
}

fn pic(s: &mut Scenario) -> Pic {
    s.settle();
    let width = s.update(|_, w, _| f32::from(w.viewport_size().width));
    let (w, px) = s.picture();
    let h = (px.len() / 4) as u32 / w;
    Pic { w, h, k: w as f32 / width, px }
}

impl Pic {
    fn at(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.w + x) * 4) as usize;
        [self.px[i], self.px[i + 1], self.px[i + 2]]
    }

    /// The device pixels of `a` (and the point each is at) that are not in any of `skip`.
    fn pixels(&self, a: Area, skip: &[Area]) -> Vec<(u32, u32)> {
        let (x0, x1) = (((a.x0 * self.k).max(0.0)) as u32, ((a.x1 * self.k) as u32).min(self.w - 1));
        let (y0, y1) = (((a.y0 * self.k).max(0.0)) as u32, ((a.y1 * self.k) as u32).min(self.h - 1));
        let mut out = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = (x as f32 / self.k, y as f32 / self.k);
                if !skip.iter().any(|s| s.holds(px, py)) {
                    out.push((x, y));
                }
            }
        }
        out
    }

    fn commonest(&self, a: Area) -> [u8; 3] {
        let mut counts = std::collections::HashMap::new();
        for (x, y) in self.pixels(a, &[]) {
            *counts.entry(self.at(x, y)).or_insert(0usize) += 1;
        }
        counts.into_iter().max_by_key(|(_, n)| *n).map(|(c, _)| c).unwrap_or([255, 255, 255])
    }

    /// The pixels of `a` that stand out from its commonest colour by `min`, the background, and the most different pixel.
    fn ink(&self, a: Area, min: f64) -> (usize, [u8; 3], [u8; 3]) {
        let bg = self.commonest(a);
        let (mut n, mut most, mut best) = (0, bg, 1.0);
        for (x, y) in self.pixels(a, &[]) {
            let p = self.at(x, y);
            let r = ratio(p, bg);
            if r >= min {
                n += 1;
            }
            if r > best {
                (best, most) = (r, p);
            }
        }
        (n, bg, most)
    }
}

/// The pixels of `a` (not in `skip`) that changed by at least 4.5:1 from `before` to `after`, and the commonest colour of `after` there.
fn ink_gain(before: &Pic, after: &Pic, a: Area, skip: &[Area]) -> (usize, [u8; 3]) {
    let n = before.pixels(a, skip).into_iter().filter(|(x, y)| ratio(before.at(*x, *y), after.at(*x, *y)) >= TEXT_CONTRAST).count();
    (n, after.commonest(a))
}

fn app_appearance(s: &mut Scenario, dark: bool) {
    let a = if dark { gpui_kit::WindowAppearance::Dark } else { gpui_kit::WindowAppearance::Light };
    s.with_app(|app| palette::follow(a, None, app));
}

fn dark_page(s: &mut Scenario, want: bool) {
    if s.with(|e, _| e.resources.dark_page) != want {
        s.menu("docx.view.dark-page");
    }
    assert_eq!(s.with(|e, _| e.resources.dark_page), want);
}

/// The background a case is drawn on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ground {
    /// No page colour, the dark page off (the control).
    White,
    /// 表示 > ダークモード（ページ）.
    DarkPage,
    /// 表示形式 > ページ > ページの色 > 黒 (the palette's item).
    BlackPageColour,
}

fn ground(s: &mut Scenario, g: Ground) {
    match g {
        Ground::White => dark_page(s, false),
        Ground::DarkPage => dark_page(s, true),
        Ground::BlackPageColour => {
            dark_page(s, false);
            s.menu("docx.page.color.black");
            assert_eq!(s.with(|e, _| e.flow().unwrap().page_color), Some(Rgb(0x000000)), "the menu set the page colour");
        }
    }
}

fn body_paragraphs(s: &mut Scenario) -> Vec<u32> {
    s.with(|e, _| e.flow().unwrap().body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).collect())
}

/// The box of the line `pos` is on, in window points, and where the caret at `pos` is: (box, caret strip). `vertical`: a 縦書き line (the box goes down the column).
fn line_area(s: &mut Scenario, pos: FlowPos, vertical: bool) -> (Area, Area) {
    s.with(|e, _| {
        let (page, x, y, h) = e.caret_box(&e.flow_lines(), pos).expect("laid out");
        let (o, k) = e.page_origin(page).expect("placed");
        let (ox, oy) = (f32::from(o.x), f32::from(o.y));
        if vertical {
            // The caret is the bar across the column at y; the column is x .. x + h.
            let line = Area { x0: ox + (x - 3.0) * k, x1: ox + (x + h + 3.0) * k, y0: oy + (y - 3.0) * k, y1: oy + (y + 240.0) * k };
            (line, Area { x0: line.x0, x1: line.x1, y0: oy + (y - 2.0) * k, y1: oy + (y + 2.0) * k })
        } else {
            let line = Area { x0: ox + (x - 3.0) * k, x1: ox + (x + 240.0) * k, y0: oy + y * k, y1: oy + (y + h) * k };
            (line, Area { x0: ox + (x - 2.0) * k, x1: ox + (x + 2.0) * k, y0: line.y0, y1: line.y1 })
        }
    })
}

/// How a case puts its text in.
#[derive(Clone, Copy, Debug)]
enum Input {
    /// 直接入力 (the input method off): the keys, committed.
    Typed(&'static str),
    /// The input method commits `commit` after showing `composing`.
    Committed(&'static str, &'static str),
    /// The input method shows `composing` and keeps it (not committed): the romaji consonant ("k"), F10's half-width ("abc"), F9's full-width, kana.
    Composing(&'static str),
}

/// The six inputs of the report: 直接入力 and F10's half-width committed, the consonant composing, F10 composing, F9 composing, kana composing, Japanese committed.
const REPORT_INPUTS: [(&str, Input); 7] = [
    ("half-width typed (直接入力)", Input::Typed("abc")),
    ("half-width committed (F10)", Input::Committed("abc", "abc")),
    ("consonant composing (k)", Input::Composing("k")),
    ("half-width composing (F10)", Input::Composing("abc")),
    ("full-width composing (F9)", Input::Composing("ａｂｃ")),
    ("kana composing", Input::Composing("かな")),
    ("Japanese committed", Input::Committed("にほんご", "日本語")),
];

/// A document to put the text in: `open` it (None: a new document), on `g`, in the light or dark app; the text goes into a new empty first paragraph
/// (an Enter at the very start), so its line has nothing else on it. Returns the readable pixels the text added and the background.
fn put_text(open: Option<&str>, g: Ground, app_dark: bool, input: Input, vertical: bool) -> (usize, [u8; 3]) {
    let mut s = match open {
        Some(path) => Scenario::open(path),
        None => {
            let mut s = Scenario::start_view();
            s.menu("file.new.document");
            s
        }
    };
    // Wide enough for a landscape vertical-writing page's right-most first column to stay in view at 96 px/in (#431).
    s.size(if vertical { 1700. } else { 1200. }, if vertical { 1000. } else { 900. });
    app_appearance(&mut s, app_dark);
    ground(&mut s, g);
    let first = body_paragraphs(&mut s)[0];
    s.update(|e, _, cx| e.set_caret(FlowPos::new(first, 0), false, cx));
    s.key("enter");
    let ids = body_paragraphs(&mut s);
    let (empty, next) = (ids[0], ids[1]);
    let (area, caret_start) = line_area(&mut s, FlowPos::new(empty, 0), vertical);
    match input {
        Input::Typed(_) | Input::Committed(..) => {
            // The caret is in the next paragraph for both pictures.
            s.update(|e, _, cx| e.set_caret(FlowPos::new(next, 0), false, cx));
            let before = pic(&mut s);
            s.update(|e, _, cx| e.set_caret(FlowPos::new(empty, 0), false, cx));
            match input {
                Input::Typed(t) => s.type_text(t),
                Input::Committed(c, t) => s.ime(c, t),
                Input::Composing(_) => unreachable!(),
            }
            s.update(|e, _, cx| e.set_caret(FlowPos::new(next, 0), false, cx));
            let after = pic(&mut s);
            ink_gain(&before, &after, area, &[])
        }
        Input::Composing(c) => {
            s.update(|e, _, cx| e.set_caret(FlowPos::new(empty, 0), false, cx));
            let before = pic(&mut s);
            let last = s.ime_ask_before_paint(c).expect("the input method gets the composing text's place");
            let (lx, ly) = (f32::from(last.origin.x + last.size.width), f32::from(last.origin.y + last.size.height));
            // Where the caret stands after the composing text: the strip at the end of its last character.
            let caret_end = if vertical { Area { x0: area.x0, x1: area.x1, y0: ly - 2.0, y1: ly + 2.0 } } else { Area { x0: lx - 2.0, x1: lx + 2.0, y0: area.y0, y1: area.y1 } };
            let after = pic(&mut s);
            ink_gain(&before, &after, area, &[caret_start, caret_end])
        }
    }
}

/// Compares each case with the same input on the white page: at least half the readable pixels (and some there at all).
fn readable_like_control(label: &str, n: usize, control: usize, bg: [u8; 3], failures: &mut Vec<String>) {
    assert!(control >= 8, "{label}: the control (the white page) has {control} readable pixels: the measuring is broken");
    if n * 2 < control {
        failures.push(format!("{label}: {n} readable pixels (the white page has {control}); background {bg:?}"));
    }
}

fn report(what: &str, failures: Vec<String>) {
    assert!(failures.is_empty(), "{what}: the text cannot be read in {} case(s):\n{}", failures.len(), failures.join("\n"));
}

/// T1 (R1): a new document, ページの色 > 黒 from the menu, text typed (Latin, 直接入力) and Japanese committed, in the light and the dark app (the report).
fn t1_black_page_menu() {
    let mut f = Vec::new();
    for app_dark in [false, true] {
        for (name, input) in [("Latin typed", Input::Typed("Auto ABC")), ("Japanese committed", Input::Committed("にほんご", "日本語"))] {
            let (control, _) = put_text(None, Ground::White, app_dark, input, false);
            let (n, bg) = put_text(None, Ground::BlackPageColour, app_dark, input, false);
            readable_like_control(&format!("T1 {name}, dark app {app_dark}"), n, control, bg, &mut f);
        }
    }
    report("T1", f);
}

/// T2 (R2): every colour of ページの色's palette (and なし): the typed automatic text is readable (4.5:1; red 3:1, see the design), and on the light
/// colours it stays dark (darker than the page).
fn t2_every_page_colour() {
    let ids = [
        ("docx.page.color.none", 0xffffffu32),
        ("docx.page.color.light-yellow", 0xfff2cc),
        ("docx.page.color.light-blue", 0xddebf7),
        ("docx.page.color.light-green", 0xe2efda),
        ("docx.page.color.light-gray", 0xf2f2f2),
        ("docx.page.color.light-orange", 0xfce4d6),
        ("docx.page.color.yellow", 0xffff00),
        ("docx.page.color.green", 0x00ff00),
        ("docx.page.color.cyan", 0x00ffff),
        ("docx.page.color.blue", 0x0000ff),
        ("docx.page.color.red", 0xff0000),
        ("docx.page.color.black", 0x000000),
    ];
    let mut f = Vec::new();
    for (id, colour) in ids {
        let mut s = Scenario::start_view();
        s.menu("file.new.document");
        s.size(1200., 900.);
        s.menu(id);
        let first = body_paragraphs(&mut s)[0];
        s.update(|e, _, cx| e.set_caret(FlowPos::new(first, 0), false, cx));
        s.type_text("Auto ABC");
        s.key("enter");
        let (area, _) = line_area(&mut s, FlowPos::new(first, 0), false);
        let (_, bg, most) = pic(&mut s).ink(area, TEXT_CONTRAST);
        let need = if colour == 0xff0000 { 3.0 } else { TEXT_CONTRAST };
        let r = ratio(most, bg);
        if ratio(bg, rgb(colour)) > 1.1 {
            f.push(format!("{id}: the page is drawn {bg:?}, not the colour {colour:06x}"));
        }
        if r < need {
            f.push(format!("{id}: contrast {r:.2}:1 (text {most:?} on {bg:?})"));
        }
        if luminance(rgb(colour)) > 0.5 && luminance(most) > luminance(bg) {
            f.push(format!("{id}: on a light page the automatic text is not dark ({most:?} on {bg:?})"));
        }
    }
    report("T2", f);
}

/// The readable pixels of body paragraph `index` of `path` (its own line), with the dark page on or off; the background and the most different pixel.
fn paragraph_ink(s: &mut Scenario, index: usize) -> (usize, [u8; 3], [u8; 3]) {
    let id = body_paragraphs(s)[index];
    let (area, _) = line_area(s, FlowPos::new(id, 0), false);
    // The caret goes to the last paragraph, out of the line.
    let last = *body_paragraphs(s).last().unwrap();
    s.update(|e, _, cx| e.set_caret(FlowPos::new(last, 0), false, cx));
    pic(s).ink(area, TEXT_CONTRAST)
}

fn open(path: &str) -> Scenario {
    let mut s = Scenario::open(path);
    s.size(1200., 1000.);
    s
}

/// T3 (R3): a file with a dark page colour (black, dark blue): its automatic Latin and Japanese text is readable, and again after saving and opening the saved file.
fn t3_file_dark_page_colour() {
    let mut f = Vec::new();
    let mut c = open("test/editing/issue473/page-none.docx");
    let control = [paragraph_ink(&mut c, 0).0, paragraph_ink(&mut c, 1).0];
    drop(c);
    for name in ["black", "dark-blue"] {
        let mut s = open(&format!("test/editing/issue473/page-{name}.docx"));
        for (i, what) in [(0, "Latin"), (1, "Japanese")] {
            let (n, bg, _) = paragraph_ink(&mut s, i);
            readable_like_control(&format!("T3 page {name}, {what}"), n, control[i], bg, &mut f);
        }
        let saved = s.save_as(&format!("issue473-{name}.docx"));
        drop(s);
        let mut r = open(saved.to_str().unwrap());
        for (i, what) in [(0, "Latin"), (1, "Japanese")] {
            let (n, bg, _) = paragraph_ink(&mut r, i);
            readable_like_control(&format!("T3 page {name}, {what}, saved and opened again"), n, control[i], bg, &mut f);
        }
    }
    report("T3", f);
}

/// T4 (R4): the colours the text was given are not changed by the page colour: explicit red stays red, explicit black stays black (Word's 自動 is the
/// only colour that follows the background), on the black page colour as on the white page.
fn t4_explicit_colours() {
    let mut f = Vec::new();
    for name in ["none", "black"] {
        let mut s = open(&format!("test/editing/issue473/page-{name}.docx"));
        // Paragraph 4: explicit red.
        let id = body_paragraphs(&mut s)[3];
        let (area, _) = line_area(&mut s, FlowPos::new(id, 0), false);
        let p = pic(&mut s);
        let red = p.pixels(area, &[]).into_iter().map(|(x, y)| p.at(x, y)).filter(|c| c[0] >= 200 && c[1] <= 60 && c[2] <= 60).count();
        if red < 20 {
            f.push(format!("page {name}: the explicit red text has {red} red pixels"));
        }
        // Paragraph 3: explicit black is kept as it is in the document (the model's colour).
        let kept = s.with(|e, _| {
            let d = e.flow().unwrap();
            d.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p) } else { None }).nth(2).unwrap().runs.iter().all(|r| r.style.color == Rgb(0))
        });
        if !kept {
            f.push(format!("page {name}: the explicit black text's colour changed in the document"));
        }
    }
    report("T4", f);
}

/// T5 (R5): automatic text on a paragraph's shading follows the shading, whatever the page colour: dark on the light shading (FFFF99), readable on the
/// dark shading (1F1F1F); on the white page, the black page colour and the dark page.
fn t5_shading() {
    let mut f = Vec::new();
    for (name, dark) in [("none", false), ("black", false), ("none", true)] {
        let mut s = open(&format!("test/editing/issue473/page-{name}.docx"));
        dark_page(&mut s, dark);
        let (_, bg, most) = paragraph_ink(&mut s, 4);
        if ratio(most, bg) < TEXT_CONTRAST || luminance(most) > luminance(bg) {
            f.push(format!("page {name}, dark page {dark}, light shading: text {most:?} on {bg:?} (should be dark and 4.5:1)"));
        }
        let (_, bg, most) = paragraph_ink(&mut s, 5);
        if ratio(most, bg) < TEXT_CONTRAST {
            f.push(format!("page {name}, dark page {dark}, dark shading: contrast {:.2}:1 (text {most:?} on {bg:?})", ratio(most, bg)));
        }
    }
    report("T5", f);
}

/// T6 (R6, no regression): 表示 > ダークモード（ページ） still makes automatic text readable, on a new document and on the black page colour file.
fn t6_dark_page_regression() {
    let mut f = Vec::new();
    for app_dark in [false, true] {
        let (control, _) = put_text(None, Ground::White, app_dark, Input::Typed("Auto ABC"), false);
        let (n, bg) = put_text(None, Ground::DarkPage, app_dark, Input::Typed("Auto ABC"), false);
        readable_like_control(&format!("T6 new document, dark app {app_dark}"), n, control, bg, &mut f);
    }
    let mut c = open("test/editing/issue473/page-none.docx");
    let control = paragraph_ink(&mut c, 0).0;
    drop(c);
    let mut s = open("test/editing/issue473/page-black.docx");
    dark_page(&mut s, true);
    let (n, bg, _) = paragraph_ink(&mut s, 0);
    readable_like_control("T6 black page colour file with the dark page", n, control, bg, &mut f);
    report("T6", f);
}

/// T7 (R7): typed text, then ページの色 > 黒; 元に戻す gives the white page with the text dark and readable; やり直し the black page with it readable.
fn t7_undo_redo() {
    let mut f = Vec::new();
    let mut s = Scenario::start_view();
    s.menu("file.new.document");
    s.size(1200., 900.);
    let first = body_paragraphs(&mut s)[0];
    s.update(|e, _, cx| e.set_caret(FlowPos::new(first, 0), false, cx));
    s.type_text("Auto ABC");
    s.key("enter");
    let (area, _) = line_area(&mut s, FlowPos::new(first, 0), false);
    let (control, _, _) = pic(&mut s).ink(area, TEXT_CONTRAST);
    s.menu("docx.page.color.black");
    for (step, key, black) in [("set", None, true), ("undone", Some("edit.undo"), false), ("redone", Some("edit.redo"), true)] {
        if let Some(k) = key {
            s.menu(k);
        }
        assert_eq!(s.with(|e, _| e.flow().unwrap().page_color), if black { Some(Rgb(0)) } else { None }, "{step}: the page colour");
        let (n, bg, most) = pic(&mut s).ink(area, TEXT_CONTRAST);
        readable_like_control(&format!("T7 {step}"), n, control, bg, &mut f);
        if !black && luminance(most) > luminance(bg) {
            f.push(format!("T7 {step}: on the white page the text is not dark ({most:?} on {bg:?})"));
        }
    }
    report("T7", f);
}

/// The saved `word/document.xml` of `s`.
fn saved_xml(s: &mut Scenario, name: &str) -> String {
    let path = s.save_as(name);
    let bytes = std::fs::read(&path).unwrap();
    let zip = ibis_formats::zip::Archive::new(&bytes).unwrap();
    String::from_utf8(zip.read("word/document.xml").unwrap().unwrap()).unwrap()
}

/// The `<w:r>…</w:r>` of the saved XML (what the text is and how it is formatted), without the page's background.
fn runs_of(xml: &str) -> Vec<String> {
    xml.split("<w:r>").skip(1).chain(xml.split("<w:r ").skip(1)).map(|r| r.split("</w:r>").next().unwrap_or("").to_string()).collect()
}

/// T8 (R8, the settings that were not touched): setting the page colour and turning the dark page on and off change nothing of the text: the runs'
/// colours in the document and the runs written to the file are as they were (the page colour is the page's `w:background`, not the text's colour).
fn t8_untouched() {
    let mut f = Vec::new();
    let mut s = open("test/editing/issue473/page-none.docx");
    let colours = |s: &mut Scenario| s.with(|e, _| e.flow().unwrap().body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.runs.iter().map(|r| (r.style.color, r.style.highlight, r.style.size)).collect::<Vec<_>>()) } else { None }).collect::<Vec<_>>());
    let before_model = colours(&mut s);
    let before_xml = runs_of(&saved_xml(&mut s, "t8-before.docx"));
    s.menu("docx.page.color.black");
    dark_page(&mut s, true);
    dark_page(&mut s, false);
    if colours(&mut s) != before_model {
        f.push("the runs' colours in the document changed with the page colour or the dark page".to_string());
    }
    let after = saved_xml(&mut s, "t8-after.docx");
    if runs_of(&after) != before_xml {
        f.push(format!("the runs written to the file changed:\nbefore {before_xml:?}\nafter {:?}", runs_of(&after)));
    }
    if !after.contains("<w:background") {
        f.push("the page colour is not written (w:background)".to_string());
    }
    report("T8", f);
}

/// T9a (R9): the font colour's automatic entries (the toolbar's palette and 表示形式 > 文字 > 色) say 自動 (Word: 自動 / Automatic), not 自動（黒）: the automatic
/// colour is white on a dark background.
fn t9a_auto_label() {
    let mut f = Vec::new();
    let mut s = open("test/editing/issue473/page-black.docx");
    // The toolbar's 文字の色 (its palette's 自動) and 表示形式 > 文字 > 色 (the menus).
    let toolbar = match s.toolbar_part("text-color") {
        Some(crate::shell::chrome::ToolItem::Button(b)) => b.menu.unwrap_or_default(),
        _ => panic!("no toolbar button text-color"),
    };
    for id in ["docx.color.black", "docx.format.text.color.black"] {
        let label = match crate::shell::scenario::find_item(&toolbar, id) {
            Some(i) => Some(i.label.to_string()),
            None => s.with(|e, _| e.menus().find_mut(id).map(|i| i.label.to_string())),
        };
        match label {
            None => f.push(format!("{id}: no such item")),
            Some(l) if l.contains('黒') || l.to_lowercase().contains("black") => f.push(format!("{id}: \"{l}\"")),
            _ => {}
        }
    }
    assert!(f.is_empty(), "T9a: the automatic entry says black:\n{}", f.join("\n"));
}

/// T9b (R9): explicit red text on the black page colour, selected, then 自動 from each entry: the text is readable on the black page and is written as
/// automatic (no `w:color` of 000000 or FF0000 on it).
fn t9b_choose_automatic() {
    let mut f = Vec::new();
    let mut c = open("test/editing/issue473/page-none.docx");
    // The black paragraph beside it, of like letters: red on white is 4.0:1, under what counts as readable here, so the red one has nothing to count.
    let control = paragraph_ink(&mut c, 2).0;
    drop(c);
    for id in ["docx.color.black", "docx.format.text.color.black"] {
        let mut s = open("test/editing/issue473/page-black.docx");
        let red = body_paragraphs(&mut s)[3];
        s.update(|e, _, cx| e.set_caret(FlowPos::new(red, 0), false, cx));
        s.key("shift-end");
        if id == "docx.color.black" {
            s.toolbar_menu("text-color", id);
        } else {
            s.menu(id);
        }
        let (n, bg, _) = paragraph_ink(&mut s, 3);
        readable_like_control(&format!("T9b {id}"), n, control, bg, &mut f);
        let xml = saved_xml(&mut s, &format!("t9b-{}.docx", id.replace('.', "-")));
        let run = runs_of(&xml).into_iter().find(|r| r.contains("Explicit red")).unwrap_or_default();
        if run.contains("w:val=\"000000\"") || run.contains("w:val=\"FF0000\"") {
            f.push(format!("T9b {id}: written as {run}"));
        }
    }
    report("T9b", f);
}

/// The Word-made 原稿用紙 (マス目付き, 20 × 20, 横書き).
const GENKO: &str = "test/editing/genko-word-default.docx";

fn genko_cases(what: &str, path: &str, g: Ground, vertical: bool, inputs: &[(&str, Input)]) {
    let mut f = Vec::new();
    for (name, input) in inputs {
        let (control, _) = put_text(Some(path), Ground::White, false, *input, vertical);
        let (n, bg) = put_text(Some(path), g, false, *input, vertical);
        readable_like_control(&format!("{what} {name}"), n, control, bg, &mut f);
    }
    report(what, f);
}

/// T10 (R10, the report's second point): 原稿用紙 with the dark page: every input of the report is readable.
fn t10_genko_dark_page() {
    genko_cases("T10 genko, dark page:", GENKO, Ground::DarkPage, false, &REPORT_INPUTS);
}

/// T11 (R1 × R10): 原稿用紙 with ページの色 > 黒: every input is readable.
fn t11_genko_black_page_colour() {
    genko_cases("T11 genko, black page colour:", GENKO, Ground::BlackPageColour, false, &REPORT_INPUTS);
}

/// T12 (R10): 縦書き 原稿用紙 (Word's .doc) with the dark page: the half-width letters (turned in the column) and the consonant, and Japanese.
fn t12_vertical_genko() {
    genko_cases(
        "T12 vertical genko, dark page:",
        "test/editing/genko-vertical.doc",
        Ground::DarkPage,
        true,
        &[REPORT_INPUTS[0], REPORT_INPUTS[2], REPORT_INPUTS[3], REPORT_INPUTS[6]],
    );
}

/// T13 (R6 × the inputs, no regression): no 原稿用紙, the dark page: every input is readable (the report says this is so).
fn t13_dark_page_no_genko() {
    let mut f = Vec::new();
    for (name, input) in REPORT_INPUTS {
        let (control, _) = put_text(None, Ground::White, false, input, false);
        let (n, bg) = put_text(None, Ground::DarkPage, false, input, false);
        readable_like_control(&format!("T13 {name}"), n, control, bg, &mut f);
    }
    report("T13", f);
}

/// T14 (R11, edges and other places): on the black page colour, automatic text in a table cell without shading, in the header, in a text box without a
/// fill, and a single letter typed.
fn t14_parts() {
    let mut f = Vec::new();
    // The table cell: the first paragraph of the first cell.
    let cell = |s: &mut Scenario| {
        let id = s.with(|e, _| e.flow().unwrap().body.iter().find_map(|b| if let Block::Table(t) = b { t.rows[0].cells[0].blocks.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }) } else { None })).unwrap();
        let (area, _) = line_area(s, FlowPos::new(id, 0), false);
        let last = *body_paragraphs(s).last().unwrap();
        s.update(|e, _, cx| e.set_caret(FlowPos::new(last, 0), false, cx));
        // Inside the cell's borders.
        pic(s).ink(Area { x0: area.x0 + 4.0, ..area }, TEXT_CONTRAST)
    };
    // The header: the band of the page from 35 pt to 75 pt (the header is at 42.5 pt, 24 pt text), across the text's width. The header is drawn
    // dimmed while the body is edited (as Word does), so it is counted at 2:1 and compared with the white page.
    let header = |s: &mut Scenario| {
        let (o, k) = s.with(|e, _| e.page_origin(0).expect("the first page"));
        let (ox, oy) = (f32::from(o.x), f32::from(o.y));
        pic(s).ink(Area { x0: ox + 80.0 * k, x1: ox + 320.0 * k, y0: oy + 35.0 * k, y1: oy + 75.0 * k }, 2.0)
    };
    let mut c = open("test/editing/issue473/parts-none.docx");
    let (cell0, header0) = (cell(&mut c).0, header(&mut c).0);
    drop(c);
    let mut s = open("test/editing/issue473/parts-black.docx");
    let (n, bg, _) = cell(&mut s);
    readable_like_control("T14 table cell", n, cell0, bg, &mut f);
    let (n, bg, _) = header(&mut s);
    readable_like_control("T14 header", n, header0, bg, &mut f);
    drop(s);
    // A text box without a fill, text typed in it.
    let text_box = |g: Ground| {
        let mut s = Scenario::start_view();
        s.menu("file.new.document");
        s.size(1200., 900.);
        ground(&mut s, g);
        s.menu("insert.text-box");
        {
            use crate::docx::scenarios::DocSteps as _;
            s.place_armed_here();
        }
        assert!(s.with(|e, _| e.doc_state().unwrap().box_edit.is_some()), "the caret is in the text box");
        let (area, caret) = s.with(|e, _| {
            let edit = e.doc_state().unwrap().box_edit.as_ref().unwrap();
            let (page, (x, y, w, _), _) = e.floating_text_box_frame_of(edit.at).unwrap();
            let (o, k) = e.page_origin(page).unwrap();
            let area = Area { x0: f32::from(o.x) + (x + 4.0) * k, x1: f32::from(o.x) + (x + w - 4.0) * k, y0: f32::from(o.y) + (y + 4.0) * k, y1: f32::from(o.y) + (y + 22.0) * k };
            (area, Area { x1: f32::from(o.x) + (x + 9.5) * k, ..area })
        });
        // The caret is at the start of the box's line in both pictures (Home after the typing); that strip (the box's inset, 7.2 pt) is not counted.
        let before = pic(&mut s);
        s.type_text("Box");
        s.key("home");
        let after = pic(&mut s);
        ink_gain(&before, &after, area, &[caret])
    };
    let (box0, _) = text_box(Ground::White);
    let (n, bg) = text_box(Ground::BlackPageColour);
    readable_like_control("T14 text box without fill", n, box0, bg, &mut f);
    // One letter.
    let (one0, _) = put_text(None, Ground::White, false, Input::Typed("a"), false);
    let (n, bg) = put_text(None, Ground::BlackPageColour, false, Input::Typed("a"), false);
    readable_like_control("T14 one letter", n, one0, bg, &mut f);
    report("T14", f);
}

/// The colours of the glyphs of `needle` in an exported PDF page, and the page's background: the last (topmost) fill that covers nearly the whole page (the
/// writer paints the paper white first, a hair bigger, then the page colour over it), else white. The writer's glyphs come back as filled outlines; one
/// belongs to the word when at least 80 % of its bounds is in the word's box (the boxes are a whole em tall, so the line above, 11.5 pt up in
/// auto-boundary.docx, reaches into the box with the feet of its letters only). A glyph run (if any) belongs when its middle is in the box.
fn pdf_glyph_colours(pdf: &[u8], needle: &str) -> (Vec<[u8; 3]>, [u8; 3]) {
    use ibis_office_pdf::ibis_pdf::{DisplayCmd, PdfContainer, PdfRect};
    let mut container = PdfContainer::from_bytes(pdf.to_vec()).expect("a PDF");
    let scene = ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, 0).expect("the first page");
    let want: Vec<char> = needle.chars().filter(|c| !c.is_whitespace()).collect();
    let chars: Vec<_> = scene.text_index.chars.iter().filter(|c| !c.ch.is_whitespace()).collect();
    let at = (0..=chars.len().saturating_sub(want.len())).find(|&i| chars[i..i + want.len()].iter().map(|c| c.ch).eq(want.iter().copied())).unwrap_or_else(|| panic!("{needle} is in the PDF"));
    let norm = |r: &PdfRect| PdfRect { x0: r.x0.min(r.x1), y0: r.y0.min(r.y1), x1: r.x0.max(r.x1), y1: r.y0.max(r.y1) };
    let word = chars[at..at + want.len()].iter().fold(norm(&chars[at].rect_pt), |a, c| {
        let r = norm(&c.rect_pt);
        PdfRect { x0: a.x0.min(r.x0), y0: a.y0.min(r.y0), x1: a.x1.max(r.x1), y1: a.y1.max(r.y1) }
    });
    let (mut colours, mut fills) = (Vec::new(), Vec::new());
    // The part of `r` inside the word's box, as a share of `r`.
    let inside = |r: &PdfRect| {
        let w = (r.x1.min(word.x1) - r.x0.max(word.x0)).max(0.0);
        let h = (r.y1.min(word.y1) - r.y0.max(word.y0)).max(0.0);
        let a = r.width() * r.height();
        if a > 0.0 { w * h / a } else { 0.0 }
    };
    for cmd in &scene.display_list {
        match cmd {
            DisplayCmd::DrawRect { rect, fill_rgba: Some(c) } | DisplayCmd::DrawPath { bounds: rect, fill_rgba: Some(c), .. } => {
                let r = norm(rect);
                let area = r.width() * r.height();
                fills.push((area, [c[0], c[1], c[2]]));
                if area < 150.0 && r.width() < 20.0 && inside(&r) >= 0.8 {
                    colours.push([c[0], c[1], c[2]]);
                }
            }
            DisplayCmd::DrawGlyphRun { origin: (x, y), font_size, rgba, .. } | DisplayCmd::DrawStyledGlyphRun { origin: (x, y), font_size, rgba, .. } => {
                let (mx, my) = (*x + *font_size * 0.25, *y - *font_size * 0.3);
                if mx > word.x0 && mx < word.x1 && my > word.y0 && my < word.y1 {
                    colours.push([rgba[0], rgba[1], rgba[2]]);
                }
            }
            _ => {}
        }
    }
    let most = fills.iter().map(|(a, _)| *a).fold(0.0f32, f32::max);
    let paper = fills.iter().rev().find(|(a, _)| *a >= most * 0.95).map_or([255, 255, 255], |(_, c)| *c);
    (colours, paper)
}

/// T15 (R12): PDF of the black page colour file: with the page colour printed (背景の色とイメージを印刷する) the automatic text is readable on it; without,
/// the paper is white and the automatic text black. Explicit red is red in both.
fn t15_pdf() {
    use crate::export::{Format, Options, export};
    let bytes = std::fs::read(crate::shell::scenario::repo_root().join("test/editing/issue473/page-black.docx")).expect("the document");
    let mut f = Vec::new();
    for backgrounds in [true, false] {
        let presentation = ibis_formats::read(&bytes).expect("read");
        let name = format!("issue473-{}", if backgrounds { "bg" } else { "nobg" });
        let out_dir = crate::test_support::private_dir(&name);
        let options = Options {
            format: Format::Pdf,
            out_dir: out_dir.clone(),
            name: name.clone(),
            width: 1920,
            dpi: 0,
            slides: Vec::new(),
            layout: false,
            file_name: Some(format!("{name}.docx")),
            print_backgrounds: backgrounds,
            print_hidden_text: false,
            print_markup: true,
            markup_view: Default::default(),
            color: Default::default(),
            handout: None,
            frame: false,
            handout_landscape: false,
            paper: None,
            fit_paper: true,
            notes_pages: false,
            outline_pages: false,
            notes_source: None,
            pdfa: None,
            handout_marks: Default::default(),
        };
        export(presentation, &options).expect("export PDF");
        let pdf = std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("the PDF");
        // The Japanese is written as CIDs the PDF reader does not map back to characters: the Latin paragraph is checked here, the Japanese on the screen (T3).
        for needle in ["AutoLatinABC"] {
            let (colours, paper) = pdf_glyph_colours(&pdf, needle);
            let want_paper = if backgrounds { [0, 0, 0] } else { [255, 255, 255] };
            if ratio(paper, want_paper) > 1.1 {
                f.push(format!("backgrounds {backgrounds}: the paper is {paper:?}"));
            }
            match colours.iter().map(|c| ratio(*c, paper)).reduce(f64::min) {
                None => f.push(format!("backgrounds {backgrounds}, {needle}: no glyph found")),
                Some(r) if r < TEXT_CONTRAST => f.push(format!("backgrounds {backgrounds}, {needle}: contrast {r:.2}:1 ({colours:?} on {paper:?})")),
                _ => {}
            }
        }
        let (red, _) = pdf_glyph_colours(&pdf, "Explicitred");
        if red.is_empty() || !red.iter().all(|c| c[0] >= 200 && c[1] <= 60 && c[2] <= 60) {
            f.push(format!("backgrounds {backgrounds}: the explicit red is {red:?}"));
        }
    }
    report("T15", f);
}

/// T16 (R13): the automatic colour is written as automatic: a run read with `w:color="auto"` is saved with `w:color="auto"` (not 000000), a run with no
/// colour is saved with none or "auto", and text typed in a new document on the black page colour is not saved as 000000; also after an edit in the run.
fn t16_auto_saved_as_auto() {
    let mut f = Vec::new();
    let mut s = open("test/editing/issue473/page-black.docx");
    // An edit in the marked run and in the plain one, so they are written again from the document.
    for (index, at) in [(6usize, 4usize), (0, 4)] {
        let id = body_paragraphs(&mut s)[index];
        s.update(|e, _, cx| e.set_caret(FlowPos::new(id, at), false, cx));
        s.type_text("x");
    }
    let xml = saved_xml(&mut s, "t16-file.docx");
    let runs = runs_of(&xml);
    let marked: Vec<_> = runs.iter().filter(|r| r.contains("Auto") && r.contains("marked")).collect();
    if marked.is_empty() || !marked.iter().all(|r| r.contains("w:color w:val=\"auto\"")) {
        f.push(format!("the w:color auto run is written as {marked:?}"));
    }
    for r in runs.iter().filter(|r| r.contains("Auto") && !r.contains("marked") && !r.contains("shd")) {
        if r.contains("w:val=\"000000\"") {
            f.push(format!("an automatic run is written black: {r}"));
        }
    }
    drop(s);
    let mut n = Scenario::start_view();
    n.menu("file.new.document");
    n.menu("docx.page.color.black");
    n.type_text("Typed");
    let xml = saved_xml(&mut n, "t16-new.docx");
    if let Some(r) = runs_of(&xml).into_iter().find(|r| r.contains("Typed")) {
        if r.contains("w:val=\"000000\"") {
            f.push(format!("typed text is written black: {r}"));
        }
    } else {
        f.push("the typed text is not in the file".to_string());
    }
    assert!(f.is_empty(), "T16:\n{}", f.join("\n"));
}

/// The PDF ibisOffice writes of `path` (背景の色とイメージを印刷する: `backgrounds`).
fn export_pdf(path: &str, name: &str, backgrounds: bool) -> Vec<u8> {
    use crate::export::{Format, Options, export};
    let presentation = ibis_formats::read(&std::fs::read(crate::shell::scenario::repo_root().join(path)).expect("the document")).expect("read");
    let out_dir = crate::test_support::private_dir(name);
    let options = Options {
        format: Format::Pdf,
        out_dir: out_dir.clone(),
        name: name.to_string(),
        width: 1920,
        dpi: 0,
        slides: Vec::new(),
        layout: false,
        file_name: Some(format!("{name}.docx")),
        print_backgrounds: backgrounds,
        print_hidden_text: false,
        print_markup: true,
        markup_view: Default::default(),
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(),
    };
    export(presentation, &options).expect("export PDF");
    std::fs::read(out_dir.join(format!("{name}.pdf"))).expect("the PDF")
}

/// What Word draws each paragraph of `auto-boundary.docx` in (its PDF, measured 2026-12-20): `true` white, `false` black. Word's rule: black where the Rec. 601
/// luma (0.299 R + 0.587 G + 0.114 B) of the shading, the cell's shading or the text box's fill is at least 60/256 of white (59.765625), white below; a highlight
/// keeps the automatic text black (even a black highlight).
const BOUNDARY_WORD: [(&str, bool); 16] = [
    ("Sg59", true),
    ("Sg60", false),
    ("Sc47x40x195", true),
    ("Sc114x42x9", false),
    ("Sc0x0x255", true),
    ("Sc199x0x0", true),
    ("Sc200x0x0", false),
    ("Sc0x101x0", true),
    ("Sc0x102x0", false),
    ("Tg59", true),
    ("Tg60", false),
    ("Xg59", true),
    ("Xg60", false),
    ("Hblack", false),
    ("HdarkBlue", false),
    ("Hyellow", false),
];

fn is_colour(c: [u8; 3], white: bool) -> bool {
    let want = if white { 255 } else { 0 };
    c.iter().all(|v| v.abs_diff(want) <= 8)
}

/// T17 (R14): the PDF of `auto-boundary.docx`: the automatic text is white or black as in Word's PDF, on both sides of the turn (shading, table cell, text box,
/// highlight); and on page colours just on each side of it (3B3B3B white, 3C3C3C black: the same rule assumed for the page, W2 confirms), the page printed.
fn t17_boundary_pdf() {
    let mut f = Vec::new();
    let pdf = export_pdf("test/editing/issue473/auto-boundary.docx", "issue473-boundary", false);
    for (label, white) in BOUNDARY_WORD {
        let (colours, _) = pdf_glyph_colours(&pdf, label);
        if colours.is_empty() || !colours.iter().all(|c| is_colour(*c, white)) {
            f.push(format!("{label}: {colours:?} (Word: {})", if white { "white" } else { "black" }));
        }
    }
    for (page, white) in [("3B3B3B", true), ("3C3C3C", false)] {
        let pdf = export_pdf(&format!("test/editing/issue473/page-{page}.docx"), &format!("issue473-page-{page}"), true);
        let (colours, _) = pdf_glyph_colours(&pdf, "AutoLatinABC");
        if colours.is_empty() || !colours.iter().all(|c| is_colour(*c, white)) {
            f.push(format!("page {page}: {colours:?} (want {})", if white { "white" } else { "black" }));
        }
    }
    report("T17", f);
}

/// T18 (R14): the same turn on the screen: the shaded paragraphs of `auto-boundary.docx` (the first nine), the dark page off: the text's most different
/// pixel is white or black as in Word.
fn t18_boundary_screen() {
    let mut f = Vec::new();
    let mut s = open("test/editing/issue473/auto-boundary.docx");
    for (index, (label, white)) in BOUNDARY_WORD.iter().take(9).enumerate() {
        // Inside the shading only: the line's box starts 3 pt left of the text, where the white paper is (the shading begins at the text).
        let id = body_paragraphs(&mut s)[index];
        let inside = s.with(|e, _| {
            let (page, x, y, h) = e.caret_box(&e.flow_lines(), FlowPos::new(id, 0)).expect("laid out");
            let (o, k) = e.page_origin(page).expect("placed");
            let (ox, oy) = (f32::from(o.x), f32::from(o.y));
            // From the text's start (where the shading starts) to 40 pt on, 1 pt in from the line's top and bottom.
            // The upper 70 % of the line: the letters, not the proofing marks' wavy line under the baseline.
            Area { x0: ox + (x + 0.5) * k, x1: ox + (x + 40.0) * k, y0: oy + (y + 1.0) * k, y1: oy + (y + h * 0.7) * k }
        });
        let last = *body_paragraphs(&mut s).last().unwrap();
        s.update(|e, _, cx| e.set_caret(FlowPos::new(last, 0), false, cx));
        // Black on a shading just above the turn is only about 2:1 from it, so "the most different pixel" picks any bright mark instead of the letters. The
        // letters' pixels are counted instead: the white ones and the black ones that differ from the shading; the text is the colour with more of them.
        let p = pic(&mut s);
        let bg = p.commonest(inside);
        let (mut whites, mut blacks, mut others) = (0usize, 0usize, Vec::new());
        for (x, y) in p.pixels(inside, &[]) {
            let c = p.at(x, y);
            if c == bg {
                continue;
            }
            match luminance(c) {
                l if l > 0.8 => whites += 1,
                l if l < 0.02 => blacks += 1,
                _ if ratio(c, bg) >= 1.5 && luminance(c) > luminance(bg) && c.iter().max().unwrap() - c.iter().min().unwrap() > 60 => others.push((x, y, c)),
                _ => {}
            }
        }
        let ok = if *white { whites >= 8 && whites > blacks } else { blacks >= 8 && blacks > whites };
        if !ok {
            let shot = crate::shell::scenario::repo_root().join(format!("tasks/scratch/issue473-t18-{label}.png"));
            let (x0, y0) = ((inside.x0 * p.k) as u32, (inside.y0 * p.k) as u32);
            let (w, h) = (((inside.x1 - inside.x0) * p.k) as u32, ((inside.y1 - inside.y0) * p.k) as u32);
            let crop = image::RgbaImage::from_fn(w.max(1), h.max(1), |x, y| {
                let c = p.at((x0 + x).min(p.w - 1), (y0 + y).min(p.h - 1));
                image::Rgba([c[0], c[1], c[2], 255])
            });
            let _ = std::fs::create_dir_all(shot.parent().unwrap());
            let _ = crop.save(&shot);
            let coloured: Vec<_> = others.iter().take(5).map(|(x, y, c)| format!("{c:?} at ({}, {}) in the crop", x - x0, y - y0)).collect();
            f.push(format!(
                "{label}: {whites} white and {blacks} black pixels on {bg:?} (Word: {}); coloured: {} of them, {coloured:?}; crop {}",
                if *white { "white" } else { "black" },
                others.len(),
                shot.display()
            ));
        }
    }
    report("T18", f);
}

/// T19 (R15): what each kind of drawn item carries as its colour, by kind. The `match` has no catch-all arm: a new kind of item does not compile here until
/// it is put in one of the two groups, and a kind put among the coloured ones must then be in `every-item.docx` and pass T19 on the dark page.
fn item_colour(item: &ibis_office_docx::flow_layout::Item) -> (&'static str, Option<gpui_kit::Hsla>) {
    use ibis_office_docx::flow_layout::Item;
    match item {
        Item::Text { color, .. } => ("Text", Some(*color)),
        Item::Turned { color, .. } => ("Turned", Some(*color)),
        Item::Scaled { color, .. } => ("Scaled", Some(*color)),
        Item::Glyph { color, .. } => ("Glyph", Some(*color)),
        Item::Rect { color, .. } => ("Rect", Some(*color)),
        Item::Stroke { color, .. } => ("Stroke", Some(*color)),
        Item::DashedStroke { color, .. } => ("DashedStroke", Some(*color)),
        Item::Shading { color, .. } => ("Shading", Some(*color)),
        Item::RoundBox { line, .. } => ("RoundBox", Some(*line)),
        // An art border: tinted in its colour, or (no tint: the automatic colour or black) drawn black; every-item.docx's is one of the one-colour kinds (basicBlackDots).
        Item::Art { tint, .. } => {
            let t = tint.unwrap_or(Rgb(0));
            ("Art", Some(gpui_kit::Hsla::from(gpui_kit::Rgba { r: ((t.0 >> 16) & 255) as f32 / 255.0, g: ((t.0 >> 8) & 255) as f32 / 255.0, b: (t.0 & 255) as f32 / 255.0, a: 1.0 })))
        }
        // Not coloured by the document's text colour: a picture and a shape draw their own colours (a shape's text is T14's), a line and a cell are
        // places (nothing is drawn of them), the comment's bubble is the application's mark, the line over a deleted picture the reviewer's.
        Item::Picture { .. } | Item::Shape { .. } | Item::Line { .. } | Item::Cell { .. } | Item::CommentBubble { .. } | Item::OverLine { .. } => ("", None),
    }
}

/// Every kind `item_colour` calls coloured and the screen's page has: each must be met in `every-item.docx` on the dark page.
const COLOURED_KINDS: [&str; 7] = ["Text", "Turned", "Scaled", "Glyph", "Rect", "Stroke", "Art"];

/// Coloured kinds the screen's page does not have: DashedStroke and RoundBox are made only for printing (the markup balloons, `add_markup_balloons`, only
/// when printing with markup; the dark page is the screen's only); Shading (a pattern) is laid out into Rect and Stroke items before it is drawn, and those
/// are looked at (every-item.docx has a run's and a paragraph's pattern). A kind of these met on the screen's page fails: it must move to `COLOURED_KINDS`.
const PRINT_ONLY_KINDS: [&str; 3] = ["DashedStroke", "RoundBox", "Shading"];

/// The box an item draws in, in page points (a generous one for the text kinds).
fn item_box(item: &ibis_office_docx::flow_layout::Item) -> Option<(f32, f32, f32, f32)> {
    use ibis_office_docx::flow_layout::Item;
    Some(match item {
        Item::Text { x, y, offsets, size, .. } => (*x, y - size, x + offsets.last().copied().unwrap_or(0.0) + size, y + size * 0.3),
        Item::Turned { x, y, text, size, .. } | Item::Scaled { x, y, text, size, .. } => {
            let n = text.chars().count().max(1) as f32 * size;
            (x - n, y - n, x + n, y + n)
        }
        Item::Glyph { x, y, size, .. } => (x - size * 0.2, y - size * 1.6, x + size * 1.6, y + size * 0.8),
        Item::Rect { x, y, w, h, .. } | Item::Shading { x, y, w, h, .. } | Item::RoundBox { x, y, w, h, .. } | Item::Art { x, y, w, h, .. } => (*x, *y, x + w, y + h),
        Item::Stroke { x, y, x2, y2, w, .. } | Item::DashedStroke { x, y, x2, y2, w, .. } => (x.min(*x2) - w - 1.0, y.min(*y2) - w - 1.0, x.max(*x2) + w + 1.0, y.max(*y2) + w + 1.0),
        _ => return None,
    })
}

/// T19 (R15): on the dark page, every kind of item that carries the document's colour is drawn converted: in `every-item.docx` (all automatic or black, no fill),
/// for each item of a coloured kind whose colour is black, no pixel of its box is black (a pixel black enough to be ink is darker than the dark paper; light
/// ink is never darker than the paper it is blended with), except where a light fill is under it (black stays on a highlight, as the dark page does now);
/// and every coloured kind is met at least once.
fn t19_every_item_kind_on_the_dark_page() {
    use ibis_office_docx::flow_layout;
    let mut s = open("test/editing/issue473/every-item.docx");
    s.size(1400., 1800.);
    // The items with the document's own colours (the dark page off): where they are does not change with the dark page.
    dark_page(&mut s, false);
    let items = s.with(|e, _| flow_layout::pages(e.flow().unwrap(), &e.resources).pages[0].items.clone());
    dark_page(&mut s, true);
    let last = *body_paragraphs(&mut s).last().unwrap();
    s.update(|e, _, cx| e.set_caret(FlowPos::new(last, 0), false, cx));
    let p = pic(&mut s);
    let (origin, k) = s.with(|e, _| {
        let (o, k) = e.page_origin(0).expect("the first page");
        ((f32::from(o.x), f32::from(o.y)), k)
    });
    let to_window = |b: (f32, f32, f32, f32)| Area { x0: origin.0 + b.0 * k, y0: origin.1 + b.1 * k, x1: origin.0 + b.2 * k, y1: origin.1 + b.3 * k };
    let light = |c: gpui_kit::Hsla| {
        let r: gpui_kit::Rgba = c.into();
        0.299 * r.r + 0.587 * r.g + 0.114 * r.b > 0.5
    };
    // The light fills: their boxes are not looked at.
    let fills: Vec<Area> = items
        .iter()
        .filter_map(|it| match it {
            flow_layout::Item::Rect { w, h, color, .. } if *w >= 4.0 && *h >= 4.0 && light(*color) => item_box(it).map(to_window),
            flow_layout::Item::RoundBox { fill, .. } if light(*fill) => item_box(it).map(to_window),
            _ => None,
        })
        .collect();
    let (vw, vh) = (p.w as f32 / p.k, p.h as f32 / p.k);
    let mut met = std::collections::BTreeSet::new();
    let mut f = Vec::new();
    for item in &items {
        let (kind, colour) = item_colour(item);
        let Some(colour) = colour else { continue };
        if PRINT_ONLY_KINDS.contains(&kind) {
            f.push(format!("{kind}: a kind not looked for on the screen is on the screen's page (move it to COLOURED_KINDS and into every-item.docx)"));
            continue;
        }
        let r: gpui_kit::Rgba = colour.into();
        if 0.299 * r.r + 0.587 * r.g + 0.114 * r.b > 0.15 || r.a == 0.0 {
            continue;
        }
        let Some(b) = item_box(item).map(to_window) else { continue };
        if b.x0 < 0.0 || b.y0 < 0.0 || b.x1 > vw || b.y1 > vh {
            continue;
        }
        met.insert(kind);
        let black = p.pixels(b, &fills).into_iter().filter(|(x, y)| p.at(*x, *y).iter().all(|v| *v <= 0x14)).count();
        if black >= 3 {
            f.push(format!("{kind} at {b:?}: {black} black pixels on the dark page"));
        }
    }
    for kind in COLOURED_KINDS {
        if !met.contains(kind) {
            f.push(format!("{kind}: every-item.docx has no black item of this kind on the screen (add one to the document)"));
        }
    }
    report("T19", f);
}
