// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0193 (design `tasks/doc/test-design/K0193.md`; the numbers T1… are that document's): the AI panel's words are selected by a drag of the pointer; when the pointer is let go a small
//! square button with rounded corners and the copy icon stands at the lower right of the selection's last character and copies the selection; Ctrl+C (Mac: ⌘C) copies it too.
//!
//! The scenarios read only what the person sees and gets: where the parts are drawn (the probe's bounds), the pixels, and the clipboard. The marks they read (the implementer draws them):
//! - `ai-bubble-{i}`: the bounds of the bubble of `ai_chat.messages[i]` (the user's and the AI's alike), recorded with `button_probe::record_bounds` when drawn;
//! - `ai-panel-log`: the bounds of the conversation's view (what the panel shows of it);
//! - `ai-panel-copy-selection`: the copy button (`button_probe::observe` or `record_bounds`);
//! - `ai-panel-proposal`, `ai-panel-error`: the bounds of the card of the changes that wait (変更案) and of the error card.
//!
//! They were written before the implementation (`ignored()`, failing); they are in `all()` now.
use super::{Scenario, button_probe as buttons};
use crate::ai::chat::ChatMsg;
use gpui_kit::*;

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0193_t1_a_drag_over_the_ais_words_selects_them_and_shows_the_selection", t1_drag_selects_and_shows),
        ("shell::k0193_t2_the_button_comes_when_the_pointer_is_let_go_not_before", t2_button_on_pointer_up),
        ("shell::k0193_t3_the_button_is_small_square_with_rounded_corners_and_an_icon_in_light_and_dark", t3_button_look),
        ("shell::k0193_t4_the_button_is_at_the_lower_right_of_the_selections_last_character", t4_button_place),
        ("shell::k0193_t5_the_button_copies_the_selection", t5_button_copies),
        ("shell::k0193_t6_the_key_copies_the_selection_on_the_three_screens", t6_key_copies_on_three_screens),
        ("shell::k0193_t7_the_users_words_are_copied_as_they_were_typed", t7_users_words),
        ("shell::k0193_t8_markdown_is_copied_as_it_is_shown", t8_markdown_as_shown),
        ("shell::k0193_t9_a_selection_over_two_bubbles_is_copied_in_order", t9_two_bubbles),
        ("shell::k0193_t10_a_drag_backwards_selects_the_same", t10_backwards),
        ("shell::k0193_t11_a_wrapped_line_is_copied_without_a_new_line", t11_wrapped_line),
        ("shell::k0193_t12_a_click_without_a_drag_selects_nothing_and_the_key_does_not_copy_the_panel", t12_click_no_selection),
        ("shell::k0193_t13_the_selection_and_its_button_go_when_the_person_clicks_elsewhere", t13_selection_goes),
        ("shell::k0193_t14_a_new_drag_replaces_the_selection", t14_new_drag),
        ("shell::k0193_t15_the_selection_follows_the_scroll", t15_scroll),
        ("shell::k0193_t16_the_button_stays_inside_the_conversation_at_its_edges", t16_button_inside),
        ("shell::k0193_t17_narrow_and_wide_panels", t17_narrow_and_wide),
        ("shell::k0193_t18_the_key_in_the_input_copies_the_inputs_text", t18_input_keeps_its_copy),
        ("shell::k0193_t19_a_new_message_keeps_the_selection", t19_new_message_keeps),
        ("shell::k0193_t20_the_documents_zoom_does_not_move_the_selection", t20_document_zoom),
        ("shell::k0193_t21_the_button_is_one_part_with_the_copy_icon", t21_one_part),
        ("shell::k0193_t28_the_words_of_the_proposal_card_are_selected_and_copied", t28_proposal_card),
        ("shell::k0193_t29_the_words_of_the_error_card_are_selected_and_copied", t29_error_card),
    ]
}

/// None waits any more (the implementation is in `ai/select.rs`).
pub fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const SENTINEL: &str = "K0193-before";
/// A reply of Markdown: a heading, strong text in a list, a table, code, a quote and a link (K0138's `REPLY`).
const REPLY: &str = "### 主な新機能\n\n- **ChatGPT との連携**\n  - OpenAI の API キーで使えます\n- **Gemini との連携**\n\n| 機能 | 状態 |\n|---|---|\n| 検索 | 済 |\n\n```\nlet x = 1;\n```\n\n> 引用\n\n詳しくは [こちら](https://example.com) へ。\n";
/// The user's words with Markdown's marks: they are shown as typed (K0138 M9).
const USER: &str = "**これは私の言葉** です # 記号";
/// A plain reply of one paragraph that wraps over several lines in a 300 px panel (ASCII: the width of a character is known to be small).
const LONG: &str = "alpha bravo charlie delta echo foxtrot golf hotel india juliet kilo lima mike november oscar papa quebec romeo sierra tango uniform victor whiskey xray yankee zulu";

