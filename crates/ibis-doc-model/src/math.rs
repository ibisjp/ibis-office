// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A math formula (Office Math, `m:oMath`) as a tree, shared by the formats
//! that carry one (PowerPoint's `a14:m`, Word's `m:oMath`).

pub use crate::latex::parse_latex;

/// One node of a formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Math {
    /// Plain characters (`m:r`).
    Text(String),
    /// Nodes side by side.
    Row(Vec<Math>),
    /// A fraction (`m:f`).
    Frac { num: Box<Math>, den: Box<Math>, kind: FracKind },
    /// A superscript, subscript, or both (`m:sSup`, `m:sSub`, `m:sSubSup`).
    Script { base: Box<Math>, sub: Option<Box<Math>>, sup: Option<Box<Math>> },
    /// A root (`m:rad`); `degree` is None for a square root.
    Radical { degree: Option<Box<Math>>, body: Box<Math> },
    /// A big operator with limits (`m:nary`): a sum, an integral, ... The limits are above and below it (`stacked`, `m:limLoc`
    /// `undOvr`) or at its right (`subSup`).
    Nary { op: String, sub: Option<Box<Math>>, sup: Option<Box<Math>>, body: Box<Math>, stacked: bool },
    /// Brackets around items (`m:d`).
    Delimited { open: String, close: String, sep: String, items: Vec<Math> },
    /// A function name and its argument (`m:func`).
    Function { name: Box<Math>, arg: Box<Math> },
    /// A mark over or under the base (`m:acc`, `m:bar`, `m:limUpp`, `m:limLow`, `m:groupChr`).
    Mark { base: Box<Math>, mark: String, over: bool },
    /// A matrix (`m:m`), row by row.
    Matrix(Vec<Vec<Math>>),
    /// An array of equations (`m:eqArr`): the rows are lined up at the `&` in them.
    EqArray(Vec<Math>),
    /// `body` (a run's text, `m:r`) in a colour of its own (`w:rPr/w:color` in the `m:r`): a formula's runs have each their colour (#171). The
    /// others are in the colour of the formula's run in the page.
    Colored { color: crate::drawing::Rgb, body: Box<Math> },
}

/// How a fraction is drawn (`m:f/m:fPr/m:type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FracKind {
    /// With a bar (`bar`).
    Bar,
    /// Stacked without a bar (`noBar`).
    NoBar,
    /// With a slash, the numerator above and the denominator below it (`skw`).
    Skew,
    /// On one line, `a/b` (`lin`).
    Linear,
}

/// Whether a big operator (`op`) has its limits above and below it by default: its limits are at its right for an
/// integral, above and below for the others (ECMA-376 22.1.2.62, `limLoc`).
pub fn stacked_by_default(op: &str) -> bool {
    !matches!(op, "∫" | "∬" | "∭" | "∮" | "∯" | "∰")
}

/// Mathematical alphabet style for Unicode Mathematical Alphanumeric Symbols (U+1D400–U+1D7FF and Letterlike Symbols).
/// Shared by the LaTeX reader (`\mathbf`, `\mathbb`, `\mathcal`, `\mathscr`, `\mathfrak`) and the OMML reader (`<m:scr>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathAlphabet {
    Bold,
    DoubleStruck,
    Script,
    Fraktur,
}

/// Map a character into its Unicode Mathematical Alphanumeric Symbol for `style` (or leave it unchanged if none exists).
pub fn map_math_alphabet_char(c: char, style: MathAlphabet) -> char {
    match style {
        MathAlphabet::Bold => match c {
            'A'..='Z' => char::from_u32(0x1D400 + (c as u32 - 'A' as u32)).unwrap_or(c),
            'a'..='z' => char::from_u32(0x1D41A + (c as u32 - 'a' as u32)).unwrap_or(c),
            '0'..='9' => char::from_u32(0x1D7CE + (c as u32 - '0' as u32)).unwrap_or(c),
            'Α'..='Ω' => char::from_u32(0x1D6A8 + (c as u32 - 'Α' as u32)).unwrap_or(c),
            '∇' => '\u{1D6C1}',
            'α'..='ω' => char::from_u32(0x1D6C2 + (c as u32 - 'α' as u32)).unwrap_or(c),
            '∂' => '\u{1D6DB}',
            'ϵ' => '\u{1D6DC}',
            'ϑ' => '\u{1D6DD}',
            'ϰ' => '\u{1D6DE}',
            'ϕ' => '\u{1D6DF}',
            'ϱ' => '\u{1D6E0}',
            'ϖ' => '\u{1D6E1}',
            _ => c,
        },
        MathAlphabet::Script => match c {
            'l' => 'ℓ', // Word saves `\ell` as `<m:scr m:val="script"/><m:t>l</m:t>` (U+2113).
            'B' => '\u{212C}',
            'E' => '\u{2130}',
            'F' => '\u{2131}',
            'H' => '\u{210B}',
            'I' => '\u{2110}',
            'L' => '\u{2112}',
            'M' => '\u{2133}',
            'R' => '\u{211B}',
            'e' => '\u{212F}',
            'g' => '\u{210A}',
            'o' => '\u{2134}',
            'A'..='Z' => char::from_u32(0x1D49C + (c as u32 - 'A' as u32)).unwrap_or(c),
            'a'..='z' => char::from_u32(0x1D4B6 + (c as u32 - 'a' as u32)).unwrap_or(c),
            _ => c,
        },
        MathAlphabet::DoubleStruck => match c {
            'C' => '\u{2102}',
            'H' => '\u{210D}',
            'N' => '\u{2115}',
            'P' => '\u{2119}',
            'Q' => '\u{211A}',
            'R' => '\u{211D}',
            'Z' => '\u{2124}',
            'A'..='Z' => char::from_u32(0x1D538 + (c as u32 - 'A' as u32)).unwrap_or(c),
            'a'..='z' => char::from_u32(0x1D552 + (c as u32 - 'a' as u32)).unwrap_or(c),
            '0'..='9' => char::from_u32(0x1D7D8 + (c as u32 - '0' as u32)).unwrap_or(c),
            _ => c,
        },
        MathAlphabet::Fraktur => match c {
            'C' => '\u{212D}',
            'H' => '\u{210C}',
            'I' => '\u{2111}',
            'R' => '\u{211C}',
            'Z' => '\u{2128}',
            'A'..='Z' => char::from_u32(0x1D504 + (c as u32 - 'A' as u32)).unwrap_or(c),
            'a'..='z' => char::from_u32(0x1D51E + (c as u32 - 'a' as u32)).unwrap_or(c),
            _ => c,
        },
    }
}

