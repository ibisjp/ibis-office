// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0129 T71: the caret, the click, the arrow keys and the selection of a right to left paragraph on the slide, through the drawn text
//! (`test/editing/k0129-pptx-rtl-caret.pptx`: shapes 0 to 3 are a Hebrew word and a Hebrew word, "abc" and a Hebrew word with rtl=1, "abc" with rtl=0 and "abc" with rtl=1; 28 pt, left aligned).
use super::Scenario;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0129_pptx_rtl_click_and_caret_are_at_the_drawn_place", click_and_caret),
        ("shell::k0129_pptx_rtl_arrows_move_by_the_drawn_order", arrows),
        ("shell::k0129_pptx_rtl_selection_is_the_drawn_pieces_of_the_selected_characters", selection),
        ("shell::k0129_pptx_rtl_typing_undo_and_ime_at_the_caret", typing_undo_ime),
        ("shell::k0129_pptx_reading_order_buttons_on_the_home_toolbar", reading_order_buttons),
        ("shell::k0129_pptx_rtl_ctrl_arrows_go_by_words_in_the_text_order_and_delete_keys_are_logical", ctrl_arrows_and_deletes),
    ]
}

fn caret_at(s: &mut Scenario, i: usize) {
    s.update(|e, _, cx| {
        if let Some(t) = e.text_editing_mut() {
            t.caret = i;
            t.anchor = i;
        }
        cx.notify();
    });
    s.settle();
}

/// The caret rectangle (x, y, height) as drawn.
fn caret_rect(s: &mut Scenario) -> (f32, f32, f32) {
    s.with(|e, _| {
        let (c, _) = e.caret_marks().expect("marks").rects(true).expect("drawn");
        let c = c.expect("a caret");
        (f32::from(c.origin.x), f32::from(c.origin.y), f32::from(c.size.height))
    })
}

fn caret_of(s: &mut Scenario) -> usize {
    s.with(|e, _| e.text_editing().map_or(usize::MAX, |t| t.caret))
}

fn text_of(s: &mut Scenario) -> String {
    s.with(|e, _| e.edited_text().unwrap_or_default())
}

/// The drawn x of the caret before each of the characters and after the last.
fn xs(s: &mut Scenario, n: usize) -> Vec<f32> {
    (0..=n)
        .map(|i| {
            caret_at(s, i);
            caret_rect(s).0
        })
        .collect()
}

fn begin(shape: usize) -> Scenario {
    let mut s = Scenario::open("test/editing/k0129-pptx-rtl-caret.pptx");
    s.click_shape(shape);
    assert!(s.with(|e, _| e.text_editing().is_some()), "the click edits the text");
    s.settle();
    s
}

const MIXED: &str = "\u{5d0}\u{5d1}\u{5d2} abc \u{5d3}\u{5d4}\u{5d5}";

/// T71-1: in a Hebrew word (rtl) the caret before the first letter is at its right edge, each later place is to the left, and a click on the left half of a letter puts the caret after it.
fn click_and_caret() {
    {
        let mut s = begin(0);
        let x = xs(&mut s, 3);
        assert!(x[0] > x[1] && x[1] > x[2] && x[2] > x[3], "places run right to left: {x:?}");
        let (_, y, h) = caret_rect(&mut s);
            for i in 0..3 {
            let (right, left) = (x[i], x[i + 1]);
            s.click((left + (right - left) * 0.25, y + h / 2.0));
            assert_eq!(caret_of(&mut s), i + 1, "left half of letter {i} is after it");
            s.click((left + (right - left) * 0.75, y + h / 2.0));
            assert_eq!(caret_of(&mut s), i, "right half of letter {i} is before it");
        }
        // Beyond the line's ends: left of the last letter is the end, right of the first is the start.
        s.click((x[3] - 20.0, y + h / 2.0));
        assert_eq!(caret_of(&mut s), 3, "left of the line");
        s.click((x[0] + 5.0, y + h / 2.0));
        assert_eq!(caret_of(&mut s), 0, "right of the first letter");
    }
    // A left to right paragraph is as before.
    let mut s = begin(2);
    let x = xs(&mut s, 3);
    assert!(x[0] < x[1] && x[1] < x[2] && x[2] < x[3], "left to right: {x:?}");
    let (_, y, h) = caret_rect(&mut s);
    s.click((x[0] + (x[1] - x[0]) * 0.25, y + h / 2.0));
    assert_eq!(caret_of(&mut s), 0);
    s.click((x[0] + (x[1] - x[0]) * 0.75, y + h / 2.0));
    assert_eq!(caret_of(&mut s), 1);
}