fn open_panel_on(file: &str) -> Scenario {
    use crate::ai::connection::{self, Connection, Service, Status};
    connection::replace_vault_for_scenarios();
    connection::save(&Connection { id: "k193".into(), name: "k193".into(), service: Service::Compat, base_url: "http://127.0.0.1:9/v1".into(), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("k193");
    let mut s = Scenario::open(file);
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    s
}

fn open_panel() -> Scenario {
    open_panel_on("test/editing/xlsx-sales.xlsx")
}

fn put(s: &mut Scenario, messages: Vec<ChatMsg>) {
    s.update(move |e, _, cx| {
        e.ai_chat.messages = messages;
        cx.notify();
    });
    for _ in 0..3 {
        s.settle();
    }
}

/// Draw again with the probe cleared: the bounds are this frame's.
fn fresh(s: &mut Scenario) {
    buttons::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn bubble(s: &mut Scenario, i: usize) -> Bounds<Pixels> {
    fresh(s);
    buttons::bounds(&format!("ai-bubble-{i}")).unwrap_or_else(|| panic!("the bubble of message {i} is drawn and marked `ai-bubble-{i}` (drawn: {:?})", buttons::all()))
}

fn log_bounds(s: &mut Scenario) -> Bounds<Pixels> {
    fresh(s);
    buttons::bounds("ai-panel-log").unwrap_or_else(|| panic!("the conversation's view is marked `ai-panel-log` (drawn: {:?})", buttons::all()))
}

fn copy_button(s: &mut Scenario) -> Option<Bounds<Pixels>> {
    fresh(s);
    buttons::bounds("ai-panel-copy-selection")
}

fn set_clipboard(s: &mut Scenario, text: &str) {
    let text = text.to_string();
    s.update(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(text)));
}

fn clipboard(s: &mut Scenario) -> String {
    s.with(|_, cx| cx.read_from_clipboard().and_then(|i| i.text())).unwrap_or_default()
}

/// The key that copies on this system: ⌘C on a Mac, Ctrl+C on Windows and Linux (the scenarios' "cmd" is the system's own).
fn copy_key(s: &mut Scenario) {
    s.key("cmd-c");
}

fn f(p: Pixels) -> f32 {
    f32::from(p)
}

/// The middle of the first line of a bubble, `frac` of its width from its left (the bubble's padding is 8 px left and right, 4 px over and under; a line of 14 px text is about 20 px).
fn first_line(b: Bounds<Pixels>, frac: f32) -> (f32, f32) {
    (f(b.left()) + 8. + (f(b.size.width) - 16.) * frac, f(b.top()) + 4. + 10.)
}

/// Before the first character of the bubble, and after its last (inside the bubble's padding).
fn start_of(b: Bounds<Pixels>) -> (f32, f32) {
    (f(b.left()) + 3., f(b.top()) + 14.)
}
fn end_of(b: Bounds<Pixels>) -> (f32, f32) {
    (f(b.right()) - 3., f(b.bottom()) - 8.)
}

/// The whole of bubble `i`, by a drag from before its first character to after its last.
fn select_bubble(s: &mut Scenario, i: usize) {
    let b = bubble(s, i);
    s.drag(start_of(b), end_of(b));
}

fn copied_by_key(s: &mut Scenario) -> String {
    set_clipboard(s, SENTINEL);
    copy_key(s);
    clipboard(s)
}

/// The window's picture, as a function from a point (logical pixels) to its colour.
struct Picture {
    width: u32,
    scale: f32,
    pixels: Vec<u8>,
}

impl Picture {
    fn take(s: &mut Scenario) -> Self {
        let (width, pixels) = s.picture();
        // The scenarios' window is 1200 px wide (`open_panel_on`): the picture's width over it is the scale.
        let scale = width as f32 / 1200.;
        Self { width, scale, pixels }
    }
    fn at(&self, x: f32, y: f32) -> [i32; 3] {
        let (px_, py_) = ((x * self.scale) as u32, (y * self.scale) as u32);
        let i = ((py_ * self.width + px_) * 4) as usize;
        [self.pixels[i] as i32, self.pixels[i + 1] as i32, self.pixels[i + 2] as i32]
    }
}

fn distance(a: [i32; 3], b: [i32; 3]) -> i32 {
    (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()
}

/// T1 (R1, R1a): a drag over the AI's words selects them: the selected part is drawn otherwise than before (in light and dark), and ⌘C / Ctrl+C gives a piece of the words.
fn t1_drag_selects_and_shows() {
    let _probe = buttons::Probe::new();
    for dark in [false, true] {
        let mut s = open_panel();
        s.with_app(|app| crate::palette::follow(if dark { WindowAppearance::Dark } else { WindowAppearance::Light }, None, app));
        put(&mut s, vec![ChatMsg::user("質問"), ChatMsg::assistant(LONG)]);
        let b = bubble(&mut s, 1);
        let (x0, y) = first_line(b, 0.0);
        let (x1, _) = first_line(b, 0.6);
        let before = Picture::take(&mut s);
        s.drag((x0, y), (x1, y));
        fresh(&mut s);
        let after = Picture::take(&mut s);
        // The selected run (between the two points, on the first line) changes colour at many places: the highlight.
        let mut changed = 0;
        let mut x = x0 + 4.;
        while x < x1 - 4. {
            for dy in [-6., -3., 0., 3., 6.] {
                if distance(before.at(x, y + dy), after.at(x, y + dy)) > 30 {
                    changed += 1;
                }
            }
            x += 2.;
        }
        assert!(changed > 20, "dark {dark}: the selection is drawn ({changed} places changed under it)");
        let copied = copied_by_key(&mut s);
        assert!(!copied.is_empty() && copied != SENTINEL, "dark {dark}: the key copied the selection: {copied:?}");
        assert!(LONG.starts_with(copied.trim_end()) && copied.trim_end().len() < LONG.len(), "dark {dark}: a piece from the start of the words, not all of them: {copied:?}");
    }
}

/// T2 (R2): the button is not there while the button of the mouse is down (the drag goes on); it comes when the pointer is let go.
fn t2_button_on_pointer_up() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::assistant(LONG)]);
    assert!(copy_button(&mut s).is_none(), "no selection: no button");
    let b = bubble(&mut s, 0);
    let (x0, y) = first_line(b, 0.0);
    let (x1, _) = first_line(b, 0.5);
    let (from, to) = (point(px(x0), px(y)), point(px(x1), px(y)));
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: from, ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: from, click_count: 1, ..Default::default() }),
        PlatformInput::MouseMove(MouseMoveEvent { position: to, pressed_button: Some(MouseButton::Left), ..Default::default() }),
    ]);
    assert!(copy_button(&mut s).is_none(), "while the button of the mouse is down: no copy button yet");
    s.dispatch(vec![PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: to, click_count: 1, ..Default::default() })]);
    assert!(copy_button(&mut s).is_some(), "let go: the copy button");
}

