// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #399 T2, T3, T4 (S1, S2, S12-S14), T5 and T7 (tasks/doc/test-design/issue-399-md-math-more-commands.md): the LaTeX commands are read as
//! the tree of the OMML Word makes of them with its LaTeX input, and written as Word writes them. Word's OMML is copied from its document
//! (test/github-issue/399/truth/all.docx, word-elements.tsv; Microsoft 365 16.0.20625, 2026-12-08), each run's properties left out.
use ibis_doc_model::latex::parse_latex;
use ibis_doc_model::math::Math;
use ibis_formats::math_xml::{read_math, write_math};

const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";

fn omml(inner: &str) -> Math {
    let xml = format!("<m:oMath xmlns:m=\"{M}\">{inner}</m:oMath>");
    let doc = roxmltree::Document::parse(&xml).expect("OMML");
    read_math(doc.root_element())
}

fn r(t: &str) -> String {
    format!("<m:r><m:t>{t}</m:t></m:r>")
}

fn e(inner: &str) -> String {
    format!("<m:e>{inner}</m:e>")
}

fn func(name: &str, arg: &str) -> String {
    format!("<m:func><m:fName>{name}</m:fName>{}</m:func>", e(arg))
}

fn lim_low(base: &str, lim: &str) -> String {
    format!("<m:limLow>{}<m:lim>{}</m:lim></m:limLow>", e(&r(base)), r(lim))
}

fn ssub(base: &str, sub: &str) -> String {
    format!("<m:sSub>{}<m:sub>{}</m:sub></m:sSub>", e(&r(base)), r(sub))
}

/// A tree compared by what it draws: rows opened and runs side by side joined (Word's runs are split where its properties change).
fn flat(m: &Math) -> String {
    fn walk(m: &Math, out: &mut Vec<String>) {
        match m {
            Math::Row(items) => items.iter().for_each(|i| walk(i, out)),
            Math::Text(t) => match out.last_mut() {
                Some(last) if last.starts_with("T:") => last.push_str(t),
                _ => out.push(format!("T:{t}")),
            },
            // Brackets by their characters (the one between items only where there are two or more) and what is in them.
            Math::Delimited { open, close, sep, items } => {
                let sep = if items.len() > 1 { sep.as_str() } else { "" };
                out.push(format!("D{open}{sep}{close}[{}]", items.iter().map(flat).collect::<Vec<_>>().join("|")));
            }
            other => out.push(format!("{other:?}")),
        }
    }
    let mut out = Vec::new();
    walk(m, &mut out);
    out.join(" ")
}

/// (LaTeX, Word's OMML of it)
fn cases() -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    // T2: the 32 functions of the issue, each applied to the x after it.
    for name in [
        "arccos", "arcsin", "arctan", "arg", "cos", "cosh", "cot", "coth", "csc", "deg", "det", "dim", "exp", "gcd", "hom", "inf", "ker", "lg", "lim", "ln", "log", "max", "min",
        "Pr", "sec", "sin", "sinh", "sup", "tan", "tanh",
    ] {
        v.push((format!("\\{name} x"), func(&r(name), &r("x"))));
    }
    v.push((r"\liminf x".into(), func(&r("lim\u{2009}inf"), &r("x"))));
    v.push((r"\limsup x".into(), func(&r("lim\u{2009}sup"), &r("x"))));
    // T3: the limits under the name, the scripts at its right.
    v.push((r"\lim_{n\to\infty} a_n".into(), func(&lim_low("lim", "n→∞"), &ssub("a", "n"))));
    v.push((r"\max_{i} x_i".into(), func(&lim_low("max", "i"), &ssub("x", "i"))));
    v.push((r"\sup_{x\in A} f".into(), func(&lim_low("sup", "x∈A"), &r("f"))));
    v.push((r"\liminf_{n} a_n".into(), func(&lim_low("lim\u{2009}inf", "n"), &ssub("a", "n"))));
    v.push((r"\gcd(a,b)".into(), func(&r("gcd"), &format!("<m:d>{}</m:d>", e(&r("a,b"))))));
    v.push((r"\Pr[X]".into(), func(&r("Pr"), &format!("<m:d><m:dPr><m:begChr m:val=\"[\"/><m:endChr m:val=\"]\"/></m:dPr>{}</m:d>", e(&r("X"))))));
    v.push((r"\log_2 x".into(), func(&ssub("log", "2"), &r("x"))));
    v.push((r"\sin^2 x".into(), func(&format!("<m:sSup>{}<m:sup>{}</m:sup></m:sSup>", e(&r("sin")), r("2")), &r("x"))));
    // T4: S1, S2, S12-S14.
    v.push((r"\dddot{x}".into(), format!("<m:acc><m:accPr><m:chr m:val=\"\u{20DB}\"/></m:accPr>{}</m:acc>", e(&r("x")))));
    v.push((r"\ddddot{x}".into(), format!("<m:acc><m:accPr><m:chr m:val=\"\u{20DC}\"/></m:accPr>{}</m:acc>", e(&r("x")))));
    let angle = format!("<m:d><m:dPr><m:begChr m:val=\"⟨\"/><m:endChr m:val=\"⟩\"/></m:dPr>{}</m:d>", e(&r("x")));
    v.push((r"\langle x \rangle".into(), angle.clone()));
    v.push((r"\left\langle x \right\rangle".into(), angle));
    v.push((
        r"\overrightarrow{AB}".into(),
        format!("<m:groupChr><m:groupChrPr><m:chr m:val=\"→\"/><m:pos m:val=\"top\"/><m:vertJc m:val=\"bot\"/></m:groupChrPr>{}</m:groupChr>", e(&r("AB"))),
    ));
    // T5: `\mod`, `\bmod`, `\pmod`.
    v.push((r"5 \mod 2 = 1".into(), format!("{}{}{}", r("5\u{2005}"), func(&r("mod"), &r("2")), r("\u{2005}=1"))));
    v.push((r"5 \bmod 2".into(), format!("{}{}{}", r("5\u{2005}"), func(&r("mod"), &r("2")), r("\u{2005}"))));
    v.push((r"a \equiv b \pmod{m}".into(), format!("{}{}<m:d>{}</m:d>", r("a≡b"), r("\u{2003}"), e(&format!("{}{}", r("mod"), r("\u{2005}m"))))));
    v
}

