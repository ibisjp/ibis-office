// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! GitHub issue #399, test T11 (`tasks/doc/test-design/issue-399-md-math-more-commands.md`): the LaTeX commands of a single character are one table that reading and writing both use,
//! and the names of functions are one list that the LaTeX reader and the drawing both use. The two lists below are what reading and writing gave before the tables were made one
//! (the commands the reader knew, and the characters `to_latex` wrote as commands): they must not change.
use ibis_doc_model::latex::{FUNCTION_NAMES, LATEX_SYMBOLS, is_function_name, latex_command_of, parse_latex};
use ibis_doc_model::math::Math;

/// Command and character, as `parse_latex` read them.
const READ: &[(&str, &str)] = &[
    ("alpha", "α"),
    ("beta", "β"),
    ("gamma", "γ"),
    ("delta", "δ"),
    ("epsilon", "ε"),
    ("varepsilon", "ε"),
    ("zeta", "ζ"),
    ("eta", "η"),
    ("theta", "θ"),
    ("vartheta", "θ"),
    ("iota", "ι"),
    ("kappa", "κ"),
    ("lambda", "λ"),
    ("mu", "μ"),
    ("nu", "ν"),
    ("xi", "ξ"),
    ("pi", "π"),
    ("varpi", "π"),
    ("rho", "ρ"),
    ("varrho", "ρ"),
    ("sigma", "σ"),
    ("varsigma", "σ"),
    ("tau", "τ"),
    ("upsilon", "υ"),
    ("phi", "φ"),
    ("varphi", "φ"),
    ("chi", "χ"),
    ("psi", "ψ"),
    ("omega", "ω"),
    ("Gamma", "Γ"),
    ("Delta", "Δ"),
    ("Theta", "Θ"),
    ("Lambda", "Λ"),
    ("Xi", "Ξ"),
    ("Pi", "Π"),
    ("Sigma", "Σ"),
    ("Upsilon", "Υ"),
    ("Phi", "Φ"),
    ("Psi", "Ψ"),
    ("Omega", "Ω"),
    ("pm", "±"),
    ("mp", "∓"),
    ("times", "×"),
    ("div", "÷"),
    ("cdot", "·"),
    ("circ", "∘"),
    ("bullet", "∙"),
    ("le", "≤"),
    ("leq", "≤"),
    ("ge", "≥"),
    ("geq", "≥"),
    ("ne", "≠"),
    ("neq", "≠"),
    ("approx", "≈"),
    ("equiv", "≡"),
    ("sim", "∼"),
    ("infty", "∞"),
    ("partial", "∂"),
    ("nabla", "∇"),
    ("in", "∈"),
    ("notin", "∉"),
    ("subset", "⊂"),
    ("subseteq", "⊆"),
    ("cup", "∪"),
    ("cap", "∩"),
    ("to", "→"),
    ("rightarrow", "→"),
    ("leftarrow", "←"),
    ("Rightarrow", "⇒"),
    ("Leftarrow", "⇐"),
    ("Leftrightarrow", "⇔"),
    ("forall", "∀"),
    ("exists", "∃"),
    ("neg", "¬"),
    ("dots", "…"),
    ("cdots", "…"),
    ("ldots", "…"),
];

/// Character and the command `to_latex` wrote for it.
const WRITTEN: &[(char, &str)] = &[
    ('α', "alpha"),
    ('β', "beta"),
    ('γ', "gamma"),
    ('δ', "delta"),
    ('ε', "epsilon"),
    ('ζ', "zeta"),
    ('η', "eta"),
    ('θ', "theta"),
    ('ι', "iota"),
    ('κ', "kappa"),
    ('λ', "lambda"),
    ('μ', "mu"),
    ('ν', "nu"),
    ('ξ', "xi"),
    ('π', "pi"),
    ('ρ', "rho"),
    ('σ', "sigma"),
    ('τ', "tau"),
    ('υ', "upsilon"),
    ('φ', "phi"),
    ('χ', "chi"),
    ('ψ', "psi"),
    ('ω', "omega"),
    ('Γ', "Gamma"),
    ('Δ', "Delta"),
    ('Θ', "Theta"),
    ('Λ', "Lambda"),
    ('Ξ', "Xi"),
    ('Π', "Pi"),
    ('Σ', "Sigma"),
    ('Υ', "Upsilon"),
    ('Φ', "Phi"),
    ('Ψ', "Psi"),
    ('Ω', "Omega"),
    ('±', "pm"),
    ('∓', "mp"),
    ('×', "times"),
    ('÷', "div"),
    ('·', "cdot"),
    ('≤', "le"),
    ('≥', "ge"),
    ('≠', "ne"),
    ('≈', "approx"),
    ('≡', "equiv"),
    ('∞', "infty"),
    ('∂', "partial"),
    ('∇', "nabla"),
    ('∈', "in"),
    ('∉', "notin"),
    ('⊂', "subset"),
    ('⊆', "subseteq"),
    ('∪', "cup"),
    ('∩', "cap"),
    ('→', "to"),
    ('←', "leftarrow"),
    ('⇒', "Rightarrow"),
    ('⇐', "Leftarrow"),
    ('⇔', "Leftrightarrow"),
    ('∀', "forall"),
    ('∃', "exists"),
    ('¬', "neg"),
];