/// T3 (R3): the button is small (14 to 32 px), square, its corners are rounded (the corner pixel is the ground, the middle of its edge is not), and it has an icon (pixels of another colour inside) — in light and
/// dark.
fn t3_button_look() {
    let _probe = buttons::Probe::new();
    for dark in [false, true] {
        let mut s = open_panel();
        s.with_app(|app| crate::palette::follow(if dark { WindowAppearance::Dark } else { WindowAppearance::Light }, None, app));
        put(&mut s, vec![ChatMsg::assistant(LONG)]);
        let b = bubble(&mut s, 0);
        s.drag(first_line(b, 0.0), first_line(b, 0.4));
        let c = copy_button(&mut s).unwrap_or_else(|| panic!("dark {dark}: the button"));
        let (w, h) = (f(c.size.width), f(c.size.height));
        assert!((14. ..=32.).contains(&w) && (w - h).abs() <= 1., "dark {dark}: small and square: {w} x {h}");
        let p = Picture::take(&mut s);
        let (l, t) = (f(c.left()), f(c.top()));
        let corner = p.at(l + 0.5, t + 0.5);
        let edge = p.at(l + w / 2., t + 0.5);
        // What is around the button is the bubble's ground, taken where there is no text: the bubble's top padding (the button stands over the next line's words, so a point beside it can be on a letter).
        // Two points of the padding say the same colour, which shows neither is on a letter.
        let bubble = bubble(&mut s, 0);
        let ground = |dx: f32| p.at(f(bubble.left()) + f(bubble.size.width) / 2. + dx, f(bubble.top()) + 1.5);
        assert!(distance(ground(0.), ground(5.)) <= 6, "dark {dark}: the bubble's padding is plain ground ({:?} / {:?})", ground(0.), ground(5.));
        let outside = ground(0.);
        assert!(distance(edge, outside) > 12, "dark {dark}: the edge of the button stands out from what is around it ({edge:?} / {outside:?})");
        assert!(distance(corner, outside) * 2 < distance(edge, outside), "dark {dark}: the corner is rounded (corner {corner:?}, edge {edge:?}, outside {outside:?})");
        let inner = p.at(l + w / 2., t + 2.);
        let mut icon = 0;
        let mut y = t + h * 0.25;
        while y < t + h * 0.75 {
            let mut x = l + w * 0.25;
            while x < l + w * 0.75 {
                if distance(p.at(x, y), inner) > 60 {
                    icon += 1;
                }
                x += 1.;
            }
            y += 1.;
        }
        assert!(icon >= 4, "dark {dark}: an icon is drawn in the button ({icon} pixels)");
    }
}

