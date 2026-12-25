// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #286 (`tasks/doc/test-design/issue-286-callouts.md`, T11–T14, T23–T24):
//! Document-screen display, keyboard editing, Undo, `.docx` menu round-trip, and `x-ibis-blocks`
//! custom kinds (light/dark rendering & save paths) for Obsidian callouts.

use std::path::Path;

use crate::docx::ext::*;
use crate::docx::flow_layout::{Item, pages};
use crate::docx::scenarios::DocSteps;
use crate::shell::actions::Undo;
use crate::shell::palette;
use crate::shell::scenario::{Scenario, forget_drawn_texts};
use gpui_kit::{FontWeight, rgb};
use ibis_doc_model::{Block, FlowDocument, FlowParagraph, FlowPos, Rgb};
use ibis_formats::markdown::normalised_html;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        (
            "shell::issue286_t11_a_callout_is_shown_with_its_title_and_body",
            t11_callout_shown as fn(),
        ),
        (
            "shell::issue286_t12_typing_in_a_callout_is_saved_inside_it",
            t12_typing_saved_inside,
        ),
        (
            "shell::issue286_t13_undo_brings_the_callout_back",
            t13_undo_brings_back,
        ),
        (
            "shell::issue286_t14_a_callout_goes_through_a_docx_from_the_menus",
            t14_through_docx_menus,
        ),
        (
            "shell::issue286_t23_a_defined_kind_is_shown_with_its_title_and_tone",
            t23_defined_kind_shown,
        ),
        (
            "shell::issue286_t24_a_defined_kind_is_saved_from_the_window",
            t24_defined_kind_saved,
        ),
    ]
}

fn open_desktop_file(s: &mut Scenario, path: &Path) {
    let before = s.with(|e, _| (e.has_document, e.file_name.clone()));
    let p = path.to_path_buf();
    s.update(|e, w, cx| e.open_path(p, None, w, cx));
    for _ in 0..80 {
        s.settle();
        let ready = s.with(|e, _| {
            !e.loading
                && e.has_document
                && (!before.0 || e.file_name != before.1 || e.path.as_deref() == Some(path))
        });
        if ready {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    s.settle();
}

fn open_markdown_scenario(filename: &str, markdown: &str) -> (Scenario, std::path::PathBuf) {
    forget_drawn_texts();
    let mut s = Scenario::start_view();
    s.size(1200., 900.);
    let path = s.dir().join(filename);
    std::fs::write(&path, markdown.as_bytes()).expect("write markdown input");
    open_desktop_file(&mut s, &path);
    (s, path)
}

fn find_para<'a>(doc: &'a FlowDocument, needle: &str) -> &'a FlowParagraph {
    doc.body
        .iter()
        .find_map(|b| match b {
            Block::Paragraph(p) if p.text().contains(needle) => Some(p),
            _ => None,
        })
        .unwrap_or_else(|| panic!("paragraph containing {needle:?} not found"))
}

fn hsla_near(a: gpui_kit::Hsla, b: gpui_kit::Hsla) -> bool {
    let rgba_a = a.to_rgb();
    let rgba_b = b.to_rgb();
    (rgba_a.r - rgba_b.r).abs() < 0.03
        && (rgba_a.g - rgba_b.g).abs() < 0.03
        && (rgba_a.b - rgba_b.b).abs() < 0.03
}

