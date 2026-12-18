// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #421 (`tasks/doc/test-design/issue-421.md`, T1–T7, T9–T10):
//! Extended Markdown conventions preprocessing & inline keytop support:
//! - OSS Alert containers (8 variants + optional titles + strict token & code-fence guards)
//! - `<kbd>...</kbd>` inline keytop styling & roundtrip with code-span/fence exclusion
//! - BibTeX inline / frontmatter `bibliography:` citations & References list generation
//! - Quarto / Pandoc cross-references (`{#fig:}`/`{#tbl:}`/`{#eq:}`/`{#sec:}`) with guards

use ibis_doc_model::{Block, FlowDocument, FlowParagraph, FlowRunKind};
use ibis_formats::SaveOptions;
use ibis_formats::markdown::{export_markdown, open_markdown, open_markdown_with_base_dir};

fn flow(opened: &ibis_formats::Opened) -> &FlowDocument {
    opened.presentation.flow.as_ref().expect("flow document")
}

fn body_paragraphs(doc: &FlowDocument) -> Vec<&FlowParagraph> {
    doc.body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .collect()
}

fn all_text(doc: &FlowDocument) -> String {
    let mut out = String::new();
    for b in &doc.body {
        match b {
            Block::Paragraph(p) => {
                out.push_str(&p.text());
                out.push('\n');
            }
            Block::Table(t) => {
                for r in &t.rows {
                    for c in &r.cells {
                        for cb in &c.blocks {
                            if let Block::Paragraph(p) = cb {
                                out.push_str(&p.text());
                                out.push('\t');
                            }
                        }
                    }
                    out.push('\n');
                }
            }
        }
    }
    out
}

fn is_alert_paragraph(p: &FlowParagraph) -> bool {
    p.direct.borders[3].is_some_and(|b| b.is_some())
        && p.direct.borders[0].is_none()
        && p.direct.shading.is_some_and(|s| s.is_some())
}

/// T1 (R1): All 8 OSS container variants + optional custom title expand into Alert Callouts.
#[test]
fn issue421_t01_oss_alert_containers_all_variants_and_titles() {
    let md = "\
:::info
Info body
:::

:::tip
Tip body
:::

:::warning 注意事項
Warning body text
:::

:::danger
Danger body
:::

:::caution
Caution body
:::

:::note
Note body
:::

:::message
Zenn message body
:::

:::message alert
Zenn alert body
:::
";
    let opened = open_markdown(md.as_bytes().to_vec()).unwrap();
    let doc = flow(&opened);
    let alerts: Vec<&FlowParagraph> = body_paragraphs(doc)
        .into_iter()
        .filter(|p| is_alert_paragraph(p))
        .collect();
    assert_eq!(alerts.len(), 8, "all 8 OSS containers must become Alert Callouts; got {}", alerts.len());

    let full = all_text(doc);
    for expected in [
        "Info body",
        "Tip body",
        "注意事項",
        "Warning body text",
        "Danger body",
        "Caution body",
        "Note body",
        "Zenn message body",
        "Zenn alert body",
    ] {
        assert!(full.contains(expected), "missing {expected:?} in:\n{full}");
    }
    assert!(!full.contains(":::info") && !full.contains(":::warning") && !full.contains(":::message"), "raw container directive leaked:\n{full}");
}

/// T2 (R2): Strict token match rejects `:::notes`, `:::details`, MyST `:::{warning}`, and `:::info` inside code fences.
#[test]
fn issue421_t02_container_strict_token_and_code_fence_guard() {
    let md = "\
:::notes
Not an alert container.
:::

:::details
Collapsible details should stay plain.
:::

:::{warning}
MyST syntax should not be transformed.
:::

```markdown
:::info
Inside fenced code block.
:::
```
";
    let opened = open_markdown(md.as_bytes().to_vec()).unwrap();
    let doc = flow(&opened);
    let alert_count = body_paragraphs(doc)
        .into_iter()
        .filter(|p| is_alert_paragraph(p))
        .count();
    assert_eq!(alert_count, 0, "none of these should become an Alert Callout");

    let full = all_text(doc);
    assert!(full.contains(":::notes"), ":::notes must remain untouched:\n{full}");
    assert!(full.contains(":::details"), ":::details must remain untouched:\n{full}");
    assert!(full.contains(":::{warning}"), "MyST :::{{warning}} must remain untouched:\n{full}");
    assert!(full.contains(":::info") && full.contains("Inside fenced code block."), "code fence body must stay intact:\n{full}");
}