/// The functions `parse_latex` read, and the other names the drawing sets upright.
const READ_FUNCTIONS: &[&str] = &["sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "log", "ln", "exp", "lim", "min", "max", "det", "coth", "lg", "deg", "dim", "hom", "ker", "arg", "liminf", "limsup", "sup", "inf", "gcd", "Pr"];
/// `\mod` is read with the spaces Word puts round it (`5\u{2005}mod 2\u{2005}`), not as a function alone.
const DRAWN_ONLY: &[&str] = &["mod"];

#[test]
fn issue399_one_symbol_table_both_ways() {
    let mut wrong = Vec::new();
    for (cmd, glyph) in READ {
        let got = parse_latex(&format!("\\{cmd}"));
        if got != Math::Text((*glyph).to_string()) {
            wrong.push(format!("reads \\{cmd}: {got:?}"));
        }
        if !LATEX_SYMBOLS.iter().any(|(c, g, _)| c == cmd && g == glyph) {
            wrong.push(format!("\\{cmd} is not in the table"));
        }
    }
    for (glyph, cmd) in WRITTEN {
        let got = Math::Text(glyph.to_string()).to_latex();
        if got != format!("\\{cmd} ") {
            wrong.push(format!("writes {glyph}: {got:?}"));
        }
        if latex_command_of(*glyph) != Some(*cmd) {
            wrong.push(format!("{glyph} has the command {:?}", latex_command_of(*glyph)));
        }
    }
    // Every command of the table that is written back is read as its character again, and no character has two written commands.
    let mut seen = Vec::new();
    for (cmd, glyph, written) in LATEX_SYMBOLS {
        if *written {
            assert!(!seen.contains(glyph), "{glyph} is written back by two commands");
            seen.push(glyph);
            assert_eq!(parse_latex(&format!("\\{cmd}")), Math::Text((*glyph).to_string()), "\\{cmd} is read as {glyph}");
        }
    }
    // What was written as it is stays so.
    for c in ['∘', '∙', '∼', '…'] {
        assert_eq!(Math::Text(c.to_string()).to_latex(), c.to_string(), "{c} is written as it is");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn issue399_one_function_list() {
    for name in READ_FUNCTIONS.iter().chain(DRAWN_ONLY) {
        assert!(is_function_name(name), "{name} is a function name");
    }
    assert_eq!(FUNCTION_NAMES.len(), READ_FUNCTIONS.len() + DRAWN_ONLY.len(), "no other name in the list");
    for name in READ_FUNCTIONS {
        assert!(matches!(parse_latex(&format!("\\{name}")), Math::Function { .. }), "\\{name} is read as a function");
    }
    for name in DRAWN_ONLY {
        let read = parse_latex(&format!("\\{name}"));
        assert!(matches!(&read, Math::Row(items) if items.iter().any(|i| matches!(i, Math::Function { .. }))), "\\{name}: {read:?}");
    }
}

/// The reader, the writer and the drawing have no table of their own (looked for in the source with a plain search, as `arrow_rule.rs` of the app does).
#[test]
fn issue399_no_second_table_in_the_source() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let math = std::fs::read_to_string(root.join("ibis-doc-model/src/math.rs")).unwrap();
    assert!(!math.contains("'α' =>"), "`to_latex` has a table of its own for the characters: it is `latex::LATEX_SYMBOLS`'s");
    let view = std::fs::read_to_string(root.join("ibis-office-render/src/math_view.rs")).unwrap();
    assert!(!view.contains("const FUNCTIONS"), "the drawing has a list of function names of its own: it is `latex::FUNCTION_NAMES`'s");
    let latex = std::fs::read_to_string(root.join("ibis-doc-model/src/latex.rs")).unwrap();
    assert!(!latex.contains("\"arcsin\" | \"arccos\""), "the LaTeX reader has a list of function commands of its own");
}