const SUPER: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿⁱ";
const SUPER_FROM: &str = "0123456789+-=()ni";
const SUB: &str = "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₙᵢ";
const SUB_FROM: &str = "0123456789+-=()ni";

fn map_chars(text: &str, from: &str, to: &str) -> Option<String> {
    let from: Vec<char> = from.chars().collect();
    let to: Vec<char> = to.chars().collect();
    text.chars().map(|c| from.iter().position(|f| *f == c).map(|i| to[i])).collect()
}

impl Math {
    /// The formula as one line of text (UnicodeMath style), which is what is
    /// shown where the formula cannot be typeset.
    pub fn linear(&self) -> String {
        match self {
            Math::Text(t) => t.clone(),
            Math::Row(items) => items.iter().map(Math::linear).collect(),
            Math::Frac { num, den, kind } => {
                let (n, d) = (num.grouped(), den.grouped());
                match kind {
                    FracKind::Bar => format!("{n}/{d}"),
                    FracKind::NoBar => format!("{n}¦{d}"),
                    FracKind::Skew => format!("{n}⊘{d}"),
                    FracKind::Linear => format!("{n}∕{d}"),
                }
            }
            Math::Script { base, sub, sup } => {
                let mut out = base.grouped();
                if let Some(s) = sub {
                    let t = s.linear();
                    out += &map_chars(&t, SUB_FROM, SUB).unwrap_or_else(|| format!("_{}", s.grouped()));
                }
                if let Some(s) = sup {
                    let t = s.linear();
                    out += &map_chars(&t, SUPER_FROM, SUPER).unwrap_or_else(|| format!("^{}", s.grouped()));
                }
                out
            }
            Math::Radical { degree, body } => match degree.as_deref().map(Math::linear).filter(|d| !d.is_empty() && d != "2") {
                None => format!("√{}", body.grouped()),
                Some(d) if d == "3" => format!("∛{}", body.grouped()),
                Some(d) if d == "4" => format!("∜{}", body.grouped()),
                Some(d) => format!("√({d}&{})", body.linear()),
            },
            Math::Nary { op, sub, sup, body, .. } => {
                let mut out = op.clone();
                if let Some(s) = sub {
                    out += &format!("_{}", s.grouped());
                }
                if let Some(s) = sup {
                    out += &format!("^{}", s.grouped());
                }
                out + &body.grouped_if_row()
            }
            Math::Delimited { open, close, sep, items } => {
                let sep = if sep.is_empty() { "|".to_string() } else { sep.clone() };
                format!("{open}{}{close}", items.iter().map(Math::linear).collect::<Vec<_>>().join(&sep))
            }
            Math::Function { name, arg } => format!("{}{}", name.linear(), arg.grouped_if_row()),
            Math::Mark { base, mark, over } => {
                if *over { format!("{}{mark}", base.linear()) } else { format!("{}_{mark}", base.grouped()) }
            }
            Math::EqArray(rows) => format!("█({})", rows.iter().map(Math::linear).collect::<Vec<_>>().join("@")),
            Math::Colored { body, .. } => body.linear(),
            Math::Matrix(rows) => {
                let body: Vec<String> = rows.iter().map(|r| r.iter().map(Math::linear).collect::<Vec<_>>().join("&")).collect();
                format!("■({})", body.join("@"))
            }
        }
    }

