// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #399, the follow-up (tasks/doc/test-design/issue-399b-math-complex.md): the 252 formulas of `test/editing/math-complex/math-complex-200.md` and the commands
//! they use that were not read (U1-U5), a command that is not known kept as its LaTeX with its braces (K1-K3), every command in every place a formula puts
//! it (P1, pairwise), and the two round trips (R1 .md, R2 .docx). The comparison with Word's PDF (W1-W3) is the measurement of the design's section 4.
//! Each table is run one by one and the failures are listed together (one failure does not hide the others).
use ibis_doc_model::latex::parse_latex;
use ibis_doc_model::math::Math;
use ibis_formats::math_xml::{read_math, write_math};

const FORMULAS: &str = include_str!("../../../test/editing/math-complex/math-complex-200.md");

/// The formulas of the file: (number, LaTeX), in the file's order.
fn formulas() -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut lines = FORMULAS.lines().peekable();
    let mut number = None;
    while let Some(line) = lines.next() {
        if let Some(n) = line.strip_prefix("**").and_then(|l| l.strip_suffix(".**")).and_then(|n| n.parse::<usize>().ok()) {
            number = Some(n);
        } else if line.trim() == "$$"
            && let Some(n) = number.take()
        {
            let mut body = Vec::new();
            for inner in lines.by_ref() {
                if inner.trim() == "$$" {
                    break;
                }
                body.push(inner);
            }
            out.push((n, body.join("\n")));
        }
    }
    out
}

/// The text of every `m:t` of the OMML Word would be given (what the .docx holds and the page draws).
fn written_text(math: &Math) -> String {
    let xml = write_math(math);
    let doc = roxmltree::Document::parse(&xml).expect("OMML");
    doc.descendants().filter(|n| n.tag_name().name() == "t").filter_map(|n| n.text()).collect::<Vec<_>>().join("")
}

/// The commands (`\name`) left as text in what is written.
fn commands_left(math: &Math) -> Vec<String> {
    let text = written_text(math);
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' {
            let name: String = chars[i + 1..].iter().take_while(|c| c.is_ascii_alphabetic()).collect();
            if !name.is_empty() {
                out.push(format!("\\{name}"));
            }
            i += name.len() + 1;
        } else {
            i += 1;
        }
    }
    out
}

fn contains(math: &Math, want: &dyn Fn(&Math) -> bool) -> bool {
    if want(math) {
        return true;
    }
    let mut kids: Vec<&Math> = Vec::new();
    match math {
        Math::Row(items) | Math::EqArray(items) => kids.extend(items),
        Math::Delimited { items, .. } => kids.extend(items),
        Math::Frac { num, den, .. } => kids.extend([num.as_ref(), den.as_ref()]),
        Math::Script { base, sub, sup } => {
            kids.push(base);
            kids.extend(sub.iter().map(|b| b.as_ref()));
            kids.extend(sup.iter().map(|b| b.as_ref()));
        }
        Math::Radical { degree, body } => {
            kids.extend(degree.iter().map(|b| b.as_ref()));
            kids.push(body);
        }
        Math::Nary { sub, sup, body, .. } => {
            kids.extend(sub.iter().map(|b| b.as_ref()));
            kids.extend(sup.iter().map(|b| b.as_ref()));
            kids.push(body);
        }
        Math::Function { name, arg } => kids.extend([name.as_ref(), arg.as_ref()]),
        Math::Mark { base, .. } => kids.push(base),
        Math::Matrix(rows) => rows.iter().for_each(|r| kids.extend(r)),
        Math::Colored { body, .. } => kids.push(body),
        Math::Text(_) => {}
    }
    kids.into_iter().any(|k| contains(k, want))
}

fn text_has(math: &Math, s: &str) -> bool {
    written_text(math).contains(s)
}

// ---------- U: the 252 formulas and the commands they use ----------

