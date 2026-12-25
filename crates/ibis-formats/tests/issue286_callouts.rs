// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #286, the rest (`tasks/doc/test-design/issue-286-callouts.md`): Obsidian callouts (`> [!type]± title` and the blocks under it) go from
//! Markdown to the document screen and back to Markdown, and through a .docx, with their kind, title, fold sign and every block of their body.
//!
//! Two things are checked of each file, without assuming how the document holds a callout:
//! - the Markdown written back renders to the same HTML as the original (`normalised_html`, the comparison of the CommonMark test): a kind, a fold sign or
//!   a title written otherwise, or a block of the body moved out of the callout or joined to another, changes the HTML;
//! - on the document screen the callout is a callout: no paragraph shows the `[!type]` marker as text (a plain quote, or the source held as it was written,
//!   would), and its title is there.

use ibis_doc_model::{Block, FlowDocument, FlowRunKind};
use ibis_formats::markdown::{export_presentation_to_markdown, import_markdown_to_docx_bytes, normalised_html, open_markdown};

/// Markdown → the document screen (the model a window holds) → Markdown, as Ctrl+S of an opened .md writes it.
fn through_the_screen(markdown: &str) -> (ibis_formats::Opened, String) {
    let opened = open_markdown(markdown.as_bytes().to_vec()).expect("opens");
    let written = export_presentation_to_markdown(&opened.presentation).expect("written back");
    (opened, written)
}

/// Markdown → a .docx → read again → Markdown (Save As .docx, then the .docx opened and saved as .md).
fn through_a_docx(markdown: &str) -> String {
    let docx = import_markdown_to_docx_bytes(markdown.as_bytes()).expect("saved as .docx");
    let opened = ibis_formats::open(docx).expect("the .docx opens");
    export_presentation_to_markdown(&opened.presentation).expect("written back")
}

fn flow(opened: &ibis_formats::Opened) -> &FlowDocument {
    opened.presentation.flow.as_ref().expect("a document")
}

/// The text of every paragraph of the body, tables' cells too, one per line.
fn shown_text(doc: &FlowDocument) -> String {
    fn add(out: &mut String, blocks: &[Block]) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    out.push_str(&p.text());
                    out.push('\n');
                }
                Block::Table(t) => {
                    for c in t.rows.iter().flat_map(|r| &r.cells) {
                        add(out, &c.blocks);
                    }
                }
            }
        }
    }
    let mut out = String::new();
    add(&mut out, &doc.body);
    out
}

/// The checks of a file: the same HTML written back on both ways, and the callout shown as one (no `[!` in the text, the titles there).
fn check(name: &str, markdown: &str, titles: &[&str]) {
    let (opened, written) = through_the_screen(markdown);
    assert_eq!(normalised_html(&written), normalised_html(markdown), "{name}: written back through the document screen\n--- original\n{markdown}\n--- written\n{written}");
    let docx = through_a_docx(markdown);
    assert_eq!(normalised_html(&docx), normalised_html(markdown), "{name}: written back through a .docx\n--- original\n{markdown}\n--- written\n{docx}");
    let shown = shown_text(flow(&opened));
    assert!(!shown.contains("[!"), "{name}: the callout is shown as a callout, not as the text of its marker:\n{shown}");
    for title in titles {
        assert!(shown.contains(title), "{name}: the title {title:?} is shown:\n{shown}");
    }
}

#[test]
fn issue286_t01_kind_title_and_fold_sign_come_back() {
    check("lower case, a title", "> [!note] 会議の前に\n> 資料を読んでおく。\n", &["会議の前に"]);
    check("fold +", "> [!tip]+ Opened at first\n> A body.\n", &["Opened at first"]);
    check("fold -", "> [!warning]- Closed at first\n> A body.\n", &["Closed at first"]);
    check("no title", "> [!question]\n> なぜ動かないのか。\n", &[]);
    check("no title, fold -", "> [!todo]-\n> 本文\n", &[]);
    check("upper case kept", "> [!Example] An example\n> Body.\n", &["An example"]);
}

