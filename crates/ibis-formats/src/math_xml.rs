// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Office Math markup (`m:oMath`) read into a [`Math`] tree.

use ibis_doc_model::math::{FracKind, Math, MathAlphabet, map_math_alphabet_char, stacked_by_default};
use roxmltree::Node;

pub(crate) const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";

fn m_child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && crate::package::is_math_ns(c.tag_name().namespace()) && c.tag_name().name() == name)
}

/// The `m:val` of `m:<pr>/m:<name>`.
fn pr_val<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    let pr = n.children().find(|c| c.is_element() && crate::package::is_math_ns(c.tag_name().namespace()) && c.tag_name().name().ends_with("Pr"))?;
    m_child(pr, name)?.attributes().find(|a| a.name() == "val" && crate::package::is_math_ns(a.namespace())).map(|a| a.value())
}

/// Whether the OMML `ST_OnOff` property `m:<pr>/m:<name>` is enabled (ECMA-376 §22.1.3.8: an omitted `m:val` means `true`).
fn pr_on(n: Node, name: &str) -> bool {
    let Some(pr) = n.children().find(|c| c.is_element() && crate::package::is_math_ns(c.tag_name().namespace()) && c.tag_name().name().ends_with("Pr")) else {
        return false;
    };
    let Some(el) = m_child(pr, name) else {
        return false;
    };
    el.attributes()
        .find(|a| a.name() == "val" && crate::package::is_math_ns(a.namespace()))
        .is_none_or(|a| matches!(a.value(), "1" | "true" | "on"))
}

/// Collect the text of an `<m:r>` run, descending into Word revision wrappers (`w:ins`, `w:del`, `w:moveFrom`, `w:moveTo`)
/// that wrap `<m:t>` in tracked-changes equations (#400 Wave N).
fn collect_math_run_text(n: Node, out: &mut String, depth: usize) {
    if depth >= ibis_doc_model::MAX_PARSE_DEPTH {
        return;
    }
    for c in n.children().filter(|c| c.is_element()) {
        match c.tag_name().name() {
            "t" | "delText" => {
                if let Some(t) = c.text() {
                    out.push_str(t);
                }
            }
            "ins" | "del" | "moveFrom" | "moveTo" if crate::package::is_word_ns(c.tag_name().namespace()) => {
                collect_math_run_text(c, out, depth + 1);
            }
            _ => {}
        }
    }
}

/// The content of a child such as `m:e` or `m:num`.
fn part(n: Node, name: &str) -> Math {
    m_child(n, name).map(row).unwrap_or(Math::Row(Vec::new()))
}

fn opt(n: Node, name: &str) -> Option<Box<Math>> {
    m_child(n, name).map(row).filter(|m| !m.linear().is_empty()).map(Box::new)
}

/// The children of `n` that are math, as one node.
fn row(n: Node) -> Math {
    let mut items: Vec<Math> = n.children().filter(|c| c.is_element()).filter_map(node).collect();
    if items.len() == 1 { items.remove(0) } else { Math::Row(items) }
}

/// An `m:oMath` or `m:oMathPara` as a node.
pub fn read_math(n: Node) -> Math {
    row(n)
}

fn node(n: Node) -> Option<Math> {
    let math = node_plain(n)?;
    // The colour of the structure's own drawing (a fraction bar, brackets, a radical or an operator sign: `m:<x>Pr/m:ctrlPr/w:rPr/w:color`, GitHub issue #197).
    Some(match ctrl_color(n) {
        Some(color) if !matches!(math, Math::Text(_) | Math::Colored { .. } | Math::Row(_)) => Math::Colored { color, body: Box::new(math) },
        _ => math,
    })
}