    /// Convert the formula to standard LaTeX math syntax.
    pub fn to_latex(&self) -> String {
        match self {
            Math::Text(t) => text_to_latex(t),
            Math::Row(items) => row_to_latex(items),
            Math::Frac { num, den, kind } => match kind {
                FracKind::Bar => format!(r"\frac{{{}}}{{{}}}", num.to_latex().trim(), den.to_latex().trim()),
                FracKind::NoBar => format!(r"\nobarfrac{{{}}}{{{}}}", num.to_latex().trim(), den.to_latex().trim()),
                FracKind::Skew => format!(r"\sfrac{{{}}}{{{}}}", num.to_latex().trim(), den.to_latex().trim()),
                FracKind::Linear => format!(r"\lfrac{{{}}}{{{}}}", num.to_latex().trim(), den.to_latex().trim()),
            },
            Math::Script { base, sub, sup } => {
                let raw_base = base.to_latex();
                let trimmed = raw_base.trim();
                let mut out = if trimmed.is_empty() {
                    "{}".to_string()
                } else if matches!(base.as_ref(), Math::Row(_) | Math::Script { .. })
                    || matches!(base.as_ref(), Math::Text(t) if t.chars().count() > 1)
                {
                    format!("{{{trimmed}}}")
                } else {
                    trimmed.to_string()
                };
                if let Some(s) = sub {
                    out.push_str(&format!(r"_{{{}}}", s.to_latex().trim()));
                }
                if let Some(s) = sup {
                    out.push_str(&format!(r"^{{{}}}", s.to_latex().trim()));
                }
                out
            }
            Math::Radical { degree, body } => match degree {
                None => format!(r"\sqrt{{{}}}", body.to_latex().trim()),
                Some(d) => format!(r"\sqrt[{}]{{{}}}", d.to_latex().trim(), body.to_latex().trim()),
            },
            Math::Nary { op, sub, sup, body, stacked } => {
                let op_cmd = match op.as_str() {
                    "∑" => r"\sum",
                    "∏" => r"\prod",
                    "∐" => r"\coprod",
                    "∫" => r"\int",
                    "∬" => r"\iint",
                    "∭" => r"\iiint",
                    "∮" => r"\oint",
                    "∯" => r"\oiint",
                    "∰" => r"\oiiint",
                    "⋃" => r"\bigcup",
                    "⋂" => r"\bigcap",
                    "⋁" => r"\bigvee",
                    "⋀" => r"\bigwedge",
                    "⨁" => r"\bigoplus",
                    "⨂" => r"\bigotimes",
                    _ => op.as_str(),
                };
                let mut out = op_cmd.to_string();
                if *stacked != stacked_by_default(op) {
                    out.push_str(if *stacked { r"\limits" } else { r"\nolimits" });
                }
                if let Some(s) = sub {
                    out.push_str(&format!(r"_{{{}}}", s.to_latex().trim()));
                }
                if let Some(s) = sup {
                    out.push_str(&format!(r"^{{{}}}", s.to_latex().trim()));
                }
                let b = body.to_latex().trim().to_string();
                if !b.is_empty() {
                    out.push(' ');
                    out.push_str(&b);
                } else if out.ends_with(|c: char| c.is_ascii_alphabetic()) {
                    out.push(' ');
                }
                out
            }
            Math::Delimited { open, close, items, .. } => {
                if open == "(" && close == ")" && items.len() == 1 {
                    if let Math::Frac { num, den, kind: FracKind::NoBar } = &items[0] {
                        return format!(r"\binom{{{}}}{{{}}}", num.to_latex().trim(), den.to_latex().trim());
                    }
                }
                let inner = items.iter().map(Math::to_latex).collect::<Vec<_>>().join(",");
                let left = match open.as_str() {
                    "{" => r"\left\{",
                    "(" => r"\left(",
                    "[" => r"\left[",
                    "|" => r"\left|",
                    "‖" => r"\left\|",
                    "⟨" => r"\left\langle ",
                    "⌊" => r"\left\lfloor ",
                    "⌈" => r"\left\lceil ",
                    "" => r"\left.",
                    other => other,
                };
                let right = match close.as_str() {
                    "}" => r"\right\}",
                    ")" => r"\right)",
                    "]" => r"\right]",
                    "|" => r"\right|",
                    "‖" => r"\right\|",
                    "⟩" => r"\right\rangle",
                    "⌋" => r"\right\rfloor",
                    "⌉" => r"\right\rceil",
                    "" => r"\right.",
                    other => other,
                };
                format!("{left}{inner}{right}")
            }
            Math::Function { name, arg } => {
                // The name with its limit (`m:limLow`) or scripts: `\lim_{n}`, `\log_{2}`, `\operatorname{tr}` (#399, #403).
                let format_base = |m: &Math, star: bool| -> String {
                    let plain = m.linear().replace('\u{2009}', "");
                    if matches!(m, Math::Text(_)) && crate::latex::latex_reads_function(&plain) {
                        format!(r"\{plain}")
                    } else if star {
                        format!(r"\operatorname*{{{}}}", m.to_latex().trim())
                    } else {
                        format!(r"\operatorname{{{}}}", m.to_latex().trim())
                    }
                };
                let n = match name.as_ref() {
                    Math::Mark { base, mark, over: false } if !matches!(mark.as_str(), "\u{332}" | "_") => {
                        let lim = if mark.starts_with("█(") && mark.ends_with(')') {
                            if let Math::EqArray(rows) = parse_linear(mark) {
                                format!(r"\substack{{{}}}", rows.iter().map(|r| r.to_latex().trim().to_string()).collect::<Vec<_>>().join(r" \\ "))
                            } else {
                                text_to_latex(mark)
                            }
                        } else {
                            text_to_latex(mark)
                        };
                        format!("{}_{{{lim}}}", format_base(base, true))
                    }
                    Math::Script { base, sub, sup } => {
                        let mut s = format_base(base, false);
                        if let Some(b) = sub {
                            s += &format!("_{{{}}}", b.to_latex().trim());
                        }
                        if let Some(p) = sup {
                            s += &format!("^{{{}}}", p.to_latex().trim());
                        }
                        s
                    }
                    other => format_base(other, false),
                };
                let a = arg.to_latex().trim().to_string();
                if a.starts_with(r"\left(") || a.starts_with('(') {
                    format!("{n}{a}")
                } else if a.is_empty() {
                    n
                } else {
                    format!("{n}{{{a}}}")
                }
            }
            Math::Mark { base, mark, over } => {
                let b = base.to_latex().trim().to_string();
                if *over {
                    match mark.as_str() {
                        "^" | "\u{302}" => format!(r"\hat{{{b}}}"),
                        "\u{20D7}" => format!(r"\vec{{{b}}}"),
                        "→" => format!(r"\overrightarrow{{{b}}}"),
                        "←" => format!(r"\overleftarrow{{{b}}}"),
                        "↔" => format!(r"\overleftrightarrow{{{b}}}"),
                        "⏞" => format!(r"\overbrace{{{b}}}"),
                        "\u{20DB}" => format!(r"\dddot{{{b}}}"),
                        "\u{20DC}" => format!(r"\ddddot{{{b}}}"),
                        "\u{305}" => format!(r"\bar{{{b}}}"),
                        "¯" | crate::latex::OVERBAR => format!(r"\overline{{{b}}}"),
                        "˙" | "\u{307}" => format!(r"\dot{{{b}}}"),
                        "¨" | "\u{308}" => format!(r"\ddot{{{b}}}"),
                        "~" | "\u{303}" => format!(r"\tilde{{{b}}}"),
                        "\u{301}" => format!(r"\acute{{{b}}}"),
                        "\u{300}" => format!(r"\grave{{{b}}}"),
                        "\u{30C}" => format!(r"\check{{{b}}}"),
                        "\u{306}" => format!(r"\breve{{{b}}}"),
                        _ if matches!(base.as_ref(), Math::Text(t) if t == "→") => format!(r"\xrightarrow{{{}}}", text_to_latex(mark).trim()),
                        _ if matches!(base.as_ref(), Math::Text(t) if t == "←") => format!(r"\xleftarrow{{{}}}", text_to_latex(mark).trim()),
                        _ => format!(r"\overline{{{b}}}"),
                    }
                } else {
                    match mark.as_str() {
                        "⏟" => format!(r"\underbrace{{{b}}}"),
                        "→" => format!(r"\underrightarrow{{{b}}}"),
                        "←" => format!(r"\underleftarrow{{{b}}}"),
                        "↔" => format!(r"\underleftrightarrow{{{b}}}"),
                        "\u{332}" | "_" => format!(r"\underline{{{b}}}"),
                        _ => {
                            if let Math::Mark { base: inner, mark: above, over: true } = base.as_ref() {
                                if matches!(inner.as_ref(), Math::Text(t) if t == "→") {
                                    return format!(r"\xrightarrow[{}]{{{}}}", text_to_latex(mark).trim(), text_to_latex(above).trim());
                                }
                                if matches!(inner.as_ref(), Math::Text(t) if t == "←") {
                                    return format!(r"\xleftarrow[{}]{{{}}}", text_to_latex(mark).trim(), text_to_latex(above).trim());
                                }
                            }
                            format!(r"\underline{{{b}}}")
                        }
                    }
                }
            }
            Math::Matrix(rows) => {
                let mut out = String::from(r"\begin{matrix}");
                for (i, r) in rows.iter().enumerate() {
                    if i > 0 {
                        out.push_str(r" \\ ");
                    }
                    out.push_str(&r.iter().map(|c| c.to_latex().trim().to_string()).collect::<Vec<_>>().join(" & "));
                }
                out.push_str(r"\end{matrix}");
                out
            }
            Math::EqArray(rows) => {
                let mut out = String::from(r"\begin{aligned}");
                for (i, r) in rows.iter().enumerate() {
                    if i > 0 {
                        out.push_str(r" \\ ");
                    }
                    out.push_str(r.to_latex().trim());
                }
                out.push_str(r"\end{aligned}");
                out
            }
            Math::Colored { body, .. } => body.to_latex(),
        }
    }