/// T4 (R4): the button's upper left is at the lower right of the last character selected: not left of the character, not above the middle of its line, and near it (a character and a line).
fn t4_button_place() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::assistant(LONG)]);
    let b = bubble(&mut s, 0);
    for frac in [0.3, 0.7] {
        let (x0, y) = first_line(b, 0.0);
        let (x1, _) = first_line(b, frac);
        s.drag((x0, y), (x1, y));
        let c = copy_button(&mut s).expect("the button");
        let (l, t) = (f(c.left()), f(c.top()));
        assert!(l >= x1 - 12. && l <= x1 + 28., "the button is right of the last character (its left {l}, the drag ended at {x1})");
        assert!(t >= y - 2. && t <= y + 30., "the button is under the last character's line (its top {t}, the line's middle {y})");
    }
    // The end on the second line: the button follows it there.
    let (x0, y0) = first_line(b, 0.0);
    let (x1, y1) = (f(b.left()) + 8. + (f(b.size.width) - 16.) * 0.4, y0 + 20.);
    s.drag((x0, y0), (x1, y1));
    let c = copy_button(&mut s).expect("the button");
    assert!(f(c.top()) >= y1 - 2. && f(c.left()) >= x1 - 12., "the button follows the end on the second line: {c:?} (end {x1}, {y1})");
}

/// T5 (R5): a click on the button puts the selection on the clipboard (the press on the button does not lose the selection first).
fn t5_button_copies() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::user("質問"), ChatMsg::assistant(LONG)]);
    select_bubble(&mut s, 1);
    set_clipboard(&mut s, SENTINEL);
    let c = copy_button(&mut s).expect("the button");
    s.click((f(c.center().x), f(c.center().y)));
    assert_eq!(clipboard(&mut s).trim_end(), LONG, "the button copied the whole reply");
    // A piece: only the piece.
    let b = bubble(&mut s, 1);
    s.drag(first_line(b, 0.0), first_line(b, 0.3));
    set_clipboard(&mut s, SENTINEL);
    let c = copy_button(&mut s).expect("the button");
    s.click((f(c.center().x), f(c.center().y)));
    let copied = clipboard(&mut s);
    assert!(copied != SENTINEL && !copied.is_empty() && LONG.starts_with(copied.trim_end()) && copied.len() < LONG.len(), "the piece: {copied:?}");
}

/// T6 (R6): with a selection, ⌘C (Mac) / Ctrl+C (Windows, Linux) copies the selection, on the document, sheet and slide screens (each has its own copy of the document's selection; the panel's selection
/// comes first while it is there).
fn t6_key_copies_on_three_screens() {
    let _probe = buttons::Probe::new();
    for file in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = open_panel_on(file);
        put(&mut s, vec![ChatMsg::user("質問"), ChatMsg::assistant(LONG)]);
        select_bubble(&mut s, 1);
        assert_eq!(copied_by_key(&mut s).trim_end(), LONG, "{file}: the key copied the panel's selection");
    }
}