fn node_plain(n: Node) -> Option<Math> {
    if crate::package::is_word_ns(n.tag_name().namespace())
        && matches!(n.tag_name().name(), "ins" | "del" | "moveFrom" | "moveTo")
    {
        return Some(row(n));
    }
    if !crate::package::is_math_ns(n.tag_name().namespace()) {
        return None;
    }
    let boxed = |m: Math| Box::new(m);
    Some(match n.tag_name().name() {
        "r" => {
            let mut raw = String::new();
            collect_math_run_text(n, &mut raw, 0);
            let rendered = match pr_val(n, "scr") {
                Some(scr) => apply_math_script(&raw, scr),
                None => raw,
            };
            let text = Math::Text(rendered);
            // The run's own colour (`w:rPr/w:color`; `auto` and the like: the formula's).
            match run_color(n) {
                Some(color) => Math::Colored { color, body: Box::new(text) },
                None => text,
            }
        }
        "oMath" | "e" | "box" | "phant" | "borderBox" => row(n),
        "oMathPara" => row(n),
        "f" => Math::Frac {
            num: boxed(part(n, "num")),
            den: boxed(part(n, "den")),
            kind: match pr_val(n, "type") {
                Some("noBar") => FracKind::NoBar,
                Some("skw") => FracKind::Skew,
                Some("lin") => FracKind::Linear,
                _ => FracKind::Bar,
            },
        },
        "sSup" => Math::Script { base: boxed(part(n, "e")), sub: None, sup: opt(n, "sup") },
        "sSub" => Math::Script { base: boxed(part(n, "e")), sub: opt(n, "sub"), sup: None },
        "sSubSup" => Math::Script { base: boxed(part(n, "e")), sub: opt(n, "sub"), sup: opt(n, "sup") },
        "sPre" => Math::Row(vec![Math::Script { base: boxed(Math::Text(String::new())), sub: opt(n, "sub"), sup: opt(n, "sup") }, part(n, "e")]),
        "rad" => Math::Radical { degree: if pr_on(n, "degHide") { None } else { opt(n, "deg") }, body: boxed(part(n, "e")) },
        "nary" => {
            let op = pr_val(n, "chr").unwrap_or("∫").to_string();
            let stacked = match pr_val(n, "limLoc") {
                Some("undOvr") => true,
                Some("subSup") => false,
                _ => stacked_by_default(&op),
            };
            Math::Nary {
                stacked,
                op,
                sub: if pr_on(n, "subHide") { None } else { opt(n, "sub") },
                sup: if pr_on(n, "supHide") { None } else { opt(n, "sup") },
                body: boxed(part(n, "e")),
            }
        }
        "d" => Math::Delimited {
            open: pr_val(n, "begChr").unwrap_or("(").to_string(),
            close: pr_val(n, "endChr").unwrap_or(")").to_string(),
            sep: pr_val(n, "sepChr").unwrap_or("|").to_string(),
            items: n.children().filter(|c| c.is_element() && crate::package::is_math_ns(c.tag_name().namespace()) && c.tag_name().name() == "e").map(row).collect(),
        },
        "func" => Math::Function { name: boxed(part(n, "fName")), arg: boxed(part(n, "e")) },
        "acc" => Math::Mark { base: boxed(part(n, "e")), mark: pr_val(n, "chr").unwrap_or("\u{302}").to_string(), over: true },
        // ECMA-376 22.1.2.80: a bar without `m:pos` is under its base.
        "bar" => {
            let over = pr_val(n, "pos") == Some("top");
            Math::Mark { base: boxed(part(n, "e")), mark: if over { ibis_doc_model::latex::OVERBAR } else { "\u{332}" }.to_string(), over }
        }
        "groupChr" => Math::Mark { base: boxed(part(n, "e")), mark: pr_val(n, "chr").unwrap_or("⏟").to_string(), over: pr_val(n, "pos") == Some("top") },
        "limUpp" => Math::Mark { base: boxed(part(n, "e")), mark: part(n, "lim").linear(), over: true },
        "limLow" => Math::Mark { base: boxed(part(n, "e")), mark: part(n, "lim").linear(), over: false },
        "eqArr" => Math::EqArray(n.children().filter(|c| c.is_element() && c.tag_name().name() == "e").map(row).collect()),
        "m" => Math::Matrix(
            n.children()
                .filter(|c| c.is_element() && crate::package::is_math_ns(c.tag_name().namespace()) && c.tag_name().name() == "mr")
                .map(|r| r.children().filter(|c| c.is_element() && c.tag_name().name() == "e").map(row).collect())
                .collect(),
        ),
        _ => return None,
    })
}

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// Map ASCII letters in an OMML `<m:r>` according to `<m:rPr><m:scr m:val="..."/>` (ECMA-376 22.1.2.94, #399 S15 `\ell`).
fn apply_math_script(text: &str, scr: &str) -> String {
    let style = match scr {
        "script" => MathAlphabet::Script,
        "double-struck" => MathAlphabet::DoubleStruck,
        "fraktur" => MathAlphabet::Fraktur,
        _ => return text.to_string(),
    };
    text.chars().map(|c| map_math_alphabet_char(c, style)).collect()
}