    /// The formula with each of its runs (`Text`, `Colored` over one) replaced by what `f` gives for it, and each structure that draws something of its own (a fraction bar,
    /// brackets, a radical or an operator sign: `Frac`, `Radical`, `Nary`, `Delimited`, `Mark`, `EqArray`, `Matrix`; its children done) by what `s` gives for it and the colour
    /// it had (`Colored` over it).
    fn map_runs(&self, f: &dyn Fn(&Math) -> Math, s: &dyn Fn(Math, Option<crate::drawing::Rgb>) -> Math) -> Math {
        let all = |items: &[Math]| items.iter().map(|m| m.map_runs(f, s)).collect::<Vec<_>>();
        let boxed = |m: &Math| Box::new(m.map_runs(f, s));
        let opt = |m: &Option<Box<Math>>| m.as_deref().map(boxed);
        let (own, shape) = match self {
            Math::Colored { color, body } if !matches!(**body, Math::Text(_)) => (Some(*color), &**body),
            other => (None, other),
        };
        match shape {
            Math::Text(_) | Math::Colored { .. } => f(shape),
            Math::Row(items) => Math::Row(all(items)),
            Math::Script { base, sub, sup } => Math::Script { base: boxed(base), sub: opt(sub), sup: opt(sup) },
            Math::Function { name, arg } => Math::Function { name: boxed(name), arg: boxed(arg) },
            Math::Frac { num, den, kind } => s(Math::Frac { num: boxed(num), den: boxed(den), kind: *kind }, own),
            Math::Radical { degree, body } => s(Math::Radical { degree: opt(degree), body: boxed(body) }, own),
            Math::Nary { op, sub, sup, body, stacked } => s(Math::Nary { op: op.clone(), sub: opt(sub), sup: opt(sup), body: boxed(body), stacked: *stacked }, own),
            Math::Delimited { open, close, sep, items } => s(Math::Delimited { open: open.clone(), close: close.clone(), sep: sep.clone(), items: all(items) }, own),
            Math::Mark { base, mark, over } => s(Math::Mark { base: boxed(base), mark: mark.clone(), over: *over }, own),
            Math::Matrix(rows) => s(Math::Matrix(rows.iter().map(|r| all(r)).collect()), own),
            Math::EqArray(rows) => s(Math::EqArray(all(rows)), own),
        }
    }

    /// The formula without the colours of its runs and of its structures (`Colored`): what is left when the whole formula is given a colour, as Word does.
    pub fn without_colors(&self) -> Math {
        self.map_runs(
            &|run| match run {
                Math::Colored { body, .. } => (**body).clone(),
                other => other.clone(),
            },
            &|m, _| m,
        )
    }

    /// The formula with `color` on each run, and on each structure's own drawing (a fraction bar, brackets...), that has no colour of its own: how it is written when its page
    /// run has a colour (Word's `w:rPr/w:color` on the `m:r`s and in the `m:ctrlPr`s).
    pub fn with_default_color(&self, color: crate::drawing::Rgb) -> Math {
        self.map_runs(
            &|run| match run {
                Math::Text(t) if !t.is_empty() => Math::Colored { color, body: Box::new(run.clone()) },
                other => other.clone(),
            },
            &|m, own| Math::Colored { color: own.unwrap_or(color), body: Box::new(m) },
        )
    }

    /// The text of a run (`Text`, or `Colored` holding one): what the neighbouring items look at to space the formula.
    pub fn run_text(&self) -> Option<&str> {
        match self {
            Math::Text(t) => Some(t),
            Math::Colored { body, .. } => body.run_text(),
            _ => None,
        }
    }

    /// The text, in brackets when it is more than one character.
    fn grouped(&self) -> String {
        let t = self.linear();
        let simple = t.chars().count() <= 1
            || t.chars().all(|c| c.is_ascii_digit() || SUPER.contains(c) || SUB.contains(c))
            || (matches!(self, Math::Script { .. }) && t.chars().all(|c| c.is_alphanumeric() || SUPER.contains(c) || SUB.contains(c)));
        if simple || matches!(self, Math::Delimited { .. }) { t } else { format!("({t})") }
    }