/// T71-2 (measured on PowerPoint 365 with the keys sent to its window): in a paragraph that runs right to left Left is the next character of the text and Right the one before,
/// also through a line of mixed text (Left from the start goes 0, 1, 2 ... to the end; Right from the end goes back), over a selection Left is its end and Right its start, and Home and
/// End are the line's start and end. In a left to right paragraph the keys are the usual ones.
fn arrows() {
    let walk = |s: &mut Scenario, from: usize, key: &str, n: usize| -> Vec<usize> {
        caret_at(s, from);
        let mut seen = vec![caret_of(s)];
        for _ in 0..n {
            s.key(key);
            seen.push(caret_of(s));
        }
        seen
    };
    // "mixed": a Hebrew word, "abc", a Hebrew word (11 characters); "five": five runs (13).
    for (shape, len) in [(1, 11), (4, 13)] {
        let mut s = begin(shape);
        let up: Vec<usize> = (0..=len).chain([len]).collect();
        assert_eq!(walk(&mut s, 0, "left", len + 1), up, "shape {shape}: Left goes forward in the text");
        let down: Vec<usize> = (0..=len).rev().chain([0]).collect();
        assert_eq!(walk(&mut s, len, "right", len + 1), down, "shape {shape}: Right goes back");
        assert_eq!(walk(&mut s, 0, "right", 2), vec![0, 0, 0], "shape {shape}: Right at the start stays");
        assert_eq!(walk(&mut s, len, "left", 2), vec![len; 3], "shape {shape}: Left at the end stays");
    }
    // The Hebrew word: Left is the next letter; Shift+Left extends forward.
    {
        let mut s = begin(0);
        caret_at(&mut s, 0);
        s.key("left");
        assert_eq!(caret_of(&mut s), 1, "Left in a right to left word is the next letter");
        s.key("right");
        assert_eq!(caret_of(&mut s), 0);
        s.key("shift-left");
        s.key("shift-left");
        assert_eq!(s.with(|e, _| e.text_editing().unwrap().range()), 0..2);
        // Left over a selection is its end, Right its start.
        s.key("left");
        assert_eq!(caret_of(&mut s), 2, "Left over a selection goes to its end");
        s.update(|e, _, cx| {
            if let Some(t) = e.text_editing_mut() {
                t.anchor = 1;
                t.caret = 3;
            }
            cx.notify();
        });
        s.key("right");
        assert_eq!(caret_of(&mut s), 1, "Right over a selection goes to its start");
    }
    // Home and End in a line of mixed text.
    {
        let mut s = begin(1);
        for at in [5, 9] {
            caret_at(&mut s, at);
            s.key("home");
            assert_eq!(caret_of(&mut s), 0, "Home from {at}");
            caret_at(&mut s, at);
            s.key("end");
            assert_eq!(caret_of(&mut s), 11, "End from {at}");
        }
    }
    // Left to right paragraph: the usual keys.
    {
        let mut s = begin(2);
        caret_at(&mut s, 1);
        s.key("left");
        assert_eq!(caret_of(&mut s), 0);
        s.key("right");
        s.key("right");
        assert_eq!(caret_of(&mut s), 2);
    }
}