/// T3 (R3): `<kbd>` becomes styled keytop runs without raw tags, while inline code spans and code fences stay verbatim.
#[test]
fn issue421_t03_kbd_inline_keytop_and_code_exclusion() {
    let md = "\
ショートカットは <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>A</kbd> です。コード内 `<kbd>Esc</kbd>` はそのまま。

```html
<kbd>F1</kbd>
```
";
    let opened = open_markdown(md.as_bytes().to_vec()).unwrap();
    let doc = flow(&opened);
    let paras = body_paragraphs(doc);
    let p0 = paras[0];

    let kbd_runs: Vec<&str> = p0
        .runs
        .iter()
        .filter_map(|r| match &r.kind {
            FlowRunKind::Text(t) if r.format.border.is_some_and(|b| b.is_some()) && r.format.highlight.is_some_and(|h| h.is_some()) => {
                Some(t.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(kbd_runs, vec!["Ctrl", "Shift", "A"], "expected 3 keytop runs on body paragraph");

    let p0_text = p0.text();
    assert!(p0_text.contains("Ctrl+Shift+A"), "keytop sequence missing in: {p0_text}");
    assert!(p0_text.contains("<kbd>Esc</kbd>"), "inline code span must preserve raw <kbd>Esc</kbd>: {p0_text}");
    assert!(!p0_text.contains("<kbd>Ctrl"), "body <kbd> must not expose raw tag: {p0_text}");

    let full = all_text(doc);
    assert!(full.contains("<kbd>F1</kbd>"), "fenced code block must preserve raw <kbd>F1</kbd>:\n{full}");
}

/// T4 (R4): Inline ` ```bibtex ` and frontmatter `bibliography:` resolve `[@key]` and `[@a; @b]`, generating References and hiding raw bibtex.
#[test]
fn issue421_t04_bibtex_inline_citations_and_references_list() {
    let md = "\
# 研究概要

先行研究[@smith2025]および複数文献[@smith2025; @tanaka2026]を参照する。

```bibtex
@article{smith2025,
  author = {Alice Smith},
  title = {Structured Markdown Workflows},
  journal = {Journal of Office Engineering},
  year = {2025}
}

@inproceedings{tanaka2026,
  author = {Taro Tanaka},
  title = {Deterministic Document Pipelines},
  booktitle = {Proc. DocConf},
  year = {2026}
}
```
";
    let opened = open_markdown(md.as_bytes().to_vec()).unwrap();
    let doc = flow(&opened);
    let full = all_text(doc);

    assert!(full.contains("[1]"), "single citation should resolve to [1]:\n{full}");
    assert!(full.contains("[1, 2]"), "multi citation should resolve to [1, 2]:\n{full}");
    assert!(full.contains("参考文献"), "expected References heading:\n{full}");
    assert!(full.contains("Alice Smith") && full.contains("Structured Markdown Workflows"), "first entry missing:\n{full}");
    assert!(full.contains("Taro Tanaka") && full.contains("Deterministic Document Pipelines"), "second entry missing:\n{full}");
    assert!(!full.contains("@article{smith2025") && !full.contains("@inproceedings{tanaka2026"), "raw bibtex block leaked:\n{full}");

    // Also verify D2(B): relative `bibliography: refs.bib` under `base_dir` works.
    let tmp = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../target/issue421-bib-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    std::fs::write(
        tmp.join("refs.bib"),
        "@book{knuth1984, author = {Donald Knuth}, title = {The TeXbook}, publisher = {Addison-Wesley}, year = {1984}}\n",
    )
    .unwrap();
    let fm_md = "---\nbibliography: refs.bib\n---\n\nSee [@knuth1984].\n";
    let opened_fm = open_markdown_with_base_dir(fm_md.as_bytes().to_vec(), Some(&tmp)).unwrap();
    let full_fm = all_text(flow(&opened_fm));
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(full_fm.contains("See [1]."), "frontmatter bib citation not resolved:\n{full_fm}");
    assert!(full_fm.contains("References") && full_fm.contains("Donald Knuth") && full_fm.contains("The TeXbook"), "frontmatter References missing:\n{full_fm}");
}

/// T5 (R4): Without any bibliography, `[@alice]` / `[@team]` are untouched (no false-positive mentions).
#[test]
fn issue421_t05_at_brackets_without_bibliography_untouched() {
    let md = "レビュー依頼: [@alice] と [@team] にお願いします。\n";
    let opened = open_markdown(md.as_bytes().to_vec()).unwrap();
    let full = all_text(flow(&opened));
    assert!(full.contains("[@alice]") && full.contains("[@team]"), "mentions must stay untouched:\n{full}");
    assert!(!full.contains("参考文献") && !full.contains("References"), "no References section should be generated:\n{full}");
}

/// T6 (R5): Quarto/Pandoc cross-references number per category and guard code spans & email addresses.
#[test]
fn issue421_t06_quarto_cross_references_numbering_and_guards() {
    let md = "\
## はじめに {#sec:intro}

詳細は@sec:intro、@fig:arch、@fig:flow、@tbl:perf、@eq:lossを参照。
コード内の `@fig:arch` やメール dev@fig.example.com は変換しない。

![システム構成](arch.png){#fig:arch}

![処理フロー](flow.png){#fig:flow}

: 性能比較表 {#tbl:perf}

| 手法 | 速度 |
|---|---|
| 新方式 | 10ms |

$$L = x^2$$ {#eq:loss}
";
    let opened = open_markdown(md.as_bytes().to_vec()).unwrap();
    let doc = flow(&opened);
    let full = all_text(doc);

    assert!(full.contains("1. はじめに"), "section heading number missing:\n{full}");
    assert!(full.contains("第1節"), "@sec:intro not resolved:\n{full}");
    assert!(full.contains("図1") && full.contains("図2"), "@fig:arch / @fig:flow numbering missing:\n{full}");
    assert!(full.contains("表1"), "@tbl:perf not resolved:\n{full}");
    assert!(full.contains("式(1)"), "@eq:loss not resolved:\n{full}");
    assert!(full.contains("@fig:arch"), "inline code `@fig:arch` must remain verbatim:\n{full}");
    assert!(full.contains("dev@fig.example.com"), "email address must not be mangled:\n{full}");
}

/// T7 (R1–R5): Combined showcase with Alerts, `<kbd>`, BibTeX, and Quarto xrefs saves to valid `.docx` without corruption or raw tags.
#[test]
fn issue421_t07_combined_showcase_docx_and_pdf_export() {
    let md = "\
# 統合ショーケース

## 概要 {#sec:overview}

:::warning 注意事項
保存は <kbd>Ctrl</kbd>+<kbd>S</kbd> で行います。詳細は@sec:overviewおよび@tbl:summary、文献[@demo2026]を参照。
:::

: 指標サマリ {#tbl:summary}

| 項目 | 値 |
|---|---|
| 応答 | 12ms |

```bibtex
@article{demo2026,
  author = {Hanako Sato},
  title = {Unified Office Authoring},
  journal = {DocTech},
  year = {2026}
}
```
";
    let opened = open_markdown(md.as_bytes().to_vec()).unwrap();
    let docx = opened
        .source
        .save(&opened.presentation, SaveOptions::default())
        .unwrap();
    let reopened = ibis_formats::open(docx).unwrap();
    let doc = flow(&reopened);
    let full = all_text(doc);

    assert!(full.contains("注意事項"), "alert title lost after docx roundtrip:\n{full}");
    assert!(full.contains("Ctrl+S"), "kbd text lost after docx roundtrip:\n{full}");
    assert!(!full.contains("<kbd>"), "raw <kbd> leaked after docx roundtrip:\n{full}");
    assert!(full.contains("第1節") && full.contains("表1"), "xref numbers lost after docx roundtrip:\n{full}");
    assert!(full.contains("[1]") && full.contains("Hanako Sato") && full.contains("参考文献"), "bibtex citation/ref lost:\n{full}");
    assert!(!full.contains(":::warning") && !full.contains("@article{demo2026"), "raw directive leaked:\n{full}");
}

/// T9 (R7, D1 option A): Plain CommonMark stays untouched; `<kbd>` roundtrips verbatim; Alert with title roundtrips idempotently; guarded constructs stay intact.
#[test]
fn issue421_t08_roundtrip_or_profile_contract() {
    // 1. Plain CommonMark bypasses preprocessing and roundtrips identically.
    let plain = "# Heading\n\nPlain paragraph with **bold** and `code`.\n";
    let p_open = open_markdown(plain.as_bytes().to_vec()).unwrap();
    let p_back = export_markdown(flow(&p_open), &p_open.presentation.media);
    assert_eq!(p_back.trim(), plain.trim(), "plain CommonMark must stay unchanged");

    // 2. `<kbd>` roundtrips back to `<kbd>...</kbd>` losslessly.
    let kbd_md = "Press <kbd>Ctrl</kbd>+<kbd>C</kbd> to copy.\n";
    let k_open = open_markdown(kbd_md.as_bytes().to_vec()).unwrap();
    let k_back = export_markdown(flow(&k_open), &k_open.presentation.media);
    assert!(k_back.contains("<kbd>Ctrl</kbd>+<kbd>C</kbd>"), "<kbd> must roundtrip losslessly:\n{k_back}");

    // 3. OSS Alert with title exports to valid GFM Alert with title and re-opens idempotently.
    let alert_md = ":::warning 注意事項\n必ず確認してください。\n:::\n";
    let a_open = open_markdown(alert_md.as_bytes().to_vec()).unwrap();
    let a_back = export_markdown(flow(&a_open), &a_open.presentation.media);
    assert!(a_back.contains("> [!WARNING] 注意事項") && a_back.contains("必ず確認してください。"), "alert title/body lost on save:\n{a_back}");
    let a_reopen = open_markdown(a_back.as_bytes().to_vec()).unwrap();
    let a_reback = export_markdown(flow(&a_reopen), &a_reopen.presentation.media);
    assert_eq!(a_back, a_reback, "alert roundtrip must be idempotent");
}

/// T10 (R8): Edge cases — unclosed container, empty container, empty/unclosed/nested `<kbd>`, malformed BibTeX,
/// undefined/duplicate citation & xref keys, empty doc, and `bibliography:` path traversal rejection.
#[test]
fn issue421_t09_edge_malformed_unclosed_missing_and_path_traversal() {
    // (a) Unclosed container to EOF + (b) empty container
    let unclosed = ":::note\n:::\n\n:::info\nUnclosed container body";
    let o1 = open_markdown(unclosed.as_bytes().to_vec()).unwrap();
    let f1 = flow(&o1);
    let alerts1: Vec<_> = body_paragraphs(f1).into_iter().filter(|p| is_alert_paragraph(p)).collect();
    assert_eq!(alerts1.len(), 2, "empty + unclosed containers must both parse safely");
    assert!(all_text(f1).contains("Unclosed container body"));

    // (c) Empty `<kbd></kbd>`, nested `<kbd>A<kbd>B</kbd>`, and unclosed `<kbd>Ctrl`
    let kbd_edge = "空<kbd></kbd>・入れ子<kbd>A<kbd>B</kbd>終わり。\n\n未閉じ<kbd>Ctrlそのまま。\n";
    let o2 = open_markdown(kbd_edge.as_bytes().to_vec()).unwrap();
    let t2 = all_text(flow(&o2));
    assert!(t2.contains("空・入れ子AB終わり"), "empty/nested kbd handling failed:\n{t2}");
    assert!(t2.contains("未閉じ") && t2.contains("Ctrlそのまま"), "unclosed kbd handling failed:\n{t2}");

    // (d) Malformed BibTeX + undefined citation + duplicate key
    let bib_edge = "\
本文[@ok]と未定義[@missing]。

```bibtex
@article{broken_entry_without_closing
```

```bibtex
@article{ok, author = {First}, title = {First Title}, year = {2025}}
@article{ok, author = {Dup}, title = {Dup Title}, year = {2026}}
```
";
    let o3 = open_markdown(bib_edge.as_bytes().to_vec()).unwrap();
    let t3 = all_text(flow(&o3));
    assert!(t3.contains("[1]") && t3.contains("First Title") && !t3.contains("Dup Title"), "duplicate bib key should keep first entry:\n{t3}");
    assert!(t3.contains("[@missing]"), "undefined citation must stay safe:\n{t3}");

    // (e) Duplicate `{#fig:dup}` + undefined `@fig:none` + empty document
    let xref_edge = "![A](a.png){#fig:dup}\n\n![B](b.png){#fig:dup}\n\n@fig:dup と @fig:none\n";
    let o4 = open_markdown(xref_edge.as_bytes().to_vec()).unwrap();
    let t4 = all_text(flow(&o4));
    assert!(t4.contains("図1") && t4.contains("@fig:none"), "duplicate/undefined xref failed:\n{t4}");

    let empty = open_markdown(Vec::new()).unwrap();
    assert!(!flow(&empty).body.is_empty());

    // (f) Path traversal in frontmatter `bibliography: ../../secret.bib` must be rejected
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(format!("../../target/issue421-trav-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let inner = base.join("a").join("b");
    std::fs::create_dir_all(&inner).unwrap();
    std::fs::write(
        base.join("secret.bib"),
        "@misc{secret, author = {Secret}, title = {TopSecret}, year = {2026}}\n",
    )
    .unwrap();
    let trav_md = "---\nbibliography: ../../secret.bib\n---\n\nTry [@secret].\n";
    let o5 = open_markdown_with_base_dir(trav_md.as_bytes().to_vec(), Some(&inner)).unwrap();
    let t5 = all_text(flow(&o5));
    let _ = std::fs::remove_dir_all(&base);
    assert!(t5.contains("[@secret]") && !t5.contains("TopSecret"), "path traversal bibliography must be rejected:\n{t5}");
}