/// U1: no formula of the 252 is written with a command left as text (49 formulas, 40 commands before the fix: section 1 of the design).
#[test]
#[ignore = "#399 follow-up: 実装待ち"]
fn issue399b_u1_no_command_left_in_the_252_formulas() {
    let all = formulas();
    assert_eq!(all.len(), 252, "the file has 252 formulas");
    let left: Vec<String> = all.iter().filter_map(|(n, latex)| {
        let cmds = commands_left(&parse_latex(latex));
        (!cmds.is_empty()).then(|| format!("{n}: {}", cmds.join(" ")))
    }).collect();
    assert!(left.is_empty(), "{} formulas keep commands:\n{}", left.len(), left.join("\n"));
}

/// U2: each command that was not read, in a formula of its own: what it is read as. The characters are the Unicode ones of the command
/// (unicode-math's table; Word's LaTeX input writes the same characters, measured by section 4 of the design, which wins where they differ).
fn command_cases() -> Vec<(&'static str, &'static str, Box<dyn Fn(&Math) -> bool>)> {
    let text = |s: &'static str| -> Box<dyn Fn(&Math) -> bool> { Box::new(move |m: &Math| text_has(m, s)) };
    let frac: Box<dyn Fn(&Math) -> bool> = Box::new(|m: &Math| contains(m, &|x| matches!(x, Math::Frac { .. })));
    let nary = |op: &'static str| -> Box<dyn Fn(&Math) -> bool> { Box::new(move |m: &Math| contains(m, &|x| matches!(x, Math::Nary { op: o, .. } if o == op))) };
    let mark = |over: bool| -> Box<dyn Fn(&Math) -> bool> { Box::new(move |m: &Math| contains(m, &|x| matches!(x, Math::Mark { over: o, .. } if *o == over))) };
    let function = |name: &'static str| -> Box<dyn Fn(&Math) -> bool> {
        Box::new(move |m: &Math| contains(m, &|x| matches!(x, Math::Function { name: n, .. } if written_text(n) == name)))
    };
    let nothing: Box<dyn Fn(&Math) -> bool> = Box::new(|_: &Math| true);
    vec![
        // Letters of other alphabets (Unicode's Mathematical Alphanumeric Symbols and the letterlike ones it points to).
        (r"\mathbb{R}", "ℝ", text("ℝ")),
        (r"\mathbb{N}", "ℕ", text("ℕ")),
        (r"\mathcal{A}", "𝒜", text("𝒜")),
        (r"\mathcal{L}", "ℒ", text("ℒ")),
        (r"\mathfrak{g}", "𝔤", text("𝔤")),
        (r"\mathscr{L}", "ℒ", text("ℒ")),
        (r"\mathbf{F}", "𝐅 (bold, not italic)", text("𝐅")),
        (r"\mathbf{r}", "𝐫", text("𝐫")),
        // Functions named by the formula.
        (r"\operatorname{tr}(AB)", "tr as a function", function("tr")),
        (r"\operatorname{softmax}(z_i)", "softmax as a function", function("softmax")),
        // Symbols of one character.
        (r"a\mid b", "∣", text("∣")),
        (r"p\iff q", "⟺", text("⟺")),
        (r"p\land q", "∧", text("∧")),
        (r"p\lor q", "∨", text("∨")),
        (r"A\cong B", "≅", text("≅")),
        (r"f\simeq g", "≃", text("≃")),
        (r"a\parallel b", "∥", text("∥")),
        (r"\aleph_0", "ℵ", text("ℵ")),
        (r"\imath", "ı (dotless i; Word's measured character wins)", text("ı")),
        (r"f:A\twoheadrightarrow B", "↠", text("↠")),
        // Big operators.
        (r"\oiint_{S} F", "∯ as an operator", nary("∯")),
        (r"\bigoplus_{i} V_i", "⨁ as an operator", nary("⨁")),
        (r"\bigotimes_{k} V_k", "⨂ as an operator", nary("⨂")),
        // Structures.
        (r"\cfrac{1}{1+\cfrac{1}{x}}", "a fraction (continued)", frac),
        (r"\sum_{\substack{i<n\\ j<m}} a_{ij}", "two lines under the sum", Box::new(|m: &Math| contains(m, &|x| matches!(x, Math::Nary { sub: Some(_), .. })) && !text_has(m, "substack"))),
        (r"\overbrace{a+b}^{n}", "a brace over", mark(true)),
        (r"\underbrace{a+b}_{n}", "a brace under", mark(false)),
        (r"\underrightarrow{EF}", "an arrow under", mark(false)),
        (r"\widehat{ABC}", "a wide hat", mark(true)),
        (r"\widetilde{xyz}", "a wide tilde", mark(true)),
        (r"\acute{x}", "an acute accent", mark(true)),
        (r"\grave{x}", "a grave accent", mark(true)),
        (r"\check{x}", "a caron", mark(true)),
        (r"\breve{x}", "a breve", mark(true)),
        (r"A\xrightarrow{f}B", "an arrow with f over it", Box::new(|m: &Math| text_has(m, "→") && text_has(m, "f"))),
        (r"A\xleftarrow{g}B", "an arrow with g over it", Box::new(|m: &Math| text_has(m, "←") && text_has(m, "g"))),
        // Sizes of brackets: the bracket is drawn, the size command is not text.
        (r"\bigl( x \bigr)", "( and )", Box::new(|m: &Math| text_has(m, "(") || contains(m, &|x| matches!(x, Math::Delimited { .. })))),
        (r"\Bigl[ x \Bigr]", "[ and ]", Box::new(|m: &Math| text_has(m, "[") || contains(m, &|x| matches!(x, Math::Delimited { .. })))),
        (r"\biggl\{ x \biggr\}", "{ and }", Box::new(|m: &Math| text_has(m, "{") || contains(m, &|x| matches!(x, Math::Delimited { .. })))),
        (r"\Biggl| x \Biggr|", "| and |", Box::new(|m: &Math| text_has(m, "|") || contains(m, &|x| matches!(x, Math::Delimited { .. })))),
        // A style switch draws nothing of itself.
        (r"\displaystyle\sum_{i} x_i", "the sum only", nothing),
    ]
}

