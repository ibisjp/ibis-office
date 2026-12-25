// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! LaTeX mathematical formula parser and converter (PPTX-MATH-012).
//!
//! Parses LaTeX math syntax (e.g. `\frac{a}{b}`, `\sqrt{x+1}`, `\sum_{i=1}^n x`,
//! `\alpha`, `\beta`, `\begin{matrix} ... \end{matrix}`) into a [`Math`] tree,
//! and converts [`Math`] trees back to standard LaTeX math syntax.

use crate::math::{FracKind, Math, MathAlphabet, map_math_alphabet_char, stacked_by_default};

/// Parse a LaTeX math string into a [`Math`] tree.
/// The mark of a bar over the base (`m:bar` at the top, `\overline`): U+0305 is the accent (`m:acc`, `\bar`).
pub const OVERBAR: &str = "\u{203E}";

pub fn parse_latex(text: &str) -> Math {
    let mut cursor = LatexParser {
        chars: text.chars().collect(),
        at: 0,
    };
    let items = cursor.parse_row(&[]);
    row_of(merge_text(items))
}

struct LatexParser {
    chars: Vec<char>,
    at: usize,
}

impl LatexParser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn peek_non_ws(&mut self) -> Option<char> {
        self.skip_ws();
        self.peek()
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    fn parse_row(&mut self, stop: &[char]) -> Vec<Math> {
        let Some(_depth) = crate::depth::Depth::enter() else { return Vec::new() };
        let mut items = Vec::new();
        while let Some(c) = self.peek_non_ws() {
            if stop.contains(&c) {
                break;
            }
            if c == '&' || c == '\\' && self.peek_at(self.at + 1) == Some('\\') {
                // Table/matrix/align cell or row breaks handled in environment parsers
                break;
            }

            let atom = self.parse_atom();
            if let Some(atom) = atom {
                // Check if followed by subscript `_` or superscript `^`
                let with_scripts = self.attach_scripts(atom);
                items.push(with_scripts);
            }
        }
        items
    }

    fn peek_at(&self, idx: usize) -> Option<char> {
        self.chars.get(idx).copied()
    }

    fn parse_atom(&mut self) -> Option<Math> {
        self.skip_ws();
        let c = self.peek()?;
        match c {
            '{' => {
                self.at += 1;
                let inner = self.parse_row(&['}']);
                if self.peek() == Some('}') {
                    self.at += 1;
                }
                Some(clean_row(inner))
            }
            '\\' => {
                self.at += 1;
                Some(self.parse_command())
            }
            '(' => {
                self.at += 1;
                let inner = self.parse_row(&[')']);
                if self.peek() == Some(')') {
                    self.at += 1;
                }
                Some(Math::Delimited {
                    open: "(".into(),
                    close: ")".into(),
                    sep: "|".into(),
                    items: vec![clean_row(inner)],
                })
            }
            '[' => {
                self.at += 1;
                let inner = self.parse_row(&[']']);
                if self.peek() == Some(']') {
                    self.at += 1;
                }
                Some(Math::Delimited {
                    open: "[".into(),
                    close: "]".into(),
                    sep: "|".into(),
                    items: vec![clean_row(inner)],
                })
            }
            _ => {
                self.at += 1;
                Some(Math::Text(c.to_string()))
            }
        }
    }