#[test]
fn issue286_t02_every_kind_of_obsidian_and_one_of_its_own() {
    // Obsidian's kinds and their other names (help.obsidian.md, Callouts), and a kind of the writer's own.
    for kind in [
        "note", "abstract", "summary", "tldr", "info", "todo", "tip", "hint", "important", "success", "check", "done", "question", "help", "faq", "warning",
        "caution", "attention", "failure", "fail", "missing", "danger", "error", "bug", "example", "quote", "cite", "my-spec_2",
    ] {
        check(kind, &format!("> [!{kind}] Title of {kind}\n> Body of {kind}.\n"), &[&format!("Title of {kind}")]);
    }
}

#[test]
fn issue286_t03_a_body_of_several_blocks_stays_in_the_callout() {
    let markdown = "\
> [!important]- 実装必須の機能
> 検索の条件を指定できる。
>
> - 条件を足す
> - 条件を外す
>
> ```rust
> fn main() {}
> ```
>
> ### 小見出し
>
> | 列 | 値 |
> | --- | --- |
> | a | 1 |
>
> 最後の段落。
";
    check("several blocks", markdown, &["実装必須の機能"]);
}

#[test]
fn issue286_t04_callouts_in_callouts_lists_and_one_after_another() {
    check("nested", "> [!note] 外\n> 外の本文\n>\n> > [!tip]- 内\n> > 内の本文\n", &["外", "内"]);
    check("in a list item", "- 項目\n\n  > [!todo] やること\n  > 本文\n", &["やること"]);
    check("two in a row", "> [!info] 一つ目\n> 本文 1\n\n> [!danger] 二つ目\n> 本文 2\n", &["一つ目", "二つ目"]);
    check("a quote after a callout", "> [!quote] 引用元\n> 本文\n\n> ただの引用\n", &["引用元"]);
}

#[test]
fn issue286_t05_the_title_keeps_its_formatting_and_the_body_may_be_empty() {
    check("formatted title", "> [!info] **重要** と [リンク](https://example.com) と `code`\n> 本文\n", &["重要"]);
    check("only a title", "> [!note] 題名だけ\n", &["題名だけ"]);
    check("CRLF", "> [!tip] Windows の改行\r\n> 本文\r\n", &["Windows の改行"]);
}

/// What is not a callout stays as it was: GitHub's alerts (as before), a quote whose first line only looks like a marker, and a marker in code.
#[test]
fn issue286_t06_what_is_not_an_obsidian_callout_is_unchanged() {
    for (name, markdown) in [
        ("GitHub alert", "> [!NOTE]\n> Useful information.\n"),
        ("GitHub alert with a title", "> [!WARNING] 注意\n> 本文\n"),
        ("a kind that starts with a digit", "> [!1abc] not a callout\n> text\n"),
        ("no space before the title", "> [!note]title\n> text\n"),
        ("a marker not at the start", "> see [!note] here\n> text\n"),
        ("in a code fence", "```\n> [!note] title\n> body\n```\n"),
        ("in a code span", "`> [!tip] x`\n"),
        ("an escaped bracket", "> \\[!note] title\n> body\n"),
    ] {
        let (_, written) = through_the_screen(markdown);
        assert_eq!(normalised_html(&written), normalised_html(markdown), "{name}\n--- original\n{markdown}\n--- written\n{written}");
    }
}

/// An edit on the document screen is written back inside the callout: a new title, and a paragraph added after the last paragraph of the body (Enter at its
/// end makes a paragraph of the same properties, as this copies them).
#[test]
fn issue286_t07_an_edit_of_the_title_and_a_new_paragraph_are_written_back() {
    let markdown = "> [!tip]- 古い題名\n> 一つ目の段落\n\n本文の外\n";
    let mut opened = open_markdown(markdown.as_bytes().to_vec()).expect("opens");
    {
        let doc = std::sync::Arc::make_mut(opened.presentation.flow.as_mut().unwrap());
        let mut title_done = false;
        let mut at = None;
        for (i, b) in doc.body.iter_mut().enumerate() {
            let Block::Paragraph(p) = b else { continue };
            for r in &mut p.runs {
                if let FlowRunKind::Text(t) = &mut r.kind
                    && t.contains("古い題名")
                {
                    *t = t.replace("古い題名", "新しい題名");
                    title_done = true;
                }
            }
            if p.text().contains("一つ目の段落") {
                at = Some(i);
            }
        }
        assert!(title_done, "the title is a text of the document");
        let at = at.expect("the body's paragraph");
        let Block::Paragraph(first) = &doc.body[at] else { unreachable!() };
        let mut second = first.clone();
        second.id = doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).max().unwrap_or(0) + 1;
        for r in &mut second.runs {
            if let FlowRunKind::Text(t) = &mut r.kind {
                *t = t.replace("一つ目の段落", "二つ目の段落");
            }
        }
        doc.body.insert(at + 1, Block::Paragraph(second));
    }
    let written = export_presentation_to_markdown(&opened.presentation).unwrap();
    let expected = "> [!tip]- 新しい題名\n> 一つ目の段落\n>\n> 二つ目の段落\n\n本文の外\n";
    assert_eq!(normalised_html(&written), normalised_html(expected), "--- written\n{written}");
}