#[test]
#[ignore = "#399 follow-up: 実装待ち"]
fn issue399b_u2_every_command_that_was_not_read() {
    let mut wrong = Vec::new();
    for (latex, what, ok) in command_cases() {
        let math = parse_latex(latex);
        let left = commands_left(&math);
        if !left.is_empty() || !ok(&math) {
            wrong.push(format!("{latex}: want {what}; left {left:?}; written {:?}", written_text(&math)));
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), command_cases().len(), wrong.join("\n"));
}

/// U3: `\mathbf` is upright bold, `\mathbb`, `\mathcal`, `\mathfrak` and `\mathscr` are not italic letters: no letter of their argument is left as the
/// plain letter (which the page draws in italic), in a formula of the file (6, 7, 108, 141, 185).
#[test]
#[ignore = "#399 follow-up: 実装待ち"]
fn issue399b_u3_alphabet_commands_change_the_letters() {
    let mut wrong = Vec::new();
    for (latex, plain) in [(r"\mathbf{F}\cdot d\mathbf{r}", ['F', 'r']), (r"\mathbb{R}^n", ['R', 'R']), (r"\mathcal{L}(x)", ['L', 'L']), (r"\mathfrak{g}", ['g', 'g']), (r"\mathscr{L}", ['L', 'L'])] {
        let written = written_text(&parse_latex(latex));
        if plain.iter().any(|c| written.contains(*c)) {
            wrong.push(format!("{latex}: {written:?} keeps a plain letter"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// ---------- K: a command that is not known ----------

/// K1-K3: a command no table knows is kept as the LaTeX it was written in, its braces and brackets too (the user's screen: `\cfrac{1}{1+...}` came out as
/// `\cfrac11 + \cfrac11`, another formula). In every place (a script, a fraction, brackets) and with arguments of every form.
#[test]
#[ignore = "#399 follow-up: 実装待ち"]
fn issue399b_k_unknown_command_kept_as_written() {
    let cases = [
        (r"\foo", r"\foo"),
        (r"\foo{a}", r"\foo{a}"),
        (r"\foo{a}{b}", r"\foo{a}{b}"),
        (r"\foo[x]{y}", r"\foo[x]{y}"),
        (r"\foo{a_{1}}", r"\foo{a_{1}}"),
        (r"\foo{\foo{1}}{2}", r"\foo{\foo{1}}{2}"),
        (r"x^{\foo{a}{b}}", r"\foo{a}{b}"),
        (r"\frac{\foo{1}}{2}", r"\foo{1}"),
        (r"\left(\foo{a}{b}\right)", r"\foo{a}{b}"),
        (r"\begin{pmatrix}\foo{a}&b\end{pmatrix}", r"\foo{a}"),
    ];
    let mut wrong = Vec::new();
    for (latex, kept) in cases {
        let written = written_text(&parse_latex(latex));
        if !written.contains(kept) {
            wrong.push(format!("{latex}: written {written:?}, not containing {kept:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// ---------- P: every command in every place (pairwise) ----------

/// The places a formula puts a command in (design 3.1).
const PLACES: [&str; 6] = ["inline", "display", "script", "fraction", "matrix", "brackets"];
/// The forms of what follows the command (design 3.1): one character, a group, a group with a command in it.
const FORMS: [&str; 3] = ["x", "{xy}", r"{\alpha_1}"];

/// The command with an argument of `form` where it takes one (the alphabets and the accents), else as it is.
fn with_form(cmd: &str, form: &str) -> String {
    let takes_one = ["\\mathbb", "\\mathcal", "\\mathfrak", "\\mathscr", "\\mathbf", "\\operatorname", "\\acute", "\\grave", "\\check", "\\breve", "\\widehat", "\\widetilde", "\\overbrace", "\\underbrace", "\\underrightarrow", "\\xrightarrow", "\\xleftarrow"];
    if takes_one.contains(&cmd) {
        let arg = if form.starts_with('{') { form.to_string() } else { format!("{{{form}}}") };
        format!("{cmd}{arg}")
    } else if cmd == "\\cfrac" {
        format!("\\cfrac{{1}}{form}")
    } else if cmd == "\\substack" {
        format!("\\sum_{{\\substack{{i\\\\{}}}}}", form.trim_matches(|c| c == '{' || c == '}'))
    } else if let Some((_, close)) = SIZES.iter().find(|(open, _)| *open == cmd) {
        format!("{cmd}( {form} {close})")
    } else {
        format!("{cmd} {form}")
    }
}

/// The sizes of brackets: the opening command and its closing one.
const SIZES: [(&str, &str); 4] = [("\\bigl", "\\bigr"), ("\\Bigl", "\\Bigr"), ("\\biggl", "\\biggr"), ("\\Biggl", "\\Biggr")];

/// The formula of `cmd` in `place`.
fn placed(cmd: &str, place: &str, form: &str) -> String {
    let c = with_form(cmd, form);
    match place {
        "script" => format!("y_{{{c}}}"),
        "fraction" => format!("\\frac{{{c}}}{{2}}"),
        "matrix" => format!("\\begin{{pmatrix}}{c}&0\\\\0&1\\end{{pmatrix}}"),
        "brackets" => format!("\\left({c}\\right)"),
        _ => c,
    }
}

/// The 41 commands of U2 (40 not read, and `\mathbf`, read but not bold).
const COMMANDS: [&str; 41] = [
    "\\Biggl", "\\Bigl", "\\acute", "\\aleph", "\\biggl", "\\bigl", "\\bigoplus", "\\bigotimes", "\\breve", "\\cfrac", "\\check", "\\cong", "\\displaystyle", "\\grave", "\\iff",
    "\\imath", "\\land", "\\lor", "\\mathbb", "\\mathcal", "\\mathfrak", "\\mathscr", "\\mathbf", "\\mid", "\\oiint", "\\operatorname", "\\overbrace", "\\parallel", "\\simeq",
    "\\substack", "\\twoheadrightarrow", "\\underbrace", "\\underrightarrow", "\\widehat", "\\widetilde", "\\xleftarrow", "\\xrightarrow", "\\Biggr", "\\Bigr", "\\biggr", "\\bigr",
];

/// The cases of P1: every command in every place (41 x 6 = 246, the product of the two largest factors, the least any pairwise set can have), the form
/// turned so that every (command, form) and every (place, form) pair is in it too (design 3.2).
fn pairwise() -> Vec<(String, &'static str, &'static str, String)> {
    let mut out = Vec::new();
    for (ci, cmd) in COMMANDS.iter().enumerate() {
        // The closing sizes are put with their opening ones.
        if SIZES.iter().any(|(_, close)| close == cmd) {
            continue;
        }
        for (pi, place) in PLACES.iter().enumerate() {
            let form = FORMS[(ci + pi) % FORMS.len()];
            out.push((cmd.to_string(), *place, form, placed(cmd, place, form)));
        }
    }
    out
}

#[test]
#[ignore = "#399 follow-up: 実装待ち"]
fn issue399b_p1_every_command_in_every_place() {
    let cases = pairwise();
    let mut wrong = Vec::new();
    for (cmd, place, form, latex) in &cases {
        let math = parse_latex(latex);
        let left = commands_left(&math);
        // The place is kept: a script stays a script, a fraction a fraction, a matrix a matrix, the brackets brackets.
        let kept = match *place {
            "script" => contains(&math, &|m| matches!(m, Math::Script { sub: Some(_), .. })),
            "fraction" => contains(&math, &|m| matches!(m, Math::Frac { .. })),
            "matrix" => contains(&math, &|m| matches!(m, Math::Matrix(_))),
            "brackets" => contains(&math, &|m| matches!(m, Math::Delimited { .. })),
            _ => true,
        };
        if !left.is_empty() || !kept {
            wrong.push(format!("{cmd} / {place} / {form}: {latex} -> left {left:?}, place kept {kept}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

// ---------- R: the round trips ----------

/// R1 (.md) and R2 (.docx): the 252 formulas and the P1 cases are read back as they were, from the LaTeX the .md is given and from the OMML the .docx is given.
#[test]
#[ignore = "#399 follow-up: 実装待ち"]
fn issue399b_r_round_trips_md_and_docx() {
    let mut all: Vec<(String, String)> = formulas().into_iter().map(|(n, l)| (format!("formula {n}"), l)).collect();
    all.extend(pairwise().into_iter().map(|(c, p, f, l)| (format!("{c}/{p}/{f}"), l)));
    let mut wrong = Vec::new();
    for (name, latex) in &all {
        let math = parse_latex(latex);
        let md = math.to_latex();
        if parse_latex(&md) != math {
            wrong.push(format!("R1 {name}: {latex} -> .md {md}"));
        }
        let xml = write_math(&math);
        let doc = roxmltree::Document::parse(&xml).expect("OMML");
        let omath = doc.descendants().find(|n| n.tag_name().name() == "oMath").expect("oMath");
        if read_math(omath) != math {
            wrong.push(format!("R2 {name}: {latex}"));
        }
        // What is read is the formula, not its commands as text (a round trip of `\cfrac11` is no round trip).
        if !commands_left(&math).is_empty() {
            wrong.push(format!("R {name}: commands left {:?}", commands_left(&math)));
        }
    }
    assert!(wrong.is_empty(), "{} of {} ways:\n{}", wrong.len(), all.len() * 2, wrong.join("\n"));
}