    fn parse_command(&mut self) -> Math {
    let Some(_depth) = crate::depth::Depth::enter() else { return Math::Text(String::new()) };
        let start = self.at;
        if let Some(c) = self.peek() {
            if !c.is_ascii_alphabetic() {
                self.at += 1;
                return match c {
                    '{' => Math::Text("{".into()),
                    '}' => Math::Text("}".into()),
                    '\\' => Math::Text("\n".into()),
                    ',' | ';' | ':' | ' ' | '!' => Math::Text(String::new()),
                    _ => Math::Text(c.to_string()),
                };
            }
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_alphabetic() {
                self.at += 1;
            } else {
                break;
            }
        }
        let cmd: String = self.chars[start..self.at].iter().collect();
        match cmd.as_str() {
            // Fractions
            "frac" | "dfrac" | "tfrac" | "cfrac" => {
                let num = self.parse_required_arg();
                let den = self.parse_required_arg();
                Math::Frac {
                    num: Box::new(num),
                    den: Box::new(den),
                    kind: FracKind::Bar,
                }
            }
            "sfrac" | "nicefrac" => {
                let num = self.parse_required_arg();
                let den = self.parse_required_arg();
                Math::Frac {
                    num: Box::new(num),
                    den: Box::new(den),
                    kind: FracKind::Skew,
                }
            }
            "lfrac" => {
                let num = self.parse_required_arg();
                let den = self.parse_required_arg();
                Math::Frac {
                    num: Box::new(num),
                    den: Box::new(den),
                    kind: FracKind::Linear,
                }
            }
            "nobarfrac" => {
                let num = self.parse_required_arg();
                let den = self.parse_required_arg();
                Math::Frac {
                    num: Box::new(num),
                    den: Box::new(den),
                    kind: FracKind::NoBar,
                }
            }
            "binom" => {
                let num = self.parse_required_arg();
                let den = self.parse_required_arg();
                Math::Delimited {
                    open: "(".into(),
                    close: ")".into(),
                    sep: "|".into(),
                    items: vec![Math::Frac {
                        num: Box::new(num),
                        den: Box::new(den),
                        kind: FracKind::NoBar,
                    }],
                }
            }
            // Radicals
            "sqrt" => {
                self.skip_ws();
                let degree = if self.peek() == Some('[') {
                    self.at += 1;
                    let deg = self.parse_row(&[']']);
                    if self.peek() == Some(']') {
                        self.at += 1;
                    }
                    Some(Box::new(clean_row(deg)))
                } else {
                    None
                };
                let body = self.parse_required_arg();
                Math::Radical {
                    degree,
                    body: Box::new(body),
                }
            }
            // Big operators (N-ary)
            "sum" => self.parse_nary("∑"),
            "prod" => self.parse_nary("∏"),
            "coprod" => self.parse_nary("∐"),
            "int" => self.parse_nary("∫"),
            "iint" => self.parse_nary("∬"),
            "iiint" => self.parse_nary("∭"),
            "oint" => self.parse_nary("∮"),
            "oiint" => self.parse_nary("∯"),
            "oiiint" => self.parse_nary("∰"),
            "bigcup" => self.parse_nary("⋃"),
            "bigcap" => self.parse_nary("⋂"),
            "bigvee" => self.parse_nary("⋁"),
            "bigwedge" => self.parse_nary("⋀"),
            "bigoplus" => self.parse_nary("⨁"),
            "bigotimes" => self.parse_nary("⨂"),

            // Delimiters: \left ... \right and sized delimiters (\bigl...\bigr, \Bigl...\Bigr, \biggl...\biggr, \Biggl...\Biggr)
            "left" => {
                self.skip_ws();
                let open = self.parse_delim_char();
                let inner = self.parse_row_until_close_cmd("right");
                let close = self.parse_delim_char();
                Math::Delimited {
                    open,
                    close,
                    sep: "|".into(),
                    items: vec![clean_row(inner)],
                }
            }
            "right" => {
                // Encountered without left
                let close = self.parse_delim_char();
                Math::Text(close)
            }
            "bigl" | "Bigl" | "biggl" | "Biggl" => {
                let close_cmd = match cmd.as_str() {
                    "bigl" => "bigr",
                    "Bigl" => "Bigr",
                    "biggl" => "biggr",
                    _ => "Biggr",
                };
                self.skip_ws();
                let open = self.parse_delim_char();
                let inner = self.parse_row_until_close_cmd(close_cmd);
                let close = self.parse_delim_char();
                Math::Delimited {
                    open,
                    close,
                    sep: "|".into(),
                    items: vec![clean_row(inner)],
                }
            }
            "bigr" | "Bigr" | "biggr" | "Biggr" | "big" | "Big" | "bigg" | "Bigg" | "bigm" | "Bigm" | "biggm" | "Biggm" => {
                let delim = self.parse_delim_char();
                Math::Text(delim)
            }

            // Environments: \begin{...} ... \end{...}
            "begin" => {
                let env = self.parse_required_arg_text();
                self.parse_environment(&env)
            }

            // Functions
            // As Word's LaTeX input makes them (#399, measured: test/github-issue/399/truth): the name with its scripts, a limit under it for
            // the names LaTeX sets limits under (`\lim_{n\to\infty}`: `m:limLow` in `m:fName`), the next item (with its scripts) the argument.
            name if latex_reads_function(name) => {
                let shown = match name {
                    "liminf" => "lim\u{2009}inf".to_string(),
                    "limsup" => "lim\u{2009}sup".to_string(),
                    _ => cmd.clone(),
                };
                let mut fname = Math::Text(shown);
                while let Some(c) = self.peek_non_ws().filter(|c| matches!(c, '_' | '^')) {
                    self.at += 1;
                    let script = self.parse_required_arg();
                    fname = if c == '_' && LIMITS_UNDER.contains(&name) && matches!(fname, Math::Text(_)) {
                        Math::Mark { base: Box::new(fname), mark: script.linear(), over: false }
                    } else {
                        add_script(fname, c == '^', script)
                    };
                }
                let arg = self.function_argument();
                Math::Function { name: Box::new(fname), arg: Box::new(arg) }
            }
            // `a \mod b`, `a \bmod b`: the function `mod` with a four-per-em space round it; `\pmod{m}`: an em space, then `(mod m)` (Word's).
            "mod" | "bmod" => {
                let arg = self.function_argument();
                Math::Row(vec![Math::Text("\u{2005}".into()), Math::Function { name: Box::new(Math::Text("mod".into())), arg: Box::new(arg) }, Math::Text("\u{2005}".into())])
            }
            "pmod" => {
                let arg = self.parse_required_arg();
                // (`mod` a text of its own: it is drawn upright, as a function's name is.)
                let inner = Math::Row(vec![Math::Text("mod".into()), Math::Text("\u{2005}".into()), arg]);
                Math::Row(vec![Math::Text("\u{2003}".into()), Math::Delimited { open: "(".into(), close: ")".into(), sep: "|".into(), items: vec![inner] }])
            }
            // `\langle x \rangle`: brackets round what is between them (Word's `m:d`).
            "langle" => {
                let mut items = Vec::new();
                while let Some(c) = self.peek_non_ws() {
                    if c == '}' || self.looking_at("\\rangle") {
                        break;
                    }
                    if let Some(atom) = self.parse_atom() {
                        items.push(self.attach_scripts(atom));
                    }
                }
                let closed = self.looking_at("\\rangle");
                if closed {
                    self.at += 7;
                }
                Math::Delimited { open: "⟨".into(), close: if closed { "⟩" } else { "" }.into(), sep: "|".into(), items: vec![clean_row(items)] }
            }
            // Custom named operators (`\operatorname{tr}`, `\operatorname*{argmin}_{x}`, `\operatorname{Res}_{z=z_0}`, #403).
            "operatorname" => {
                let limits_under = if self.peek_non_ws() == Some('*') {
                    self.at += 1;
                    true
                } else {
                    false
                };
                let mut fname = self.parse_required_arg();
                while let Some(c) = self.peek_non_ws().filter(|c| matches!(c, '_' | '^')) {
                    self.at += 1;
                    let script = self.parse_required_arg();
                    fname = if c == '_' && limits_under && matches!(fname, Math::Text(_)) {
                        Math::Mark { base: Box::new(fname), mark: script.linear(), over: false }
                    } else {
                        add_script(fname, c == '^', script)
                    };
                }
                let arg = self.function_argument();
                Math::Function { name: Box::new(fname), arg: Box::new(arg) }
            }
            // Stacked subscript lines (`\substack{i<n \\ j<m}`, #403): an equation array of rows.
            "substack" => self.parse_substack(),
            // An arrow or brace stretched over/under the base (Word's `m:groupChr`, #399, #403).
            "overrightarrow" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "→".into(), over: true },
            "overleftarrow" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "←".into(), over: true },
            "overleftrightarrow" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "↔".into(), over: true },
            "underrightarrow" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "→".into(), over: false },
            "underleftarrow" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "←".into(), over: false },
            "underleftrightarrow" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "↔".into(), over: false },
            "overbrace" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "⏞".into(), over: true },
            "underbrace" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "⏟".into(), over: false },
            // Extensible arrows with labels above (and optional `[below]`, #403): Word's `m:limUpp` / `m:limLow` over `→` / `←`.
            "xrightarrow" => self.parse_xarrow("→"),
            "xleftarrow" => self.parse_xarrow("←"),

            // Accents
            // (The mark is the combining character Word's `m:acc` holds: one tree for the formula, whichever way it came in: #398.)
            "hat" | "widehat" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{302}".into(), over: true },
            "vec" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{20D7}".into(), over: true },
            // `\bar` is Word's accent (`m:acc` of U+0305), `\overline` its bar over the base (`m:bar`): measured with Word's LaTeX input (#398).
            "bar" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{305}".into(), over: true },
            "overline" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: OVERBAR.into(), over: true },
            "dot" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{307}".into(), over: true },
            "ddot" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{308}".into(), over: true },
            "dddot" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{20DB}".into(), over: true },
            "ddddot" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{20DC}".into(), over: true },
            "tilde" | "widetilde" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{303}".into(), over: true },
            "acute" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{301}".into(), over: true },
            "grave" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{300}".into(), over: true },
            "check" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{30C}".into(), over: true },
            "breve" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{306}".into(), over: true },
            "underline" => Math::Mark { base: Box::new(self.parse_required_arg()), mark: "\u{332}".into(), over: false },

            // Mathematical alphabets (Unicode Mathematical Alphanumeric Symbols, #403)
            "mathbf" => map_math_alphabet(self.parse_required_arg(), MathAlphabet::Bold),
            "mathbb" => map_math_alphabet(self.parse_required_arg(), MathAlphabet::DoubleStruck),
            "mathcal" | "mathscr" => map_math_alphabet(self.parse_required_arg(), MathAlphabet::Script),
            "mathfrak" => map_math_alphabet(self.parse_required_arg(), MathAlphabet::Fraktur),

            // Text / upright modes
            "text" => {
                let text = self.parse_required_arg_text();
                Math::Text(text)
            }
            "mathrm" | "mathit" | "mathsf" | "mathtt" => self.parse_required_arg(),

            // Style switches (draw nothing of themselves, #403)
            "displaystyle" | "textstyle" | "scriptstyle" | "scriptscriptstyle" => Math::Text(String::new()),

            // Spacing
            "quad" | "qquad" => Math::Text(" ".into()),

            // Greek letters and math symbols; unknown commands kept verbatim with their `[...]` / `{...}` arguments (Q1 A, #403)
            _ => {
                if let Some(symbol) = lookup_latex_symbol(&cmd) {
                    Math::Text(symbol.into())
                } else {
                    self.parse_unknown_command(&cmd)
                }
            }
        }
    }

    fn parse_nary(&mut self, op: &str) -> Math {
        let mut sub = None;
        let mut sup = None;
        let mut stacked = stacked_by_default(op);
        while let Some(c) = self.peek_non_ws() {
            if c == '_' {
                self.at += 1;
                sub = Some(Box::new(self.parse_required_arg()));
            } else if c == '^' {
                self.at += 1;
                sup = Some(Box::new(self.parse_required_arg()));
            } else if c == '\\' && self.looking_at("\\limits") {
                self.at += 7;
                stacked = true;
            } else if c == '\\' && self.looking_at("\\nolimits") {
                self.at += 9;
                stacked = false;
            } else {
                break;
            }
        }
        Math::Nary {
            op: op.to_string(),
            sub,
            sup,
            body: Box::new(Math::Row(Vec::new())),
            stacked,
        }
    }

    /// Parse `\xrightarrow[below]{above}` or `\xleftarrow[below]{above}` (#403).
    fn parse_xarrow(&mut self, arrow: &str) -> Math {
        self.skip_ws();
        let below = if self.peek() == Some('[') {
            self.at += 1;
            let inner = self.parse_row(&[']']);
            if self.peek() == Some(']') {
                self.at += 1;
            }
            Some(clean_row(inner))
        } else {
            None
        };
        let above = self.parse_required_arg();
        let upper = Math::Mark { base: Box::new(Math::Text(arrow.to_string())), mark: above.linear(), over: true };
        match below {
            Some(b) => Math::Mark { base: Box::new(upper), mark: b.linear(), over: false },
            None => upper,
        }
    }

    /// Parse `\substack{row1 \\ row2 ...}` into a `Math::EqArray` (#403).
    fn parse_substack(&mut self) -> Math {
        self.skip_ws();
        if self.peek() != Some('{') {
            return Math::EqArray(vec![self.parse_required_arg()]);
        }
        self.at += 1;
        let mut rows: Vec<Math> = Vec::new();
        let mut current: Vec<Math> = Vec::new();
        while let Some(c) = self.peek_non_ws() {
            if c == '}' {
                self.at += 1;
                break;
            }
            if c == '\\' && self.peek_at(self.at + 1) == Some('\\') {
                self.at += 2;
                rows.push(clean_row(std::mem::take(&mut current)));
                continue;
            }
            if let Some(atom) = self.parse_atom() {
                current.push(self.attach_scripts(atom));
            }
        }
        if !current.is_empty() || rows.is_empty() {
            rows.push(clean_row(current));
        }
        Math::EqArray(rows)
    }

    /// Keep an unknown command verbatim together with any immediately following `[...]` and `{...}` argument groups (Q1 A, #403).
    fn parse_unknown_command(&mut self, cmd: &str) -> Math {
        let mut raw = format!(r"\{cmd}");
        if cmd.is_empty() {
            return Math::Text(raw);
        }
        loop {
            let save = self.at;
            self.skip_ws();
            match self.peek() {
                Some('[') => self.consume_balanced_group('[', ']', &mut raw),
                Some('{') => self.consume_balanced_group('{', '}', &mut raw),
                _ => {
                    self.at = save;
                    break;
                }
            }
        }
        Math::Text(raw)
    }

    fn consume_balanced_group(&mut self, open: char, close: char, out: &mut String) {
        let mut depth = 0usize;
        while let Some(c) = self.peek() {
            out.push(c);
            self.at += 1;
            if c == '\\' {
                if let Some(next) = self.peek() {
                    out.push(next);
                    self.at += 1;
                }
                continue;
            }
            if c == open {
                depth += 1;
            } else if c == close {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
        }
    }

    fn parse_delim_char(&mut self) -> String {
        self.skip_ws();
        let Some(c) = self.peek() else { return String::new() };
        self.at += 1;
        if c == '\\' {
            if let Some(next) = self.peek() {
                self.at += 1;
                match next {
                    '{' => "{".to_string(),
                    '}' => "}".to_string(),
                    '|' => "‖".to_string(),
                    c if c.is_ascii_alphabetic() => {
                        // A named one: `\left\langle`.
                        let start = self.at - 1;
                        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
                            self.at += 1;
                        }
                        let name: String = self.chars[start..self.at].iter().collect();
                        match name.as_str() {
                            "lbrace" => "{".to_string(),
                            "rbrace" => "}".to_string(),
                            "vert" => "|".to_string(),
                            "Vert" => "‖".to_string(),
                            "langle" => "⟨".to_string(),
                            other => lookup_latex_symbol(other).map_or_else(|| format!(r"\{other}"), str::to_string),
                        }
                    }
                    _ => next.to_string(),
                }
            } else {
                "\\".to_string()
            }
        } else if c == '.' {
            String::new()
        } else {
            c.to_string()
        }
    }

    fn parse_row_until_close_cmd(&mut self, close_cmd: &str) -> Vec<Math> {
        let Some(_depth) = crate::depth::Depth::enter() else { return Vec::new() };
        let mut items = Vec::new();
        while let Some(c) = self.peek_non_ws() {
            if c == '\\' {
                let at_mark = self.at;
                self.at += 1;
                let start = self.at;
                while let Some(d) = self.peek() {
                    if d.is_ascii_alphabetic() {
                        self.at += 1;
                    } else {
                        break;
                    }
                }
                let cmd: String = self.chars[start..self.at].iter().collect();
                if cmd == close_cmd {
                    // Stop before consuming the delimiter char
                    break;
                }
                // Backtrack and let regular atom parser handle it
                self.at = at_mark;
            }
            if let Some(atom) = self.parse_atom() {
                let with_scripts = self.attach_scripts(atom);
                items.push(with_scripts);
            }
        }
        items
    }

    fn parse_environment(&mut self, env: &str) -> Math {
        let end_tag = format!(r"\end{{{env}}}");
        let mut rows: Vec<Vec<Math>> = vec![vec![]];
        let mut current_cell: Vec<Math> = Vec::new();

        while let Some(c) = self.peek_non_ws() {
            if c == '\\' {
                let at_mark = self.at;
                if self.starts_with(&end_tag) {
                    self.at += end_tag.len();
                    break;
                }
                if self.peek_at(self.at + 1) == Some('\\') {
                    // Row break `\\`
                    self.at += 2;
                    rows.last_mut().expect("a row").push(clean_row(std::mem::take(&mut current_cell)));
                    rows.push(vec![]);
                    continue;
                }
                self.at = at_mark;
            }
            if c == '&' {
                self.at += 1;
                rows.last_mut().expect("a row").push(clean_row(std::mem::take(&mut current_cell)));
                continue;
            }

            if let Some(atom) = self.parse_atom() {
                let with_scripts = self.attach_scripts(atom);
                current_cell.push(with_scripts);
            }
        }

        if !current_cell.is_empty() || rows.len() == 1 {
            rows.last_mut().expect("a row").push(clean_row(current_cell));
        }

        // Clean trailing empty rows
        if rows.last().is_some_and(|r| r.is_empty() || r.len() == 1 && matches!(r[0], Math::Row(ref v) if v.is_empty())) && rows.len() > 1 {
            rows.pop();
        }

        match env {
            "pmatrix" => Math::Delimited {
                open: "(".into(),
                close: ")".into(),
                sep: "|".into(),
                items: vec![Math::Matrix(rows)],
            },
            "bmatrix" => Math::Delimited {
                open: "[".into(),
                close: "]".into(),
                sep: "|".into(),
                items: vec![Math::Matrix(rows)],
            },
            "Bmatrix" => Math::Delimited {
                open: "{".into(),
                close: "}".into(),
                sep: "|".into(),
                items: vec![Math::Matrix(rows)],
            },
            "vmatrix" => Math::Delimited {
                open: "|".into(),
                close: "|".into(),
                sep: "|".into(),
                items: vec![Math::Matrix(rows)],
            },
            "Vmatrix" => Math::Delimited {
                open: "‖".into(),
                close: "‖".into(),
                sep: "|".into(),
                items: vec![Math::Matrix(rows)],
            },
            "cases" => Math::Delimited {
                open: "{".into(),
                close: String::new(),
                sep: "|".into(),
                items: vec![Math::Matrix(rows)],
            },
            "aligned" | "align" => {
                let eq_rows: Vec<Math> = rows
                    .into_iter()
                    .map(|r| {
                        let mut row_items = Vec::new();
                        for (i, cell) in r.into_iter().enumerate() {
                            if i > 0 {
                                row_items.push(Math::Text("&".into()));
                            }
                            row_items.push(cell);
                        }
                        clean_row(row_items)
                    })
                    .collect();
                Math::EqArray(eq_rows)
            }
            _ => Math::Matrix(rows),
        }
    }

    fn starts_with(&self, s: &str) -> bool {
        let s_chars: Vec<char> = s.chars().collect();
        if self.at + s_chars.len() > self.chars.len() {
            return false;
        }
        for (i, &sc) in s_chars.iter().enumerate() {
            if self.chars[self.at + i] != sc {
                return false;
            }
        }
        true
    }

    fn attach_scripts(&mut self, mut base: Math) -> Math {
        while let Some(c) = self.peek_non_ws() {
            if c == '_' {
                self.at += 1;
                let sub = self.parse_required_arg();
                base = add_script(base, false, sub);
            } else if c == '^' {
                self.at += 1;
                let sup = self.parse_required_arg();
                base = add_script(base, true, sup);
            } else {
                break;
            }
        }
        base
    }

    /// Whether the text from here is `word` (a command whole: `\right` is not the start of `\rightarrow`).
    fn looking_at(&self, word: &str) -> bool {
        let n = word.chars().count();
        word.chars().enumerate().all(|(i, c)| self.chars.get(self.at + i) == Some(&c))
            && !(word.ends_with(|c: char| c.is_ascii_alphabetic()) && self.chars.get(self.at + n).is_some_and(|c| c.is_ascii_alphabetic()))
    }

    /// What a function (`\sin`) is applied to: the next item with its scripts (`\sin x`, `\gcd(a,b)`, `\lim_{n} a_n`); nothing at the end.
    fn function_argument(&mut self) -> Math {
        match self.peek_non_ws() {
            None | Some('}' | '&' | ')' | ']') => Math::Row(Vec::new()),
            // A row's end (`\\`), or the end of what it is in (`\right`, `\rangle`, `\end`).
            Some('\\') if ["\\\\", "\\right", "\\rangle", "\\end"].iter().any(|w| self.looking_at(w)) => Math::Row(Vec::new()),
            Some(_) => match self.parse_atom() {
                Some(atom) => self.attach_scripts(atom),
                None => Math::Row(Vec::new()),
            },
        }
    }

    fn parse_required_arg(&mut self) -> Math {
        self.skip_ws();
        let Some(c) = self.peek() else { return Math::Row(Vec::new()) };
        if c == '{' {
            self.at += 1;
            let inner = self.parse_row(&['}']);
            if self.peek() == Some('}') {
                self.at += 1;
            }
            clean_row(inner)
        } else if c == '\\' {
            self.at += 1;
            self.parse_command()
        } else {
            self.at += 1;
            Math::Text(c.to_string())
        }
    }

    fn parse_required_arg_text(&mut self) -> String {
        self.skip_ws();
        let Some(c) = self.peek() else { return String::new() };
        if c == '{' {
            self.at += 1;
            let start = self.at;
            let mut depth = 1usize;
            while let Some(d) = self.peek() {
                if d == '{' {
                    depth += 1;
                } else if d == '}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                self.at += 1;
            }
            let s: String = self.chars[start..self.at].iter().collect();
            if self.peek() == Some('}') {
                self.at += 1;
            }
            s
        } else {
            self.at += 1;
            c.to_string()
        }
    }
}

