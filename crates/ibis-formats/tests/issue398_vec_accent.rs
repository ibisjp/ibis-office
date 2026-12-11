// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #398 T1-T4 (tasks/doc/test-design/issue-398-md-math-vec-arrow.md): the accents of a LaTeX formula are the tree Word's OMML reads as (the mark is the combining character of `m:acc`, or
//! `m:bar` for the bars), they are written the way Word writes them, and they come back as the LaTeX commands.
//! The OMML of each is the form Word writes (`m:acc` with the combining character as its `m:chr`, `m:bar` with its `m:pos`); the Word documents of the truth (design, section 3) check it.
use ibis_doc_model::math::Math;
use ibis_doc_model::latex::parse_latex;
use ibis_formats::math_xml::{read_math, write_math};

const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";

/// The tree the OMML `inner` (the content of an `m:oMath`) is read as.
fn omml(inner: &str) -> Math {
    let xml = format!("<m:oMath xmlns:m=\"{M}\">{inner}</m:oMath>");
    let doc = roxmltree::Document::parse(&xml).expect("OMML");
    read_math(doc.root_element())
}

fn acc(chr: char, base: &str) -> String {
    format!("<m:acc><m:accPr><m:chr m:val=\"{chr}\"/></m:accPr><m:e><m:r><m:t>{base}</m:t></m:r></m:e></m:acc>")
}

/// A bar as Word writes it: at the top with `m:pos`, under the base without it (its default).
fn bar(pos: Option<&str>, base: &str) -> String {
    let props = pos.map(|p| format!("<m:barPr><m:pos m:val=\"{p}\"/></m:barPr>")).unwrap_or_default();
    format!("<m:bar>{props}<m:e><m:r><m:t>{base}</m:t></m:r></m:e></m:bar>")
}

/// `\hat` as Word writes it: `m:acc` without `m:chr` (its default, U+0302).
fn hat(base: &str) -> String {
    format!("<m:acc><m:e><m:r><m:t>{base}</m:t></m:r></m:e></m:acc>")
}

/// (the LaTeX, the OMML Word makes of it with its LaTeX input: test/github-issue/398/truth/word-elements.tsv, Microsoft 365 16.0.20625,
/// 2026-12-08)
fn cases(base: &str) -> Vec<(String, String)> {
    vec![
        (format!(r"\vec{{{base}}}"), acc('\u{20D7}', base)),
        (format!(r"\hat{{{base}}}"), hat(base)),
        (format!(r"\tilde{{{base}}}"), acc('\u{303}', base)),
        (format!(r"\dot{{{base}}}"), acc('\u{307}', base)),
        (format!(r"\ddot{{{base}}}"), acc('\u{308}', base)),
        (format!(r"\bar{{{base}}}"), acc('\u{305}', base)),
        (format!(r"\overline{{{base}}}"), bar(Some("top"), base)),
        (format!(r"\underline{{{base}}}"), bar(None, base)),
    ]
}

/// A tree compared by what it draws (a `Row` of one is the item).
fn flat(m: &Math) -> String {
    format!("{:?}", m).replace("Row([", "").replace("])", "")
}

#[test]
fn issue398_latex_vec_equals_word_acc() {
    let from_latex = parse_latex(r"\vec{V}");
    let from_word = omml(&acc('\u{20D7}', "V"));
    assert_eq!(flat(&from_latex), flat(&from_word), "{from_latex:?} against {from_word:?}");
}

#[test]
fn issue398_every_latex_accent_equals_word() {
    for base in ["V", "a"] {
        for (latex, word) in cases(base) {
            let (a, b) = (parse_latex(&latex), omml(&word));
            assert_eq!(flat(&a), flat(&b), "{latex}: {a:?} against {b:?}");
        }
    }
}

#[test]
fn issue398_accents_written_as_word_writes_them() {
    for (latex, word) in cases("V") {
        let written = write_math(&parse_latex(&latex));
        assert!(!written.contains("limUpp") && !written.contains("limLow"), "{latex}: {written}");
        // The element Word writes, with the same properties (`m:chr`, `m:pos`; none where Word writes none).
        let element = word.split("<m:e>").next().unwrap_or_default();
        assert!(written.contains(&format!("{element}<m:e>")), "{latex}: {written} has no {element}");
        // Read back: the same tree as Word's.
        let doc = roxmltree::Document::parse(&written).expect("the markup");
        let back = read_math(doc.root_element().first_element_child().expect("m:oMath"));
        assert_eq!(flat(&back), flat(&omml(&word)), "{latex}");
    }
}

#[test]
fn issue398_word_accents_to_latex() {
    for (latex, word) in cases("V") {
        let back = omml(&word).to_latex();
        assert_eq!(back.trim(), latex, "{word}");
    }
}
