// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A formula ([`Math`], the tree of Office Math) as MathML 3 (Presentation Markup) and back: the formula objects of OpenDocument
//! (`draw:object` whose `content.xml` is a MathML `math`, ODF 1.3 part 3, 5.1 and the formula document of part 1) (K0135 T46).
//!
//! Each node is one element, so that a tree written here reads back as it was: a run of characters a token (`mn` digits, `mo`
//! operators, else `mi`), a row `mrow`, a fraction `mfrac` (without a bar `linethickness="0"`, skewed `bevelled="true"`, on one line
//! also of the class `ibis-linear`), scripts `msub` / `msup` / `msubsup`, roots `msqrt` / `mroot`, marks `mover` / `munder`, brackets
//! `mfenced` (MathML 3's, which LibreOffice reads and writes), a matrix `mtable`, colour `mstyle mathcolor`. What MathML has no element for is an `mrow` of a class that says it (MathML's `class`
//! attribute): a big operator with its limits and body `ibis-nary` (`ibis-nary-stacked` with the limits above and below), a function and its argument `ibis-func` (with the
//! function application U+2061 between, as MathML writes it), an array of equations an `mtable` of the class `ibis-eqarray`.
//! A reader that does not know the classes reads plain MathML. MathML from elsewhere is read as the nearest tree.

use ibis_doc_model::math::{FracKind, Math};
use roxmltree::Node;

pub const MATHML_NS: &str = "http://www.w3.org/1998/Math/MathML";

fn esc(s: &str) -> String {
    crate::docx_convert::xml_escape(s)
}