    fn grouped_if_row(&self) -> String {
        let t = self.linear();
        if t.chars().count() <= 1 || matches!(self, Math::Delimited { .. }) { t } else { format!("({t})") }
    }
}

const FUNCTIONS: [&str; 16] = ["sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh", "log", "ln", "exp", "lim"];
const NARY: &str = "∑∏∐∫∬∭∮∯∰⋃⋂⋁⋀⨁⨂";

/// Serialize a `Math::Text` payload back to LaTeX: unknown commands (`\cmd[...]{...}`) kept verbatim,
/// literal braces and spaces escaped so `parse_latex` reconstructs the exact `Math::Text`.
fn text_to_latex(t: &str) -> String {
    let chars: Vec<char> = t.chars().collect();
    let mut out = String::with_capacity(t.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && chars.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic()) {
            // Preserve unknown LaTeX commands and their balanced `[...]` / `{...}` groups verbatim (Q1 A, #403).
            out.push(c);
            i += 1;
            while i < chars.len() && chars[i].is_ascii_alphabetic() {
                out.push(chars[i]);
                i += 1;
            }
            loop {
                let open = match chars.get(i).copied() {
                    Some('[') => ('[', ']'),
                    Some('{') => ('{', '}'),
                    _ => break,
                };
                let mut depth = 0usize;
                while i < chars.len() {
                    let ch = chars[i];
                    out.push(ch);
                    i += 1;
                    if ch == '\\' && i < chars.len() {
                        out.push(chars[i]);
                        i += 1;
                        continue;
                    }
                    if ch == open.0 {
                        depth += 1;
                    } else if ch == open.1 {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            break;
                        }
                    }
                }
            }
            continue;
        }
        i += 1;
        match c {
            '{' => out.push_str(r"\{"),
            '}' => out.push_str(r"\}"),
            ' ' => out.push_str(r"\quad "),
            other => match crate::latex::latex_command_of(other) {
                Some(cmd) => {
                    out.push('\\');
                    out.push_str(cmd);
                    out.push(' ');
                }
                None => out.push(other),
            },
        }
    }
    out
}

/// Extract the argument `m` from a `\pmod{m}` delimiter node `Delimited("(", ")", [Row([Text("mod"), Text("\u{2005}"), m])])`.
fn pmod_arg(item: &Math) -> Option<&Math> {
    if let Math::Delimited { open, close, items, .. } = item
        && open == "("
        && close == ")"
        && items.len() == 1
        && let Math::Row(inner) = &items[0]
        && inner.len() == 3
        && matches!(&inner[0], Math::Text(m) if m == "mod")
        && matches!(&inner[1], Math::Text(sp) if sp == "\u{2005}")
    {
        Some(&inner[2])
    } else {
        None
    }
}

/// Serialize a `Math::Row` back to LaTeX, recognizing `\pmod{m}` and `\bmod` runs so their em/four-per-em spaces roundtrip.
fn row_to_latex(items: &[Math]) -> String {
    let mut out = String::new();
    let mut i = 0;
    let mut strip_leading_2005 = false;
    while i < items.len() {
        if let Math::Text(t) = &items[i] {
            let slice = if strip_leading_2005 { t.strip_prefix('\u{2005}').unwrap_or(t) } else { t.as_str() };
            strip_leading_2005 = false;
            // `\pmod{m}`: trailing `\u{2003}` followed by `(mod\u{2005}m)`.
            if let Some(prefix) = slice.strip_suffix('\u{2003}')
                && let Some(arg) = items.get(i + 1).and_then(pmod_arg)
            {
                out.push_str(&text_to_latex(prefix));
                out.push_str(&format!(r"\pmod{{{}}}", arg.to_latex().trim()));
                i += 2;
                continue;
            }
            // `\bmod arg`: trailing `\u{2005}`, `Function("mod", arg)`, leading `\u{2005}` on next text.
            if let Some(prefix) = slice.strip_suffix('\u{2005}')
                && let Some(Math::Function { name, arg }) = items.get(i + 1)
                && matches!(name.as_ref(), Math::Text(m) if m == "mod")
                && matches!(items.get(i + 2), Some(Math::Text(next)) if next.starts_with('\u{2005}'))
            {
                out.push_str(&text_to_latex(prefix));
                let a = arg.to_latex().trim().to_string();
                if a.is_empty() {
                    out.push_str(r"\bmod ");
                } else {
                    out.push_str(&format!(r"\bmod {{{a}}}"));
                }
                i += 2;
                strip_leading_2005 = true;
                continue;
            }
            out.push_str(&text_to_latex(slice));
            i += 1;
            continue;
        }
        strip_leading_2005 = false;
        out.push_str(&items[i].to_latex());
        i += 1;
    }
    out
}

fn unscript(c: char, table_from: &str, table_to: &str) -> Option<char> {
    table_to.chars().position(|t| t == c).and_then(|i| table_from.chars().nth(i))
}

/// A cursor over the characters of a formula typed in UnicodeMath's linear form.
struct Linear {
    chars: Vec<char>,
    at: usize,
}