/// T2, T3, T4, T5: the tree of the LaTeX is the tree of Word's OMML.
#[test]
fn issue399_commands_read_as_word_makes_them() {
    let wrong: Vec<String> = cases()
        .into_iter()
        .filter_map(|(latex, word)| {
            let (ours, theirs) = (flat(&parse_latex(&latex)), flat(&omml(&word)));
            (ours != theirs).then(|| format!("{latex}: {ours} / Word {theirs}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T7: written as Word writes it (the same elements and properties, in the same order), and read back the same.
#[test]
fn issue399_commands_written_as_word_writes_them() {
    let tags = |xml: &str| -> String {
        let doc = roxmltree::Document::parse(xml).expect("OMML");
        // The structure: the elements but the runs and what is in them (Word's run properties are its own: the font, `m:sty`).
        doc.descendants().filter(|n| n.is_element() && !n.ancestors().any(|a| a.tag_name().name() == "r")).filter(|n| n.tag_name().name() != "r").map(|n| {
            let val = n.attribute((M, "val")).map(|v| format!("={v}")).unwrap_or_default();
            format!("{}{val}", n.tag_name().name())
        }).collect::<Vec<_>>().join(" ")
    };
    let mut wrong = Vec::new();
    for (latex, word) in cases() {
        let written = write_math(&parse_latex(&latex));
        let ours = tags(&written).replace("oMathPara oMath ", "");
        let theirs = tags(&format!("<m:oMath xmlns:m=\"{M}\">{word}</m:oMath>")).replace("oMath ", "");
        if ours != theirs {
            wrong.push(format!("{latex}: {ours} / Word {theirs}"));
        }
        let doc = roxmltree::Document::parse(&written).expect("the markup");
        let back = read_math(doc.root_element().first_element_child().expect("m:oMath"));
        if flat(&back) != flat(&omml(&word)) {
            wrong.push(format!("{latex}: read back {}", flat(&back)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// #399 T8 S15 & T3d1–d4: Word's `<m:r><m:rPr><m:scr m:val="script"/></m:rPr><m:t>l</m:t></m:r>` reads as `ℓ` (U+2113),
/// and written `<m:lim>` leaves variables italic (no `<m:sty m:val="p"/>`).
#[test]
fn issue399_t8_word_script_ell_and_italic_lim() {
    let word_ell = omml("<m:r><m:rPr><m:scr m:val=\"script\"/></m:rPr><m:t>l</m:t></m:r>");
    assert_eq!(flat(&word_ell), flat(&parse_latex(r"\ell")));
    assert_eq!(word_ell, Math::Text("ℓ".into()));

    let word_bb = omml("<m:r><m:rPr><m:scr m:val=\"double-struck\"/></m:rPr><m:t>R</m:t></m:r>");
    assert_eq!(word_bb, Math::Text("ℝ".into()));

    let lim_xml = write_math(&parse_latex(r"\lim_{n\to\infty} a_n"));
    let lim_start = lim_xml.find("<m:lim>").expect("m:lim");
    let lim_end = lim_xml[lim_start..].find("</m:lim>").expect("/m:lim") + lim_start;
    let lim_part = &lim_xml[lim_start..lim_end];
    assert!(!lim_part.contains("m:sty"), "<m:lim> variables should stay italic (no m:sty=p): {lim_part}");
}