/// T11 (R4, Q2): Callout title is bold, body is laid out inside the callout box,
/// no `[!` marker appears, and a `-` (collapsed) callout still shows its body expanded.
fn t11_callout_shown() {
    let md = "\
> [!note] 会議メモ
> 議題を確認する。

> [!warning]- 折りたたみの印
> 隠さずに見せる本文。
";
    let (mut s, _) = open_markdown_scenario("t11.md", md);
    let doc = s.document().clone();

    let note_title = find_para(&doc, "会議メモ");
    let note_body = find_para(&doc, "議題を確認する");
    let warn_title = find_para(&doc, "折りたたみの印");
    let warn_body = find_para(&doc, "隠さずに見せる本文");

    assert!(
        note_title.runs.iter().all(|r| r.style.bold),
        "callout title runs must resolve bold"
    );
    assert!(
        warn_title.runs.iter().all(|r| r.style.bold),
        "folded callout title runs must resolve bold"
    );
    assert!(note_title.borders[3].is_some() && note_title.shading.is_some());
    assert!(note_body.borders[3].is_some() && note_body.shading.is_some());
    assert!(warn_title.borders[3].is_some() && warn_title.shading.is_some());
    assert!(warn_body.borders[3].is_some() && warn_body.shading.is_some());

    let laid = s.with(|e, _| pages(e.flow().expect("flow"), &e.resources));
    assert!(!laid.pages.is_empty());
    let items = &laid.pages[0].items;
    let all_text: String = items
        .iter()
        .filter_map(|it| match it {
            Item::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(!all_text.contains("[!"), "raw [! marker leaked into layout:\n{all_text}");
    assert!(all_text.contains("会議メモ"), "note title missing from layout:\n{all_text}");
    assert!(all_text.contains("議題を確認する"), "note body missing from layout:\n{all_text}");
    assert!(all_text.contains("折りたたみの印"), "folded title missing from layout:\n{all_text}");
    assert!(all_text.contains("隠さずに見せる本文"), "folded body must be shown expanded:\n{all_text}");

    // Verify title and body line boxes sit inside the shaded callout rectangles.
    let line_box = |para_id: u32| -> (f32, f32) {
        items
            .iter()
            .find_map(|it| match it {
                Item::Line { para, y, h, .. } if *para == para_id => Some((*y, *h)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("line box missing for para {para_id}"))
    };
    let in_shaded_rect = |y: f32, h: f32, fill: Rgb| -> bool {
        let want: gpui_kit::Hsla = rgb(fill.0).into();
        let mid = y + h * 0.5;
        items.iter().any(|it| match it {
            Item::Rect { y: ry, h: rh, color, .. } => {
                hsla_near(*color, want) && mid >= *ry - 2.0 && mid <= *ry + *rh + 2.0
            }
            _ => false,
        })
    };
    for (p, fill) in [
        (note_title, Rgb(0xEDF5FF)),
        (note_body, Rgb(0xEDF5FF)),
        (warn_title, Rgb(0xFFF8E6)),
        (warn_body, Rgb(0xFFF8E6)),
    ] {
        let (y, h) = line_box(p.id);
        assert!(
            in_shaded_rect(y, h, fill),
            "paragraph {:?} (y={y}, h={h}) must lie inside shaded callout box #{:06X}",
            p.text(),
            fill.0
        );
    }
}

/// T12 (R7): Pressing Enter at the end of a callout body and typing saves the new paragraph
/// inside `> `, and editing the title saves the new title on the callout header line.
fn t12_typing_saved_inside() {
    let md = "> [!tip]- 古い題名\n> 一つ目の段落\n\n本文の外\n";
    let (mut s, path) = open_markdown_scenario("t12.md", md);

    // 1. Place caret at end of body paragraph, press Enter, type a second paragraph, save.
    let (body_id, body_len) = {
        let doc = s.document();
        let p = find_para(&doc, "一つ目の段落");
        (p.id, p.len())
    };
    s.update(|e, _, cx| e.set_caret(FlowPos::new(body_id, body_len), false, cx));
    s.key("enter");
    s.type_text("二つ目の段落");
    s.settle();
    s.key("cmd-s");
    s.settle();

    let after_body = std::fs::read_to_string(&path).expect("read saved md");
    let expected_body = "> [!tip]- 古い題名\n> 一つ目の段落\n>\n> 二つ目の段落\n\n本文の外\n";
    assert_eq!(
        normalised_html(&after_body),
        normalised_html(expected_body),
        "new paragraph after Enter must be saved inside callout:\n{after_body}"
    );

    // 2. Replace title text and save.
    let (title_id, title_len) = {
        let doc = s.document();
        let p = find_para(&doc, "古い題名");
        (p.id, p.len())
    };
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(title_id, 0), false, cx);
        e.set_caret(FlowPos::new(title_id, title_len), true, cx);
    });
    s.type_text("新しい題名");
    s.settle();
    s.key("cmd-s");
    s.settle();

    let after_title = std::fs::read_to_string(&path).expect("read saved md after title edit");
    let expected_title = "> [!tip]- 新しい題名\n> 一つ目の段落\n>\n> 二つ目の段落\n\n本文の外\n";
    assert_eq!(
        normalised_html(&after_title),
        normalised_html(expected_title),
        "edited title must be saved on the callout header:\n{after_title}"
    );
}

/// T13 (R7): Undoing all edits from T12 and saving restores the original HTML exactly.
fn t13_undo_brings_back() {
    let md = "> [!tip]- 古い題名\n> 一つ目の段落\n\n本文の外\n";
    let (mut s, path) = open_markdown_scenario("t13.md", md);

    let (body_id, body_len) = {
        let doc = s.document();
        let p = find_para(&doc, "一つ目の段落");
        (p.id, p.len())
    };
    s.update(|e, _, cx| e.set_caret(FlowPos::new(body_id, body_len), false, cx));
    s.key("enter");
    s.type_text("二つ目の段落");
    s.settle();

    let (title_id, title_len) = {
        let doc = s.document();
        let p = find_para(&doc, "古い題名");
        (p.id, p.len())
    };
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(title_id, 0), false, cx);
        e.set_caret(FlowPos::new(title_id, title_len), true, cx);
    });
    s.type_text("新しい題名");
    s.settle();

    // Undo everything back to the opened state.
    for _ in 0..40 {
        if !s.with(|e, _| e.can_undo_now()) {
            break;
        }
        s.update(|e, w, cx| e.undo(&Undo, w, cx));
        s.settle();
    }
    assert!(!s.with(|e, _| e.can_undo_now()), "all edits should be undone");

    s.key("cmd-s");
    s.settle();
    let restored = std::fs::read_to_string(&path).expect("read restored md");
    assert_eq!(
        normalised_html(&restored),
        normalised_html(md),
        "undoing all edits must restore the original callout:\n{restored}"
    );
}