fn clean_row(items: Vec<Math>) -> Math {
    row_of(merge_text(items))
}

fn row_of(mut items: Vec<Math>) -> Math {
    if items.len() == 1 {
        items.remove(0)
    } else {
        Math::Row(items)
    }
}

fn merge_text(items: Vec<Math>) -> Vec<Math> {
    let mut out: Vec<Math> = Vec::new();
    for item in items {
        push_merged(&mut out, item);
    }
    out
}

fn push_merged(out: &mut Vec<Math>, item: Math) {
    let Some(_depth) = crate::depth::Depth::enter() else { return };
    match item {
        Math::Row(inner) => {
            for sub in inner {
                push_merged(out, sub);
            }
        }
        Math::Text(b) if b.is_empty() => {}
        Math::Text(b) => match out.last_mut() {
            Some(Math::Text(a)) => a.push_str(&b),
            _ => out.push(Math::Text(b)),
        },
        other => out.push(other),
    }
}

/// Apply a mathematical alphabet (`\mathbf`, `\mathbb`, `\mathcal`, `\mathscr`, `\mathfrak`) recursively to all letters inside `math`.
fn map_math_alphabet(math: Math, style: MathAlphabet) -> Math {
    let Some(_depth) = crate::depth::Depth::enter() else { return math };
    match math {
        Math::Text(t) => Math::Text(t.chars().map(|c| map_math_alphabet_char(c, style)).collect()),
        Math::Row(items) => Math::Row(items.into_iter().map(|m| map_math_alphabet(m, style)).collect()),
        Math::Frac { num, den, kind } => Math::Frac {
            num: Box::new(map_math_alphabet(*num, style)),
            den: Box::new(map_math_alphabet(*den, style)),
            kind,
        },
        Math::Script { base, sub, sup } => Math::Script {
            base: Box::new(map_math_alphabet(*base, style)),
            sub: sub.map(|b| Box::new(map_math_alphabet(*b, style))),
            sup: sup.map(|b| Box::new(map_math_alphabet(*b, style))),
        },
        Math::Radical { degree, body } => Math::Radical {
            degree: degree.map(|b| Box::new(map_math_alphabet(*b, style))),
            body: Box::new(map_math_alphabet(*body, style)),
        },
        Math::Nary { op, sub, sup, body, stacked } => Math::Nary {
            op,
            sub: sub.map(|b| Box::new(map_math_alphabet(*b, style))),
            sup: sup.map(|b| Box::new(map_math_alphabet(*b, style))),
            body: Box::new(map_math_alphabet(*body, style)),
            stacked,
        },
        Math::Delimited { open, close, sep, items } => Math::Delimited {
            open,
            close,
            sep,
            items: items.into_iter().map(|m| map_math_alphabet(m, style)).collect(),
        },
        Math::Function { name, arg } => Math::Function {
            name: Box::new(map_math_alphabet(*name, style)),
            arg: Box::new(map_math_alphabet(*arg, style)),
        },
        Math::Mark { base, mark, over } => Math::Mark { base: Box::new(map_math_alphabet(*base, style)), mark, over },
        Math::Matrix(rows) => Math::Matrix(rows.into_iter().map(|r| r.into_iter().map(|c| map_math_alphabet(c, style)).collect()).collect()),
        Math::EqArray(rows) => Math::EqArray(rows.into_iter().map(|r| map_math_alphabet(r, style)).collect()),
        Math::Colored { color, body } => Math::Colored { color, body: Box::new(map_math_alphabet(*body, style)) },
    }
}

