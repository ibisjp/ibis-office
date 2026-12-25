// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #420 (`tasks/doc/test-design/issue-420.md`, T1–T7, T10–T11):
//! 1. Markdown 2-version comparison to native Word tracked-changes (w:ins / w:del) `.docx`.
//! 2. Existing `.docx` to structured Markdown migration (image asset extraction, CriticMarkup/Accept/Reject,
//!    numbered/article bold heading promotion, preservation of comments/math/tables/links, and edge cases).

use ibis_doc_model::flow_command::{CommentAuthor, add_comment};
use ibis_doc_model::{
    Block, Command, Document, EmuSize, FlowCommand, FlowDocument, FlowParagraph, FlowPos, FlowRun,
    FlowRunKind, FlowRunStyle, MediaFormat, PictureLook, Revision, RevisionKind,
};
use ibis_formats::markdown::{
    MarkdownCompareOptions, StructuredMarkdownOptions, TrackChangesMode, compare_markdown_to_docx,
    export_structured_markdown,
};
use ibis_formats::{Kind, SaveOptions};

fn flow(p: &ibis_doc_model::Presentation) -> &FlowDocument {
    p.flow.as_ref().expect("flow document")
}

fn body_paragraphs(doc: &FlowDocument) -> Vec<&FlowParagraph> {
    doc.body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            Block::Table(_) => None,
        })
        .collect()
}

fn count_revisions(doc: &FlowDocument) -> (usize, usize) {
    fn visit(blocks: &[Block], ins: &mut usize, del: &mut usize) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    for r in &p.runs {
                        match r.revision.as_ref().map(|v| &v.kind) {
                            Some(RevisionKind::Insert | RevisionKind::MoveTo) => *ins += 1,
                            Some(RevisionKind::Delete | RevisionKind::MoveFrom) => *del += 1,
                            _ => {}
                        }
                    }
                }
                Block::Table(t) => {
                    for row in &t.rows {
                        for cell in &row.cells {
                            visit(&cell.blocks, ins, del);
                        }
                    }
                }
            }
        }
    }
    let (mut ins, mut del) = (0, 0);
    visit(&doc.body, &mut ins, &mut del);
    (ins, del)
}

/// Minimal valid 1x1 PNG bytes.
fn tiny_png() -> Vec<u8> {
    vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, b'I', b'H', b'D',
        b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90,
        0x77, 0x53, 0xDE, 0x00, 0x00, 0x00, 0x0C, b'I', b'D', b'A', b'T', 0x08, 0xD7, 0x63, 0xF8,
        0xCF, 0xC0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xDD, 0x8D, 0xB0, 0x00, 0x00, 0x00,
        0x00, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ]
}

/// Minimal JPEG marker bytes sufficient for binary roundtrip identity checks.
fn tiny_jpeg() -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0xFF, 0xD9]
}

/// T1 (R1, R2): Markdown 2-version comparison produces native `w:ins` / `w:del` in `word/document.xml` and reloads tracked changes.
#[test]
fn issue420_t01_markdown_redline_docx_contains_native_ins_del() {
    let before = "# Spec v1\n\nKeep this sentence.\n\nOld paragraph to remove.\n\nPay 100 USD on delivery.\n\n| Item | Price |\n|---|---|\n| Plan A | 100 |\n";
    let after = "# Spec v2\n\nKeep this sentence.\n\nPay 200 USD on delivery.\n\nBrand new paragraph.\n\n| Item | Price |\n|---|---|\n| Plan A | 250 |\n";
    let opts = MarkdownCompareOptions {
        author: "Alice".into(),
        date: "2026-12-12T00:00:00Z".into(),
        ..Default::default()
    };
    let docx = compare_markdown_to_docx(before, after, None, None, &opts).unwrap();
    if let Ok(dir) = std::env::var("IBIS_ISSUE420_T12_DIR") {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(std::path::Path::new(&dir).join("t01_redline.docx"), &docx);
    }
    let xml = ibis_formats::test_files::part_text(&docx, "word/document.xml").unwrap();
    assert!(xml.contains("<w:ins "), "expected native w:ins in document.xml:\n{xml}");
    assert!(xml.contains("<w:del "), "expected native w:del in document.xml:\n{xml}");
    assert!(xml.contains("Alice"), "expected revision author in document.xml");

    let reopened = ibis_formats::open(docx).unwrap();
    let f = flow(&reopened.presentation);
    let (ins, del) = count_revisions(f);
    assert!(ins > 0 && del > 0, "reopened docx must have both ins and del runs: ins={ins}, del={del}");
}

