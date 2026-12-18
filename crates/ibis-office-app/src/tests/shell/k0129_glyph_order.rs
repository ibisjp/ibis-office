// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 (`tasks/doc/test-design/K0129-rtl-glyph-order.md`): the letters of Arabic and Hebrew are drawn from right to left inside a word too. The tests before these looked at widths, which are the same in either
//! order, and passed while every Arabic word was drawn backwards on Windows (2026-12-16).
//!
//! The samples are three thin letters and a wide one (three alefs and a seen, three vavs and a shin), each in a pure colour of its own: where the thin strokes are in the picture says the order, with nothing
//! asked of the program. `test/editing/k0129-rtl-order.{docx,xlsx,pptx}` have the same five, drawn by Word, Excel and PowerPoint as `SAMPLES` says.
use crate::shell::i18n::{self, Language};
use crate::shell::scenario::{Scenario, button_probe as buttons};
use gpui_kit::{TextRun, black, font, px};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    if cfg!(any(windows, target_os = "macos", target_os = "linux")) { order() } else { Vec::new() }
}

/// Waiting for a run on that system.
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    if cfg!(any(windows, target_os = "macos", target_os = "linux")) { Vec::new() } else { order() }
}

fn order() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0129_o01_docx_screen_letters_run_right_to_left", (|| screen("docx")) as fn()),
        ("shell::k0129_o02_xlsx_screen_letters_run_right_to_left", (|| screen("xlsx")) as fn()),
        ("shell::k0129_o03_pptx_screen_letters_run_right_to_left", (|| screen("pptx")) as fn()),
        ("shell::k0129_o04_docx_pdf_letters_run_right_to_left", (|| pdf("docx")) as fn()),
        ("shell::k0129_o05_xlsx_pdf_letters_run_right_to_left", (|| pdf("xlsx")) as fn()),
        ("shell::k0129_o06_pptx_pdf_letters_run_right_to_left", (|| pdf("pptx")) as fn()),
        ("shell::k0129_o07_every_wrapped_line_starts_at_the_right", wrapped),
        ("shell::k0129_o08_docx_dragging_over_three_letters_copies_those_letters", (|| drag_selects("docx")) as fn()),
        ("shell::k0129_o09_pptx_dragging_over_three_letters_copies_those_letters", (|| drag_selects("pptx")) as fn()),
        ("shell::k0129_o10_xlsx_dragging_over_three_letters_copies_those_letters", (|| drag_selects("xlsx")) as fn()),
        ("shell::k0129_o11_docx_a_letter_is_typed_where_the_click_was", (|| typed_at_the_click("docx")) as fn()),
        ("shell::k0129_o12_pptx_a_letter_is_typed_where_the_click_was", (|| typed_at_the_click("pptx")) as fn()),
        ("shell::k0129_o13_words_mixed_lines_ligature_and_marks_are_shaped_in_order", shaped as fn()),
        ("shell::k0129_o14_every_ui_word_of_ar_and_he_is_shaped_in_order", ui_words as fn()),
        ("shell::k0129_o15_a_tab_shows_an_arabic_and_a_hebrew_name_in_order", tab_name),
        ("shell::k0129_o16_xlsx_screen_a_right_to_left_cell_begins_at_the_right", (|| cell_direction(true)) as fn()),
        ("shell::k0129_o17_xlsx_pdf_a_right_to_left_cell_begins_at_the_right", (|| cell_direction(false)) as fn()),
        ("shell::k0129_o16b_xlsx_dragging_in_a_right_to_left_cell_copies_what_is_seen_there", cell_direction_edited as fn()),
        ("shell::k0129_o19_xlsx_words_of_a_substitute_typeface_are_seen_in_order_on_screen_and_in_the_pdf", words_in_order as fn()),
        ("shell::k0129_o20_xlsx_words_of_a_substitute_typeface_keep_their_order_while_edited", words_edited as fn()),
        ("shell::k0129_o21_xlsx_wrapped_words_of_a_substitute_typeface_are_seen_in_order", words_wrapped as fn()),
        ("shell::k0129_o18_each_letter_of_a_word_keeps_its_own_width", own_widths),
    ]
}

// ---------------------------------------------------------------------------------------------------------------------------------
// What a picture says

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hue {
    Red,
    Blue,
    Green,
    Magenta,
    Cyan,
}

impl Hue {
    /// Whether the pixel is more than half covered by a letter of this colour on white (or on the tint of a selection).
    fn inks(self, p: &image::Rgba<u8>) -> bool {
        let on = |c: u8| c < 110;
        let off = |c: u8| c > 150;
        let (r, g, b) = (p[0], p[1], p[2]);
        match self {
            Hue::Red => off(r) && on(g) && on(b),
            Hue::Blue => on(r) && on(g) && off(b),
            Hue::Green => on(r) && off(g) && on(b),
            Hue::Magenta => off(r) && on(g) && off(b),
            // (The marks of the document screen's paragraphs are a light blue.)
            Hue::Cyan => r < 70 && g > 215 && b > 215,
        }
    }
}

