// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! GitHub issue #397: spaces just inside the `$` of inline math in Markdown (`$ \alpha $`). Test design: `tasks/doc/test-design/issue-397-md-math-dollar-spaces.md`
//! (D1 B: spaces allowed on both sides; D2 A: a `$` before a digit does not close; D3 A: `\$` inside is part of the formula; D4 A: saved in the normal form).
use ibis_doc_model::{Block, FlowDocument, FlowRunKind};

/// What one paragraph's runs read as: `M<latex>` for a formula, `T<text>` for text.
fn read_blocks(blocks: &[Block]) -> Vec<String> {
    let Some(Block::Paragraph(p)) = blocks.first() else { panic!("a paragraph") };
    let mut out: Vec<String> = Vec::new();
    for run in &p.runs {
        match &run.kind {
            FlowRunKind::Math { math, .. } => out.push(format!("M{}", math.to_latex().trim_end())),
            FlowRunKind::Text(t) => match out.last_mut() {
                Some(last) if last.starts_with('T') => last.push_str(t),
                _ => out.push(format!("T{t}")),
            },
            _ => {}
        }
    }
    out
}

fn read(md: &str) -> Vec<String> {
    let opened = ibis_formats::markdown::open_markdown(md.as_bytes().to_vec()).expect("opens");
    let flow = opened.presentation.flow.as_deref().expect("a document");
    read_blocks(&flow.body)
}

fn m(s: &str) -> String {
    format!("M{s}")
}
fn t(s: &str) -> String {
    format!("T{s}")
}

#[test]
fn issue397_no_space_is_math() {
    assert_eq!(read(r"$\alpha$"), vec![m(r"\alpha")]);
}

#[test]
fn issue397_space_after_opening_is_math() {
    assert_eq!(read(r"$ \alpha$"), vec![m(r"\alpha")]);
}

#[test]
fn issue397_space_before_closing_is_math() {
    assert_eq!(read(r"$\alpha $"), vec![m(r"\alpha")]);
}

#[test]
fn issue397_spaces_on_both_sides_is_math() {
    assert_eq!(read(r"$ \alpha $"), vec![m(r"\alpha")]);
}

#[test]
fn issue397_the_issue_line_gives_four_formulas() {
    let got = read(r"$\alpha$, $ \alpha$, $\alpha $, $ \alpha $");
    assert_eq!(got, vec![m(r"\alpha"), t(", "), m(r"\alpha"), t(", "), m(r"\alpha"), t(", "), m(r"\alpha")]);
    assert!(got.iter().all(|r| !(r.starts_with('T') && r.contains('$'))), "no `$` is left in the text");
}

#[test]
fn issue397_several_spaces_and_tabs() {
    assert_eq!(read(r"$  \alpha$"), vec![m(r"\alpha")]);
    assert_eq!(read(r"$\alpha  $"), vec![m(r"\alpha")]);
    assert_eq!(read("$\t\\alpha\t$"), vec![m(r"\alpha")]);
}

#[test]
fn issue397_spaced_formula_equals_unspaced() {
    for body in [r"\frac{a}{b} + x^2", r"\vec{V}"] {
        assert_eq!(read(&format!("$ {body} $")), read(&format!("${body}$")), "{body}");
        assert!(read(&format!("${body}$"))[0].starts_with('M'));
    }
}

#[test]
fn issue397_prices_stay_text() {
    for line in ["$5 and $10", "$20,000 and $30,000", "cost $5, tax $1"] {
        assert_eq!(read(line), vec![t(line)], "{line}");
    }
}

#[test]
fn issue397_closing_dollar_before_a_digit() {
    assert_eq!(read("$x$1"), vec![t("$x$1")]);
}

#[test]
fn issue397_unclosed_dollar_is_text() {
    for line in ["US$ 5", r"$ \alpha"] {
        assert_eq!(read(line), vec![t(line)], "{line}");
    }
}