/// T2 (R1): Japanese text (full-width punctuation, bullet list) and table row addition/deletion produce UTF-8-safe `w:ins`/`w:del` without corrupting table structure.
#[test]
fn issue420_t02_markdown_redline_japanese_and_table_diff() {
    let before = "\
# 仕様書

甲は乙に対し、金100万円を支払う。

- 項目一：従来仕様
- 項目二：削除予定

| 項目 | 値 |
|---|---|
| 応答時間 | 500ms |
| 削除行 | 旧値 |
";
    let after = "\
# 仕様書

甲は乙に対し、金200万円を支払う。

- 項目一：改定仕様
- 項目三：新規追加

| 項目 | 値 |
|---|---|
| 応答時間 | 200ms |
| 追加行A | 新値A |
| 追加行B | 新値B |
";
    let docx = compare_markdown_to_docx(before, after, None, None, &MarkdownCompareOptions::default()).unwrap();
    if let Ok(dir) = std::env::var("IBIS_ISSUE420_T12_DIR") {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(std::path::Path::new(&dir).join("t02_japanese_redline.docx"), &docx);
    }
    let xml = ibis_formats::test_files::part_text(&docx, "word/document.xml").unwrap();
    assert!(xml.contains("<w:ins ") && xml.contains("<w:del "), "Japanese diff must emit w:ins and w:del");
    let reopened = ibis_formats::open(docx).unwrap();
    let f = flow(&reopened.presentation);
    let tables: Vec<_> = f.body.iter().filter(|b| matches!(b, Block::Table(_))).collect();
    assert!(!tables.is_empty(), "tables must survive Japanese/table-row comparison");
    let (ins, del) = count_revisions(f);
    assert!(ins > 0 && del > 0, "expected revisions: ins={ins}, del={del}");
}

/// T3 (R3): Embedded PNG & JPEG images are extracted into `assets/img-001.png` and `assets/img-002.jpg` with exact bytes and zero `data:image/` left in Markdown.
#[test]
fn issue420_t03_migrate_docx_extracts_images_to_assets() {
    let png = tiny_png();
    let jpg = tiny_jpeg();
    let mut opened = ibis_formats::open(ibis_formats::blank_file(Kind::Document).unwrap()).unwrap();
    let m1 = opened.presentation.add_media(MediaFormat::Png, png.clone());
    let m2 = opened.presentation.add_media(MediaFormat::Jpeg, jpg.clone());
    {
        let doc = std::sync::Arc::make_mut(opened.presentation.flow.as_mut().unwrap());
        doc.body = vec![
            Block::Paragraph(FlowParagraph {
                id: 1,
                runs: vec![
                    FlowRun::new(FlowRunKind::Text("図1: ".into()), FlowRunStyle::default()),
                    FlowRun::new(
                        FlowRunKind::Picture {
                            media: m1,
                            size: EmuSize::new(360_000, 360_000),
                            look: PictureLook::default(),
                        },
                        FlowRunStyle::default(),
                    ),
                ],
                ..Default::default()
            }),
            Block::Paragraph(FlowParagraph {
                id: 2,
                runs: vec![
                    FlowRun::new(FlowRunKind::Text("図2: ".into()), FlowRunStyle::default()),
                    FlowRun::new(
                        FlowRunKind::Picture {
                            media: m2,
                            size: EmuSize::new(720_000, 360_000),
                            look: PictureLook::default(),
                        },
                        FlowRunStyle::default(),
                    ),
                ],
                ..Default::default()
            }),
        ];
    }
    let out = export_structured_markdown(&opened.presentation, &StructuredMarkdownOptions::default()).unwrap();
    assert!(!out.markdown.contains("data:image/"), "migrated Markdown must not retain data:image URIs:\n{}", out.markdown);
    assert!(out.markdown.contains("assets/img-001.png"), "missing PNG asset ref:\n{}", out.markdown);
    assert!(out.markdown.contains("assets/img-002.jpg"), "missing JPEG asset ref:\n{}", out.markdown);
    assert_eq!(out.assets.len(), 2);
    assert_eq!(out.assets[0].relative_path, "assets/img-001.png");
    assert_eq!(out.assets[0].data, png);
    assert_eq!(out.assets[1].relative_path, "assets/img-002.jpg");
    assert_eq!(out.assets[1].data, jpg);
}