/// What each colour's line looks like from the left: `w` a wide letter, `t` a thin one.
const SAMPLES: [(Hue, &str, &str); 5] = [
    (Hue::Red, "wttt", "اااس, right to left paragraph"),
    (Hue::Blue, "wttt", "וווש, right to left paragraph"),
    (Hue::Green, "wttt", "اااس, left to right paragraph"),
    (Hue::Magenta, "wtttww", "mm וווש, right to left paragraph"),
    (Hue::Cyan, "wwwttt", "mm וווש, left to right paragraph"),
];

/// The letters of a colour in a part of the picture: the stretches of columns with ink (x from, x to), and the rows they are in.
struct Ink {
    letters: Vec<(u32, u32)>,
    top: u32,
    bottom: u32,
}

impl Ink {
    fn widths(&self) -> Vec<u32> {
        self.letters.iter().map(|(a, b)| b - a + 1).collect()
    }

    /// `w` for a letter at least half as wide as the widest, `t` for one at most a third (a letter between is `?`).
    fn shape(&self) -> String {
        let widest = self.widths().into_iter().max().unwrap_or(0);
        self.widths().into_iter().map(|w| if w * 2 >= widest { 'w' } else if w * 3 <= widest + 2 { 't' } else { '?' }).collect()
    }
}

/// The picture without the program's own colours round the page (the tool bar's coloured icons, the slides' thumbnails at the left, the sheet's selected cell A1, the status bar).
fn page_part(ext: &str, img: &image::RgbaImage) -> (u32, u32, u32, u32) {
    let (w, h) = img.dimensions();
    (if ext == "xlsx" { w / 20 } else { w / 5 }, h * 16 / 100, w, h * 94 / 100)
}