/// T7 (R7): the user's own words are copied as typed (the marks of Markdown are kept: they are shown so).
fn t7_users_words() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::user(USER), ChatMsg::assistant("答え")]);
    select_bubble(&mut s, 0);
    assert_eq!(copied_by_key(&mut s).trim_end(), USER);
}

/// T8 (R8): a reply of Markdown is copied as it is shown: the words of the heading, the list, the table's cells, the code, the quote and the link, in order, with no marks of Markdown; the items of the list
/// on lines of their own; the code as it is.
fn t8_markdown_as_shown() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    s.update(|e, _, cx| {
        e.sidebar_width = 600.;
        cx.notify();
    });
    put(&mut s, vec![ChatMsg::user("質問"), ChatMsg::assistant(REPLY)]);
    select_bubble(&mut s, 1);
    let copied = copied_by_key(&mut s);
    let words = ["主な新機能", "ChatGPT との連携", "OpenAI の API キーで使えます", "Gemini との連携", "機能", "状態", "検索", "済", "let x = 1;", "引用", "こちら"];
    let mut from = 0;
    for w in words {
        let at = copied[from..].find(w).unwrap_or_else(|| panic!("{w:?} is copied after what comes before it: {copied:?}"));
        from += at + w.len();
    }
    for mark in ["###", "**", "|---", "```", "](https://", "> 引用"] {
        assert!(!copied.contains(mark), "no mark of Markdown {mark:?}: {copied:?}");
    }
    let (a, b) = (copied.find("ChatGPT との連携").unwrap(), copied.find("OpenAI の API").unwrap());
    assert!(copied[a..b].contains('\n'), "the items are on lines of their own: {copied:?}");
    let (c, d) = (copied.find("検索").unwrap(), copied.find("済").unwrap());
    assert!(!copied[c..d].contains('\n'), "the cells of a row are on one line: {copied:?}");
}

/// T9 (R9): a drag from the first bubble into the third copies the words of the three, in the order shown, a bubble's words on lines of their own.
fn t9_two_bubbles() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::user("最初の質問"), ChatMsg::assistant("最初の答え"), ChatMsg::user("次の質問")]);
    let (a, c) = (bubble(&mut s, 0), bubble(&mut s, 2));
    s.drag(start_of(a), end_of(c));
    let copied = copied_by_key(&mut s);
    let (x, y, z) = (copied.find("最初の質問"), copied.find("最初の答え"), copied.find("次の質問"));
    assert!(matches!((x, y, z), (Some(x), Some(y), Some(z)) if x < y && y < z), "the three in order: {copied:?}");
    let (x, y) = (x.unwrap(), y.unwrap());
    assert!(copied[x..y].contains('\n'), "a bubble's words on lines of their own: {copied:?}");
    assert!(copy_button(&mut s).is_some(), "the button for a selection over bubbles too");
}

/// T10 (R1): a drag from the end to the start selects what the drag from the start to the end does.
fn t10_backwards() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::assistant(LONG)]);
    let b = bubble(&mut s, 0);
    let (p, q) = (first_line(b, 0.1), first_line(b, 0.7));
    s.drag(p, q);
    let forward = copied_by_key(&mut s);
    s.drag(q, p);
    let backward = copied_by_key(&mut s);
    assert!(!forward.is_empty() && forward != SENTINEL && forward == backward, "the same both ways: {forward:?} / {backward:?}");
    assert!(copy_button(&mut s).is_some(), "the button after a backward drag too");
}

/// T11 (R8): a paragraph that the panel wraps is one line on the clipboard (a wrap is not a new line).
fn t11_wrapped_line() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::assistant(LONG)]);
    let b = bubble(&mut s, 0);
    assert!(f(b.size.height) > 50., "setup: the reply wraps in the panel ({b:?})");
    select_bubble(&mut s, 0);
    let copied = copied_by_key(&mut s);
    assert_eq!(copied.trim_end(), LONG, "one line, as written");
}

/// T12 (R10): a click on the words (no drag) selects nothing: no button, and the key does not put the panel's words (nor an empty text) on the clipboard.
fn t12_click_no_selection() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::assistant(LONG)]);
    let b = bubble(&mut s, 0);
    s.click(first_line(b, 0.3));
    assert!(copy_button(&mut s).is_none(), "a click: no button");
    let copied = copied_by_key(&mut s);
    assert!(!copied.is_empty() && !LONG.contains(copied.trim()), "the key put none of the panel's words on the clipboard: {copied:?}");
}