/// The rest of the document is written as before: a file with callouts and other blocks, saved without an edit, keeps the blocks around the callouts.
/// Note (#421 D1 Option A, Commander-approved 2026-12-21): OSS `:::tip` containers intentionally normalize to GFM Alert `> [!TIP]` on Markdown export
/// (`issue421_t08_roundtrip_or_profile_contract`); all other surrounding blocks (front matter, heading, ordered list, GFM Alert, callout) stay verbatim.
#[test]
fn issue286_t08_the_blocks_around_callouts_are_unchanged() {
    let markdown = "\
---
title: 会議のメモ
tags: [a, b]
---

# 見出し

前の段落。

> [!note] 決まったこと
> - 来週までに試す
> - 結果を共有する

1. 番号つき
2. もう一つ

> [!NOTE]
> GitHub のアラート

:::tip 囲み
中身
:::

後の段落。
";
    let expected = "\
---
title: 会議のメモ
tags: [a, b]
---

# 見出し

前の段落。

> [!note] 決まったこと
> - 来週までに試す
> - 結果を共有する

1. 番号つき
2. もう一つ

> [!NOTE]
> GitHub のアラート

> [!TIP] 囲み
> 中身

後の段落。
";
    let (opened, written) = through_the_screen(markdown);
    assert_eq!(normalised_html(&written), normalised_html(expected), "around: written back through the document screen\n--- written\n{written}");
    let docx = through_a_docx(markdown);
    assert_eq!(normalised_html(&docx), normalised_html(expected), "around: written back through a .docx\n--- written\n{docx}");
    let shown = shown_text(flow(&opened));
    assert!(!shown.contains("[!"), "around: the callout is shown as a callout:\n{shown}");
    assert!(shown.contains("決まったこと"), "around: the callout title is shown:\n{shown}");
}

/// T16 (edge cases): single-line empty callout (`> [!note]`), callout at EOF with no trailing newline,
/// and a 1,000-line body completing well within 1 second.
#[test]
fn issue286_t16_edge_cases_empty_eof_no_newline_and_1000_lines() {
    check("single-line empty callout", "> [!note]\n", &["note"]);
    check("no trailing newline at EOF", "> [!tip] 改行なし\n> 最後の行", &["改行なし"]);

    let mut long_md = String::from("> [!note] 長い本文\n");
    for n in 1..=1000 {
        long_md.push_str(&format!("> 行 {n}\n"));
    }
    let start = std::time::Instant::now();
    let (opened, written) = through_the_screen(&long_md);
    let elapsed = start.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(1), "1,000-line callout took {elapsed:?} (>= 1s)");
    assert_eq!(normalised_html(&written), normalised_html(&long_md));
    let shown = shown_text(flow(&opened));
    assert!(!shown.contains("[!"));
    assert!(shown.contains("長い本文") && shown.contains("行 1000"));
}

// ---- x-ibis-blocks: the kinds of the writer's own, their title and look in the front matter (the user, 2026-12-18: Q3 is in) ----

/// The look of a callout's paragraph: the colour of its left border and its shading.
type Look = (Option<ibis_doc_model::Rgb>, Option<ibis_doc_model::Rgb>);

fn look_of(p: &ibis_doc_model::FlowParagraph) -> Look {
    (p.borders[3].as_ref().map(|b| b.color), p.shading)
}