fn add_script(base: Math, sup: bool, arg: Math) -> Math {
    match base {
        Math::Script { base, sub, sup: old_sup } if (sup && old_sup.is_none()) || (!sup && sub.is_none()) => {
            if sup {
                Math::Script { base, sub, sup: Some(Box::new(arg)) }
            } else {
                Math::Script { base, sub: Some(Box::new(arg)), sup: old_sup }
            }
        }
        Math::Nary { op, sub, sup: old_sup, body, stacked } if (sup && old_sup.is_none()) || (!sup && sub.is_none()) => {
            if sup {
                Math::Nary { op, sub, sup: Some(Box::new(arg)), body, stacked }
            } else {
                Math::Nary { op, sub: Some(Box::new(arg)), sup: old_sup, body, stacked }
            }
        }
        base if sup => Math::Script { base: Box::new(base), sub: None, sup: Some(Box::new(arg)) },
        base => Math::Script { base: Box::new(base), sub: Some(Box::new(arg)), sup: None },
    }
}

/// The one table of the LaTeX commands for a single character: the command, the character, and whether a formula is written back to LaTeX with this command (`Math::to_latex`; `false` for a second
/// name of a character, as `\varepsilon` is for `\epsilon`, and for a character that is written as it is). Reading (`lookup_latex_symbol`, the linear input) and writing (`latex_command_of`) both
/// go through it (#399), so a command added here is read and written back.
pub const LATEX_SYMBOLS: &[(&str, &str, bool)] = &[
    ("alpha", "α", true),
    ("beta", "β", true),
    ("gamma", "γ", true),
    ("delta", "δ", true),
    ("epsilon", "ε", true),
    ("varepsilon", "ε", false),
    ("zeta", "ζ", true),
    ("eta", "η", true),
    ("theta", "θ", true),
    ("vartheta", "θ", false),
    ("iota", "ι", true),
    ("kappa", "κ", true),
    ("lambda", "λ", true),
    ("mu", "μ", true),
    ("nu", "ν", true),
    ("xi", "ξ", true),
    ("pi", "π", true),
    ("varpi", "π", false),
    ("rho", "ρ", true),
    ("varrho", "ρ", false),
    ("sigma", "σ", true),
    ("varsigma", "σ", false),
    ("tau", "τ", true),
    ("upsilon", "υ", true),
    ("phi", "φ", true),
    ("varphi", "φ", false),
    ("chi", "χ", true),
    ("psi", "ψ", true),
    ("omega", "ω", true),
    ("Gamma", "Γ", true),
    ("Delta", "Δ", true),
    ("Theta", "Θ", true),
    ("Lambda", "Λ", true),
    ("Xi", "Ξ", true),
    ("Pi", "Π", true),
    ("Sigma", "Σ", true),
    ("Upsilon", "Υ", true),
    ("Phi", "Φ", true),
    ("Psi", "Ψ", true),
    ("Omega", "Ω", true),
    ("pm", "±", true),
    ("mp", "∓", true),
    ("times", "×", true),
    ("div", "÷", true),
    ("cdot", "·", true),
    ("circ", "∘", false),
    ("bullet", "∙", false),
    ("le", "≤", true),
    ("leq", "≤", false),
    ("ge", "≥", true),
    ("geq", "≥", false),
    ("ne", "≠", true),
    ("neq", "≠", false),
    ("approx", "≈", true),
    ("equiv", "≡", true),
    ("sim", "∼", false),
    ("infty", "∞", true),
    ("partial", "∂", true),
    ("nabla", "∇", true),
    ("in", "∈", true),
    ("notin", "∉", true),
    ("subset", "⊂", true),
    ("subseteq", "⊆", true),
    ("cup", "∪", true),
    ("cap", "∩", true),
    ("to", "→", true),
    ("rightarrow", "→", false),
    ("leftarrow", "←", true),
    ("Rightarrow", "⇒", true),
    ("Leftarrow", "⇐", true),
    ("Leftrightarrow", "⇔", true),
    // LaTeX's standard arrows (Lamport, Table 3.5: the 31 of #399; `\leftarrow`, `\rightarrow`, `\Leftarrow`, `\Rightarrow` and `\Leftrightarrow` are above).
    ("uparrow", "↑", true),
    ("downarrow", "↓", true),
    ("Uparrow", "⇑", true),
    ("Downarrow", "⇓", true),
    ("updownarrow", "↕", true),
    ("Updownarrow", "⇕", true),
    ("leftrightarrow", "↔", true),
    ("longleftarrow", "⟵", true),
    ("longrightarrow", "⟶", true),
    ("Longleftarrow", "⟸", true),
    ("Longrightarrow", "⟹", true),
    ("longleftrightarrow", "⟷", true),
    ("Longleftrightarrow", "⟺", true),
    ("nwarrow", "↖", true),
    ("nearrow", "↗", true),
    ("swarrow", "↙", true),
    ("searrow", "↘", true),
    ("mapsto", "↦", true),
    ("longmapsto", "⟼", true),
    ("hookleftarrow", "↩", true),
    ("hookrightarrow", "↪", true),
    ("leftharpoonup", "↼", true),
    ("rightharpoonup", "⇀", true),
    ("leftharpoondown", "↽", true),
    ("rightharpoondown", "⇁", true),
    ("rightleftharpoons", "⇌", true),
    ("forall", "∀", true),
    ("exists", "∃", true),
    ("neg", "¬", true),
    // The symbols of #399 that are one character (`\S` is § also inside a formula; § is not written back as a command).
    ("S", "§", false),
    ("dagger", "†", true),
    ("rangle", "⟩", true),
    ("lfloor", "⌊", true),
    ("rfloor", "⌋", true),
    ("lceil", "⌈", true),
    ("rceil", "⌉", true),
    ("ddagger", "‡", true),
    ("vdots", "⋮", true),
    ("ddots", "⋱", true),
    ("angle", "∠", true),
    ("ell", "ℓ", true),
    ("hbar", "ℏ", true),
    ("propto", "∝", true),
    ("otimes", "⊗", true),
    // Symbols from #403 (#399 follow-up: 252 complex formulas).
    ("mid", "∣", true),
    ("iff", "⟺", false),
    ("land", "∧", true),
    ("lor", "∨", true),
    ("cong", "≅", true),
    ("simeq", "≃", true),
    ("parallel", "∥", true),
    ("aleph", "ℵ", true),
    ("imath", "ı", true),
    ("twoheadrightarrow", "↠", true),
    ("dots", "…", false),
    ("cdots", "…", false),
    ("ldots", "…", false),
];