#[test]
fn issue397_escaped_dollar_is_a_dollar() {
    assert_eq!(read(r"\$5 and \$10"), vec![t("$5 and $10")]);
    assert_eq!(read(r"\$ \alpha \$"), vec![t(r"$ \alpha $")]);
    assert_eq!(read(r"$a$ と \$"), vec![m("a"), t(" と $")]);
}

#[test]
fn issue397_escaped_dollar_inside_a_formula() {
    let got = read(r"$a \$ b$");
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].starts_with('M'), "{got:?}");
}

#[test]
fn issue397_code_span_keeps_dollars() {
    for line in ["`$ \\alpha $`", "`$\\alpha$`"] {
        let got = read(line);
        assert_eq!(got.len(), 1, "{line}: {got:?}");
        assert!(got[0].starts_with('T'), "{line}: no formula in a code span: {got:?}");
    }
}

#[test]
fn issue397_pairs_are_taken_from_the_left() {
    assert_eq!(read("$ a $ と $ b $"), vec![m("a"), t(" と "), m("b")]);
    assert_eq!(read("$a$ costs $5"), vec![m("a"), t(" costs $5")]);
    assert_eq!(read("$ a$b$"), vec![m("a"), t("b$")]);
}

#[test]
fn issue397_blank_inside_is_not_math() {
    for line in ["$ $", "$  $", "a $$ b"] {
        let got = read(line);
        assert!(got.iter().all(|r| r.starts_with('T')), "{line}: {got:?}");
        assert_eq!(got.concat().replace('T', ""), line, "{line}: the text is as written");
    }
}

#[test]
fn issue397_display_math_unchanged() {
    // A paragraph of its own, a `$$` block, and `$$x$$` inside a line: read as they were before.
    let one = ibis_formats::markdown::open_markdown("$$ \\alpha $$".as_bytes().to_vec()).unwrap();
    let flow = one.presentation.flow.as_deref().unwrap();
    assert!(matches!(&flow.body[0], Block::Paragraph(p) if p.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Math { display: true, .. }))));
    let block = ibis_formats::markdown::open_markdown("$$\n\\alpha\n$$".as_bytes().to_vec()).unwrap();
    let flow = block.presentation.flow.as_deref().unwrap();
    assert!(matches!(&flow.body[0], Block::Paragraph(p) if p.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Math { display: true, .. }))));
}

#[test]
fn issue397_paste_reads_the_same() {
    let mut doc = FlowDocument::default();
    let mut media = Vec::new();
    let blocks = ibis_formats::markdown::parse_markdown_fragment_blocks(r"$\alpha$, $ \alpha$, $\alpha $, $ \alpha $", &mut doc, &mut media).unwrap();
    assert_eq!(read_blocks(&blocks), read(r"$\alpha$, $ \alpha$, $\alpha $, $ \alpha $"));
    assert_eq!(read_blocks(&blocks).iter().filter(|r| r.starts_with('M')).count(), 4);
}

#[test]
fn issue397_round_trip_md() {
    let line = r"$\alpha$, $ \alpha$, $\alpha $, $ \alpha $";
    let opened = ibis_formats::markdown::open_markdown(line.as_bytes().to_vec()).unwrap();
    let written = ibis_formats::markdown::export_presentation_to_markdown(&opened.presentation).unwrap();
    assert_eq!(read(&written), read(line), "written as {written:?}");
    assert_eq!(written.matches('$').count(), 8, "a `$` pair for each of the four: {written:?}");
}

#[test]
fn issue397_round_trip_docx() {
    let docx = ibis_formats::markdown::import_markdown_to_docx_bytes(r"$\alpha$, $ \alpha$, $\alpha $, $ \alpha $".as_bytes()).unwrap();
    let opened = ibis_formats::open(docx).unwrap();
    let flow = opened.presentation.flow.as_deref().unwrap();
    assert_eq!(read_blocks(&flow.body).iter().filter(|r| r.starts_with('M')).count(), 4);
}