/// The first paragraph of the body whose text contains `text`.
fn paragraph_with<'a>(doc: &'a FlowDocument, text: &str) -> &'a ibis_doc_model::FlowParagraph {
    doc.body
        .iter()
        .find_map(|b| if let Block::Paragraph(p) = b && p.text().contains(text) { Some(p) } else { None })
        .unwrap_or_else(|| panic!("a paragraph shows {text:?}:\n{}", shown_text(doc)))
}

/// The look of a tone: the look of GitHub's alert of that tone (`> [!IMPORTANT]`), the colours the tones of x-ibis-blocks name.
fn tone(name: &str) -> Look {
    let upper = name.to_uppercase();
    let opened = open_markdown(format!("> [!{upper}]\n> body\n").into_bytes()).expect("opens");
    let doc = flow(&opened);
    let p = doc
        .body
        .iter()
        .find_map(|b| if let Block::Paragraph(p) = b && p.borders[3].is_some() { Some(p) } else { None })
        .expect("GitHub's alert has a left border");
    look_of(p)
}

/// A file with x-ibis-blocks: written back the same on both ways (the front matter too, as it was written), the callout shown with `title` and the look
/// of `tone`. `body` is a text of the callout's body (its paragraphs have the same look, being in the same box).
fn check_defined(name: &str, markdown: &str, front_matter: &str, title: &str, tone_name: &str, body: &str) {
    check(name, markdown, &[title]);
    let (opened, written) = through_the_screen(markdown);
    assert!(written.contains(front_matter), "{name}: the front matter is written back as it was written\n--- written\n{written}");
    let docx = through_a_docx(markdown);
    assert!(docx.contains(front_matter), "{name}: the front matter comes back from a .docx as it was written\n--- written\n{docx}");
    let doc = flow(&opened);
    let want = tone(tone_name);
    assert_eq!(look_of(paragraph_with(doc, title)), want, "{name}: the title has the look of the tone {tone_name}");
    assert_eq!(look_of(paragraph_with(doc, body)), want, "{name}: the body has the look of the tone {tone_name}");
    let reopened = ibis_formats::open(import_markdown_to_docx_bytes(markdown.as_bytes()).unwrap()).unwrap();
    let doc = flow(&reopened);
    assert_eq!(look_of(paragraph_with(doc, title)), want, "{name}: through a .docx, the title has the look of the tone {tone_name}");
}

/// R11・R12・R13: a kind defined in the front matter is shown with the definition's title and tone, and comes back without the title written into it.
#[test]
fn issue286_t17_a_kind_defined_in_the_front_matter_has_its_title_and_tone() {
    let fm = "x-ibis-blocks: { must: { title: 実装必須機能, tone: important } }\n";
    check_defined("flow mapping", &format!("---\n{fm}---\n\n> [!must]\n> 本文の一。\n"), fm, "実装必須機能", "important", "本文の一");
    let fm = "x-ibis-blocks:\n  City-Rule_2: { title: '条文: 詳細', tone: warning }\n  option:\n    title: 標準オプション機能\n    tone: note\n";
    let md = format!("---\n{fm}---\n\n> [!City-Rule_2]+\n>\n> 本文の二。\n\n> [!option]-\n> 本文の三。\n");
    check_defined("block mapping, a colon in the title, fold +", &md, fm, "条文: 詳細", "warning", "本文の二");
    check_defined("the second definition, fold -", &md, fm, "標準オプション機能", "note", "本文の三");
    for t in ["note", "tip", "important", "warning", "caution"] {
        let fm = format!("x-ibis-blocks:\n  k-{t}: {{ title: 題名 {t}, tone: {t} }}\n");
        check_defined(t, &format!("---\n{fm}---\n\n> [!k-{t}]\n> 本文 {t}。\n"), &fm, &format!("題名 {t}"), t, &format!("本文 {t}"));
    }
}

/// R11・R13: a title written in the callout is shown instead of the definition's, and comes back as written; the definition's tone still applies.
#[test]
fn issue286_t18_a_written_title_wins_over_the_definition() {
    let fm = "x-ibis-blocks:\n  must: { title: 実装必須機能, tone: important }\n";
    let md = format!("---\n{fm}---\n\n> [!must] この節だけの題名\n> 本文。\n");
    check_defined("written title", &md, fm, "この節だけの題名", "important", "本文");
    let (opened, _) = through_the_screen(&md);
    assert!(!shown_text(flow(&opened)).contains("実装必須機能"), "the definition's title is not shown when one is written");
}