/// The character a LaTeX command stands for (`alpha` gives `α`).
pub(crate) fn lookup_latex_symbol(cmd: &str) -> Option<&'static str> {
    LATEX_SYMBOLS.iter().find(|(name, _, _)| *name == cmd).map(|(_, glyph, _)| *glyph)
}

/// The LaTeX command `to_latex` writes for the character `c`, if it has one (`α` gives `alpha`).
pub fn latex_command_of(c: char) -> Option<&'static str> {
    LATEX_SYMBOLS.iter().find(|(_, glyph, written)| *written && glyph.chars().eq(std::iter::once(c))).map(|(name, _, _)| *name)
}

/// The one list of the names of functions (upright, with a thin space before the argument): the name, and whether LaTeX reads `\name` as a function (`Math::Function`). The drawing
/// (`math_view`) takes its upright names from it, and the LaTeX reader its commands (#399).
pub const FUNCTION_NAMES: &[(&str, bool)] = &[
    ("sin", true), ("cos", true), ("tan", true), ("cot", true), ("sec", true), ("csc", true), ("arcsin", true), ("arccos", true), ("arctan", true), ("sinh", true), ("cosh", true), ("tanh", true),
    ("coth", true), ("log", true), ("ln", true), ("lg", true), ("exp", true), ("lim", true), ("liminf", true), ("limsup", true), ("max", true), ("min", true), ("sup", true), ("inf", true),
    ("det", true), ("gcd", true), ("dim", true), ("ker", true), ("deg", true), ("arg", true), ("mod", false), ("Pr", true), ("hom", true),
];

/// The functions whose subscript LaTeX sets under the name (`\lim_{n\to\infty}`); Word's LaTeX input makes it an `m:limLow` (#399).
const LIMITS_UNDER: &[&str] = &["lim", "liminf", "limsup", "max", "min", "sup", "inf", "det", "gcd", "Pr"];

/// Whether `name` is the name of a function, as the drawing sets it upright.
pub fn is_function_name(name: &str) -> bool {
    FUNCTION_NAMES.iter().any(|(n, _)| *n == name)
}

/// Whether LaTeX's `\name` is read as a function.
pub(crate) fn latex_reads_function(name: &str) -> bool {
    FUNCTION_NAMES.iter().any(|(n, read)| *read && *n == name)
}