/// T13 (R11): the selection and its button go when the person clicks elsewhere in the conversation, in the document, or presses Esc in the conversation; then the key copies the document's selection again
/// (the sheet's cell), not the panel's.
fn t13_selection_goes() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::user("質問"), ChatMsg::assistant(LONG)]);
    // Elsewhere in the conversation (below the last bubble).
    select_bubble(&mut s, 1);
    assert!(copy_button(&mut s).is_some(), "setup: the button");
    let log = log_bounds(&mut s);
    s.click((f(log.center().x), f(log.bottom()) - 10.));
    assert!(copy_button(&mut s).is_none(), "a click in the conversation's empty place: the button is gone");
    let copied = copied_by_key(&mut s);
    assert!(!copied.trim().is_empty() && !LONG.contains(copied.trim()), "the old selection is not copied (nor an empty text): {copied:?}");
    // In the document: the sheet's cell is selected and the key copies it.
    select_bubble(&mut s, 1);
    let work = s.with(|e, _| e.workspace_bounds).expect("the workspace");
    s.click((f(work.left()) + 120., f(work.top()) + 60.));
    assert!(copy_button(&mut s).is_none(), "a click in the document: the button is gone");
    let copied = copied_by_key(&mut s);
    let first_words: String = LONG.chars().take(8).collect();
    assert!(copied != SENTINEL && !copied.contains(&first_words), "the key copies the sheet's cell again, not the panel: {copied:?}");
    // Esc in the conversation.
    select_bubble(&mut s, 1);
    s.key("escape");
    assert!(copy_button(&mut s).is_none(), "Esc: the button is gone");
}

/// T14 (R11): a new drag replaces the selection: the button moves to the new end and the key copies the new piece.
fn t14_new_drag() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::user("最初の質問"), ChatMsg::assistant(LONG)]);
    select_bubble(&mut s, 0);
    let first = copy_button(&mut s).expect("the button");
    select_bubble(&mut s, 1);
    let second = copy_button(&mut s).expect("the button");
    assert!(f(second.top()) > f(first.top()) + 10., "the button moved to the new end: {first:?} -> {second:?}");
    assert_eq!(copied_by_key(&mut s).trim_end(), LONG, "the new piece only");
}

/// T15 (R12): in a long conversation scrolled to the middle, a drag selects the words under the pointer (not those under it before the scroll); the wheel moves the button with the selection (or hides
/// it when the end is out of the view) and the selection stays.
fn t15_scroll() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    let messages: Vec<ChatMsg> = (0..40).map(|n| if n % 2 == 0 { ChatMsg::user(format!("質問 {n}")) } else { ChatMsg::assistant(format!("答え {n} {LONG}")) }).collect();
    put(&mut s, messages);
    s.update(|e, _, cx| {
        let mid = -e.ai_chat.scroll.max_offset().y / 2.;
        e.ai_chat.scroll.set_offset(point(px(0.), mid));
        cx.notify();
    });
    s.settle();
    let log = log_bounds(&mut s);
    // A bubble of the AI in the view's upper half.
    let n = (1..40).step_by(2).find(|n| {
        fresh(&mut s);
        buttons::bounds(&format!("ai-bubble-{n}")).is_some_and(|b| f(b.top()) > f(log.top()) + 10. && f(b.bottom()) < f(log.center().y))
    });
    let n = n.expect("setup: an answer in the upper half of the view");
    select_bubble(&mut s, n);
    let want = format!("答え {n} {LONG}");
    let before = copy_button(&mut s).expect("the button");
    s.wheel((f(log.center().x), f(log.center().y)), 40.);
    s.settle();
    // Either the button moved with the words, or the end went out of the view and the button with it.
    if let Some(after) = copy_button(&mut s) {
        assert!((f(after.top()) - f(before.top())).abs() > 10. && f(after.top()) >= f(log.top()) - 1., "the button moved with the words: {before:?} -> {after:?}");
    }
    assert_eq!(copied_by_key(&mut s).trim_end(), want, "the selection stayed through the scroll");
}