/// R14: a kind with no definition has the look of note and its name as its title; written back without a title.
#[test]
fn issue286_t19_a_kind_without_a_definition_looks_like_note() {
    for (name, md) in [
        ("no front matter", "> [!memo]\n> 本文。\n".to_string()),
        ("defined are others", "---\nx-ibis-blocks: { must: { title: 実装必須機能, tone: important } }\n---\n\n> [!memo]\n> 本文。\n".to_string()),
    ] {
        check(name, &md, &["memo"]);
        let (opened, _) = through_the_screen(&md);
        let doc = flow(&opened);
        assert_eq!(look_of(paragraph_with(doc, "memo")), tone("note"), "{name}: the look of note");
        assert!(!shown_text(doc).contains("実装必須機能"), "{name}: another kind's title is not used");
    }
}

/// R15: a definition that cannot be used does not stop the file from opening, and the file comes back as it was. A tone that is not one of the five is
/// note's look, a definition without a title shows the kind's name, x-ibis-blocks that is not a mapping, and YAML that does not parse, define nothing.
#[test]
fn issue286_t20_a_broken_definition_is_ignored_and_kept() {
    for (name, fm, title, tone_name) in [
        ("an unknown tone", "x-ibis-blocks: { must: { title: 実装必須機能, tone: purple } }\n", "実装必須機能", "note"),
        ("no tone", "x-ibis-blocks: { must: { title: 実装必須機能 } }\n", "実装必須機能", "note"),
        ("no title", "x-ibis-blocks: { must: { tone: warning } }\n", "must", "warning"),
        ("an empty title", "x-ibis-blocks: { must: { title: '', tone: warning } }\n", "must", "warning"),
        ("a title that is not a string", "x-ibis-blocks: { must: { title: [a, b], tone: tip } }\n", "must", "tip"),
        ("not a mapping: a string", "x-ibis-blocks: must\n", "must", "note"),
        ("not a mapping: a list", "x-ibis-blocks:\n  - must\n  - option\n", "must", "note"),
        ("a definition that is not a mapping", "x-ibis-blocks: { must: 実装必須機能 }\n", "must", "note"),
        ("YAML that does not parse", "x-ibis-blocks: { must: { title: 実装必須機能, tone: important }\n", "must", "note"),
    ] {
        check_defined(name, &format!("---\n{fm}---\n\n> [!must]\n> 本文。\n"), fm, title, tone_name, "本文");
    }
}

/// R11 (the designer's addition, Q4 of 5 節): a kind matches its definition whatever its case, as Obsidian reads kinds; the kind is written back as written.
#[test]
fn issue286_t21_a_kind_matches_its_definition_in_any_case() {
    let fm = "x-ibis-blocks: { must: { title: 実装必須機能, tone: important } }\n";
    check_defined("upper case", &format!("---\n{fm}---\n\n> [!MUST]\n> 本文。\n"), fm, "実装必須機能", "important", "本文");
    let fm = "x-ibis-blocks: { Must: { title: 実装必須機能, tone: important } }\n";
    check_defined("the definition in another case", &format!("---\n{fm}---\n\n> [!must]\n> 本文。\n"), fm, "実装必須機能", "important", "本文");
}

/// R13: an edit of the title shown from the definition writes it into the callout; an edit of the body only leaves the callout's line without a title.
#[test]
fn issue286_t22_an_edit_of_the_defined_title_is_written_into_the_callout() {
    let fm = "---\nx-ibis-blocks: { must: { title: 実装必須機能, tone: important } }\n---\n\n";
    let md = format!("{fm}> [!must]\n> 本文。\n");
    for (name, from, to, expected) in [
        ("the title", "実装必須機能", "変えた題名", format!("{fm}> [!must] 変えた題名\n> 本文。\n")),
        ("the body only", "本文。", "直した本文。", format!("{fm}> [!must]\n> 直した本文。\n")),
    ] {
        let mut opened = open_markdown(md.as_bytes().to_vec()).expect("opens");
        let doc = std::sync::Arc::make_mut(opened.presentation.flow.as_mut().unwrap());
        let mut done = false;
        for b in &mut doc.body {
            let Block::Paragraph(p) = b else { continue };
            for r in &mut p.runs {
                if let FlowRunKind::Text(t) = &mut r.kind
                    && t.contains(from)
                {
                    *t = t.replace(from, to);
                    done = true;
                }
            }
        }
        assert!(done, "{name}: {from:?} is a text of the document");
        let written = export_presentation_to_markdown(&opened.presentation).unwrap();
        assert_eq!(normalised_html(&written), normalised_html(&expected), "{name}\n--- written\n{written}");
    }
}