/// T14 (R6): Save As `.docx`, reopen that `.docx`, and Save As `.md` preserves callout & body blocks.
fn t14_through_docx_menus() {
    let md = "\
> [!important]- 実装必須の機能
> 検索の条件を指定できる。
>
> - 条件を足す
> - 条件を外す
>
> 最後の段落。
";
    let (mut s, _) = open_markdown_scenario("t14.md", md);
    let docx_path = s.save_as("t14_roundtrip.docx");
    assert!(docx_path.exists(), "saved .docx must exist");

    // Reopen the .docx in the window and save back as .md.
    open_desktop_file(&mut s, &docx_path);
    let md_back_path = s.save_as("t14_roundtrip.md");
    let back = std::fs::read_to_string(&md_back_path).expect("read roundtripped md");
    assert_eq!(
        normalised_html(&back),
        normalised_html(md),
        "callout must survive Save As .docx -> reopen -> Save As .md:\n{back}"
    );
}

/// T23 (R11, R12): A kind defined in `x-ibis-blocks` shows its defined title in bold at the top
/// with the tone's left accent bar and tinted shading in both light and dark modes.
fn t23_defined_kind_shown() {
    let fm = "x-ibis-blocks: { must: { title: 実装必須機能, tone: important } }\n";
    let md = format!("---\n{fm}---\n\n> [!must]\n> 本文の一。\n");
    let (mut s, _) = open_markdown_scenario("t23.md", &md);

    let want_accent = Rgb(0x8250DF);
    let want_bg = Rgb(0xF6F0FF);
    let want_accent_hsla: gpui_kit::Hsla = rgb(want_accent.0).into();
    let want_bg_hsla: gpui_kit::Hsla = rgb(want_bg.0).into();

    let doc = s.document().clone();
    let title_p = find_para(&doc, "実装必須機能");
    let body_p = find_para(&doc, "本文の一");
    assert_eq!(title_p.borders[3].as_ref().map(|b| b.color), Some(want_accent));
    assert_eq!(title_p.shading, Some(want_bg));
    assert_eq!(body_p.borders[3].as_ref().map(|b| b.color), Some(want_accent));
    assert_eq!(body_p.shading, Some(want_bg));

    let verify_mode = |s: &mut Scenario, label: &str| {
        let laid = s.with(|e, _| pages(e.flow().expect("flow"), &e.resources));
        assert!(!laid.pages.is_empty(), "{label}: page laid out");
        let items = &laid.pages[0].items;
        let all_text: String = items
            .iter()
            .filter_map(|it| match it {
                Item::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert!(!all_text.contains("[!"), "{label}: raw [! leaked:\n{all_text}");
        assert!(all_text.contains("実装必須機能"), "{label}: defined title missing:\n{all_text}");
        assert!(all_text.contains("本文の一"), "{label}: body missing:\n{all_text}");

        let has_bold_accent_title = items.iter().any(|it| match it {
            Item::Text { text, font, color, .. } => {
                text.contains("実")
                    && font.weight >= FontWeight::BOLD
                    && hsla_near(*color, want_accent_hsla)
            }
            _ => false,
        });
        assert!(has_bold_accent_title, "{label}: title must be laid out bold in tone accent color");

        let has_shading = items.iter().any(|it| match it {
            Item::Rect { color, .. } => hsla_near(*color, want_bg_hsla),
            _ => false,
        });
        assert!(has_shading, "{label}: callout shading rect in tone background color missing");

        let has_left_bar = items.iter().any(|it| match it {
            Item::Stroke { color, .. } | Item::Rect { color, .. } => {
                hsla_near(*color, want_accent_hsla)
            }
            _ => false,
        });
        assert!(has_left_bar, "{label}: callout left border in tone accent color missing");
    };

    verify_mode(&mut s, "light");

    // Dark UI + dark page mode, then restore light mode.
    s.with_app(|app| palette::follow(gpui_kit::WindowAppearance::Dark, None, app));
    s.update(|e, _, cx| {
        e.resources.dark_page = true;
        cx.notify();
    });
    s.render_frame();
    verify_mode(&mut s, "dark");
    s.update(|e, _, cx| {
        e.resources.dark_page = false;
        cx.notify();
    });
    s.with_app(|app| palette::follow(gpui_kit::WindowAppearance::Light, None, app));
}

/// T24 (R13): Editing the body of an `x-ibis-blocks` callout and saving (`Ctrl+S`), then
/// Save As `.docx` -> reopen -> Save As `.md`, preserves the verbatim front matter and
/// keeps `> [!must]` without appending the defined title.
fn t24_defined_kind_saved() {
    let fm = "x-ibis-blocks: { must: { title: 実装必須機能, tone: important } }\n";
    let md = format!("---\n{fm}---\n\n> [!must]\n> 本文。\n");
    let (mut s, path) = open_markdown_scenario("t24.md", &md);

    let (body_id, body_len) = {
        let doc = s.document();
        let p = find_para(&doc, "本文。");
        (p.id, p.len())
    };
    s.update(|e, _, cx| e.set_caret(FlowPos::new(body_id, body_len), false, cx));
    s.type_text("追記");
    s.settle();
    s.key("cmd-s");
    s.settle();

    let expected = format!("---\n{fm}---\n\n> [!must]\n> 本文。追記\n");
    let saved_md = std::fs::read_to_string(&path).expect("read saved md");
    assert!(saved_md.contains(fm), "verbatim front matter must be kept after Ctrl+S:\n{saved_md}");
    assert!(
        saved_md.contains("> [!must]\n"),
        "implicit title must not be written into > [!must] line:\n{saved_md}"
    );
    assert_eq!(normalised_html(&saved_md), normalised_html(&expected), "Ctrl+S output mismatch:\n{saved_md}");

    let docx_path = s.save_as("t24_defined.docx");
    open_desktop_file(&mut s, &docx_path);
    let md_back_path = s.save_as("t24_defined_back.md");
    let back = std::fs::read_to_string(&md_back_path).expect("read back md");
    assert!(back.contains(fm), "verbatim front matter must survive .docx round-trip:\n{back}");
    assert!(
        back.contains("> [!must]\n"),
        "implicit title must not be written after .docx round-trip:\n{back}"
    );
    assert_eq!(normalised_html(&back), normalised_html(&expected), ".docx round-trip output mismatch:\n{back}");
}