/// K0129 T71 (measured on PowerPoint 365, Hebrew + "abc" + Hebrew in a right to left paragraph): Ctrl+Left goes on to the next word of the text (0, 4, 8, 11) and Ctrl+Right back
/// (11, 8, 4, 0, in the text's order, not the drawn one); Backspace takes away the character before the caret and Delete the one after it, as in a left to right paragraph.
fn ctrl_arrows_and_deletes() {
    let mut s = begin(1);
    // The word keys of the platform (macOS: Alt+arrows; elsewhere Ctrl+arrows).
    let (word_left, word_right) = if cfg!(target_os = "macos") { ("alt-left", "alt-right") } else { ("ctrl-left", "ctrl-right") };
    let walk = |s: &mut Scenario, from: usize, key: &str| -> Vec<usize> {
        caret_at(s, from);
        let mut seen = vec![caret_of(s)];
        for _ in 0..4 {
            s.key(key);
            seen.push(caret_of(s));
        }
        seen
    };
    // Forward by words: to the start of the next word where Ctrl+arrow is the word key (Windows, Linux: 0, 4, 8, 11), to the end of the word where Option+arrow is (macOS: 0, 3, 7, 11).
    let forward = if cfg!(target_os = "macos") { vec![0, 3, 7, 11, 11] } else { vec![0, 4, 8, 11, 11] };
    assert_eq!(walk(&mut s, 0, word_left), forward, "the word key goes forward by words");
    assert_eq!(walk(&mut s, 11, word_right), vec![11, 8, 4, 0, 0], "Ctrl+Right goes back by words");
    assert_eq!(walk(&mut s, 11, word_left), vec![11; 5], "Ctrl+Left at the end stays");
    assert_eq!(walk(&mut s, 0, word_right), vec![0; 5], "Ctrl+Right at the start stays");
    // Delete keys.
    let before = text_of(&mut s);
    caret_at(&mut s, 3);
    s.key("backspace");
    let chars: Vec<char> = before.chars().collect();
    let expected: String = chars.iter().enumerate().filter(|(i, _)| *i != 2).map(|(_, c)| *c).collect();
    assert_eq!(text_of(&mut s), expected, "Backspace takes away the character before the caret");
    assert_eq!(caret_of(&mut s), 2);
    s.key("cmd-z");
    caret_at(&mut s, 3);
    s.key("delete");
    let expected: String = chars.iter().enumerate().filter(|(i, _)| *i != 3).map(|(_, c)| *c).collect();
    assert_eq!(text_of(&mut s), expected, "Delete takes away the character after the caret");
    drop(s);
    // A left to right paragraph keeps the usual ones.
    let mut ltr = begin(2);
    assert!(walk(&mut ltr, 0, word_right)[1] > 0, "Ctrl+Right goes forward in a left to right paragraph");
}

fn selection_rects(s: &mut Scenario, from: usize, to: usize) -> Vec<(f32, f32)> {
    s.update(|e, _, cx| {
        if let Some(t) = e.text_editing_mut() {
            t.anchor = from;
            t.caret = to;
        }
        cx.notify();
    });
    s.settle();
    s.with(|e, _| e.caret_marks().unwrap().rects(true).unwrap().1.iter().map(|r| (f32::from(r.origin.x), f32::from(r.origin.x + r.size.width))).collect())
}

/// T71-3: the selection of text that is drawn out of its order is the rectangles of its drawn pieces: one for characters next to each other.
fn selection() {
    {
        let mut s = begin(1);
        let len = 11;
        let x = xs(&mut s, len);
        // The Hebrew word (0..3) is one piece, from the left edge of the last letter to the right edge of the first.
        let one = selection_rects(&mut s, 0, 3);
        assert_eq!(one.len(), 1, "{one:?}");
        assert!((one[0].1 - x[0]).abs() < 0.6 && (one[0].0 - x[3]).abs() < 0.6, "{one:?} against {x:?}");
        // From the last letter of the first word to the first letter of the second: all next to each other on the drawn line.
        let across = selection_rects(&mut s, 2, 9);
        assert_eq!(across.len(), 1, "{across:?}");
        // "abc" selected whole is as wide as its places.
        let abc = selection_rects(&mut s, 4, 7);
        assert_eq!(abc.len(), 1);
        assert!((abc[0].0 - x[4]).abs() < 0.6 && (30.0..50.0).contains(&(abc[0].1 - abc[0].0)), "{abc:?} against {x:?}");
        assert_eq!(selection_rects(&mut s, 0, len).len(), 1);
    }
    // Five runs (alef, "abc", bet, "def", gimel; the spaces between runs are right to left): drawn left to right the line is gimel, "def", bet, "abc", alef, so the selection "abc", bet and "de"
    // is two pieces: "de" (apart from the rest by the "f"), and bet with "abc" and the spaces between.
    {
        let mut s = begin(4);
        let n = text_of(&mut s).chars().count();
        assert_eq!(n, 13);
        let pieces = selection_rects(&mut s, 2, 10);
        assert_eq!(pieces.len(), 2, "{pieces:?}");
        assert!(pieces.windows(2).all(|w| w[0].1 < w[1].0 - 1.0 || w[1].1 < w[0].0 - 1.0), "the pieces are apart: {pieces:?}");
        assert_eq!(selection_rects(&mut s, 0, n).len(), 1, "all of it is one piece");
    }
    // A left to right paragraph: one piece, the width of the places.
    let mut s = begin(2);
    let x = xs(&mut s, 3);
    let r = selection_rects(&mut s, 0, 2);
    assert_eq!(r.len(), 1);
    assert!((r[0].0 - x[0]).abs() < 0.6 && (r[0].1 - x[2]).abs() < 0.6, "{r:?} {x:?}");
}