/// The colour a run (`m:r`) is given (`w:rPr/w:color/@w:val`): Word writes the colour of a formula's text on its runs, each its own (#171).
/// `None`: none (or `auto`).
fn run_color(r: Node) -> Option<ibis_doc_model::drawing::Rgb> {
    parse_color(run_color_value(r)?)
}

/// The colour in the control properties of a structure `n` (`m:<x>Pr/m:ctrlPr/w:rPr/w:color/@w:val`); `None`: none (or `auto`).
fn ctrl_color(n: Node) -> Option<ibis_doc_model::drawing::Rgb> {
    let pr = n.children().find(|c| c.is_element() && crate::package::is_math_ns(c.tag_name().namespace()) && c.tag_name().name().ends_with("Pr") && c.tag_name().name() != "rPr")?;
    let ctrl = m_child(pr, "ctrlPr")?;
    parse_color(run_color_value(ctrl)?)
}

fn parse_color(value: &str) -> Option<ibis_doc_model::drawing::Rgb> {
    (value.len() == 6).then(|| u32::from_str_radix(value, 16).ok()).flatten().map(ibis_doc_model::drawing::Rgb)
}

/// The colour among the children of `n`: Word's `w:rPr/w:color/@w:val`, or PowerPoint's `a:rPr/a:solidFill/a:srgbClr/@val` (a formula's runs and control properties
/// have a run's properties of the application's own).
fn run_color_value<'a>(n: Node<'a, '_>) -> Option<&'a str> {
    let word = n
        .children()
        .filter(|c| c.is_element() && crate::package::is_word_ns(c.tag_name().namespace()) && c.tag_name().name() == "rPr")
        .flat_map(|rpr| rpr.children().filter(|c| c.is_element() && crate::package::is_word_ns(c.tag_name().namespace()) && c.tag_name().name() == "color"))
        .find_map(|c| c.attributes().find(|a| a.name() == "val" && crate::package::is_word_ns(a.namespace())).map(|a| a.value()));
    word.or_else(|| {
        n.children()
            .filter(|c| c.is_element() && crate::package::is_drawing_ns(c.tag_name().namespace()) && c.tag_name().name() == "rPr")
            .flat_map(|rpr| rpr.children().filter(|c| c.is_element() && crate::package::is_drawing_ns(c.tag_name().namespace()) && c.tag_name().name() == "solidFill"))
            .flat_map(|fill| fill.children().filter(|c| c.is_element() && crate::package::is_drawing_ns(c.tag_name().namespace()) && c.tag_name().name() == "srgbClr"))
            .find_map(|c| c.attribute("val"))
    })
}