fn tracked_sample_presentation() -> ibis_doc_model::Presentation {
    let mut opened = ibis_formats::open(ibis_formats::blank_file(Kind::Document).unwrap()).unwrap();
    let del = |t: &str| FlowRun {
        revision: Some(Revision { kind: RevisionKind::Delete, author: "A".into(), date: "2026-12-12T00:00:00Z".into(), also: None }),
        ..FlowRun::new(FlowRunKind::Text(t.into()), FlowRunStyle::default())
    };
    let ins = |t: &str| FlowRun {
        revision: Some(Revision { kind: RevisionKind::Insert, author: "A".into(), date: "2026-12-12T00:00:00Z".into(), also: None }),
        ..FlowRun::new(FlowRunKind::Text(t.into()), FlowRunStyle::default())
    };
    let plain = |t: &str| FlowRun::new(FlowRunKind::Text(t.into()), FlowRunStyle::default());
    {
        let doc = std::sync::Arc::make_mut(opened.presentation.flow.as_mut().unwrap());
        doc.track_changes = true;
        doc.body = vec![Block::Paragraph(FlowParagraph {
            id: 1,
            runs: vec![
                plain("価格は"),
                del("100"),
                ins("200"),
                plain("円です。"),
                ins("税込。"),
                plain("備考："),
                del("旧注記"),
            ],
            ..Default::default()
        })];
    }
    opened.presentation
}