fn ink(img: &image::RgbaImage, hue: Hue, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> Ink {
    let mut columns = std::collections::BTreeSet::new();
    let (mut top, mut bottom) = (u32::MAX, 0);
    for y in y0..y1 {
        for x in x0..x1 {
            if hue.inks(img.get_pixel(x, y)) {
                columns.insert(x);
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
    }
    let mut letters: Vec<(u32, u32)> = Vec::new();
    for x in columns {
        match letters.last_mut() {
            Some((_, b)) if *b + 1 == x => *b = x,
            _ => letters.push((x, x)),
        }
    }
    Ink { letters, top, bottom }
}

/// Every sample of the picture against `SAMPLES`; all that differ are named at once.
fn check_samples(img: &image::RgbaImage, part: (u32, u32, u32, u32), what: &str, samples: &[(Hue, &str, &str)]) {
    let mut wrong = Vec::new();
    for &(hue, want, sample) in samples {
        let found = ink(img, hue, part);
        let got = found.shape();
        if got != want {
            wrong.push(format!("{sample}: from the left {got:?}, not {want:?} (widths {:?})", found.widths()));
        }
    }
    assert!(wrong.is_empty(), "{what}:\n{}", wrong.join("\n"));
}

/// The repository.
fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The samples of a kind of file. The magenta one of the sheet also needs the direction of the cell (`readingOrder`), another matter: `cell_direction`.
fn samples(ext: &str) -> Vec<(Hue, &'static str, &'static str)> {
    SAMPLES.into_iter().filter(|s| ext != "xlsx" || s.0 != Hue::Magenta).collect()
}

fn opened(path: &str) -> Scenario {
    let mut s = Scenario::open(path);
    s.size(1400., 1100.);
    s.update(|e, _, cx| {
        e.zoom = Some(1.);
        cx.notify();
    });
    s.settle();
    s
}

fn picture(s: &mut Scenario, label: &str) -> image::RgbaImage {
    image::open(s.screenshot(label)).expect("the screenshot").to_rgba8()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// O01 to O07: the document, the sheet and the slide, on the screen and in the PDF

fn screen(ext: &str) {
    let mut s = opened(&format!("test/editing/k0129-rtl-order.{ext}"));
    let img = picture(&mut s, "order");
    check_samples(&img, page_part(ext, &img), &format!("{ext} on the screen"), &samples(ext));
}

/// The PDF's first page, drawn by poppler (nothing of ours reads it back).
fn pdf_page(path: &str) -> image::RgbaImage {
    let name = std::path::Path::new(path).file_name().unwrap().to_str().unwrap().to_string();
    let dir = crate::test_support::private_dir(&format!("k0129-order-{name}"));
    let presentation = ibis_formats::open(std::fs::read(root().join(path)).expect("the file")).expect("opens").presentation;
    let options = crate::export::Options {
        format: crate::export::Format::Pdf,
        out_dir: dir.clone(),
        name: "order".into(),
        width: 1920,
        slides: Vec::new(),
        layout: false,
        file_name: Some(name),
        print_backgrounds: false,
        print_hidden_text: false,
        print_markup: true,
        color: Default::default(),
        handout: None,
        frame: false,
        handout_landscape: false,
        dpi: 0,
        paper: None,
        fit_paper: true,
        notes_pages: false,
        outline_pages: false,
        notes_source: None,
        pdfa: None,
        handout_marks: Default::default(),
        markup_view: Default::default(),
    };
    crate::export::export(presentation, &options).expect("the PDF");
    let ok = std::process::Command::new("pdftoppm").args(["-r", "144", "-f", "1", "-l", "1", "-singlefile", "-png"]).arg(dir.join("order.pdf")).arg(dir.join("page")).status().expect("pdftoppm").success();
    assert!(ok, "pdftoppm drew the page");
    image::open(dir.join("page.png")).expect("the page").to_rgba8()
}

fn pdf(ext: &str) {
    let img = pdf_page(&format!("test/editing/k0129-rtl-order.{ext}"));
    let (w, h) = img.dimensions();
    check_samples(&img, (0, 0, w, h), &format!("{ext} in the PDF"), &samples(ext));
}

/// A cell of right to left direction (the format's alignment, `readingOrder="2"`): the English letters, the first in the text, are at the right.
fn cell_direction(on_screen: bool) {
    let path = "test/editing/k0129-rtl-order.xlsx";
    let (img, part) = if on_screen {
        let mut s = opened(path);
        let img = picture(&mut s, "direction");
        let part = page_part("xlsx", &img);
        (img, part)
    } else {
        let img = pdf_page(path);
        let (w, h) = img.dimensions();
        (img, (0, 0, w, h))
    };
    let found = ink(&img, Hue::Magenta, part);
    let shape = found.shape();
    assert!(shape.len() == 6 && shape.ends_with("ww"), "mm וווש in a right to left cell: from the left {shape:?}, not \"wtttww\" (widths {:?})", found.widths());
}

/// The same cell while it is edited: a drag over the two letters at the right copies them, and one over the three thin ones copies those.
fn cell_direction_edited() {
    let mut s = opened("test/editing/k0129-rtl-order.xlsx");
    let letters = |s: &mut Scenario, label: &str| {
        let img = picture(s, label);
        let found = ink(&img, Hue::Magenta, page_part("xlsx", &img));
        let scale = img.width() as f32 / 1400.;
        assert_eq!(found.shape(), "wtttww", "{label}");
        let at: Vec<(f32, f32)> = found.letters.iter().map(|&(a, b)| (a as f32 / scale, (b + 1) as f32 / scale)).collect();
        (at, (found.top + found.bottom) as f32 / 2. / scale)
    };
    let (at, y) = letters(&mut s, "before");
    s.double_click((at[2].0, y));
    s.settle();
    let (at, y) = letters(&mut s, "editing");
    for (from, to, want) in [(at[5].1 + 2., at[4].0 - 1., "mm"), (at[3].1 + 1., (at[0].1 + at[1].0) / 2., "\u{5d5}\u{5d5}\u{5d5}")] {
        s.drag((from, y), (to, y));
        s.settle();
        s.screenshot("selected");
        assert_eq!(copied(&mut s), want);
    }
}

/// The cells of `k0129-rtl-words-*.xlsx` (several words each) and their letters from the left, as Excel 365 draws them, in an installed typeface and in one that is not (whose spaces are drawn in a size of
/// their own): two lines by their text (Hebrew, Arabic), a left to right and a right to left one, and one of two fonts (Excel puts the second right of the first).
const WORD_CELLS: [(Hue, &str); 5] = [(Hue::Red, "twttt"), (Hue::Blue, "ttwttt"), (Hue::Green, "wwwttt"), (Hue::Magenta, "wtttww"), (Hue::Cyan, "ttttw")];
const WORD_FONTS: [&str; 2] = ["arial", "missing"];

fn words_in_order() {
    let mut wrong = Vec::new();
    for typeface in WORD_FONTS {
        let path = format!("test/editing/k0129-rtl-words-{typeface}.xlsx");
        let mut s = opened(&path);
        let img = picture(&mut s, typeface);
        let page = pdf_page(&path);
        let whole = (0, 0, page.width(), page.height());
        for (hue, want) in WORD_CELLS {
            for (place, found) in [("screen", ink(&img, hue, page_part("xlsx", &img))), ("pdf", ink(&page, hue, whole))] {
                if found.shape() != want {
                    wrong.push(format!("{typeface} {place} {hue:?}: {:?} not {want:?} {:?}", found.shape(), found.widths()));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The same cells while they are edited: the letters stay in that order, all of the text is selected in one stretch, a drag copies the letters it went over and a letter is typed where the click was.
fn words_edited() {
    let mut wrong = Vec::new();
    // (The letters of each cell from the left to drag over, and what they are.)
    let drags: [(std::ops::Range<usize>, &str); 5] =
        [(2..5, "\u{5d5}\u{5d5}\u{5d5}"), (3..6, "\u{627}\u{627}\u{627}"), (3..6, "\u{5d5}\u{5d5}\u{5d5}"), (1..4, "\u{5d5}\u{5d5}\u{5d5}"), (0..3, "\u{5d5}\u{5d5}\u{5d5}")];
    for typeface in WORD_FONTS {
        for ((hue, want), (letters, text)) in WORD_CELLS.into_iter().zip(drags.clone()) {
            let mut s = opened(&format!("test/editing/k0129-rtl-words-{typeface}.xlsx"));
            let seen = |s: &mut Scenario, label: &str| {
                let img = picture(s, &format!("{typeface}-{hue:?}-{label}"));
                let part = page_part("xlsx", &img);
                let found = ink(&img, hue, part);
                let scale = img.width() as f32 / 1400.;
                let at: Vec<(f32, f32)> = found.letters.iter().map(|&(a, b)| (a as f32 / scale, (b + 1) as f32 / scale)).collect();
                (found.shape(), at, (found.top + found.bottom) as f32 / 2. / scale)
            };
            let (_, at, y) = seen(&mut s, "shown");
            s.double_click((at[0].0 + 1., y));
            s.settle();
            let (shape, at, y) = seen(&mut s, "edited");
            if shape != want {
                wrong.push(format!("{typeface} {hue:?} edited: {shape:?} not {want:?}"));
                continue;
            }
            let (left, right) = (at[letters.start].0, at[letters.end - 1].1);
            s.drag((right + 1., y), (left - 1., y));
            s.settle();
            let got = copied(&mut s);
            if got != text {
                wrong.push(format!("{typeface} {hue:?} dragged: {got:?} not {text:?}"));
            }
            // Between the first two of the thin letters from the left: after the second of them in the text.
            let between = (at[letters.start].1 + at[letters.start + 1].0) / 2.;
            s.click((between, y));
            s.type_text("x");
            s.settle();
            s.key("cmd-a");
            s.settle();
            let all = copied(&mut s);
            let typed: String = { let mut c: Vec<char> = text.chars().collect(); c.insert(2, 'x'); c.into_iter().collect() };
            if !all.contains(&typed) {
                wrong.push(format!("{typeface} {hue:?} typed at the click: {all:?} has no {typed:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Cells of two lines: each is in order by itself, whatever the direction of the cell (Excel 365's PDF).
fn words_wrapped() {
    let cells: [(Hue, [&str; 2]); 3] = [(Hue::Red, ["twttt", "ttw"]), (Hue::Blue, ["ttwttt", "tw"]), (Hue::Green, ["wwwttt", "tw"])];
    let mut wrong = Vec::new();
    for typeface in WORD_FONTS {
        let path = format!("test/editing/k0129-rtl-words-{typeface}-wrap.xlsx");
        let mut s = opened(&path);
        let img = picture(&mut s, typeface);
        let page = pdf_page(&path);
        let whole = (0, 0, page.width(), page.height());
        for (hue, want) in cells {
            for (place, img, part) in [("screen", &img, page_part("xlsx", &img)), ("pdf", &page, whole)] {
                let all = ink(img, hue, part);
                let middle = (all.top + all.bottom) / 2;
                let lines = [ink(img, hue, (part.0, all.top, part.2, middle)), ink(img, hue, (part.0, middle, part.2, all.bottom + 1))].map(|l| l.shape());
                if lines != want {
                    wrong.push(format!("{typeface} {place} {hue:?}: {lines:?} not {want:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// 24 words in a right to left paragraph of three lines: each line is full words, from the right edge, and each word has its wide letter at the left.
fn wrapped() {
    let img = pdf_page("test/editing/k0129-rtl-wrap.docx");
    let (w, h) = img.dimensions();
    for (hue, what) in [(Hue::Red, "Arabic"), (Hue::Blue, "Hebrew")] {
        let has = |y: u32| (0..w).any(|x| hue.inks(img.get_pixel(x, y)));
        let all = ink(&img, hue, (0, 0, w, h));
        let right = all.letters.last().expect("ink").1;
        // The lines: their rows, with the bowl of a letter that hangs apart taken with the line above it.
        let mut lines: Vec<(u32, u32)> = Vec::new();
        for y in (all.top..=all.bottom).filter(|&y| has(y)) {
            match lines.last_mut() {
                Some((_, b)) if y - *b < 8 => *b = y,
                _ => lines.push((y, y)),
            }
        }
        assert!(lines.len() >= 3, "{what}: the paragraph wraps: {lines:?}");
        for (n, &(a, b)) in lines.iter().enumerate() {
            let line = ink(&img, hue, (0, a, w, b + 1));
            let shape = line.shape();
            assert!(shape.len().is_multiple_of(4) && shape == "wttt".repeat(shape.len() / 4), "{what}, line {n}: from the left {shape:?}, not words of \"wttt\"");
            assert!(right - line.letters.last().unwrap().1 <= 6, "{what}, line {n} begins at the right edge");
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// O08 to O12: the pointer and the caret are where the letters are drawn

/// The red and the blue sample, with the text of their three thin letters.
const WORDS: [(Hue, &str, &str); 2] = [(Hue::Red, "\u{627}\u{627}\u{627}", "\u{633}"), (Hue::Blue, "\u{5d5}\u{5d5}\u{5d5}", "\u{5e9}")];

/// In window units: the three thin letters (from, to), the wide one (from, to) and the middle of the rows.
fn places(s: &mut Scenario, ext: &str, hue: Hue, label: &str) -> ((f32, f32), (f32, f32), f32) {
    let img = picture(s, label);
    let found = ink(&img, hue, page_part(ext, &img));
    let scale = img.width() as f32 / 1400.;
    let shape = found.shape();
    let at = |(a, b): (u32, u32)| (a as f32 / scale, (b + 1) as f32 / scale);
    let l = &found.letters;
    let (thin, wide) = match shape.as_str() {
        "wttt" => ((at(l[1]).0, at(l[3]).1), at(l[0])),
        "tttw" => ((at(l[0]).0, at(l[2]).1), at(l[3])),
        _ => panic!("three thin letters and a wide one are seen: {shape:?}"),
    };
    (thin, wide, (found.top + found.bottom) as f32 / 2. / scale)
}

fn copied(s: &mut Scenario) -> String {
    s.key("cmd-c");
    s.with_app(|cx| cx.read_from_clipboard().and_then(|c| c.text())).unwrap_or_default().trim_end().to_string()
}

/// Begins to edit the text of the sample (a cell and a shape need it).
fn edit(s: &mut Scenario, ext: &str, hue: Hue) {
    let (thin, wide, y) = places(s, ext, hue, "before");
    let middle = ((thin.0.min(wide.0) + thin.1.max(wide.1)) / 2., y);
    match ext {
        "xlsx" => s.double_click(middle),
        _ => s.click(middle),
    }
    s.settle();
    // The caret before the first letter, where its line does not cut a letter in two.
    s.key("home");
    s.settle();
}

/// A drag from one side of the three thin letters, as they are drawn, to the other selects those letters: what is copied is them.
fn drag_selects(ext: &str) {
    for (hue, thin_letters, _) in WORDS {
        let mut s = opened(&format!("test/editing/k0129-rtl-order.{ext}"));
        edit(&mut s, ext, hue);
        let (thin, wide, y) = places(&mut s, ext, hue, "editing");
        let gap = if wide.0 < thin.0 { (wide.1 + thin.0) / 2. } else { (thin.1 + wide.0) / 2. };
        let outer = if wide.0 < thin.0 { thin.1 + 2. } else { thin.0 - 2. };
        s.drag((outer, y), (gap, y));
        s.settle();
        s.screenshot("selected");
        assert_eq!(copied(&mut s), thin_letters, "{ext} {hue:?}: the letters dragged over are those copied");
        assert!(wide.0 < thin.0, "{ext} {hue:?}: and the wide letter, the last, is at the left");
    }
}

/// A click between the wide letter and its thin neighbour, as they are drawn, puts the caret between those two letters.
fn typed_at_the_click(ext: &str) {
    for (hue, thin_letters, wide_letter) in WORDS {
        let mut s = opened(&format!("test/editing/k0129-rtl-order.{ext}"));
        edit(&mut s, ext, hue);
        let (thin, wide, y) = places(&mut s, ext, hue, "editing");
        let gap = if wide.0 < thin.0 { (wide.1 + thin.0) / 2. } else { (thin.1 + wide.0) / 2. };
        s.click((gap, y));
        s.settle();
        s.type_text("X");
        s.settle();
        s.key("home");
        s.key("shift-end");
        assert_eq!(copied(&mut s), format!("{thin_letters}X{wide_letter}"), "{ext} {hue:?}: typed between the letters clicked between");
        assert!(wide.0 < thin.0, "{ext} {hue:?}: and the wide letter, the last, is at the left");
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// O13, O14, O18: what the text system of the platform gives (DirectWrite, Core Text, cosmic-text): the same three on each

/// A glyph of a line: the typeface it came from and its number there (the same letter in the same form is the same glyph), and its x.
type Glyph = ((usize, u32), f32);

/// The glyphs of `text` from the left. Nothing is read from `ShapedGlyph::index`: the text systems do not agree on it in a right to left word (macOS's gives the glyphs the indices in the order of
/// the text, Linux's leaves them going down), so an order read from it says nothing of what is drawn.
fn glyphs(s: &mut Scenario, family: &str, text: &str) -> Vec<Glyph> {
    let mut out = s.update(|_, w, _| {
        let line = shape(w, family, text);
        line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| ((r.font_id.0, g.id.0), f32::from(g.position.x)))).collect::<Vec<Glyph>>()
    });
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out
}

fn shape(w: &mut gpui_kit::Window, family: &str, text: &str) -> gpui_kit::ShapedLine {
    let text = gpui_kit::SharedString::from(text.to_string());
    let run = TextRun { len: text.len(), font: font(gpui_kit::SharedString::from(family.to_string())), color: black(), background_color: None, underline: None, strikethrough: None };
    w.text_system().shape_line(text, px(40.), &[run], None)
}

fn numbers(glyphs: &[Glyph]) -> Vec<(usize, u32)> {
    glyphs.iter().map(|g| g.0).collect()
}

/// The glyphs of `seen`, each letter set alone, in that order.
fn alone(s: &mut Scenario, family: &str, seen: &str) -> Vec<(usize, u32)> {
    seen.chars().flat_map(|c| letter(s, &mut Letters::new(), family, c)).collect()
}

type Letters = std::collections::HashMap<char, Vec<(usize, u32)>>;

/// The glyphs of a letter set alone, kept in `known`.
fn letter(s: &mut Scenario, known: &mut Letters, family: &str, c: char) -> Vec<(usize, u32)> {
    known.entry(c).or_insert_with(|| numbers(&glyphs(s, family, &c.to_string()))).clone()
}

/// A line and what is seen of it from the left: the order of UAX #9 in a left to right line, written out by hand. The Arabic letters are of those that do not join the one after them, so that each
/// has the same form in the word as alone.
const LINES: [(&str, &str); 7] = [
    ("\u{627}\u{62f}\u{631}\u{648}", "\u{648}\u{631}\u{62f}\u{627}"),
    ("\u{5e9}\u{5dc}\u{5d5}\u{5dd}", "\u{5dd}\u{5d5}\u{5dc}\u{5e9}"),
    ("abc \u{5e9}\u{5dc}\u{5d5}\u{5dd} def", "abc \u{5dd}\u{5d5}\u{5dc}\u{5e9} def"),
    // A line that begins with a right to left word and goes on in English: still a left to right line.
    ("\u{5e9}\u{5dc}\u{5d5}\u{5dd} def", "\u{5dd}\u{5d5}\u{5dc}\u{5e9} def"),
    ("\u{5d0}\u{5d1} \u{5d2}\u{5d3}", "\u{5d3}\u{5d2} \u{5d1}\u{5d0}"),
    ("a \u{5d0}\u{5d1} 12", "a 12 \u{5d1}\u{5d0}"),
    ("a(\u{5d0}\u{5d1})b", "a(\u{5d1}\u{5d0})b"),
];

fn shaped() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut wrong = Vec::new();
    for (text, want) in LINES {
        let (got, expected) = (numbers(&glyphs(&mut s, "Arial", text)), alone(&mut s, "Arial", want));
        if got != expected {
            let backwards = got == alone(&mut s, "Arial", text);
            wrong.push(format!("{text:?} is not seen as {want:?} from the left ({})", if backwards { "each letter is where it is in the text" } else { "another order" }));
        }
    }
    // The ligature of lam and alef between two letters that do not join: the reh, the ligature (one glyph or two, as it is alone), the dal.
    let (dal, lam_alef, reh) = ("\u{62f}", "\u{644}\u{627}", "\u{631}");
    let got = numbers(&glyphs(&mut s, "Arial", &format!("{dal}{lam_alef}{reh}")));
    let parts: Vec<Vec<(usize, u32)>> = [reh, lam_alef, dal].into_iter().map(|t| numbers(&glyphs(&mut s, "Arial", t))).collect();
    if got != parts.concat() {
        wrong.push(format!("dal, lam-alef, reh: from the left {got:?}, not {parts:?}"));
    }
    // And it is the ligature: not the lam and the alef as they are alone.
    if parts[1] == alone(&mut s, "Arial", "\u{627}\u{644}") || parts[1] == alone(&mut s, "Arial", lam_alef) {
        wrong.push("lam and alef are drawn as two letters apart".into());
    }
    // A vowel mark (fatha) is on its own letter, the dal, at the right of the reh.
    let marked = glyphs(&mut s, "Arial", &format!("{dal}\u{64e}{reh}"));
    let of = |glyphs: &[Glyph], id: (usize, u32)| glyphs.iter().find(|g| g.0 == id).map(|g| g.1);
    let (dal_id, reh_id) = (parts[2][0], parts[0][0]);
    let mark = marked.iter().find(|g| g.0 != dal_id && g.0 != reh_id).map(|g| g.1);
    match (of(&marked, reh_id), of(&marked, dal_id), mark) {
        // (Arial's dal is 18 wide at this size; a mark's own origin may lie a little off its letter's.)
        (Some(reh), Some(dal), Some(mark)) if reh < dal && (mark - dal).abs() <= 20. && (mark - dal).abs() < (mark - reh).abs() => {}
        _ => wrong.push(format!("a dal with a fatha, then a reh: {marked:?}")),
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The app puts the caret and the selection in a right to left word by the widths it reads with `x_for_index`, in the order of the text: each letter must have its own width, not that of the letter
/// at the other end of the word.
fn own_widths() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let mut wrong = Vec::new();
    // A vav, a shin, a vav, a mem: narrow and wide ones, not the same read backwards.
    for text in ["\u{5d5}\u{5e9}\u{5e9}\u{5d5}\u{5de}", "\u{627}\u{62f}\u{648}"] {
        let ends: Vec<usize> = text.char_indices().map(|(i, _)| i).chain([text.len()]).collect();
        let (in_word, alone) = s.update(|_, w, _| {
            let line = shape(w, "Arial", text);
            let x = |i: usize| if i == text.len() { f32::from(line.width) } else { f32::from(line.x_for_index(i)) };
            let in_word: Vec<f32> = ends.windows(2).map(|p| x(p[1]) - x(p[0])).collect();
            let alone: Vec<f32> = text.chars().map(|c| f32::from(shape(w, "Arial", &c.to_string()).width)).collect();
            (in_word, alone)
        });
        // (Half a pixel at 40 px for the kerning a typeface may have.)
        if in_word.iter().zip(&alone).any(|(a, b)| (a - b).abs() > 0.5) {
            wrong.push(format!("{text:?}: widths {in_word:?} in the word, {alone:?} alone"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A glyph of a word: the glyph, the place in the text it says it is for (`ShapedGlyph::index`), from the left.
fn places_of(s: &mut Scenario, family: &str, text: &str) -> Vec<((usize, u32), usize)> {
    let mut out = s.update(|_, w, _| {
        let line = shape(w, family, text);
        line.runs.iter().flat_map(|r| r.glyphs.iter().map(|g| (((r.font_id.0, g.id.0), g.index), f32::from(g.position.x)))).collect::<Vec<_>>()
    });
    out.sort_by(|a, b| a.1.total_cmp(&b.1));
    out.into_iter().map(|(g, _)| g).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    Form,
    Index,
}

#[derive(Debug, PartialEq)]
enum Order {
    RightToLeft(By),
    Backwards,
}

/// Whether a word's glyphs, from the left, run from its last letter to its first. `forms`: from the left as it should be, the glyph each letter has alone (`None`: a letter that joins, its form is another).
///
/// A letter in a place that is not its own is out of order; one in its own place, where the word read the other way has another, tells the order. A typeface may draw a letter in another form beside some
/// letters (the UI's typefaces of macOS and Linux do, in 61 and in 10 of the 1,744 words): a glyph that is no letter of the word says nothing, and where no letter tells it the indices do. They are asked
/// last, as a text system may give them falling while it draws backwards (macOS's did): such a one is found by the forms, in nearly every word.
fn runs_right_to_left(places: &[((usize, u32), usize)], forms: &[Option<(usize, u32)>]) -> Order {
    let (n, last) = (places.len(), forms.len() - 1);
    if n == 0 {
        return Order::Backwards;
    }
    // (With a ligature there are fewer glyphs than letters: only the two ends have a place of their own.)
    let own: Vec<(usize, usize)> = if n == forms.len() { (0..n).map(|i| (i, i)).collect() } else { vec![(0, 0), (n - 1, last)] };
    let mut told = false;
    for (glyph, letter) in own {
        let Some(form) = forms[letter] else { continue };
        let seen = places[glyph].0;
        if seen == form {
            told |= forms[last - letter] != Some(form);
        } else if forms.contains(&Some(seen)) {
            return Order::Backwards;
        }
    }
    if told {
        return Order::RightToLeft(By::Form);
    }
    if places.windows(2).all(|p| p[0].1 >= p[1].1) && places[0].1 > places[n - 1].1 { Order::RightToLeft(By::Index) } else { Order::Backwards }
}

/// The words of the Arabic and the Hebrew tables of the UI, in the UI's typeface, by `runs_right_to_left`.
fn ui_words() {
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    let hebrew = |c: char| matches!(c as u32, 0x05D0..=0x05EA);
    let arabic = |c: char| matches!(c as u32, 0x0621..=0x064A) && c != '\u{640}';
    let apart = |c: char| matches!(c as u32, 0x0622..=0x0625 | 0x0627 | 0x062F..=0x0632 | 0x0648);
    let (mut seen, mut told, mut wrong, mut known) = ([0, 0], [0, 0], Vec::new(), Letters::new());
    for (n, language) in ["ar", "he"].into_iter().enumerate() {
        let mut words = std::collections::BTreeSet::new();
        for file in ["shell", "docx", "xlsx", "pptx"] {
            let path = root().join(format!("crates/ibis-office-base/i18n/{language}/{file}.tsv"));
            for text in std::fs::read_to_string(&path).expect("the table").lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t').map(|(_, t)| t.to_string())) {
                words.extend(text.split(|c: char| !(hebrew(c) || arabic(c))).filter(|w| w.chars().count() >= 2).map(str::to_string));
            }
        }
        // (Every fourth: 1,700 words.)
        for word in words.into_iter().step_by(4) {
            let letters: Vec<char> = word.chars().collect();
            let last = letters.len() - 1;
            let forms: Vec<Option<(usize, u32)>> = (0..letters.len())
                .rev()
                .map(|i| {
                    // Hebrew letters do not join; of the Arabic ones the first is as alone where it does not join the next, the last where the one before does not join it.
                    let as_alone = language == "he" || (i == 0 && apart(letters[0])) || (i == last && apart(letters[last - 1]));
                    as_alone.then(|| letter(&mut s, &mut known, ".SystemUIFont", letters[i])).and_then(|g| g.first().copied())
                })
                .collect();
            if forms.iter().all(Option::is_none) || (language == "ar" && letters[0] == letters[last]) {
                continue;
            }
            seen[n] += 1;
            match runs_right_to_left(&places_of(&mut s, ".SystemUIFont", &word), &forms) {
                Order::RightToLeft(by) => told[by as usize] += 1,
                Order::Backwards => wrong.push(word),
            }
        }
    }
    assert!(seen[0] > 200 && seen[1] > 200, "words of ar and he looked at: {seen:?}");
    println!("told by the letters' forms: {}, by the indices: {}, wrong: {}", told[0], told[1], wrong.len());
    assert!(wrong.is_empty(), "{} of the {} words of the UI are not drawn from the right, among them {:?}", wrong.len(), seen[0] + seen[1], &wrong[..wrong.len().min(6)]);
}

/// The tab of a file with an Arabic and one with a Hebrew name, in the Arabic UI: a part of the chrome, as it is drawn.
fn tab_name() {
    let dir = super::k0129_languages::settings_folder("k0129-o15");
    let mut wrong = Vec::new();
    for (name, what) in [("\u{627}\u{627}\u{627}\u{633}", "Arabic"), ("\u{5d5}\u{5d5}\u{5d5}\u{5e9}", "Hebrew")] {
        let path = dir.parent().unwrap().join(format!("{name}.docx"));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::copy(root().join("test/editing/k0129-rtl-order.docx"), &path).expect("a copy");
        i18n::show(Language::Arabic);
        let mut s = Scenario::open(path.to_str().unwrap());
        s.size(1400., 1100.);
        s.settle();
        let tab = buttons::bounds("doc-tab-0").or_else(|| s.with(|e, _| e.tab_bounds_snapshot().first().copied())).expect("the tab");
        let img = picture(&mut s, what);
        let scale = img.width() as f32 / 1400.;
        let at = |v: f32| (v * scale) as u32;
        let (x0, x1) = (at(f32::from(tab.origin.x)), at(f32::from(tab.origin.x + tab.size.width)));
        let (y0, y1) = (at(f32::from(tab.origin.y)), at(f32::from(tab.origin.y + tab.size.height)));
        let dark = |x: u32| (y0..y1).any(|y| { let p = img.get_pixel(x, y); p[0] < 120 && p[1] < 120 && p[2] < 120 });
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for x in (x0..x1).filter(|&x| dark(x)) {
            match runs.last_mut() {
                Some((_, b)) if *b + 1 == x => *b = x,
                _ => runs.push((x, x)),
            }
        }
        // Three neighbours at most half as wide as the fourth, which is at their left.
        let w: Vec<u32> = runs.iter().map(|(a, b)| b - a + 1).collect();
        let found = |wide_first: bool| w.windows(4).any(|q| { let (wide, thin) = if wide_first { (q[0], &q[1..]) } else { (q[3], &q[..3]) }; thin.iter().all(|t| t * 2 <= wide && thin[0].abs_diff(*t) <= 1) });
        if !found(true) {
            wrong.push(format!("{what}: no wide letter with three thin ones at its right in the tab (backwards: {}; widths {w:?})", found(false)));
        }
    }
    super::k0129_languages::end_settings();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
