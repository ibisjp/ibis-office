// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0138 (design `tasks/doc/test-design/K0138-ai-reply-markdown.md`; M1 to M6, M10 are the unit tests of `shell/markdown_view.rs`): the AI panel draws the replies as Markdown. Here the panel itself:
//! a conversation of a user's message that has Markdown marks, replies with headings, lists, a table and a link, and a streamed reply, is drawn (M9, M6), and the long reply does not stop the panel (M10).
use super::Scenario;
use ibis_office_shell::ai::chat::ChatMsg;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0138_m9_m6_the_panel_draws_replies_as_markdown_and_the_users_words_as_they_are", panel_draws_markdown),
        ("shell::k0138_m10_a_long_reply_does_not_stop_the_panel", long_reply),
        ("shell::k0138_m8_one_reader_and_one_drawing_part", one_reader),
    ]
}

const REPLY: &str = "### 主な新機能\n\n- **ChatGPT との連携**\n  - OpenAI の API キーで使えます\n- **Gemini との連携**\n\n| 機能 | 状態 |\n|---|---|\n| 検索 | 済 |\n\n```\nlet x = 1;\n```\n\n> 引用\n\n詳しくは [こちら](https://example.com) へ。\n";

fn open_panel() -> Scenario {
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 800.);
    s.update(|e, window, cx| e.toggle_ai_panel(window, cx));
    s.settle();
    s
}

fn panel_draws_markdown() {
    let mut s = open_panel();
    s.update(|e, _, cx| {
        e.ai_chat.messages.push(ChatMsg::user("**これは私の言葉** です # 記号"));
        e.ai_chat.messages.push(ChatMsg::assistant(REPLY));
        cx.notify();
    });
    s.settle();
    // The same reply in pieces: each piece is drawn.
    let chars: Vec<char> = REPLY.chars().collect();
    for end in (1..chars.len()).step_by(7) {
        let piece: String = chars[..end].iter().collect();
        s.update(move |e, _, cx| {
            e.ai_chat.messages.truncate(2);
            e.ai_chat.messages.push(ChatMsg::assistant(piece));
            cx.notify();
        });
        s.settle();
    }
    // The user's own words are kept as typed (M9): not read as Markdown.
    assert_eq!(s.with(|e, _| e.ai_chat.messages[0].text.clone()), "**これは私の言葉** です # 記号");
}

fn long_reply() {
    let mut s = open_panel();
    let mut text = String::new();
    for n in 0..50 {
        text.push_str(&format!("### 見出し {n}\n\n- **項目** {n}: {}\n\n", "文字".repeat(10)));
    }
    text.push_str("| a | b |\n|---|---|\n");
    for n in 0..50 {
        text.push_str(&format!("| {n} | x |\n"));
    }
    s.update(move |e, _, cx| {
        e.ai_chat.messages.push(ChatMsg::assistant(text));
        cx.notify();
    });
    let started = std::time::Instant::now();
    for _ in 0..3 {
        s.settle();
    }
    // (Three frames of the panel with the long reply: the first plans it, the others take it from the cache.)
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "the panel drew the long reply in {:?}", started.elapsed());
}

/// M8 (a source rule): the panel's bubble draws the AI's words by `markdown_view`; the Markdown is read by `ibis_formats::markdown` only (no reader of its own in the panel or the drawing part), the user's
/// words and the notes stay plain.
fn one_reader() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-shell/src");
    let view = std::fs::read_to_string(root.join("markdown_view.rs")).unwrap();
    let chat = std::fs::read_to_string(root.join("ai/chat_ui.rs")).unwrap();
    assert!(view.contains("ibis_formats::markdown::parse_markdown_fragment_blocks"), "the reader is the one of the document screen");
    let code: String = view.split("#[cfg(test)]").next().unwrap().lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    // The rules of a table: every cell of a row as high as the row, and no colour of its own (the theme's border).
    let table = view.split("fn draw_table(").nth(1).unwrap().split("fn draw_paragraph(").next().unwrap();
    assert!(table.contains("items_stretch()") && !table.contains("items_start()"), "the cells of a row are as high as the row");
    assert!(!code.contains("0xc4c7cc") && !code.contains("0xd0d7de"), "no rule colour written in the part: the theme's border");
    for own in ["starts_with(\"#\")", "starts_with(\"- \")", "strip_prefix(\"**\")", "split(\"```\")", "pulldown", "comrak"] {
        assert!(!code.contains(own), "the drawing part has no reader of its own: {own}");
    }
    assert!(chat.contains("crate::markdown_view::markdown_view_with(&words, &id, 14., border, Some(&hook))") && chat.contains("if user { crate::markdown_view::plain_view(&words, Some(&hook)) }"), "the AI's words are Markdown, the user's are plain");
}