/// `xml`, the markup of the structure `<m:x>...`, with the colour `color` in its control properties.
fn with_ctrl_color(xml: String, color: ibis_doc_model::drawing::Rgb) -> String {
    let ctrl = format!("<m:ctrlPr><w:rPr><w:color w:val=\"{:06X}\"/></w:rPr></m:ctrlPr>", color.0);
    let Some(tag) = xml.strip_prefix("<m:").and_then(|r| r.split('>').next()) else { return xml };
    let tag = tag.to_string();
    let pr = format!("{tag}Pr");
    let open = format!("<m:{tag}>");
    let pr_close = format!("</m:{pr}>");
    if xml[open.len().min(xml.len())..].starts_with(&format!("<m:{pr}>")) && xml.starts_with(&open) {
        // Its own properties come first: the control properties end them.
        let at = xml.find(&pr_close).unwrap_or(0);
        let mut out = xml;
        out.insert_str(at, &ctrl);
        out
    } else if xml.starts_with(&open) && matches!(tag.as_str(), "f" | "rad" | "nary" | "d" | "acc" | "bar" | "limUpp" | "limLow" | "eqArr" | "m" | "groupChr") {
        format!("{open}<m:{pr}>{ctrl}</m:{pr}>{}", &xml[open.len()..])
    } else {
        xml
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn run(text: &str, upright: bool, color: Option<ibis_doc_model::drawing::Rgb>) -> String {
    if text.is_empty() {
        return String::new();
    }
    let props = if upright { "<m:rPr><m:sty m:val=\"p\"/></m:rPr>" } else { "" };
    let color = color.map_or(String::new(), |c| format!("<w:rPr><w:color w:val=\"{:06X}\"/></w:rPr>", c.0));
    format!("<m:r>{props}{color}<m:t xml:space=\"preserve\">{}</m:t></m:r>", esc(text))
}

fn wrap(tag: &str, inner: String) -> String {
    format!("<m:{tag}>{inner}</m:{tag}>")
}

/// The content of a part (`m:e`, `m:num`, ...) as markup.
// limit-ok: the XML tree of a part that `Package::read` checked (nested at most `MAX_ELEMENT_NESTING`; tests/limits_nesting.rs)
fn content(m: &Math, upright: bool) -> String {
    match m {
        Math::Text(t) => run(t, upright, None),
        Math::Colored { color, body } => match &**body {
            Math::Text(t) => run(t, upright, Some(*color)),
            other => with_ctrl_color(content(other, upright), *color),
        },
        Math::Row(items) => items.iter().map(|i| content(i, upright)).collect(),
        Math::Frac { num, den, kind } => {
            let props = match kind {
                FracKind::Bar => String::new(),
                FracKind::NoBar => "<m:fPr><m:type m:val=\"noBar\"/></m:fPr>".to_string(),
                FracKind::Skew => "<m:fPr><m:type m:val=\"skw\"/></m:fPr>".to_string(),
                FracKind::Linear => "<m:fPr><m:type m:val=\"lin\"/></m:fPr>".to_string(),
            };
            wrap("f", format!("{props}{}{}", wrap("num", content(num, upright)), wrap("den", content(den, upright))))
        }
        Math::Script { base, sub, sup } => match (sub, sup) {
            (None, None) => content(base, upright),
            (None, Some(u)) => wrap("sSup", format!("{}{}", wrap("e", content(base, upright)), wrap("sup", content(u, upright)))),
            (Some(d), None) => wrap("sSub", format!("{}{}", wrap("e", content(base, upright)), wrap("sub", content(d, upright)))),
            (Some(d), Some(u)) => wrap("sSubSup", format!("{}{}{}", wrap("e", content(base, upright)), wrap("sub", content(d, upright)), wrap("sup", content(u, upright)))),
        },
        Math::Radical { degree, body } => match degree {
            None => wrap("rad", format!("<m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/>{}", wrap("e", content(body, upright)))),
            Some(d) => wrap("rad", format!("{}{}", wrap("deg", content(d, upright)), wrap("e", content(body, upright)))),
        },
        Math::Nary { op, sub, sup, body, stacked } => {
            let mut props = format!("<m:chr m:val=\"{}\"/><m:limLoc m:val=\"{}\"/>", esc(op), if *stacked { "undOvr" } else { "subSup" });
            if sub.is_none() {
                props += "<m:subHide m:val=\"1\"/>";
            }
            if sup.is_none() {
                props += "<m:supHide m:val=\"1\"/>";
            }
            let empty = Math::Row(Vec::new());
            wrap(
                "nary",
                format!(
                    "<m:naryPr>{props}</m:naryPr>{}{}{}",
                    wrap("sub", content(sub.as_deref().unwrap_or(&empty), upright)),
                    wrap("sup", content(sup.as_deref().unwrap_or(&empty), upright)),
                    wrap("e", content(body, upright))
                ),
            )
        }
        Math::Delimited { open, close, sep, items } => {
            // As Word writes them (#399): only the characters that are not the defaults (`(`, `)`, and `|` between items), none for one item.
            let mut props = String::new();
            if open != "(" {
                props += &format!("<m:begChr m:val=\"{}\"/>", esc(open));
            }
            if sep != "|" && items.len() > 1 {
                props += &format!("<m:sepChr m:val=\"{}\"/>", esc(sep));
            }
            if close != ")" {
                props += &format!("<m:endChr m:val=\"{}\"/>", esc(close));
            }
            let props = if props.is_empty() { props } else { format!("<m:dPr>{props}</m:dPr>") };
            wrap("d", format!("{props}{}", items.iter().map(|i| wrap("e", content(i, upright))).collect::<String>()))
        }
        Math::Function { name, arg } => wrap("func", format!("{}{}", wrap("fName", content(name, true)), wrap("e", content(arg, upright)))),
        Math::Mark { base, mark, over } => {
            let combining = mark.chars().count() == 1 && mark.chars().next().is_some_and(|c| matches!(c as u32, 0x300..=0x36F | 0x20D0..=0x20FF));
            if *over && combining {
                // As Word writes an accent (#398): U+0302, the default of `m:chr`, without it.
                let props = if mark == "\u{302}" { String::new() } else { format!("<m:accPr><m:chr m:val=\"{}\"/></m:accPr>", esc(mark)) };
                wrap("acc", format!("{props}{}", wrap("e", content(base, upright))))
            } else if *over && matches!(mark.as_str(), ibis_doc_model::latex::OVERBAR | "¯") {
                wrap("bar", format!("<m:barPr><m:pos m:val=\"top\"/></m:barPr>{}", wrap("e", content(base, upright))))
            } else if !*over && matches!(mark.as_str(), "\u{332}" | "_") {
                // Under the base: Word writes no `m:pos` (its default, `bot`).
                wrap("bar", wrap("e", content(base, upright)))
            } else if *over && matches!(mark.as_str(), "→" | "←" | "↔" | "⏞" | "⏜" | "⎴") || !*over && matches!(mark.as_str(), "→" | "←" | "↔" | "⏟" | "⏝" | "⎵") {
                // A character stretched over or under the base (`\overrightarrow`, `\overbrace`, `\underrightarrow`: Word's `m:groupChr`, #399, #403).
                let place = if *over { "<m:pos m:val=\"top\"/><m:vertJc m:val=\"bot\"/>" } else { "" };
                wrap("groupChr", format!("<m:groupChrPr><m:chr m:val=\"{}\"/>{place}</m:groupChrPr>{}", esc(mark), wrap("e", content(base, upright))))
            } else {
                let tag = if *over { "limUpp" } else { "limLow" };
                let lim = if mark.starts_with("█(") && mark.ends_with(')') {
                    content(&ibis_doc_model::math::parse_linear(mark), false)
                } else {
                    run(mark, false, None)
                };
                wrap(tag, format!("{}{}", wrap("e", content(base, upright)), wrap("lim", lim)))
            }
        }
        Math::EqArray(rows) => wrap("eqArr", rows.iter().map(|r| wrap("e", content(r, upright))).collect::<String>()),
        Math::Matrix(rows) => wrap("m", rows.iter().map(|r| wrap("mr", r.iter().map(|c| wrap("e", content(c, upright))).collect::<String>())).collect::<String>()),
    }
}

/// The markup of a display formula: `m:oMathPara` holding an `m:oMath` (its `m` namespace declared on it).
pub fn write_math(math: &Math) -> String {
    format!("<m:oMathPara xmlns:m=\"{M}\" xmlns:w=\"{W}\"><m:oMath>{}</m:oMath></m:oMathPara>", content(math, false))
}

/// The markup of an inline formula: `m:oMath` (its `m` namespace declared on it).
pub fn write_math_inline(math: &Math) -> String {
    format!("<m:oMath xmlns:m=\"{M}\" xmlns:w=\"{W}\">{}</m:oMath>", content(math, false))
}

/// The paragraph content that holds a formula the way PowerPoint writes it: `a14:m` in the `Choice` of a
/// markup-compatibility wrapper, the formula's line of text as its fallback.
pub fn write_math_content(math: &Math, a: &str, inline: bool, color: Option<ibis_doc_model::drawing::Rgb>) -> String {
    // A formula in a line of text is an `m:oMath`; one of its own, an `m:oMathPara` holding it.
    // The colour of the text run (the whole formula's) replaces those of its runs; none: they keep their own (GitHub issue #198). PowerPoint writes a colour in the
    // run's properties of its own (`a:rPr/a:solidFill`), on each `m:r` and in each `m:ctrlPr`.
    let math = &match color {
        Some(c) => math.without_colors().with_default_color(c),
        None => math.clone(),
    };
    let markup = if inline { format!("<m:oMath xmlns:m=\"{M}\">{}</m:oMath>", content(math, false)) } else { format!("<m:oMathPara xmlns:m=\"{M}\"><m:oMath>{}</m:oMath></m:oMathPara>", content(math, false)) };
    // Word's `<w:rPr><w:color w:val="X"/></w:rPr>` (all the colours `content` writes; a text's `<` is escaped, so these never come from a text) as PowerPoint's.
    let markup = markup.replace("<w:rPr><w:color w:val=\"", &format!("<{a}rPr><{a}solidFill><{a}srgbClr val=\"")).replace("\"/></w:rPr>", &format!("\"/></{a}solidFill></{a}rPr>"));
    format!(
        "<mc:AlternateContent xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\"><mc:Choice xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" Requires=\"a14\"><a14:m>{markup}</a14:m></mc:Choice><mc:Fallback><{a}r><{a}t>{}</{a}t></{a}r></mc:Fallback></mc:AlternateContent>",
        esc(&math.linear())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_formula() {
        let xml = format!(
            r#"<m:oMath xmlns:m="{M}"><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:sSup><m:e><m:r><m:t>b</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:den></m:f><m:r><m:t>=</m:t></m:r><m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad></m:oMath>"#
        );
        let doc = roxmltree::Document::parse(&xml).unwrap();
        assert_eq!(read_math(doc.root_element()).linear(), "a/b²=√x");
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        for text in ["a/(b+c)", "x²", "x^a", "√(x+1)", "∛x", "∑_(i=1)^n x", "a=b+c", "■(1&2@3&4)", "█(x&=1@yy&=2)", "sin x", "(a+b)/2", "x_i^2", "[a,b]"] {
            let math = ibis_doc_model::math::parse_linear(text);
            let xml = write_math(&math);
            let doc = roxmltree::Document::parse(&xml).unwrap_or_else(|e| panic!("{text}: {e}\n{xml}"));
            assert_eq!(read_math(doc.root_element()).linear(), math.linear(), "{text}\n{xml}");
        }
    }

    #[test]
    fn reads_tracked_changes_inside_math_runs_and_bare_onoff_flags() {
        let xml = format!(
            r#"<m:oMath xmlns:m="{M}" xmlns:w="{W}"><m:rad><m:deg><m:r><w:ins w:id="1"><m:t>3</m:t></w:ins></m:r></m:deg><m:e><m:r><w:ins w:id="2"><m:t>x</m:t></w:ins></m:r></m:e></m:rad><m:r><w:del w:id="3"><m:t>+</m:t></w:del></m:r><m:nary><m:naryPr><m:subHide/><m:supHide m:val="0"/></m:naryPr><m:sub><m:r><m:t>0</m:t></m:r></m:sub><m:sup><m:r><m:t>1</m:t></m:r></m:sup><m:e><m:r><m:t>y</m:t></m:r></m:e></m:nary></m:oMath>"#
        );
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let math = read_math(doc.root_element());
        assert_eq!(math.linear(), "∛x+∫^1y");
    }
}