impl Linear {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    /// Items up to `close` (not taken) or the end.
    fn row(&mut self, close: &[char]) -> Vec<Math> {
        let mut items: Vec<Math> = Vec::new();
        while let Some(c) = self.peek() {
            if close.contains(&c) {
                break;
            }
            match c {
                '/' | '¦' | '⊘' | '∕' => {
                    self.at += 1;
                    let den = self.operand();
                    let num = items.pop().map(unwrap_group).unwrap_or(Math::Row(Vec::new()));
                    let kind = match c {
                        '/' => FracKind::Bar,
                        '¦' => FracKind::NoBar,
                        '⊘' => FracKind::Skew,
                        _ => FracKind::Linear,
                    };
                    items.push(Math::Frac { num: Box::new(num), den: Box::new(unwrap_group(den)), kind });
                }
                '^' | '_' => {
                    self.at += 1;
                    let arg = unwrap_group(self.operand());
                    let base = items.pop().unwrap_or(Math::Row(Vec::new()));
                    items.push(add_script(base, c == '^', arg));
                }
                _ if unscript(c, SUPER_FROM, SUPER).is_some() || unscript(c, SUB_FROM, SUB).is_some() => {
                    let mut sup = String::new();
                    let mut sub = String::new();
                    while let Some(d) = self.peek() {
                        if let Some(n) = unscript(d, SUPER_FROM, SUPER) {
                            sup.push(n);
                        } else if let Some(n) = unscript(d, SUB_FROM, SUB) {
                            sub.push(n);
                        } else {
                            break;
                        }
                        self.at += 1;
                    }
                    let mut base = items.pop().unwrap_or(Math::Row(Vec::new()));
                    if !sub.is_empty() {
                        base = add_script(base, false, Math::Text(sub));
                    }
                    if !sup.is_empty() {
                        base = add_script(base, true, Math::Text(sup));
                    }
                    items.push(base);
                }
                _ => {
                    let item = self.primary();
                    items.push(item);
                }
            }
        }
        merge_text(items)
    }

    /// One operand: a bracketed group, a number, or one character.
    fn operand(&mut self) -> Math {
        match self.peek() {
            Some('(') | Some('√') | Some('■') | Some('█') => self.primary(),
            Some(c) if c.is_ascii_digit() => {
                let mut t = String::new();
                while let Some(d) = self.peek().filter(|d| d.is_ascii_digit() || *d == '.') {
                    t.push(d);
                    self.at += 1;
                }
                Math::Text(t)
            }
            Some(c) if NARY.contains(c) => self.primary(),
            Some(c) => {
                self.at += 1;
                Math::Text(c.to_string())
            }
            None => Math::Row(Vec::new()),
        }
    }

    fn primary(&mut self) -> Math {
        let c = self.peek().expect("a character");
        match c {
            '\\' => {
                self.at += 1;
                let start = self.at;
                while self.peek().is_some_and(|d| d.is_alphabetic()) {
                    self.at += 1;
                }
                let cmd: String = self.chars[start..self.at].iter().collect();
                // If followed by space (Math AutoCorrect delimiter), consume it
                if self.peek() == Some(' ') {
                    self.at += 1;
                }
                match cmd.as_str() {
                    "sqrt" => {
                        let body = self.operand();
                        Math::Radical { degree: None, body: Box::new(unwrap_group(body)) }
                    }
                    "sum" => {
                        let (mut sub, mut sup) = (None, None);
                        while let Some(m @ ('_' | '^')) = self.peek() {
                            self.at += 1;
                            let arg = Box::new(unwrap_group(self.operand()));
                            if m == '_' { sub = Some(arg) } else { sup = Some(arg) }
                        }
                        let body = if self.peek().is_some_and(|d| !")]}⟩".contains(d)) { unwrap_group(self.operand()) } else { Math::Row(Vec::new()) };
                        Math::Nary { op: "∑".into(), sub, sup, body: Box::new(body), stacked: true }
                    }
                    "int" => {
                        let (mut sub, mut sup) = (None, None);
                        while let Some(m @ ('_' | '^')) = self.peek() {
                            self.at += 1;
                            let arg = Box::new(unwrap_group(self.operand()));
                            if m == '_' { sub = Some(arg) } else { sup = Some(arg) }
                        }
                        let body = if self.peek().is_some_and(|d| !")]}⟩".contains(d)) { unwrap_group(self.operand()) } else { Math::Row(Vec::new()) };
                        Math::Nary { op: "∫".into(), sub, sup, body: Box::new(body), stacked: false }
                    }
                    _ => {
                        if let Some(symbol) = crate::latex::lookup_latex_symbol(&cmd) {
                            Math::Text(symbol.into())
                        } else {
                            Math::Text(format!("\\{cmd}"))
                        }
                    }
                }
            }
            '(' => {
                self.at += 1;
                let inner = self.row(&[')']);
                if self.peek() == Some(')') {
                    self.at += 1;
                }
                Math::Delimited { open: "(".into(), close: ")".into(), sep: "|".into(), items: vec![row_of(inner)] }
            }
            '[' | '{' | '⟨' => {
                let close = match c {
                    '[' => ']',
                    '{' => '}',
                    _ => '⟩',
                };
                self.at += 1;
                let inner = self.row(&[close]);
                if self.peek() == Some(close) {
                    self.at += 1;
                }
                Math::Delimited { open: c.to_string(), close: close.to_string(), sep: "|".into(), items: vec![row_of(inner)] }
            }
            '√' | '∛' | '∜' => {
                self.at += 1;
                let body = self.operand();
                let mut degree = match c {
                    '∛' => Some(Box::new(Math::Text("3".into()))),
                    '∜' => Some(Box::new(Math::Text("4".into()))),
                    _ => None,
                };
                // `√(n&x)`: the degree and the body.
                let body = match body {
                    Math::Delimited { items, .. } if matches!(items.first(), Some(Math::Row(r)) if r.iter().any(|m| matches!(m, Math::Text(t) if t.contains('&')))) => {
                        let flat = Math::Row(items).linear();
                        match flat.split_once('&') {
                            Some((d, b)) => {
                                degree = Some(Box::new(parse_linear(d)));
                                parse_linear(b)
                            }
                            None => parse_linear(&flat),
                        }
                    }
                    other => unwrap_group(other),
                };
                Math::Radical { degree, body: Box::new(body) }
            }
            '█' => {
                self.at += 1;
                if self.peek() != Some('(') {
                    return Math::Text("█".into());
                }
                self.at += 1;
                let mut rows: Vec<Math> = Vec::new();
                loop {
                    let part = self.row(&[')', '@']);
                    rows.push(row_of(part));
                    match self.peek() {
                        Some('@') => self.at += 1,
                        Some(')') => {
                            self.at += 1;
                            break;
                        }
                        _ => break,
                    }
                }
                Math::EqArray(rows)
            }
            '■' => {
                self.at += 1;
                if self.peek() != Some('(') {
                    return Math::Text("■".into());
                }
                self.at += 1;
                let mut rows: Vec<Vec<Math>> = vec![vec![]];
                let mut cell: Vec<Math> = Vec::new();
                loop {
                    let part = self.row(&[')', '&', '@']);
                    cell.extend(part);
                    match self.peek() {
                        Some('&') => {
                            self.at += 1;
                            rows.last_mut().expect("a row").push(row_of(std::mem::take(&mut cell)));
                        }
                        Some('@') => {
                            self.at += 1;
                            rows.last_mut().expect("a row").push(row_of(std::mem::take(&mut cell)));
                            rows.push(vec![]);
                        }
                        Some(')') => {
                            self.at += 1;
                            rows.last_mut().expect("a row").push(row_of(std::mem::take(&mut cell)));
                            break;
                        }
                        _ => {
                            rows.last_mut().expect("a row").push(row_of(std::mem::take(&mut cell)));
                            break;
                        }
                    }
                }
                Math::Matrix(rows)
            }
            _ if NARY.contains(c) => {
                self.at += 1;
                let (mut sub, mut sup) = (None, None);
                while let Some(m @ ('_' | '^')) = self.peek() {
                    self.at += 1;
                    let arg = Box::new(unwrap_group(self.operand()));
                    if m == '_' { sub = Some(arg) } else { sup = Some(arg) }
                }
                let body = if self.peek().is_some_and(|d| !")]}⟩".contains(d)) { unwrap_group(self.operand()) } else { Math::Row(Vec::new()) };
                Math::Nary { op: c.to_string(), sub, sup, body: Box::new(body), stacked: stacked_by_default(&c.to_string()) }
            }
            _ if c.is_alphabetic() => {
                let start = self.at;
                while self.peek().is_some_and(|d| d.is_alphabetic()) {
                    self.at += 1;
                }
                let word: String = self.chars[start..self.at].iter().collect();
                for f in FUNCTIONS.iter().rev() {
                    if word == *f {
                        // A function name takes the operand after it.
                        let arg = if self.peek().is_some_and(|d| !")]}⟩/^_&@".contains(d) && d != ' ') { unwrap_group(self.operand()) } else { Math::Row(Vec::new()) };
                        return Math::Function { name: Box::new(Math::Text(word)), arg: Box::new(arg) };
                    }
                }
                // Letters go one at a time (the last may take a script or a fraction).
                if word.chars().count() > 1 {
                    let last = word.chars().last().expect("a letter");
                    self.at -= 1;
                    let head: String = word.chars().take(word.chars().count() - 1).collect();
                    // The last letter is left for the next turn: the head is returned now.
                    let _ = last;
                    return Math::Text(head);
                }
                Math::Text(word)
            }
            _ => {
                self.at += 1;
                Math::Text(c.to_string())
            }
        }
    }
}