/// T4 (R4): `track_changes = Critic` normalizes adjacent delete+insert into `{~~old~>new~~}` while keeping standalone `{++...++}` and `{--...--}`.
#[test]
fn issue420_t04_migrate_track_changes_critic_normalizes_substitutions() {
    let pres = tracked_sample_presentation();
    let out = export_structured_markdown(
        &pres,
        &StructuredMarkdownOptions {
            track_changes: TrackChangesMode::Critic,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(out.markdown.contains("{~~100~>200~~}"), "adjacent del+ins should normalize to substitution:\n{}", out.markdown);
    assert!(out.markdown.contains("{++税込。++}"), "standalone insert missing:\n{}", out.markdown);
    assert!(out.markdown.contains("{--旧注記--}"), "standalone delete missing:\n{}", out.markdown);
    assert!(!out.markdown.contains("{--100--}{++200++}"), "raw adjacent del+ins should be normalized");
}

/// T5 (R4): `Accept` keeps only revised text and `Reject` keeps only original text, with zero CriticMarkup markers in either.
#[test]
fn issue420_t05_migrate_track_changes_accept_and_reject() {
    let pres = tracked_sample_presentation();
    let accepted = export_structured_markdown(
        &pres,
        &StructuredMarkdownOptions {
            track_changes: TrackChangesMode::Accept,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(accepted.markdown.contains("価格は200円です。税込。備考："), "accepted:\n{}", accepted.markdown);
    assert!(!accepted.markdown.contains("100") && !accepted.markdown.contains("旧注記"), "deleted text leaked into accepted:\n{}", accepted.markdown);
    for m in ["{++", "{--", "{~~"] {
        assert!(!accepted.markdown.contains(m), "CriticMarkup {m} leaked into accepted:\n{}", accepted.markdown);
    }

    let rejected = export_structured_markdown(
        &pres,
        &StructuredMarkdownOptions {
            track_changes: TrackChangesMode::Reject,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(rejected.markdown.contains("価格は100円です。備考：旧注記"), "rejected:\n{}", rejected.markdown);
    assert!(!rejected.markdown.contains("200") && !rejected.markdown.contains("税込。"), "inserted text leaked into rejected:\n{}", rejected.markdown);
    for m in ["{++", "{--", "{~~"] {
        assert!(!rejected.markdown.contains(m), "CriticMarkup {m} leaked into rejected:\n{}", rejected.markdown);
    }
}

/// T6 (R5): Standalone numbered/article bold paragraphs promote to headings only when `promote_headings` is enabled; partial bold, list bold, table bold, and >200-char bold paragraphs do not promote.
#[test]
fn issue420_t06_migrate_heading_promotion_and_false_positive_guard() {
    let long_bold = format!("1. {}", "あ".repeat(210));
    let md = format!(
        "**1. 概要**\n\n**2.1 詳細**\n\n**第1条 総則**\n\n**1. 一部だけ太字**と通常本文。\n\n- **1. 箇条書き内の太字**\n\n| 見出し |\n|---|\n| **1. 表セル内の太字** |\n\n**{long_bold}**\n"
    );
    let opened = ibis_formats::markdown::open_markdown(md.into_bytes()).unwrap();

    // Enabled: promote only the 3 standalone short numbered/article bold paragraphs.
    let on = export_structured_markdown(
        &opened.presentation,
        &StructuredMarkdownOptions {
            promote_headings: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(on.markdown.contains("## 1. 概要\n"), "1. 概要 should promote to H2:\n{}", on.markdown);
    assert!(on.markdown.contains("### 2.1 詳細\n"), "2.1 詳細 should promote to H3:\n{}", on.markdown);
    assert!(on.markdown.contains("## 第1条 総則\n"), "第1条 総則 should promote to H2:\n{}", on.markdown);
    assert!(!on.markdown.contains("# 1. 一部だけ太字"), "partial bold must not promote:\n{}", on.markdown);
    assert!(!on.markdown.contains("# 1. 箇条書き内の太字"), "list bold must not promote:\n{}", on.markdown);
    assert!(!on.markdown.contains("# 1. 表セル内の太字"), "table bold must not promote:\n{}", on.markdown);
    assert!(!on.markdown.contains(&format!("# {long_bold}")), "long bold (>200 chars) must not promote:\n{}", on.markdown);

    // Disabled: none of the standalone bold paragraphs promote.
    let off = export_structured_markdown(
        &opened.presentation,
        &StructuredMarkdownOptions {
            promote_headings: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(!off.markdown.contains("## 1. 概要"), "heading promotion must stay off when disabled:\n{}", off.markdown);
    assert!(off.markdown.contains("**1. 概要**"), "bold paragraph kept when promotion off:\n{}", off.markdown);
}

/// T7 (R6): Comments, math, tables, and hyperlinks survive structured Markdown migration intact.
#[test]
fn issue420_t07_migrate_preserves_comments_math_tables_links() {
    let md = "# 要素保持\n\nリンク [ibis](https://example.com) と数式 $E = mc^2$ と対象語{>>Alice: 確認メモ<<}。\n\n| 列1 | 列2 |\n|---|---|\n| A | B |\n";
    let opened = ibis_formats::markdown::open_markdown(md.as_bytes().to_vec()).unwrap();
    // Also verify a DOCX-native comment on paragraph 0 saved & reloaded preserves everything.
    let mut base = ibis_formats::open(ibis_formats::blank_file(Kind::Document).unwrap()).unwrap();
    let mut doc = Document::new(base.presentation);
    let p0 = body_paragraphs(flow(doc.presentation()))[0].id;
    doc.execute(vec![Command::Flow(FlowCommand::InsertText {
        at: FlowPos::new(p0, 0),
        text: "コメント付き本文".into(),
        format: None,
    })])
    .unwrap();
    let who = CommentAuthor { author: "Bob".into(), initials: "B".into(), date: "2026-12-12T00:00:00Z".into() };
    let cmds = add_comment(flow(doc.presentation()), FlowPos::new(p0, 0), FlowPos::new(p0, 4), &who, "DOCXコメント").unwrap();
    doc.execute(cmds.into_iter().map(Command::Flow).collect()).unwrap();
    let saved = base.source.save(doc.presentation(), SaveOptions::default()).unwrap();
    base = ibis_formats::open(saved).unwrap();

    let out_md = export_structured_markdown(&opened.presentation, &StructuredMarkdownOptions::default()).unwrap();
    assert!(out_md.markdown.contains("[ibis](https://example.com)"), "link lost:\n{}", out_md.markdown);
    assert!(out_md.markdown.contains("$E=mc^{2}$"), "math lost:\n{}", out_md.markdown);
    assert!(out_md.markdown.contains("列1") && out_md.markdown.contains("列2") && out_md.markdown.contains("| A | B |"), "table lost:\n{}", out_md.markdown);
    assert!(out_md.markdown.contains("{>>Alice: 確認メモ<<}"), "comment lost:\n{}", out_md.markdown);

    let out_docx = export_structured_markdown(&base.presentation, &StructuredMarkdownOptions::default()).unwrap();
    assert!(out_docx.markdown.contains("{>>Bob: DOCXコメント<<}"), "native DOCX comment lost:\n{}", out_docx.markdown);
}

/// T10 (R9): Edge cases — identical Markdown comparison (0 revisions), empty strings, empty DOCX / 0 images / 0 revisions (all 3 modes identical), broken/unknown image bytes.
#[test]
fn issue420_t09_edge_identical_empty_and_no_assets() {
    // (a) Identical Markdown comparison -> valid docx with 0 w:ins / w:del
    let same = "# 同一文書\n\n変更なしの本文です。\n";
    let docx = compare_markdown_to_docx(same, same, None, None, &MarkdownCompareOptions::default()).unwrap();
    let xml = ibis_formats::test_files::part_text(&docx, "word/document.xml").unwrap();
    assert!(!xml.contains("<w:ins") && !xml.contains("<w:del"), "identical inputs must emit zero revisions:\n{xml}");

    // (b) Empty vs empty, empty vs non-empty, non-empty vs empty
    for (a, b) in [("", ""), ("", "追加文\n"), ("削除文\n", "")] {
        let bytes = compare_markdown_to_docx(a, b, None, None, &MarkdownCompareOptions::default()).unwrap();
        assert!(ibis_formats::open(bytes).is_ok(), "edge comparison ({a:?}, {b:?}) must yield valid docx");
    }

    // (c) Empty DOCX and 0-image 0-revision DOCX across all 3 modes
    let blank = ibis_formats::open(ibis_formats::blank_file(Kind::Document).unwrap()).unwrap();
    let blank_out = export_structured_markdown(&blank.presentation, &StructuredMarkdownOptions::default()).unwrap();
    assert!(blank_out.assets.is_empty());

    let plain = ibis_formats::markdown::open_markdown(b"Plain text without changes.\n".to_vec()).unwrap();
    let outputs: Vec<_> = [TrackChangesMode::Critic, TrackChangesMode::Accept, TrackChangesMode::Reject]
        .into_iter()
        .map(|mode| {
            export_structured_markdown(
                &plain.presentation,
                &StructuredMarkdownOptions {
                    track_changes: mode,
                    ..Default::default()
                },
            )
            .unwrap()
        })
        .collect();
    assert_eq!(outputs[0], outputs[1]);
    assert_eq!(outputs[1], outputs[2]);
    assert!(outputs[0].assets.is_empty());

    // (d) Broken/unknown media bytes handled safely without panic
    let mut broken = ibis_formats::open(ibis_formats::blank_file(Kind::Document).unwrap()).unwrap();
    let mid = broken.presentation.add_media(MediaFormat::Other, vec![0x00, 0xFF, 0x13, 0x37]);
    {
        let doc = std::sync::Arc::make_mut(broken.presentation.flow.as_mut().unwrap());
        doc.body = vec![Block::Paragraph(FlowParagraph {
            id: 1,
            runs: vec![FlowRun::new(
                FlowRunKind::Picture {
                    media: mid,
                    size: EmuSize::new(360_000, 360_000),
                    look: PictureLook::default(),
                },
                FlowRunStyle::default(),
            )],
            ..Default::default()
        })];
    }
    let broken_out = export_structured_markdown(&broken.presentation, &StructuredMarkdownOptions::default()).unwrap();
    assert_eq!(broken_out.assets.len(), 1);
    assert_eq!(broken_out.assets[0].relative_path, "assets/img-001.bin");
    assert_eq!(broken_out.assets[0].data, vec![0x00, 0xFF, 0x13, 0x37]);
}

/// T11 (R1, R2 roundtrip): Markdown v1 & v2 -> redline `.docx` -> structured Markdown (`critic`/`accept`/`reject`), where `accept` matches v2 body and `reject` matches v1 body.
#[test]
fn issue420_t10_redline_to_structured_markdown_roundtrip() {
    let v1 = "# 規約\n\n第1段落は変更なし。\n\n金額は100円です。\n\n旧段落は削除。\n";
    let v2 = "# 規約\n\n第1段落は変更なし。\n\n金額は200円です。\n\n新段落を追加。\n";
    let redline_docx = compare_markdown_to_docx(v1, v2, None, None, &MarkdownCompareOptions::default()).unwrap();
    let reopened = ibis_formats::open(redline_docx).unwrap();

    let critic = export_structured_markdown(
        &reopened.presentation,
        &StructuredMarkdownOptions {
            track_changes: TrackChangesMode::Critic,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(critic.markdown.contains("{~~100~>200~~}"), "critic roundtrip:\n{}", critic.markdown);

    let accept = export_structured_markdown(
        &reopened.presentation,
        &StructuredMarkdownOptions {
            track_changes: TrackChangesMode::Accept,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(accept.markdown.contains("金額は200円です。") && accept.markdown.contains("新段落を追加。"), "accept must match v2:\n{}", accept.markdown);
    assert!(!accept.markdown.contains("100円") && !accept.markdown.contains("旧段落は削除"), "accept must drop v1 deletions:\n{}", accept.markdown);

    let reject = export_structured_markdown(
        &reopened.presentation,
        &StructuredMarkdownOptions {
            track_changes: TrackChangesMode::Reject,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(reject.markdown.contains("金額は100円です。") && reject.markdown.contains("旧段落は削除。"), "reject must match v1:\n{}", reject.markdown);
    assert!(!reject.markdown.contains("200円") && !reject.markdown.contains("新段落を追加"), "reject must drop v2 insertions:\n{}", reject.markdown);
}