/// T16 (R4a): the button stays inside the conversation's view when the selection ends at its right edge or at its last line.
fn t16_button_inside() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    let messages: Vec<ChatMsg> = (0..21).map(|n| if n % 2 == 0 { ChatMsg::user(format!("質問 {n}")) } else { ChatMsg::assistant(LONG) }).collect();
    put(&mut s, messages);
    s.update(|e, _, cx| {
        let end = -e.ai_chat.scroll.max_offset().y;
        e.ai_chat.scroll.set_offset(point(px(0.), end));
        cx.notify();
    });
    s.settle();
    let log = log_bounds(&mut s);
    // The last bubble (a user's: at the right edge of the view, at its bottom).
    let last = bubble(&mut s, 20);
    s.drag(start_of(last), end_of(last));
    let c = copy_button(&mut s).expect("the button");
    assert!(f(c.right()) <= f(log.right()) + 0.5 && f(c.left()) >= f(log.left()) - 0.5, "inside the view's width: {c:?} in {log:?}");
    assert!(f(c.bottom()) <= f(log.bottom()) + 0.5 && f(c.top()) >= f(log.top()) - 0.5, "inside the view's height: {c:?} in {log:?}");
}

/// T17 (R1, R4a, R6 at the panel's narrowest and a wide one): the narrowest panel (300 px) and a wide one (600 px): the drag, the button inside the view, the key.
fn t17_narrow_and_wide() {
    let _probe = buttons::Probe::new();
    for width in [300., 600.] {
        let mut s = open_panel();
        s.update(move |e, _, cx| {
            e.sidebar_width = width;
            cx.notify();
        });
        put(&mut s, vec![ChatMsg::user("質問"), ChatMsg::assistant(LONG)]);
        let log = log_bounds(&mut s);
        select_bubble(&mut s, 1);
        let c = copy_button(&mut s).unwrap_or_else(|| panic!("width {width}: the button"));
        assert!(f(c.right()) <= f(log.right()) + 0.5, "width {width}: inside the view: {c:?} in {log:?}");
        assert_eq!(copied_by_key(&mut s).trim_end(), LONG, "width {width}: the key");
    }
}

/// T18 (R13): the panel's selection does not take the key from the input: in the input, ⌘C / Ctrl+C copies the input's own selected text.
fn t18_input_keeps_its_copy() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::assistant(LONG)]);
    select_bubble(&mut s, 0);
    s.update(|e, window, cx| {
        if let Some(p) = e.ai_panel.as_ref() {
            p.input().update(cx, |state, cx| state.focus(window, cx));
        }
    });
    s.settle();
    s.type_text("abc");
    s.key("cmd-a");
    assert_eq!(copied_by_key(&mut s), "abc", "the input's text");
}

/// T19 (R12): a message that comes while words are selected (the AI's next answer) does not lose the selection.
fn t19_new_message_keeps() {
    let _probe = buttons::Probe::new();
    let mut s = open_panel();
    put(&mut s, vec![ChatMsg::user("質問"), ChatMsg::assistant(LONG)]);
    select_bubble(&mut s, 1);
    s.update(|e, _, cx| {
        e.ai_chat.messages.push(ChatMsg::user("次の質問"));
        e.ai_chat.messages.push(ChatMsg::assistant("次の答え"));
        cx.notify();
    });
    for _ in 0..3 {
        s.settle();
    }
    assert_eq!(copied_by_key(&mut s).trim_end(), LONG, "the same selection after new messages");
}

/// T20: the document's zoom (50 %, 200 %) does not change the panel: the drag and the key work as at 100 %.
fn t20_document_zoom() {
    let _probe = buttons::Probe::new();
    for zoom in [0.5, 2.0] {
        let mut s = open_panel();
        s.update(move |e, window, cx| e.set_zoom(Some(zoom), window, cx));
        put(&mut s, vec![ChatMsg::user("質問"), ChatMsg::assistant(LONG)]);
        select_bubble(&mut s, 1);
        assert!(copy_button(&mut s).is_some(), "zoom {zoom}: the button");
        assert_eq!(copied_by_key(&mut s).trim_end(), LONG, "zoom {zoom}: the key");
    }
}