/// The formula as a MathML `math` element (its namespace declared on it); `display`: on a line of its own (`display="block"`).
pub fn write_mathml(math: &Math, display: bool) -> String {
    format!(r#"<math xmlns="{MATHML_NS}" display="{}">{}</math>"#, if display { "block" } else { "inline" }, node(math))
}

fn token(t: &str) -> String {
    let tag = if t.chars().any(|c| c.is_ascii_digit()) && t.chars().all(|c| c.is_ascii_digit() || c == '.') {
        "mn"
    } else if !t.is_empty() && t.chars().all(|c| !c.is_alphanumeric() && !c.is_whitespace()) {
        "mo"
    } else {
        "mi"
    };
    format!("<{tag}>{}</{tag}>", esc(t))
}

fn opt(m: &Option<Box<Math>>) -> Option<String> {
    m.as_deref().map(node)
}

fn node(m: &Math) -> String {
    match m {
        Math::Text(t) => token(t),
        Math::Row(items) => format!("<mrow>{}</mrow>", items.iter().map(node).collect::<String>()),
        Math::Frac { num, den, kind } => {
            let attrs = match kind {
                FracKind::Bar => "",
                FracKind::NoBar => r#" linethickness="0""#,
                FracKind::Skew => r#" bevelled="true""#,
                FracKind::Linear => r#" bevelled="true" class="ibis-linear""#,
            };
            format!("<mfrac{attrs}>{}{}</mfrac>", node(num), node(den))
        }
        Math::Script { base, sub, sup } => match (opt(sub), opt(sup)) {
            (Some(b), Some(p)) => format!("<msubsup>{}{b}{p}</msubsup>", node(base)),
            (Some(b), None) => format!("<msub>{}{b}</msub>", node(base)),
            (None, Some(p)) => format!("<msup>{}{p}</msup>", node(base)),
            (None, None) => format!(r#"<mrow class="ibis-script">{}</mrow>"#, node(base)),
        },
        Math::Radical { degree, body } => match degree {
            Some(d) => format!("<mroot>{}{}</mroot>", node(body), node(d)),
            None => format!("<msqrt>{}</msqrt>", node(body)),
        },
        Math::Nary { op, sub, sup, body, stacked } => {
            let o = format!(r#"<mo largeop="true">{}</mo>"#, esc(op));
            let limits = match (opt(sub), opt(sup), stacked) {
                (Some(b), Some(p), true) => format!("<munderover>{o}{b}{p}</munderover>"),
                (Some(b), Some(p), false) => format!("<msubsup>{o}{b}{p}</msubsup>"),
                (Some(b), None, true) => format!("<munder>{o}{b}</munder>"),
                (Some(b), None, false) => format!("<msub>{o}{b}</msub>"),
                (None, Some(p), true) => format!("<mover>{o}{p}</mover>"),
                (None, Some(p), false) => format!("<msup>{o}{p}</msup>"),
                (None, None, _) => o,
            };
            format!(r#"<mrow class="{}">{limits}{}</mrow>"#, if *stacked { "ibis-nary-stacked" } else { "ibis-nary" }, node(body))
        }
        Math::Delimited { open, close, sep, items } => {
            format!(r#"<mfenced open="{}" close="{}" separators="{}">{}</mfenced>"#, esc(open), esc(close), esc(sep), items.iter().map(node).collect::<String>())
        }
        Math::Function { name, arg } => format!(r#"<mrow class="ibis-func">{}<mo>&#x2061;</mo>{}</mrow>"#, node(name), node(arg)),
        Math::Mark { base, mark, over } => {
            if *over {
                format!(r#"<mover accent="true">{}<mo>{}</mo></mover>"#, node(base), esc(mark))
            } else {
                format!(r#"<munder accentunder="true">{}<mo>{}</mo></munder>"#, node(base), esc(mark))
            }
        }
        Math::Matrix(rows) => format!("<mtable>{}</mtable>", rows.iter().map(|r| format!("<mtr>{}</mtr>", r.iter().map(|c| format!("<mtd>{}</mtd>", node(c))).collect::<String>())).collect::<String>()),
        Math::EqArray(rows) => format!(r#"<mtable class="ibis-eqarray">{}</mtable>"#, rows.iter().map(|r| format!("<mtr><mtd>{}</mtd></mtr>", node(r))).collect::<String>()),
        Math::Colored { color, body } => format!(r##"<mstyle mathcolor="#{:06X}">{}</mstyle>"##, color.0 & 0xFF_FF_FF, node(body)),
    }
}

/// A MathML `math` element (or any element of a formula) read into a tree, and whether it is on a line of its own (`display="block"`).
pub fn read_mathml(math: Node) -> (Math, bool) {
    let display = math.attribute("display") == Some("block");
    (row(math), display)
}

fn elements<'a, 'i>(n: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(|c| c.is_element() && c.tag_name().name() != "annotation" && c.tag_name().name() != "annotation-xml")
}

/// The children of `n` as one node (one child itself, else a row), as MathML reads an element's inferred row.
fn row(n: Node) -> Math {
    let mut items: Vec<Math> = elements(n).map(read).collect();
    if items.len() == 1 { items.remove(0) } else { Math::Row(items) }
}

fn text(n: Node) -> String {
    n.descendants().filter(|t| t.is_text()).map(|t| t.text().unwrap_or("")).collect::<String>().trim().to_string()
}

// limit-ok: the nesting of the elements is that of a document whose nesting past MAX_ELEMENT_NESTING the reader refused
fn read(n: Node) -> Math {
    let kids: Vec<Node> = elements(n).collect();
    let at = |i: usize| kids.get(i).map(|k| read(*k)).unwrap_or(Math::Row(Vec::new()));
    let class = n.attribute("class").unwrap_or("");
    match n.tag_name().name() {
        "mi" | "mn" | "mo" | "mtext" | "ms" => Math::Text(text(n)),
        "mspace" => Math::Text(" ".into()),
        "semantics" | "mpadded" | "mphantom" | "menclose" | "merror" => kids.first().map(|k| read(*k)).unwrap_or(Math::Row(Vec::new())),
        "mstyle" => match n.attribute("mathcolor").and_then(|c| c.strip_prefix('#')).and_then(|c| u32::from_str_radix(c, 16).ok()) {
            Some(c) => Math::Colored { color: ibis_doc_model::drawing::Rgb(c), body: Box::new(row(n)) },
            None => row(n),
        },
        "mfrac" => {
            let kind = if class == "ibis-linear" {
                FracKind::Linear
            } else if n.attribute("bevelled") == Some("true") {
                FracKind::Skew
            } else if n.attribute("linethickness").is_some_and(|t| t.trim_start_matches(['0', '.']).trim_end_matches(char::is_alphabetic).is_empty()) {
                FracKind::NoBar
            } else {
                FracKind::Bar
            };
            Math::Frac { num: Box::new(at(0)), den: Box::new(at(1)), kind }
        }
        "msub" => Math::Script { base: Box::new(at(0)), sub: Some(Box::new(at(1))), sup: None },
        "msup" => Math::Script { base: Box::new(at(0)), sub: None, sup: Some(Box::new(at(1))) },
        "msubsup" => Math::Script { base: Box::new(at(0)), sub: Some(Box::new(at(1))), sup: Some(Box::new(at(2))) },
        "msqrt" => Math::Radical { degree: None, body: Box::new(row(n)) },
        "mroot" => Math::Radical { degree: Some(Box::new(at(1))), body: Box::new(at(0)) },
        "mover" => Math::Mark { base: Box::new(at(0)), mark: kids.get(1).map(|k| text(*k)).unwrap_or_default(), over: true },
        "munder" => Math::Mark { base: Box::new(at(0)), mark: kids.get(1).map(|k| text(*k)).unwrap_or_default(), over: false },
        "munderover" => Math::Script { base: Box::new(at(0)), sub: Some(Box::new(at(1))), sup: Some(Box::new(at(2))) },
        "mtable" if class == "ibis-eqarray" => Math::EqArray(kids.iter().map(|r| elements(*r).next().map(row).unwrap_or(Math::Row(Vec::new()))).collect()),
        "mtable" => Math::Matrix(kids.iter().map(|r| elements(*r).map(row).collect()).collect()),
        "mfenced" => Math::Delimited {
            open: n.attribute("open").unwrap_or("(").to_string(),
            close: n.attribute("close").unwrap_or(")").to_string(),
            sep: n.attribute("separators").unwrap_or(",").trim().to_string(),
            items: kids.iter().map(|k| read(*k)).collect(),
        },
        "mrow" if class == "ibis-script" => Math::Script { base: Box::new(at(0)), sub: None, sup: None },
        "mrow" if class == "ibis-nary" || class == "ibis-nary-stacked" => {
            let stacked = class == "ibis-nary-stacked";
            let body = Box::new(at(1));
            let Some(l) = kids.first() else { return Math::Row(Vec::new()) };
            let limits: Vec<Node> = elements(*l).collect();
            let part = |i: usize| limits.get(i).map(|k| Box::new(read(*k)));
            let (op, sub, sup) = match l.tag_name().name() {
                "munderover" | "msubsup" => (limits.first().map(|k| text(*k)), part(1), part(2)),
                "munder" | "msub" => (limits.first().map(|k| text(*k)), part(1), None),
                "mover" | "msup" => (limits.first().map(|k| text(*k)), None, part(1)),
                _ => (Some(text(*l)), None, None),
            };
            Math::Nary { op: op.unwrap_or_default(), sub, sup, body, stacked }
        }
        "mrow" if class == "ibis-func" => Math::Function { name: Box::new(at(0)), arg: Box::new(at(2)) },
        "mrow" => Math::Row(kids.iter().map(|k| read(*k)).collect()),
        _ => row(n),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn back(m: &Math, display: bool) -> (Math, bool) {
        let xml = write_mathml(m, display);
        let doc = roxmltree::Document::parse(&xml).unwrap();
        read_mathml(doc.root_element())
    }

    #[test]
    fn every_kind_of_node_reads_back_as_it_was() {
        let t = |s: &str| Box::new(Math::Text(s.into()));
        let all = vec![
            Math::Text("x".into()),
            Math::Text("12.5".into()),
            Math::Text("+".into()),
            Math::Row(vec![Math::Text("a".into()), Math::Text("=".into()), Math::Text("1".into())]),
            Math::Row(vec![Math::Text("a".into())]),
            Math::Frac { num: t("a"), den: t("b"), kind: FracKind::Bar },
            Math::Frac { num: t("a"), den: t("b"), kind: FracKind::NoBar },
            Math::Frac { num: t("a"), den: t("b"), kind: FracKind::Skew },
            Math::Frac { num: t("a"), den: t("b"), kind: FracKind::Linear },
            Math::Script { base: t("x"), sub: Some(t("i")), sup: Some(t("2")) },
            Math::Script { base: t("x"), sub: Some(t("i")), sup: None },
            Math::Script { base: t("x"), sub: None, sup: Some(t("2")) },
            Math::Script { base: t("x"), sub: None, sup: None },
            Math::Radical { degree: None, body: t("y") },
            Math::Radical { degree: Some(t("3")), body: t("y") },
            Math::Nary { op: "∑".into(), sub: Some(t("k")), sup: Some(t("n")), body: t("k"), stacked: true },
            Math::Nary { op: "∫".into(), sub: Some(t("0")), sup: Some(t("1")), body: t("f"), stacked: false },
            Math::Nary { op: "∏".into(), sub: Some(t("k")), sup: None, body: t("k"), stacked: true },
            Math::Nary { op: "∮".into(), sub: None, sup: Some(t("C")), body: t("f"), stacked: false },
            Math::Nary { op: "∑".into(), sub: None, sup: None, body: t("k"), stacked: true },
            Math::Delimited { open: "(".into(), close: "]".into(), sep: "|".into(), items: vec![Math::Text("a".into()), Math::Text("b".into())] },
            Math::Delimited { open: "{".into(), close: "".into(), sep: ",".into(), items: vec![Math::Text("a".into())] },
            Math::Delimited { open: "".into(), close: "".into(), sep: "".into(), items: vec![] },
            Math::Function { name: t("sin"), arg: t("θ") },
            Math::Mark { base: t("v"), mark: "→".into(), over: true },
            Math::Mark { base: t("x"), mark: "_".into(), over: false },
            Math::Matrix(vec![vec![Math::Text("1".into()), Math::Text("0".into())], vec![Math::Text("0".into()), Math::Text("1".into())]]),
            Math::EqArray(vec![Math::Text("x=1".into()), Math::Row(vec![Math::Text("y".into()), Math::Text("=".into()), Math::Text("2".into())])]),
            Math::Colored { color: ibis_doc_model::drawing::Rgb(0xC0_00_00), body: t("z") },
            Math::Text("<&>\"".into()),
        ];
        for (i, m) in all.iter().enumerate() {
            assert_eq!(back(m, i % 2 == 0), (m.clone(), i % 2 == 0), "{}", write_mathml(m, false));
        }
    }

    #[test]
    fn mathml_from_elsewhere_is_read() {
        let xml = r#"<math xmlns="http://www.w3.org/1998/Math/MathML"><semantics><mrow><msup><mi>x</mi><mn>2</mn></msup><mo>+</mo><mfenced><mi>a</mi><mi>b</mi></mfenced></mrow><annotation encoding="StarMath 5.0">x^2 + (a,b)</annotation></semantics></math>"#;
        let doc = roxmltree::Document::parse(xml).unwrap();
        let (m, display) = read_mathml(doc.root_element());
        assert!(!display);
        assert_eq!(
            m,
            Math::Row(vec![
                Math::Script { base: Box::new(Math::Text("x".into())), sub: None, sup: Some(Box::new(Math::Text("2".into()))) },
                Math::Text("+".into()),
                Math::Delimited { open: "(".into(), close: ")".into(), sep: ",".into(), items: vec![Math::Text("a".into()), Math::Text("b".into())] },
            ])
        );
    }
}