fn row_of(mut items: Vec<Math>) -> Math {
    if items.len() == 1 { items.remove(0) } else { Math::Row(items) }
}

/// A bracketed group used as an argument loses its round brackets.
fn unwrap_group(m: Math) -> Math {
    match m {
        Math::Delimited { open, close, mut items, .. } if open == "(" && close == ")" && items.len() == 1 => items.remove(0),
        other => other,
    }
}

fn add_script(base: Math, sup: bool, arg: Math) -> Math {
    match base {
        Math::Script { base, sub, sup: old_sup } if (sup && old_sup.is_none()) || (!sup && sub.is_none()) => {
            if sup { Math::Script { base, sub, sup: Some(Box::new(arg)) } } else { Math::Script { base, sub: Some(Box::new(arg)), sup: old_sup } }
        }
        base if sup => Math::Script { base: Box::new(base), sub: None, sup: Some(Box::new(arg)) },
        base => Math::Script { base: Box::new(base), sub: Some(Box::new(arg)), sup: None },
    }
}

/// Adjacent text joined.
fn merge_text(items: Vec<Math>) -> Vec<Math> {
    let mut out: Vec<Math> = Vec::new();
    for item in items {
        match (out.last_mut(), item) {
            (Some(Math::Text(a)), Math::Text(b)) => a.push_str(&b),
            (_, item) => out.push(item),
        }
    }
    out
}