/// T21 (R3, a source rule): the button is defined in one place, with the Material icon `content_copy` (the copy icon the screens already use).
fn t21_one_part() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut defining = Vec::new();
    fn walk(dir: &std::path::Path, out: &mut Vec<(std::path::PathBuf, String)>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n != "tests") {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push((path.clone(), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    walk(&root, &mut files);
    for (path, text) in &files {
        let code = text.split("#[cfg(test)]").next().unwrap_or("");
        if code.contains("\"ai-panel-copy-selection\"") {
            defining.push((path.clone(), code.contains("\"content_copy\"")));
        }
    }
    assert_eq!(defining.len(), 1, "the button is made in one file: {defining:?}");
    assert!(defining[0].1, "with the icon content_copy: {defining:?}");
}

/// The panel with a connection to a fake AI on this computer that answers with `script`; `open_panel` with a send.
fn open_panel_with_fake(script: crate::ai::client::fake::Script) -> (Scenario, crate::ai::client::fake::FakeAi) {
    use crate::ai::client::fake::FakeAi;
    use crate::ai::connection::{self, Connection, Service, Status};
    connection::replace_vault_for_scenarios();
    let fake = FakeAi::start(script);
    connection::save(&Connection { id: "k193f".into(), name: "k193f".into(), service: Service::Compat, base_url: format!("{}/v1", fake.url()), env: None, status: Status::Untested, region: String::new(), api_format: Default::default(), reasoning: String::new() });
    connection::select("k193f");
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    (s, fake)
}

fn send_and_wait(s: &mut Scenario, words: &str) {
    let words = words.to_string();
    s.update(move |e, window, cx| {
        if let Some(panel) = e.ai_panel.as_ref() {
            panel.input().update(cx, |state, cx| state.set_value(words, window, cx));
        }
        e.ai_send(window, cx);
    });
    for _ in 0..300 {
        if !s.with(|e, _| e.ai_chat.is_busy()) {
            break;
        }
        s.wait(50);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    for _ in 0..3 {
        s.settle();
    }
}

/// The whole of the card marked `id`, by a drag from its upper left to its lower right; the key's copy.
fn copy_card(s: &mut Scenario, id: &str) -> String {
    fresh(s);
    let card = buttons::bounds(id).unwrap_or_else(|| panic!("the card is drawn and marked `{id}` (drawn: {:?})", buttons::all()));
    s.drag((f(card.left()) + 3., f(card.top()) + 3.), (f(card.right()) - 3., f(card.bottom()) - 3.));
    assert!(copy_button(s).is_some(), "{id}: the copy button");
    copied_by_key(s)
}

/// T28 (R15, the commander's answer 2 of 2026-12-08: every word in the panel is selected): the card of the changes that wait (変更案, with 「確認してから適用する」) is selected by a drag and copied: its title and
/// its lines.
fn t28_proposal_card() {
    use crate::ai::connection::{self, ApplyMode};
    use serde_json::json;
    let _probe = buttons::Probe::new();
    let (mut s, _fake) = open_panel_with_fake(std::sync::Arc::new(|r| {
        let answer = if r.body.contains("\"tool\"") {
            format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices":[{"delta":{"content": "了解"}}]}))
        } else {
            format!("data: {}\n\ndata: [DONE]\n\n", json!({"choices":[{"delta":{"tool_calls":[{"index":0,"id":"c1","function":{"name":"xlsx_set_cells","arguments": json!({"sheet":"月次売上","range":"A1","values":"AI"}).to_string()}}]}}]}))
        };
        (200, answer, vec![])
    }));
    connection::set_apply_mode(ApplyMode::Ask);
    send_and_wait(&mut s, "A1に書いて");
    let lines = s.with(|e, _| e.ai_chat.proposal().map(|p| p.lines()));
    connection::set_apply_mode(ApplyMode::Auto);
    let lines = lines.expect("setup: the card of the change waits");
    let copied = copy_card(&mut s, "ai-panel-proposal");
    for line in lines {
        for piece in line.lines() {
            assert!(copied.contains(piece.trim()), "the card's line {piece:?} is copied: {copied:?}");
        }
    }
}

/// T29 (R15): the error card (the service said no) is selected by a drag and copied: what it says, and its detail.
fn t29_error_card() {
    let _probe = buttons::Probe::new();
    let (mut s, _fake) = open_panel_with_fake(std::sync::Arc::new(|_| (401, r#"{"error":{"code":"invalid_api_key","message":"K0193 detail words"}}"#.into(), vec![])));
    send_and_wait(&mut s, "質問");
    let summary = s.with(|e, _| e.ai_chat.error().map(|e| crate::i18n::text(e.summary).to_string())).expect("setup: the error card");
    let copied = copy_card(&mut s, "ai-panel-error");
    assert!(copied.contains(summary.trim()), "what the card says is copied: {summary:?} in {copied:?}");
}