/// Q5 (user decision 2026-12-18): `x-ibis-blocks` applies only to custom kinds; definitions targeting
/// built-in Obsidian kinds/aliases (e.g. `note`, `tip`, `hint`, `warning`) are ignored visually while
/// the front matter is preserved verbatim on round-trip.
#[test]
fn issue286_q5_x_ibis_blocks_does_not_override_builtin_kinds() {
    let fm = "x-ibis-blocks:\n  note: { title: 上書きメモ, tone: caution }\n  hint: { title: 上書きヒント, tone: warning }\n";
    let md = format!("---\n{fm}---\n\n> [!note]\n> 本文1。\n\n> [!hint]\n> 本文2。\n");
    let (opened, written) = through_the_screen(&md);
    assert!(written.contains(fm), "front matter preserved verbatim:\n{written}");
    assert_eq!(normalised_html(&written), normalised_html(&md));
    let docx = through_a_docx(&md);
    assert!(docx.contains(fm), "front matter preserved through .docx:\n{docx}");
    assert_eq!(normalised_html(&docx), normalised_html(&md));
    let doc = flow(&opened);
    let shown = shown_text(doc);
    assert!(!shown.contains("上書きメモ"), "built-in `note` must not be overridden:\n{shown}");
    assert!(!shown.contains("上書きヒント"), "built-in alias `hint` must not be overridden:\n{shown}");
    assert_eq!(look_of(paragraph_with(doc, "本文1")), tone("note"));
    assert_eq!(look_of(paragraph_with(doc, "本文2")), tone("tip"));
}

/// T10 (R9): Survey `.md` files in this repository (`docs/`, `publish/`, `tasks/doc/`) and report
/// `Markdown Source` paragraph ratio and CommonMark HTML round-trip parity.
#[test]
#[ignore = "T10 repo .md round-trip survey (run with --ignored --nocapture)"]
fn issue286_t10_repo_markdown_roundtrip_survey() {
    fn collect_md(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n == "scratch") {
                    continue;
                }
                collect_md(&p, out);
            } else if p.extension().is_some_and(|e| e == "md") {
                out.push(p);
            }
        }
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for sub in ["docs", "publish", "tasks/doc"] {
        collect_md(&root.join(sub), &mut files);
    }
    files.sort();
    let mut total_files = 0usize;
    let mut total_paras = 0usize;
    let mut source_paras = 0usize;
    let mut html_diffs = 0usize;
    let mut errors = 0usize;
    for path in &files {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let Ok(text) = std::str::from_utf8(&bytes) else { continue };
        if ibis_formats::marp::is_marp(&bytes) {
            continue;
        }
        total_files += 1;
        let Ok(opened) = open_markdown(bytes.clone()) else {
            errors += 1;
            continue;
        };
        let doc = flow(&opened);
        for b in &doc.body {
            if let Block::Paragraph(p) = b {
                total_paras += 1;
                if p.style
                    .as_deref()
                    .and_then(|id| doc.styles.styles.get(id))
                    .is_some_and(|s| s.name == "Markdown Source")
                {
                    source_paras += 1;
                }
            }
        }
        if let Ok(written) = export_presentation_to_markdown(&opened.presentation) {
            if normalised_html(&written) != normalised_html(text) {
                html_diffs += 1;
            }
        } else {
            errors += 1;
        }
    }
    let pct = if total_paras == 0 {
        0.0
    } else {
        source_paras as f64 * 100.0 / total_paras as f64
    };
    eprintln!(
        "T10 repo .md survey: files={total_files}, paras={total_paras}, source_paras={source_paras} ({pct:.3}%), html_diffs={html_diffs}, errors={errors}"
    );
    assert_eq!(errors, 0, "no repo .md file may fail to open/export");
}