/// A formula typed in UnicodeMath's linear form (`a/b`, `x^2`, `√(x+1)`, `∑_(i=1)^n i`, `■(a&b@c&d)`)
/// as a tree. What it does not know is kept as text.
pub fn parse_linear(text: &str) -> Math {
    let mut cursor = Linear { chars: text.chars().collect(), at: 0 };
    let mut items = Vec::new();
    while cursor.peek().is_some() {
        items.extend(cursor.row(&[]));
        // A stray closing bracket is text.
        if let Some(c) = cursor.peek() {
            cursor.at += 1;
            items.push(Math::Text(c.to_string()));
        }
    }
    row_of(merge_text(items))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Box<Math> {
        Box::new(Math::Text(s.to_string()))
    }

    #[test]
    fn linear_forms() {
        assert_eq!(Math::Frac { num: t("a"), den: t("b+c"), kind: FracKind::Bar }.linear(), "a/(b+c)");
        assert_eq!(Math::Script { base: t("x"), sub: None, sup: Some(t("2")) }.linear(), "x²");
        assert_eq!(Math::Script { base: t("x"), sub: Some(t("i")), sup: Some(t("n+1")) }.linear(), "xᵢⁿ⁺¹");
        assert_eq!(Math::Script { base: t("x"), sub: None, sup: Some(t("a")) }.linear(), "x^a");
        assert_eq!(Math::Radical { degree: None, body: t("x+1") }.linear(), "√(x+1)");
        assert_eq!(Math::Nary { op: "∑".into(), sub: Some(t("i=1")), sup: Some(t("n")), body: t("i"), stacked: true }.linear(), "∑_(i=1)^ni");
    }

    #[test]
    fn linear_form_is_read_back() {
        for text in ["a/(b+c)", "x²", "x^a", "√(x+1)", "√x", "∑_(i=1)^n x", "a=b+c", "■(1&2@3&4)", "█(x&=1@yy&=2)", "sin x", "(a+b)/2"] {
            let tree = parse_linear(text);
            let back = tree.linear();
            // Reading what was written gives the same tree.
            assert_eq!(parse_linear(&back), tree, "{text} -> {back}");
        }
        assert_eq!(parse_linear("a/b"), Math::Frac { num: t("a"), den: t("b"), kind: FracKind::Bar });
        assert_eq!(parse_linear("a⊘b"), Math::Frac { num: t("a"), den: t("b"), kind: FracKind::Skew });
        assert_eq!(parse_linear("a∕b"), Math::Frac { num: t("a"), den: t("b"), kind: FracKind::Linear });
        assert_eq!(parse_linear("(a+b)/2").linear(), "(a+b)/2");
        assert_eq!(parse_linear("x^2"), Math::Script { base: t("x"), sub: None, sup: Some(t("2")) });
        assert_eq!(parse_linear("x_i^2"), Math::Script { base: t("x"), sub: Some(t("i")), sup: Some(t("2")) });
        assert_eq!(parse_linear("√x"), Math::Radical { degree: None, body: t("x") });
        assert!(matches!(parse_linear("■(a&b@c&d)"), Math::Matrix(rows) if rows.len() == 2 && rows[0].len() == 2));
    }

    #[test]
    fn latex_parse_and_to_latex() {
        // Fraction
        let frac = parse_latex(r"\frac{a}{b+c}");
        assert_eq!(frac, Math::Frac { num: t("a"), den: t("b+c"), kind: FracKind::Bar });
        assert_eq!(frac.to_latex(), r"\frac{a}{b+c}");

        // Scripts
        let scr = parse_latex("x^2 + y_i^3");
        assert_eq!(scr.linear(), "x²+yᵢ³");
        assert_eq!(scr.to_latex(), r"x^{2}+y_{i}^{3}");

        // Square root and nth root
        let sqrt = parse_latex(r"\sqrt{x+1}");
        assert_eq!(sqrt, Math::Radical { degree: None, body: t("x+1") });
        assert_eq!(sqrt.to_latex(), r"\sqrt{x+1}");

        let root3 = parse_latex(r"\sqrt[3]{x+y}");
        assert_eq!(root3, Math::Radical { degree: Some(t("3")), body: t("x+y") });
        assert_eq!(root3.to_latex(), r"\sqrt[3]{x+y}");

        // Big operators
        let sum = parse_latex(r"\sum_{i=1}^{n} x_i");
        assert_eq!(sum.linear(), "∑_(i=1)^nxᵢ");
        assert_eq!(sum.to_latex(), r"\sum_{i=1}^{n}x_{i}");

        // Greek letters & symbols
        let greek = parse_latex(r"\alpha + \beta = \gamma \pm \infty");
        assert_eq!(greek.linear(), "α+β=γ±∞");
        assert_eq!(greek.to_latex(), r"\alpha +\beta =\gamma \pm \infty ");

        // Delimiters
        let delim = parse_latex(r"\left( \frac{a}{b} \right)");
        assert!(matches!(delim, Math::Delimited { ref open, ref close, .. } if open == "(" && close == ")"));

        // Matrix
        let mat = parse_latex(r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}");
        assert!(matches!(mat, Math::Delimited { ref open, ref close, ref items, .. } if open == "(" && close == ")" && items.len() == 1 && matches!(items[0], Math::Matrix(_))));

        // Quadratic formula roundtrip
        let quad = parse_latex(r"x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}");
        assert!(quad.linear().contains("√"));
        assert!(quad.to_latex().contains(r"\frac"));
        assert!(quad.to_latex().contains(r"\sqrt"));

        // Binomial coefficient
        let bin = parse_latex(r"\binom{n}{k}");
        assert_eq!(bin.to_latex(), r"\binom{n}{k}");

        // Dots
        let dots = parse_latex(r"1 + 2 + \dots + n");
        assert!(dots.linear().contains("…"));
    }

    #[test]
    fn linear_math_autocorrect() {
        let tree = parse_linear(r"\alpha+\beta=\gamma\pm\infty");
        assert_eq!(tree.linear(), "α+β=γ±∞");

        let spaced = parse_linear(r"\alpha \beta \gamma");
        assert_eq!(spaced.linear(), "αβγ");

        let sqrt = parse_linear(r"\sqrt(x+1)");
        assert_eq!(sqrt, Math::Radical { degree: None, body: t("x+1") });

        let sum = parse_linear(r"\sum_(i=1)^n x_i");
        assert!(sum.linear().starts_with("∑_(i=1)^n"));
    }

    #[test]
    fn issue399b_r11_edge_cases() {
        // R11: empty arguments, command at end of formula, EOF right after backslash, unclosed groups.
        assert_eq!(parse_latex(r"\mathbb{}"), Math::Row(Vec::new()));
        assert_eq!(parse_latex(r"\mathbf{}"), Math::Row(Vec::new()));
        assert_eq!(parse_latex(r"\foo"), Math::Text(r"\foo".into()));
        assert_eq!(parse_latex(r"x+\foo"), Math::Text(r"x+\foo".into()));
        assert_eq!(parse_latex(r"\"), Math::Text(r"\".into()));
        assert_eq!(parse_latex(r"\foo{unclosed"), Math::Text(r"\foo{unclosed".into()));
        assert_eq!(parse_latex(r"\foo[opt"), Math::Text(r"\foo[opt".into()));
        assert!(matches!(parse_latex(r"\substack{a\\b"), Math::EqArray(rows) if rows.len() == 2));
        // Unknown command roundtrips cleanly through to_latex.
        for raw in [r"\foo", r"\foo{a}{b}", r"\foo[x]{y}", r"\foo{a_{1}}"] {
            let m = parse_latex(raw);
            assert_eq!(parse_latex(&m.to_latex()), m, "roundtrip {raw}");
        }
    }
}

