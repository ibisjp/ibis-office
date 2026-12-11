// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! GitHub issue #399, the part that needs no measurement of Word (`tasks/doc/test-design/issue-399-md-math-more-commands.md`): T1 (the 31 standard arrows), T2 (the functions whose
//! limits are put at the right), T4 (the symbols of one character), T9 (the linear input knows the same commands), T12 and T13 (what was read stays; what is unknown stays as it is).
//! Each table is run one by one and the failures are listed together. The characters are the standard Unicode ones (Lamport, Table 3.5); where Word's own differ, the measurement wins (D2).
use ibis_doc_model::latex::parse_latex;
use ibis_doc_model::math::{Math, parse_linear};

/// T1: command and character of the 31 arrows (`\leftarrow` `\rightarrow` `\Leftarrow` `\Rightarrow` `\Leftrightarrow` were read before).
const ARROWS: &[(&str, &str)] = &[
    ("uparrow", "↑"), ("downarrow", "↓"), ("Uparrow", "⇑"), ("Downarrow", "⇓"), ("updownarrow", "↕"), ("Updownarrow", "⇕"), ("leftarrow", "←"), ("rightarrow", "→"), ("leftrightarrow", "↔"),
    ("Leftrightarrow", "⇔"), ("Leftarrow", "⇐"), ("Rightarrow", "⇒"), ("longleftarrow", "⟵"), ("longrightarrow", "⟶"), ("Longleftarrow", "⟸"), ("Longrightarrow", "⟹"),
    ("longleftrightarrow", "⟷"), ("Longleftrightarrow", "⟺"), ("nwarrow", "↖"), ("nearrow", "↗"), ("swarrow", "↙"), ("searrow", "↘"), ("mapsto", "↦"), ("longmapsto", "⟼"),
    ("hookleftarrow", "↩"), ("hookrightarrow", "↪"), ("leftharpoonup", "↼"), ("rightharpoonup", "⇀"), ("leftharpoondown", "↽"), ("rightharpoondown", "⇁"), ("rightleftharpoons", "⇌"),
];

/// T4: the symbols of one character in the issue's section 3.
const SYMBOLS: &[(&str, &str)] =
    &[("S", "§"), ("dagger", "†"), ("ddagger", "‡"), ("vdots", "⋮"), ("ddots", "⋱"), ("angle", "∠"), ("ell", "ℓ"), ("hbar", "ℏ"), ("propto", "∝"), ("otimes", "⊗")];

/// T2: the functions of the issue (and `\arg`) that were not read (the others, with Word's names and limits, are in
/// crates/ibis-formats/tests/issue399_word_elements.rs).
const FUNCTIONS: &[&str] = &["coth", "lg", "deg", "dim", "hom", "ker", "arg", "gcd", "inf", "sup", "Pr"];

fn run(table: &[(&str, &str)], read: impl Fn(&str) -> Math) -> Vec<String> {
    table.iter().filter_map(|(cmd, glyph)| {
        let got = read(&format!("\\{cmd}"));
        (got != Math::Text((*glyph).to_string())).then(|| format!("\\{cmd}: {got:?}, not {glyph}"))
    }).collect()
}

#[test]
fn issue399_standard_arrows_all_31() {
    assert_eq!(ARROWS.len(), 31);
    let wrong = run(ARROWS, parse_latex);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn issue399_symbols_of_one_character() {
    let wrong = run(SYMBOLS, parse_latex);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn issue399_functions_read_as_functions() {
    let mut wrong = Vec::new();
    for name in FUNCTIONS {
        // The next item is the argument, as Word's LaTeX input makes it (`m:e` of `m:func`, #399 D2).
        let got = parse_latex(&format!("\\{name} x"));
        let want = Math::Function { name: Box::new(Math::Text((*name).to_string())), arg: Box::new(Math::Text("x".into())) };
        if got != want {
            wrong.push(format!("\\{name} x: {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn issue399_linear_input_knows_the_same_commands() {
    let one_char: Vec<(&str, &str)> = ARROWS.iter().chain(SYMBOLS).copied().collect();
    let wrong = run(&one_char, parse_linear);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn issue399_unknown_and_case() {
    for cmd in ["foo", "uparrowx", "UPARROW", "Dagger"] {
        assert_eq!(parse_latex(&format!("\\{cmd}")), Math::Text(format!("\\{cmd}")), "\\{cmd} stays as it is");
    }
    assert_ne!(parse_latex(r"\Uparrow"), parse_latex(r"\uparrow"));
}

/// T12: what was read before reads the same.
#[test]
fn issue399_existing_commands_unchanged() {
    for (cmd, glyph) in [("alpha", "α"), ("to", "→"), ("le", "≤"), ("infty", "∞"), ("forall", "∀"), ("cdots", "…")] {
        assert_eq!(parse_latex(&format!("\\{cmd}")), Math::Text(glyph.to_string()), "\\{cmd}");
    }
    assert!(matches!(parse_latex(r"\sin x"), Math::Function { .. }));
    assert!(matches!(parse_latex(r"\frac{a}{b}"), Math::Frac { .. }));
}