/// T71-4: a letter typed in a right to left paragraph goes at the caret and Undo and Redo take it out and put it back; an IME's text is the same.
fn typing_undo_ime() {
    {
        let mut s = begin(1);
        caret_at(&mut s, 3);
        s.type_text("x");
        assert_eq!(text_of(&mut s), format!("\u{5d0}\u{5d1}\u{5d2}x{}", &MIXED["\u{5d0}\u{5d1}\u{5d2}".len()..]));
        assert_eq!(caret_of(&mut s), 4);
        s.key("cmd-z");
        assert_eq!(text_of(&mut s), MIXED, "Undo");
        s.key("cmd-shift-z");
        assert!(text_of(&mut s).contains('x'), "Redo");
    }
    // The committed text of an IME goes at the caret.
    let mut s = begin(0);
    caret_at(&mut s, 1);
    s.ime_compose("\u{5d3}");
    s.ime_commit("\u{5d3}");
    assert_eq!(text_of(&mut s), "\u{5d0}\u{5d3}\u{5d1}\u{5d2}", "the IME's text goes at the caret");
    assert_eq!(caret_of(&mut s), 2);
    let after = caret_rect(&mut s).0;
    let before = xs(&mut s, 4);
    assert!((after - before[2]).abs() < 0.01 && before[1] > before[2], "the caret is left of the new letter: {before:?}");
}

/// T71-5: the home toolbar has the buttons "Left-to-Right" and "Right-to-Left" (the same ids as on the document screen): the one for the paragraph's direction is on, pressing the other sets
/// `a:pPr/@rtl` of the paragraph in one undoable step, the text is then drawn from the right and the caret goes to the other side.
fn reading_order_buttons() {
    let mut s = begin(2);
    let (ltr, rtl) = ("set-reading-order-left-to-right", "set-reading-order-right-to-left");
    let state = |s: &mut Scenario, id: &str| s.toolbar_state(id).map(|t| (t.enabled, t.on));
    let is_rtl = |s: &mut Scenario| s.with(|e, _| e.edited_body().map(|b| b.paragraphs[0].right_to_left));
    assert_eq!((state(&mut s, ltr), state(&mut s, rtl)), (Some((true, true)), Some((true, false))), "a left to right paragraph: its button is on");
    caret_at(&mut s, 0);
    let before = caret_rect(&mut s).0;
    s.toolbar(rtl);
    assert_eq!(is_rtl(&mut s), Some(true));
    assert_eq!((state(&mut s, ltr), state(&mut s, rtl)), (Some((true, false)), Some((true, true))));
    // Left to right "abc" in a right to left paragraph is still drawn left to right, so only the paragraph's own edges change: the key moves the other way now.
    s.key("left");
    assert_eq!(caret_of(&mut s), 1, "Left is the next character in a right to left paragraph");
    s.key("cmd-z");
    assert_eq!(is_rtl(&mut s), Some(false), "Undo");
    s.key("cmd-shift-z");
    assert_eq!(is_rtl(&mut s), Some(true), "Redo");
    s.toolbar(ltr);
    assert_eq!(is_rtl(&mut s), Some(false));
    assert_eq!((state(&mut s, ltr), state(&mut s, rtl)), (Some((true, true)), Some((true, false))));
    caret_at(&mut s, 0);
    assert!((caret_rect(&mut s).0 - before).abs() < 0.01);
}
