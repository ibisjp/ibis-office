// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! OpenDocument text (`.odt`, ODF 1.2/1.3) read as the `.docx` made from it: the page (size, margins, header and footer), the
//! styles (the document's own named and automatic styles, with their parents), paragraphs, character formatting, tab stops, lists,
//! tables, pictures. Written from the OpenDocument specification (OASIS ODF 1.3, parts 1 and 3), not from any program's code.

use std::collections::HashMap;

use ibis_formats::zip::Archive;
use ibis_formats::Error;
use ibis_ooxml::zip::{EntryMeta, Writer};
use roxmltree::{Document, Node};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const DOC_NS: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" "#,
    r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
    r#"xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" "#,
    r#"xmlns:wps="http://schemas.openxmlformats.org/office/word/2010/wordprocessingShape" "#,
    r#"xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml""#,
);

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The value of the attribute whose local name is `name` (the ODF names are told apart by their element, not by the prefix).
fn attr<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}

fn is(n: Node, name: &str) -> bool {
    n.is_element() && n.tag_name().name() == name
}

/// A length (`2.5cm`, `12pt`, `0.5in`, `10mm`, `16px`, `1pc`) in twips (1/20 pt).
fn twips(s: &str) -> Option<i64> {
    twips_f(s).map(|t| t.round() as i64)
}

/// `twips` without the rounding.
fn twips_f(s: &str) -> Option<f64> {
    let s = s.trim();
    let split = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))?;
    let (n, unit) = s.split_at(split);
    let n: f64 = n.parse().ok()?;
    let per = match unit {
        "in" => 1440.0,
        "cm" => 1440.0 / 2.54,
        "mm" => 1440.0 / 25.4,
        "pt" => 20.0,
        "pc" => 240.0,
        "px" => 15.0,
        _ => return None,
    };
    Some(n * per)
}

fn emu(s: &str) -> Option<i64> {
    twips(s).map(|t| t * 635)
}

type Props = HashMap<String, String>;

fn props_of(style: Node, child: &str) -> Props {
    let mut m = Props::new();
    for c in style.children().filter(|c| is(*c, child)) {
        for a in c.attributes() {
            m.insert(a.name().to_string(), a.value().to_string());
        }
    }
    m
}

#[derive(Clone, Debug, Default)]
struct Tab {
    position: i64,
    kind: String,
    leader: Option<char>,
    exact_leader: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct StyleDef {
    family: String,
    name: String,
    display: String,
    parent: Option<String>,
    para: Props,
    text: Props,
    table: Props,
    cell: Props,
    column: Props,
    /// `style:ruby-properties` of a ruby style.
    ruby: Props,
    row: Props,
    graphic: Props,
    tabs: Vec<Tab>,
    /// An empty `<style:tab-stops/>`: the style drops the tab stops it would inherit.
    tabs_cleared: bool,
    list_style: Option<String>,
    master_page: Option<String>,
    /// The style that Enter starts after this one, whether the style updates itself, and where it comes in the gallery (`ibis:ui-priority`, `ibis:quick`).
    next: Option<String>,
    /// The name the style had in the document it was written from (`ibis:model-name`): the reader's ` (N)` is not added to it again, so that what is read from what was written has the names it had.
    model_name: Option<String>,
    auto_update: bool,
    ui_priority: Option<String>,
    quick: bool,
    /// `style:section-properties` of a section style, and its `style:columns` as `w:cols`.
    section: Props,
    section_cols: Option<String>,
    /// An automatic style (`office:automatic-styles`): Word reads it as direct formatting of the paragraph, not as a style.
    automatic: bool,
    /// A table style's parts (the writer's `ibis:table-part`: the part's name, its cells' fill, its paragraph and text properties) and whether it is the default (`ibis:default-table`).
    table_parts: Vec<(String, Props, Props, Props)>,
    default_table: bool,
}

/// The name of a style without the ` (N)` that the reader adds to it (so that a file written from what was read does not add a second one, and a third on the next round).
fn strip_index(name: &str) -> &str {
    match name.rsplit_once(" (") {
        Some((base, rest)) if rest.strip_suffix(')').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) => base,
        _ => name,
    }
}

fn read_tabs(style: Node) -> Vec<Tab> {
    let mut tabs = Vec::new();
    for pp in style.children().filter(|c| is(*c, "paragraph-properties")) {
        for ts in pp.children().filter(|c| is(*c, "tab-stops")) {
            for t in ts.children().filter(|c| is(*c, "tab-stop")) {
                let Some(position) = attr(t, "position").and_then(twips) else { continue };
                let leader = attr(t, "leader-text").and_then(|s| s.chars().next()).or_else(|| match attr(t, "leader-style") {
                    Some("none") | None => None,
                    Some("dotted") => Some('.'),
                    Some("solid") => Some('_'),
                    Some(_) => Some('-'),
                });
                // The kind and the leader exactly (`ibis:tab`, `ibis:leader`: Word's names), where ODF's are fewer.
                let kind = attr(t, "tab").filter(|k| k.chars().all(|c| c.is_ascii_alphanumeric())).or(attr(t, "type")).unwrap_or("left").to_string();
                let exact_leader = attr(t, "leader").filter(|k| k.chars().all(|c| c.is_ascii_alphanumeric())).map(str::to_string);
                tabs.push(Tab { position, kind, leader, exact_leader });
            }
        }
    }
    tabs
}

fn read_style(n: Node) -> Option<StyleDef> {
    let name = attr(n, "name")?.to_string();
    // What a paragraph or a run in a table with a style specifies itself (the writer's `ibis:own`, K0135 E6): its style says its whole formatting, the table style's parts in it, for Word and
    // LibreOffice to draw; its own formatting is taken from here, so that the table style's is not taken as the paragraph's or the run's own.
    let own = n.children().find(|c| is(*c, "own")).unwrap_or(n);
    Some(StyleDef {
        family: attr(n, "family").unwrap_or("paragraph").to_string(),
        display: attr(n, "display-name").unwrap_or(&name).to_string(),
        name,
        parent: attr(n, "parent-style-name").map(str::to_string),
        para: props_of(own, "paragraph-properties"),
        text: props_of(own, "text-properties"),
        table: props_of(n, "table-properties"),
        cell: props_of(n, "table-cell-properties"),
        column: props_of(n, "table-column-properties"),
        ruby: props_of(n, "ruby-properties"),
        row: props_of(n, "table-row-properties"),
        graphic: props_of(n, "graphic-properties"),
        tabs: read_tabs(own),
        tabs_cleared: own.children().filter(|c| is(*c, "paragraph-properties")).flat_map(|c| c.children()).any(|c| is(c, "tab-stops") && !c.children().any(|t| is(t, "tab-stop"))),
        list_style: attr(n, "list-style-name").map(str::to_string),
        master_page: attr(n, "master-page-name").map(str::to_string),
        next: attr(n, "next-style-name").map(str::to_string),
        model_name: attr(n, "model-name").map(str::to_string),
        auto_update: attr(n, "auto-update") == Some("true"),
        ui_priority: attr(n, "ui-priority").map(str::to_string),
        quick: attr(n, "quick") == Some("true"),
        section: props_of(n, "section-properties"),
        section_cols: n.children().find(|c| is(*c, "section-properties")).and_then(|sp| sp.children().find(|c| is(*c, "columns"))).and_then(|c| {
            let count = attr(c, "column-count").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
            (count > 1).then(|| {
                let sep = if c.children().any(|x| is(x, "column-sep")) { r#" w:sep="1""# } else { "" };
                format!(r#"<w:cols w:num="{count}" w:space="{}"{sep}/>"#, attr(c, "column-gap").and_then(twips).unwrap_or(720))
            })
        }),
        automatic: n.parent().is_some_and(|p| is(p, "automatic-styles")),
        table_parts: n
            .children()
            .filter(|c| is(*c, "table-part"))
            .filter_map(|c| {
                let region = attr(c, "region").filter(|r| ibis_doc_model::TableRegion::from_name(r).is_some())?;
                let fill = attr(c, "background-color").map(|v| Props::from([("background-color".to_string(), v.to_string())])).unwrap_or_default();
                Some((region.to_string(), fill, props_of(c, "paragraph-properties"), props_of(c, "text-properties")))
            })
            .collect(),
        default_table: attr(n, "default-table") == Some("true"),
    })
}

#[derive(Default)]
struct Styles {
    all: Vec<StyleDef>,
    index: HashMap<(String, String), usize>,
    default_para: Option<StyleDef>,
    /// `style:use-optimal-column-width` of the default style of the `table-column` family.
    default_optimal_column: Option<bool>,
    fonts: HashMap<String, String>,
}

impl Styles {
    fn get(&self, family: &str, name: &str) -> Option<&StyleDef> {
        self.index.get(&(family.to_string(), name.to_string())).map(|i| &self.all[*i])
    }
    /// The tab stops a style inherits from its parents (the nearest parent that has any), as `clear` tabs.
    fn inherited_clears(&self, family: &str, parent: Option<&str>) -> Vec<Tab> {
        let mut cur = parent.and_then(|p| self.get(family, p));
        for _ in 0..16 {
            let Some(c) = cur else { return Vec::new() };
            if !c.tabs.is_empty() {
                return c.tabs.iter().map(|t| Tab { kind: "clear".into(), leader: None, ..t.clone() }).collect();
            }
            if c.tabs_cleared {
                return Vec::new();
            }
            cur = c.parent.as_deref().and_then(|p| self.get(family, p));
        }
        Vec::new()
    }
    /// The id of the style named `name`: an automatic style is direct formatting on its named parent (as Word reads it, and as the paragraphs' are), so its id is the nearest
    /// named style's above it, none when it has none (K0135 E7: an automatic style read as a style of its own came back written as a named one, a style more each round).
    fn id(&self, family: &str, name: &str) -> Option<String> {
        let mut i = *self.index.get(&(family.to_string(), name.to_string()))?;
        let mut guard = 0;
        while self.all[i].automatic {
            let parent = self.all[i].parent.as_deref()?;
            i = *self.index.get(&(family.to_string(), parent.to_string()))?;
            guard += 1;
            if guard > 16 {
                return None;
            }
        }
        Some(self.style_id(i))
    }
    /// The run properties of the automatic styles from `name` up to its named parent (the nearest last), as direct formatting of the runs that have it (`id`).
    fn automatic_rpr(&self, family: &str, name: &str) -> String {
        let mut chain = Vec::new();
        let mut cur = self.get(family, name);
        while let Some(c) = cur.filter(|c| c.automatic && chain.len() < 16) {
            chain.push(c);
            cur = c.parent.as_deref().and_then(|p| self.get(family, p));
        }
        if chain.is_empty() {
            return String::new();
        }
        let mut text = Props::new();
        for c in chain.iter().rev() {
            text.extend(c.text.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        rpr(&text, self)
    }
    /// Whether `s` or one of its parents is a heading style (`Heading N`).
    fn is_heading(&self, s: &StyleDef) -> bool {
        let is_heading_name = |n: &str| n.replace("_20_", " ").strip_prefix("Heading ").is_some_and(|n| n.trim().parse::<u32>().is_ok());
        let mut cur = Some(s);
        let mut guard = 0;
        while let Some(c) = cur {
            if is_heading_name(&c.name) || c.parent.as_deref().is_some_and(is_heading_name) {
                return true;
            }
            guard += 1;
            if guard > 16 {
                break;
            }
            cur = c.parent.as_deref().and_then(|p| self.get(&c.family, p));
        }
        false
    }
    /// The list style a paragraph style gets from itself or its parents (`style:list-style-name`).
    fn chain_list_style<'s>(&'s self, s: &'s StyleDef) -> Option<&'s str> {
        let mut cur = Some(s);
        let mut guard = 0;
        while let Some(c) = cur {
            if let Some(l) = &c.list_style {
                return Some(l);
            }
            guard += 1;
            if guard > 16 {
                break;
            }
            cur = c.parent.as_deref().and_then(|p| self.get(&c.family, p));
        }
        None
    }
    /// Whether `s` or one of its parents sets the paragraph property `key`.
    /// The `fo:margin-left` (twips) a style gives its paragraphs, from the nearest style of its chain that sets one. ODF tab stops
    /// (`style:position`) are relative to it; `w:tab w:pos` is measured from the margin of the text area.
    fn chain_margin_left(&self, s: &StyleDef) -> i64 {
        let mut cur = Some(s);
        for _ in 0..16 {
            let Some(c) = cur else { break };
            if let Some(v) = c.para.get("margin-left").and_then(|v| twips(v)) {
                return v;
            }
            cur = c.parent.as_deref().and_then(|p| self.get(&c.family, p));
        }
        0
    }
    fn chain_has_para(&self, s: &StyleDef, key: &str) -> bool {
        let mut cur = Some(s);
        let mut guard = 0;
        while let Some(c) = cur {
            if c.para.contains_key(key) {
                return true;
            }
            guard += 1;
            if guard > 16 {
                break;
            }
            cur = c.parent.as_deref().and_then(|p| self.get(&c.family, p));
        }
        false
    }
    /// The id of style `i`: the built-in `HeadingN` for the style named `Heading N` (ODF writes the space as `_20_`); the style's own name for a style ibisOffice wrote (it has
    /// `ibis:model-name`: the name is the id it had, `odt_write::style_name`), so that what is read from what was written is written again the same (K0135 E7); else `S<i>`.
    fn style_id(&self, i: usize) -> String {
        let s = &self.all[i];
        // ODF's `Standard` is the document's default paragraph style: Word's Normal (what the writer writes Normal as; read as a style of its own it came back as `S0`
        // beside an empty Normal, and `S0` was then another style's id, K0135 E7).
        if s.family == "paragraph" && s.name == "Standard" && !s.automatic {
            return "Normal".to_string();
        }
        if s.family == "paragraph" {
            let name = s.name.replace("_20_", " ");
            // Word's built-in headings are nine (`Heading1` .. `Heading9`); 7 to 9 had `S<i>`, a number that moves with the styles before them (K0135 E7).
            if let Some(n) = name.strip_prefix("Heading ").and_then(|n| n.trim().parse::<u32>().ok()).filter(|n| (1..=9).contains(n)) {
                return format!("Heading{n}");
            }
        }
        let own = s.model_name.is_some()
            && !s.name.is_empty()
            && s.name != "Normal"
            && !s.name.starts_with("Heading")
            && s.name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
            && !self.all.iter().enumerate().any(|(j, o)| j != i && o.name == s.name && matches!(o.family.as_str(), "paragraph" | "text"));
        if own { s.name.clone() } else { format!("S{i}") }
    }
    fn add(&mut self, s: StyleDef) {
        self.index.insert((s.family.clone(), s.name.clone()), self.all.len());
        self.all.push(s);
    }
    /// The graphic properties of a graphic style with those of its parents under them.
    fn graphic(&self, name: &str) -> Props {
        let mut chain = Vec::new();
        let mut cur = self.get("graphic", name);
        while let Some(c) = cur {
            chain.push(c);
            if chain.len() > 16 {
                break;
            }
            cur = c.parent.as_deref().and_then(|p| self.get("graphic", p));
        }
        let mut out = Props::new();
        for c in chain.iter().rev() {
            for (k, v) in &c.graphic {
                out.insert(k.clone(), v.clone());
            }
        }
        out
    }
    /// `style:writing-mode` of a graphic style (its `style:paragraph-properties`), looked up through the parents.
    fn graphic_writing_mode(&self, name: &str) -> Option<String> {
        let mut cur = self.get("graphic", name);
        for _ in 0..16 {
            let c = cur?;
            if let Some(v) = c.para.get("writing-mode") {
                return Some(v.clone());
            }
            cur = c.parent.as_deref().and_then(|p| self.get("graphic", p));
        }
        None
    }
    fn font(&self, name: &str) -> String {
        self.fonts.get(name).cloned().unwrap_or_else(|| name.to_string())
    }
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('\'').trim_matches('"').to_string()
}

fn load_styles(docs: &[&Document]) -> Styles {
    let mut st = Styles::default();
    for doc in docs {
        for decl in doc.descendants().filter(|n| is(*n, "font-face")) {
            if let Some(name) = attr(decl, "name") {
                let family = attr(decl, "font-family").map(unquote).unwrap_or_else(|| name.to_string());
                st.fonts.insert(name.to_string(), family);
            }
        }
    }
    for doc in docs {
        for n in doc.descendants() {
            if is(n, "default-style") && attr(n, "family") == Some("paragraph") && st.default_para.is_none() {
                st.default_para = Some(StyleDef {
                    family: "paragraph".into(),
                    para: props_of(n, "paragraph-properties"),
                    text: props_of(n, "text-properties"),
                    tabs: read_tabs(n),
                    ..Default::default()
                });
            }
            if is(n, "default-style") && attr(n, "family") == Some("table-column") && st.default_optimal_column.is_none() {
                st.default_optimal_column = props_of(n, "table-column-properties").get("use-optimal-column-width").map(|v| v == "true");
            }
            if is(n, "style") && n.parent().is_some_and(|p| is(p, "styles") || is(p, "automatic-styles")) {
                if let Some(s) = read_style(n) {
                    st.add(s);
                }
            }
        }
    }
    st
}

/// A border (`0.5pt solid #000000`) as the attributes of a `w:top`-like element.
fn border_attrs(v: &str) -> Option<String> {
    let v = v.trim();
    if v.is_empty() || v == "none" || v == "hidden" {
        return None;
    }
    let mut width = 0.75_f64;
    let mut style = "single";
    let mut color = "auto".to_string();
    for part in v.split_whitespace() {
        if let Some(t) = twips(part) {
            width = t as f64 / 20.0;
        } else if part.starts_with('#') && part.len() == 7 {
            color = part[1..].to_uppercase();
        } else {
            style = match part {
                "double" => "double",
                "dotted" => "dotted",
                "dashed" => "dashed",
                "groove" | "ridge" | "inset" | "outset" => "single",
                _ => "single",
            };
        }
    }
    let sz = if style == "double" {
        // `fo:border` of a double line is the whole width (two lines and the gap, Word writes 3 x the line). Word reads it as the line
        // width `w:sz` of one of its double-line presets (2, 4, 6, 12, 18, 24 = 1/4, 1/2, 3/4, 1 1/2, 2 1/4, 3 pt): measured with -SaveAs todocx
        // on 50 whole widths (0.75 to 20 pt, three equal lines): 0.75-1.15pt gives 2, 1.2-1.92 gives 4, 1.93-3.4 gives 6, 3.45-5.5 gives 12,
        // 5.75-7.5 gives 18, 8 and more gives 24, that is the nearest preset to width/3 (the switch points lie within 0.2/8 pt of the middles).
        let line = width * 8.0 / 3.0;
        [2_i64, 4, 6, 12, 18, 24].windows(2).find(|w| line <= (w[0] + w[1]) as f64 / 2.0).map_or(24, |w| w[0])
    } else {
        // A single line is one of the presets 1/4, 1/2, 3/4, 1, 1 1/2, 2 1/4, 3, 4 1/2, 6 pt (2, 4, 6, 8, 12, 18, 24, 36, 48 in 1/8 pt; 0.1 of 1/8 pt for the ODF value rounded to 4 digits of an inch): measured with
        // -SaveAs todocx on 160 cell borders (0.2 to 8 pt in steps of 0.05) and 52 paragraph borders (0.2 to 30 pt): the nearest preset, a
        // tie (0.375, 0.625, 0.875, 1.25, 1.875, 2.625, 3.75, 5.25 pt) going to the larger one; more than 6 pt is 6 pt.
        let eighths = width * 8.0;
        let presets = [2_i64, 4, 6, 8, 12, 18, 24, 36, 48];
        presets.windows(2).find(|w| eighths < (w[0] + w[1]) as f64 / 2.0 - 0.1).map_or(48, |w| w[0])
    };
    Some(format!(r#"w:val="{style}" w:sz="{sz}" w:space="0" w:color="{color}""#))
}

/// A preferred width as `ibis:tbl-w` and `ibis:tc-w` have it ("auto 0", "nil 0", "dxa <twips>", "pct <fiftieths of a percent>"): `w:type` and `w:w`.
fn preferred_width(v: &str) -> Option<(&'static str, i64)> {
    let (kind, w) = v.split_once(' ')?;
    let w = w.parse::<i64>().ok()?;
    Some((
        match kind {
            "auto" => "auto",
            "nil" => "nil",
            "dxa" => "dxa",
            "pct" => "pct",
            _ => return None,
        },
        w,
    ))
}

/// A border exactly as the document had it (`ibis:w-border-<side>` and the like: the `ST_Border` name, the width, the distance in points, the colour) as the attributes of a `w:` border.
fn exact_border(v: &str) -> Option<String> {
    let f: Vec<&str> = v.split_whitespace().collect();
    match f[..] {
        [val, sz, space, color] if val.chars().all(|c| c.is_ascii_alphanumeric()) && [sz, space].iter().all(|n| n.parse::<i64>().is_ok()) && color.len() == 6 && color.chars().all(|c| c.is_ascii_hexdigit()) => {
            Some(format!(r#"w:val="{val}" w:sz="{sz}" w:space="{space}" w:color="{color}""#))
        }
        _ => None,
    }
}

/// The four borders of `props` (`border`, then `border-top` and so on) as `w:top`/`w:left`/`w:bottom`/`w:right` elements in `tag`.
fn borders(props: &Props, tag: &str) -> String {
    let all = props.get("border");
    let mut out = String::new();
    for (side, w) in [("top", "top"), ("left", "left"), ("bottom", "bottom"), ("right", "right")] {
        // The line exactly as the document had it (`ibis:w-border-<side>`: the `ST_Border` name, the width, the distance in points, the colour), which ODF's four kinds of line cannot say.
        if let Some(a) = props.get(&format!("w-border-{side}")).and_then(|v| exact_border(v)) {
            out.push_str(&format!("<w:{w} {a}/>"));
            continue;
        }
        let v = props.get(&format!("border-{side}")).or(all);
        // A cell's side that says it has none has none (`nil`), whatever the table's border is there.
        if tag == "tcBorders" && v.is_some_and(|v| v.trim() == "none") {
            out.push_str(&format!(r#"<w:{w} w:val="nil"/>"#));
            continue;
        }
        if let Some(mut a) = v.and_then(|v| border_attrs(v)) {
            // A paragraph border's distance from the text is the padding of that side (`w:space` in points, at most 31: Word reads
            // `fo:padding` 0.4305in as 31 and writes it back so; measured with -SaveAs todocx on a border of width 0).
            if tag == "pBdr" {
                let pad = props.get(&format!("padding-{side}")).or_else(|| props.get("padding")).and_then(|v| twips_f(v)).unwrap_or(0.0);
                let space = (pad / 20.0).round().clamp(0.0, 31.0) as i64;
                a = a.replace(r#"w:space="0""#, &format!(r#"w:space="{space}""#));
            }
            out.push_str(&format!("<w:{w} {a}/>"));
        }
    }
    // The line between paragraphs boxed alike, kept in `ibis:w-border-between` as ODF has no name for it (#400); after the sides, as `w:pBdr` has it.
    if tag == "pBdr"
        && let Some(a) = props.get("w-border-between").and_then(|v| exact_border(v))
    {
        out.push_str(&format!("<w:between {a}/>"));
    }
    if out.is_empty() { String::new() } else { format!("<w:{tag}>{out}</w:{tag}>") }
}

/// `w:shd` of `fo:background-color`, with the pattern over it (`ibis:shd-pattern`: Word's name of the pattern and its colour).
fn shade(props: &Props) -> String {
    match props.get("background-color").map(String::as_str) {
        Some(c) if c.starts_with('#') && c.len() == 7 => {
            let fill = c[1..].to_uppercase();
            let pattern = props.get("shd-pattern").and_then(|v| v.split_once(' ')).filter(|(n, c)| n.chars().all(|x| x.is_ascii_alphanumeric()) && c.len() == 6 && c.chars().all(|x| x.is_ascii_hexdigit()));
            match pattern {
                Some((name, color)) => format!(r#"<w:shd w:val="{name}" w:color="{}" w:fill="{fill}"/>"#, color.to_uppercase()),
                None => format!(r#"<w:shd w:val="clear" w:color="auto" w:fill="{fill}"/>"#),
            }
        }
        _ => String::new(),
    }
}

/// The run properties of `text-properties`, in the order of the schema.
fn rpr(text: &Props, styles: &Styles) -> String {
    let mut out = String::new();
    let font = |key: &str| text.get(key).map(|n| styles.font(n));
    let ascii = font("font-name").or_else(|| text.get("font-family").map(|s| unquote(s)));
    let east = font("font-name-asian").or_else(|| text.get("font-family-asian").map(|s| unquote(s)));
    let cs = font("font-name-complex").or_else(|| text.get("font-family-complex").map(|s| unquote(s)));
    let hint = text.get("east-asia-hint").is_some_and(|v| v == "true");
    let themes: String = [("font-theme", "asciiTheme"), ("east-asian-font-theme", "eastAsiaTheme"), ("h-ansi-font-theme", "hAnsiTheme"), ("cs-font-theme", "cstheme")]
        .iter()
        .filter_map(|(k, a)| text.get(*k).map(|v| format!(r#" w:{a}="{}""#, esc(v))))
        .collect();
    if ascii.is_some() || east.is_some() || cs.is_some() || hint || !themes.is_empty() {
        let mut f = String::from("<w:rFonts");
        f.push_str(&themes);
        if hint {
            f.push_str(r#" w:hint="eastAsia""#);
        }
        if let Some(a) = &ascii {
            f.push_str(&format!(r#" w:ascii="{0}" w:hAnsi="{0}""#, esc(a)));
        }
        if let Some(e) = &east {
            f.push_str(&format!(r#" w:eastAsia="{}""#, esc(e)));
        }
        if let Some(c) = &cs {
            f.push_str(&format!(r#" w:cs="{}""#, esc(c)));
        }
        f.push_str("/>");
        out.push_str(&f);
    }
    match text.get("font-weight").map(String::as_str) {
        Some("bold") => out.push_str("<w:b/>"),
        Some("normal") => out.push_str(r#"<w:b w:val="0"/>"#),
        _ => {}
    }
    match text.get("font-weight-complex").map(String::as_str) {
        Some("bold") => out.push_str("<w:bCs/>"),
        Some("normal") => out.push_str(r#"<w:bCs w:val="0"/>"#),
        _ => {}
    }
    match text.get("font-style").map(String::as_str) {
        Some("italic") | Some("oblique") => out.push_str("<w:i/>"),
        Some("normal") => out.push_str(r#"<w:i w:val="0"/>"#),
        _ => {}
    }
    match text.get("font-style-complex").map(String::as_str) {
        Some("italic") | Some("oblique") => out.push_str("<w:iCs/>"),
        Some("normal") => out.push_str(r#"<w:iCs w:val="0"/>"#),
        _ => {}
    }
    match text.get("rtl").map(String::as_str) {
        Some("true") => out.push_str("<w:rtl/>"),
        Some("false") => out.push_str(r#"<w:rtl w:val="0"/>"#),
        _ => {}
    }
    match text.get("complex-script").map(String::as_str) {
        Some("true") => out.push_str("<w:cs/>"),
        Some("false") => out.push_str(r#"<w:cs w:val="0"/>"#),
        _ => {}
    }
    match text.get("text-transform").map(String::as_str) {
        Some("uppercase") => out.push_str("<w:caps/>"),
        _ => {}
    }
    if text.get("font-variant").map(String::as_str) == Some("small-caps") {
        out.push_str("<w:smallCaps/>");
    }
    match text.get("text-line-through-style").map(String::as_str) {
        Some("none") => out.push_str(r#"<w:strike w:val="0"/>"#),
        Some(_) => out.push_str(if text.get("text-line-through-type").map(String::as_str) == Some("double") { "<w:dstrike/>" } else { "<w:strike/>" }),
        None => {}
    }
    if text.get("display").map(String::as_str) == Some("none") {
        out.push_str("<w:vanish/>");
    }
    if text.get("use-window-font-color").map(String::as_str) == Some("true") {
        // ODF 1.2 §20.385: style:use-window-font-color="true" overrides fo:color and maps to Word's automatic text colour (#473).
        out.push_str(r#"<w:color w:val="auto"/>"#);
    } else if let Some(c) = text.get("color").map(String::as_str).filter(|c| c.starts_with('#') && c.len() == 7) {
        // A colour the theme gave (`ibis:theme-color` "name|tint|shade"): the theme's name goes with it.
        let theme = text.get("theme-color").map(|t| {
            let mut it = t.split('|');
            let (name, tint, shade) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
            format!(r#" w:themeColor="{}"{}{}"#, esc(name), if tint.is_empty() { String::new() } else { format!(r#" w:themeTint="{}""#, esc(tint)) }, if shade.is_empty() { String::new() } else { format!(r#" w:themeShade="{}""#, esc(shade)) })
        });
        out.push_str(&format!(r#"<w:color w:val="{}"{}/>"#, c[1..].to_uppercase(), theme.unwrap_or_default()));
    }
    // `fo:letter-spacing="normal"` is `w:spacing w:val="0"`: Word writes it on the runs (and paragraph marks) that say it, over a style that spaces.
    if let Some(sp) = text.get("letter-spacing").and_then(|s| if s.trim() == "normal" { Some(0) } else { twips(s) }) {
        out.push_str(&format!(r#"<w:spacing w:val="{sp}"/>"#));
    }
    if let Some(p) = text.get("text-scale").and_then(|s| s.trim_end_matches('%').parse::<i64>().ok()) {
        out.push_str(&format!(r#"<w:w w:val="{p}"/>"#));
    }
    // `style:letter-kerning` is `w:kern`: Word writes 3 for true and 0 for false (measured with todocx on the default style set to true,
    // to false and without the attribute: true and absent both give `w:kern 3` in the docDefaults, false gives none; a run or a style that says
    // false under a default of true gets `w:kern 0`).
    let kern_n = text.get("kern").and_then(|k| k.parse::<u32>().ok());
    if let Some(k) = kern_n {
        out.push_str(&format!(r#"<w:kern w:val="{k}"/>"#));
    }
    match text.get("letter-kerning").map(String::as_str).filter(|_| kern_n.is_none()) {
        Some("true") => out.push_str(r#"<w:kern w:val="3"/>"#),
        Some("false") => out.push_str(r#"<w:kern w:val="0"/>"#),
        _ => {}
    }
    if let Some(sz) = text.get("font-size").and_then(|s| s.strip_suffix("pt")).and_then(|s| s.parse::<f64>().ok()) {
        let half = (sz * 2.0).round() as i64;
        out.push_str(&format!(r#"<w:sz w:val="{half}"/>"#));
    }
    if let Some(sz) = text.get("font-size-complex").and_then(|s| s.strip_suffix("pt")).and_then(|s| s.parse::<f64>().ok()) {
        out.push_str(&format!(r#"<w:szCs w:val="{}"/>"#, (sz * 2.0).round() as i64));
    } else if let Some(sz) = text.get("font-size").and_then(|s| s.strip_suffix("pt")).and_then(|s| s.parse::<f64>().ok()) {
        out.push_str(&format!(r#"<w:szCs w:val="{}"/>"#, (sz * 2.0).round() as i64));
    }
    let word = |k: &str| text.get(k).filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric())).map(String::as_str);
    let hex6 = |v: &str| (v.len() == 6 && v.chars().all(|c| c.is_ascii_hexdigit())).then(|| v.to_uppercase());
    match text.get("text-underline-style").map(String::as_str) {
        Some("none") => out.push_str(r#"<w:u w:val="none"/>"#),
        Some(s) => {
            // The underline exactly (`ibis:underline`, Word's name), else what ODF's style, type and width say.
            let bold = text.get("text-underline-width").map(String::as_str) == Some("bold");
            let double = text.get("text-underline-type").map(String::as_str) == Some("double");
            let val = word("underline").unwrap_or(match (s, double, bold) {
                ("wave", true, _) => "wavyDouble",
                (_, true, _) => "double",
                ("solid", _, true) => "thick",
                ("dotted", _, false) => "dotted",
                ("dotted", _, true) => "dottedHeavy",
                ("dash", _, false) => "dash",
                ("dash", _, true) => "dashedHeavy",
                ("long-dash", _, false) => "dashLong",
                ("long-dash", _, true) => "dashLongHeavy",
                ("dot-dash", _, false) => "dotDash",
                ("dot-dash", _, true) => "dashDotHeavy",
                ("dot-dot-dash", _, false) => "dotDotDash",
                ("dot-dot-dash", _, true) => "dashDotDotHeavy",
                ("wave", _, false) => "wave",
                ("wave", _, true) => "wavyHeavy",
                _ if text.get("text-underline-mode").map(String::as_str) == Some("skip-white-space") => "words",
                _ => "single",
            });
            let color = text.get("text-underline-color").and_then(|c| c.strip_prefix('#')).and_then(hex6).map(|c| format!(r#" w:color="{c}""#)).unwrap_or_default();
            out.push_str(&format!(r#"<w:u w:val="{val}"{color}/>"#));
        }
        None => {}
    }
    // The run's border (its line exactly in `ibis:w-border-top`, as a paragraph's).
    if text.get("border").map(String::as_str) == Some("none") {
        out.push_str(r#"<w:bdr w:val="nil"/>"#);
    } else {
        let b = borders(text, "bdr");
        if let Some(top) = b.split("<w:top ").nth(1).and_then(|t| t.split("/>").next()) {
            out.push_str(&format!("<w:bdr {top}/>"));
        }
    }
    if let Some(bg) = text.get("background-color") {
        if bg.starts_with('#') && bg.len() == 7 {
            // A pattern over the shading (`ibis:shd-pattern`: Word's name of the pattern and its colour).
            let pattern = text.get("shd-pattern").and_then(|v| v.split_once(' ')).filter(|(n, _)| n.chars().all(|c| c.is_ascii_alphanumeric())).and_then(|(n, c)| hex6(c).map(|c| (n.to_string(), c)));
            match pattern {
                Some((name, color)) => out.push_str(&format!(r#"<w:shd w:val="{name}" w:color="{color}" w:fill="{}"/>"#, bg[1..].to_uppercase())),
                None => out.push_str(&format!(r#"<w:shd w:val="clear" w:color="auto" w:fill="{}"/>"#, bg[1..].to_uppercase())),
            }
        }
    }
    if let Some((width, id)) = text.get("fit-text").and_then(|v| v.split_once(' ')).filter(|(w, i)| w.parse::<u32>().is_ok() && i.parse::<u32>().is_ok()) {
        out.push_str(&format!(r#"<w:fitText w:val="{width}" w:id="{id}"/>"#));
    }
    if let Some(pos) = text.get("text-position") {
        let first = pos.split_whitespace().next().unwrap_or("");
        if raise_percent(pos).is_some() {
            // A raise or lowering by a percentage of the font size at the size of the text: `w:position`, written on the run (the size comes from the paragraph).
        } else if first.starts_with("super") || first.starts_with('+') && first != "+0%" {
            out.push_str(r#"<w:vertAlign w:val="superscript"/>"#);
        } else if first.starts_with("sub") || first.starts_with('-') {
            out.push_str(r#"<w:vertAlign w:val="subscript"/>"#);
        }
    }
    if let Some(r) = text.get("raise").and_then(|v| v.parse::<i32>().ok()) {
        out.push_str(&format!(r#"<w:position w:val="{r}"/>"#));
    }
    let flag = |k: &str, tag: &str, out: &mut String| match text.get(k).map(String::as_str) {
        Some("true") => out.push_str(&format!("<w:{tag}/>")),
        Some("false") | Some("none") => out.push_str(&format!(r#"<w:{tag} w:val="0"/>"#)),
        _ => {}
    };
    flag("spec-vanish", "specVanish", &mut out);
    flag("web-hidden", "webHidden", &mut out);
    flag("text-outline", "outline", &mut out);
    match text.get("text-shadow").map(String::as_str) {
        Some("none") => out.push_str(r#"<w:shadow w:val="0"/>"#),
        Some(_) => out.push_str("<w:shadow/>"),
        None => {}
    }
    match text.get("font-relief").map(String::as_str) {
        Some("embossed") => out.push_str("<w:emboss/>"),
        Some("engraved") => out.push_str("<w:imprint/>"),
        Some("none") => out.push_str(r#"<w:emboss w:val="0"/><w:imprint w:val="0"/>"#),
        _ => {}
    }
    flag("no-proof", "noProof", &mut out);
    // The emphasis marks (`style:text-emphasize`: ODF's mark and where it stands).
    if let Some(e) = text.get("text-emphasize") {
        let v = match e.as_str() {
            "none" => Some("none"),
            "dot above" | "dot" => Some("dot"),
            "accent above" | "accent" => Some("comma"),
            "circle above" | "circle" => Some("circle"),
            "dot below" => Some("underDot"),
            _ => None,
        };
        if let Some(v) = v {
            out.push_str(&format!(r#"<w:em w:val="{v}"/>"#));
        }
    }
    // The languages (the RFC tag when it is there, else language and country).
    let tag_of = |rfc: &str, lang: &str, country: &str| -> Option<String> {
        let ok = |v: &str| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        if let Some(t) = text.get(rfc).filter(|t| ok(t)) {
            return Some(t.clone());
        }
        let l = text.get(lang).filter(|l| ok(l) && l.as_str() != "none" && l.as_str() != "zxx")?;
        Some(match text.get(country).filter(|c| ok(c) && c.as_str() != "none") {
            Some(c) => format!("{l}-{c}"),
            None => l.clone(),
        })
    };
    let langs = [("val", tag_of("rfc-language-tag", "language", "country")), ("eastAsia", tag_of("rfc-language-tag-asian", "language-asian", "country-asian")), ("bidi", tag_of("rfc-language-tag-complex", "language-complex", "country-complex"))];
    let lang: String = langs.iter().filter_map(|(a, v)| v.as_ref().map(|v| format!(r#" w:{a}="{v}""#))).collect();
    if !lang.is_empty() {
        out.push_str(&format!("<w:lang{lang}/>"));
    }
    // Two lines in one and horizontal in vertical text are one `w:eastAsianLayout`.
    let combine = combine_xml(text);
    let tcy = text.get("tate-chu-yoko").map(|v| (v.starts_with("true"), v.ends_with(" fit")));
    match (combine.is_empty(), tcy) {
        (true, None) => {}
        (_, None) => out.push_str(&combine),
        (empty, Some((on, fit))) => {
            let vert = if on { format!(r#" w:vert="1"{}"#, if fit { r#" w:vertCompress="1""# } else { "" }) } else { String::from(r#" w:vert="0""#) };
            if empty {
                out.push_str(&format!(r#"<w:eastAsianLayout w:id="1"{vert}/>"#));
            } else {
                out.push_str(&combine.replacen("/>", &format!("{vert}/>"), 1));
            }
        }
    }
    // Word 2010's text effects (`ibis:text-effects`), as the `w14:` elements Word has them in (before the OpenType features, as `CT_RPr` orders them).
    if let Some(v) = text.get("text-effects") {
        out.push_str(&text_effects_xml(v));
    }
    // OpenType features (Word 2010's `w14:` elements).
    for (k, tag) in [("ligatures", "ligatures"), ("num-form", "numForm"), ("num-spacing", "numSpacing")] {
        if let Some(v) = word(k) {
            out.push_str(&format!(r#"<w14:{tag} w14:val="{v}"/>"#));
        }
    }
    match text.get("contextual-alternates").map(String::as_str) {
        Some("true") => out.push_str("<w14:cntxtAlts/>"),
        Some("false") => out.push_str(r#"<w14:cntxtAlts w14:val="0"/>"#),
        _ => {}
    }
    out
}

/// The `w14:` elements of a run's text effects as `ibis:text-effects` has them (`text_effects_value` of the writer): glow, shadow, reflection, outline, fill and bevel, in
/// `CT_RPr`'s order. What is not a number or a name is left out.
fn text_effects_xml(value: &str) -> String {
    let mut items: HashMap<&str, Vec<&str>> = HashMap::new();
    for item in value.split(';') {
        let mut words = item.split_whitespace();
        if let Some(name) = words.next() {
            items.insert(name, words.collect());
        }
    }
    let num = |v: &str| v.parse::<i64>().ok();
    let rgb = |v: &str| (v.len() == 6 && v.chars().all(|c| c.is_ascii_hexdigit())).then(|| v.to_uppercase());
    let colour = |hex: &str, alpha: Option<&str>| -> Option<String> {
        let hex = rgb(hex)?;
        let alpha = match alpha.and_then(|a| a.parse::<u8>().ok()) {
            Some(a) if a != 255 => format!(r#"<w14:alpha w14:val="{}"/>"#, ibis_doc_model::Alpha::from_u8(a).ooxml()),
            _ => String::new(),
        };
        Some(format!(r#"<w14:srgbClr w14:val="{hex}">{alpha}</w14:srgbClr>"#))
    };
    let gradient = |words: &[&str], path: bool| -> Option<String> {
        let (angle, stops) = words.split_first()?;
        let angle = num(angle)?;
        let mut list = String::new();
        for stop in stops {
            let (pos, hex) = stop.split_once(':')?;
            list.push_str(&format!(r#"<w14:gs w14:pos="{}">{}</w14:gs>"#, num(pos)?, colour(hex, None)?));
        }
        let shade = if path { r#"<w14:path w14:path="circle"/>"#.to_string() } else { format!(r#"<w14:lin w14:ang="{angle}" w14:scaled="0"/>"#) };
        Some(format!("<w14:gradFill><w14:gsLst>{list}</w14:gsLst>{shade}</w14:gradFill>"))
    };
    fn name(v: &str) -> Option<&str> {
        (!v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric())).then_some(v)
    }
    let mut out = String::new();
    if let Some(w) = items.get("glow")
        && let [radius, hex, alpha] = w[..]
        && let (Some(radius), Some(c)) = (num(radius), colour(hex, Some(alpha)))
    {
        out.push_str(&format!(r#"<w14:glow w14:rad="{radius}">{c}</w14:glow>"#));
    }
    if let Some(w) = items.get("shadow")
        && let [blur, dist, dir, hex, alpha, sx, sy, kx, ky, align] = w[..]
        && let (Some(blur), Some(dist), Some(dir), Some(c), Some(sx), Some(sy), Some(kx), Some(ky), Some(align)) = (num(blur), num(dist), num(dir), colour(hex, Some(alpha)), num(sx), num(sy), num(kx), num(ky), name(align))
    {
        out.push_str(&format!(r#"<w14:shadow w14:blurRad="{blur}" w14:dist="{dist}" w14:dir="{dir}" w14:sx="{sx}" w14:sy="{sy}" w14:kx="{kx}" w14:ky="{ky}" w14:algn="{align}">{c}</w14:shadow>"#));
    }
    if let Some(w) = items.get("reflection")
        && w.len() == 13
        && let Some(n) = w[..12].iter().map(|v| num(v)).collect::<Option<Vec<i64>>>()
        && let Some(align) = name(w[12])
    {
        out.push_str(&format!(
            r#"<w14:reflection w14:blurRad="{}" w14:stA="{}" w14:endA="{}" w14:stPos="{}" w14:endPos="{}" w14:dist="{}" w14:dir="{}" w14:fadeDir="{}" w14:sx="{}" w14:sy="{}" w14:kx="{}" w14:ky="{}" w14:algn="{align}"/>"#,
            n[0], n[1], n[2], n[3], n[4], n[5], n[6], n[7], n[8], n[9], n[10], n[11]
        ));
    }
    let outline = items.get("outline").and_then(|w| match w[..] {
        [width, hex] => Some((num(width)?, colour(hex, None)?)),
        _ => None,
    });
    let outline_gradient = items.get("outline-gradient").and_then(|w| gradient(w, false));
    let dash = items.get("outline-dash").and_then(|w| w.first().copied()).and_then(name);
    if outline.is_some() || outline_gradient.is_some() || dash.is_some() {
        let width = outline.as_ref().map_or(9525, |o| o.0);
        let solid = outline.map(|o| format!("<w14:solidFill>{}</w14:solidFill>", o.1)).unwrap_or_default();
        let dash = dash.map(|d| format!(r#"<w14:prstDash w14:val="{d}"/>"#)).unwrap_or_default();
        out.push_str(&format!(r#"<w14:textOutline w14:w="{width}" w14:cap="flat" w14:cmpd="sng" w14:algn="ctr">{solid}{}{dash}</w14:textOutline>"#, outline_gradient.unwrap_or_default()));
    }
    let path = items.contains_key("gradient-path");
    let mut fill = String::new();
    if items.contains_key("no-fill") {
        fill.push_str("<w14:noFill/>");
    }
    if let Some(w) = items.get("solid-fill")
        && let [hex, alpha] = w[..]
        && let Some(c) = colour(hex, Some(alpha))
    {
        fill.push_str(&format!("<w14:solidFill>{c}</w14:solidFill>"));
    }
    match items.get("gradient").and_then(|w| gradient(w, path)) {
        Some(g) => fill.push_str(&g),
        None if path => fill.push_str(r#"<w14:gradFill><w14:path w14:path="circle"/></w14:gradFill>"#),
        None => {}
    }
    if !fill.is_empty() {
        out.push_str(&format!("<w14:textFill>{fill}</w14:textFill>"));
    }
    if let Some(w) = items.get("bevel")
        && let [preset, width, height] = w[..]
        && let (Some(preset), Some(width), Some(height)) = (name(preset), num(width), num(height))
    {
        out.push_str(&format!(r#"<w14:props3d w14:extrusionH="0" w14:contourW="0" w14:prstMaterial="none"><w14:bevelT w14:w="{width}" w14:h="{height}" w14:prst="{preset}"/></w14:props3d>"#));
    }
    out
}

/// `style:text-combine="lines"` (two lines in one) is `w:eastAsianLayout w:combine` with the bracket pair named by
/// `style:text-combine-start-char` (measured with -SaveAs todocx: "(" ")" is `w:combineBrackets="round"`; the .docx has it in the run's
/// own properties, which is where the renderer reads it).
fn combine_xml(text: &Props) -> String {
    if text.get("text-combine").map(String::as_str) != Some("lines") {
        return String::new();
    }
    let brackets = match text.get("text-combine-start-char").map(String::as_str) {
        Some("(") => r#" w:combineBrackets="round""#,
        Some("[") => r#" w:combineBrackets="square""#,
        Some("<") => r#" w:combineBrackets="angle""#,
        Some("{") => r#" w:combineBrackets="curly""#,
        _ => "",
    };
    format!(r#"<w:eastAsianLayout w:id="1" w:combine="1"{brackets}/>"#)
}

/// The paragraph properties of `paragraph-properties` (and the tab stops), in the order of the schema. `lists` leaves out the
/// indents (the list level's own apply).
fn ppr(para: &Props, tabs: &[Tab], lists: bool, tab_origin: i64) -> String {
    let mut out = String::new();
    if para.get("keep-with-next").map(String::as_str) == Some("always") {
        out.push_str("<w:keepNext/>");
    }
    if para.get("keep-together").map(String::as_str) == Some("always") {
        out.push_str("<w:keepLines/>");
    }
    if para.get("break-before").map(String::as_str) == Some("page") {
        out.push_str("<w:pageBreakBefore/>");
    }
    // The frame or drop cap of the paragraph (`ibis:frame-pr`, the attributes of `w:framePr`).
    if let Some(fp) = para.get("frame-pr") {
        let mut e = String::from("<w:framePr");
        for kv in fp.split_whitespace() {
            if let Some((k, v)) = kv.split_once('=') {
                if k != "w:framed" {
                    e.push_str(&format!(r#" {k}="{}""#, esc(v)));
                }
            }
        }
        e.push_str("/>");
        out.push_str(&e);
    }
    if let Some(w) = para.get("widows").and_then(|s| s.parse::<i64>().ok()) {
        out.push_str(if w > 0 { "<w:widowControl/>" } else { r#"<w:widowControl w:val="0"/>"# });
    }
    out.push_str(&borders(para, "pBdr"));
    out.push_str(&shade(para));
    if !tabs.is_empty() {
        out.push_str("<w:tabs>");
        for t in tabs {
            let val = match t.kind.as_str() {
                "center" => "center",
                "right" => "right",
                "char" => "decimal",
                "clear" => "clear",
                "bar" => "bar",
                "num" => "num",
                _ => "left",
            };
            let leader = match (&t.exact_leader, t.leader) {
                (Some(l), _) => format!(r#" w:leader="{l}""#),
                (None, Some('.')) => String::from(r#" w:leader="dot""#),
                (None, Some('_')) => String::from(r#" w:leader="underscore""#),
                (None, Some('-')) => String::from(r#" w:leader="hyphen""#),
                (None, Some('·')) => String::from(r#" w:leader="middleDot""#),
                _ => String::new(),
            };
            out.push_str(&format!(r#"<w:tab w:val="{val}"{leader} w:pos="{}"/>"#, t.position + tab_origin));
        }
        out.push_str("</w:tabs>");
    }
    // Measured with Word (-SaveAs todocx on variants of one odt, 102): `style:line-break="normal"` is `w:wordWrap w:val="0"` (strict writes
    // nothing: the kinsoku rules stay on), `style:punctuation-wrap="simple"` is `w:overflowPunct w:val="0"` (hanging writes nothing),
    // `style:text-autospace="none"` is `w:autoSpaceDE w:val="0"` (ideograph-alpha writes nothing), and `w:autoSpaceDN` is 0 whatever the
    // ODF says (Word's pPrDefault of an imported ODF has `autoSpaceDN w:val="0"`; ODF has no property for it). Corpus: documents 0.840 with DN
    // following DE, 0.846 with DN 0 (049, 130, 043 and others up; 128 down: its pages are 0.70 against Word's PDF for Word's own docx too).
    let flag = |on: bool| if on { "" } else { r#" w:val="0""# };
    if let Some(v) = para.get("line-break") {
        out.push_str(&format!("<w:wordWrap{}/>", flag(v == "strict")));
    }
    if let Some(v) = para.get("punctuation-wrap") {
        out.push_str(&format!("<w:overflowPunct{}/>", flag(v == "hanging")));
    }
    if let Some(v) = para.get("text-autospace") {
        out.push_str(&format!(r#"<w:autoSpaceDE{}/><w:autoSpaceDN w:val="0"/>"#, flag(v == "ideograph-alpha")));
    }
    let toggle = |v: &str| if v == "true" { "" } else { r#" w:val="0""# };
    if let Some(v) = para.get("kinsoku") {
        out.push_str(&format!("<w:kinsoku{}/>", toggle(v)));
    }
    if let Some(v) = para.get("collapsed") {
        out.push_str(&format!("<w:collapsed{}/>", toggle(v)));
    }
    if let Some(v) = para.get("text-alignment") {
        out.push_str(&format!(r#"<w:textAlignment w:val="{}"/>"#, esc(v)));
    }
    if let Some(v) = para.get("auto-space-dn") {
        // The reader of ODF takes `w:autoSpaceDN` as off whatever the file says; this one the file says.
        out = out.replace(r#"<w:autoSpaceDN w:val="0"/>"#, "");
        out.push_str(&format!("<w:autoSpaceDN{}/>", toggle(v)));
    }
    match para.get("snap-to-layout-grid").map(String::as_str) {
        Some("false") => out.push_str(r#"<w:snapToGrid w:val="0"/>"#),
        // Word writes an explicit `true` as `w:snapToGrid` too (todocx of 034: a paragraph of the Header style, whose style has it off,
        // with `style:snap-to-layout-grid="true"` is `<w:snapToGrid/>`), which turns the style's off back on.
        Some("true") => out.push_str("<w:snapToGrid/>"),
        _ => {}
    }
    let mut sp = String::new();
    if let Some(v) = para.get("margin-top").and_then(|s| twips(s)) {
        sp.push_str(&format!(r#" w:before="{}""#, v.max(0)));
    }
    if let Some(v) = para.get("margin-bottom").and_then(|s| twips(s)) {
        sp.push_str(&format!(r#" w:after="{}""#, v.max(0)));
    }
    if let Some(lh) = para.get("line-height") {
        if let Some(p) = lh.strip_suffix('%').and_then(|s| s.parse::<f64>().ok()) {
            sp.push_str(&format!(r#" w:line="{}" w:lineRule="auto""#, (p * 2.4).round() as i64));
        } else if let Some(t) = twips(lh) {
            if t > 0 {
                sp.push_str(&format!(r#" w:line="{t}" w:lineRule="exact""#));
            }
        }
    } else if let Some(t) = para.get("line-height-at-least").and_then(|s| twips(s)) {
        sp.push_str(&format!(r#" w:line="{t}" w:lineRule="atLeast""#));
    }
    for (key, attr_name) in [("lines-before", "beforeLines"), ("lines-after", "afterLines")] {
        if let Some(v) = para.get(key).and_then(|v| v.parse::<i32>().ok()) {
            sp.push_str(&format!(r#" w:{attr_name}="{v}""#));
        }
    }
    for (key, attr_name) in [("auto-before", "beforeAutospacing"), ("auto-after", "afterAutospacing")] {
        if para.get(key).is_some_and(|v| v == "true") {
            sp.push_str(&format!(r#" w:{attr_name}="1""#));
        }
    }
    if !sp.is_empty() {
        out.push_str(&format!("<w:spacing{sp}/>"));
    }
    // ODF 1.3 20.346 `style:contextual-spacing`: no space between paragraphs of the same style (`w:contextualSpacing`, which Word writes it
    // from and reads it as).
    if let Some(v) = para.get("contextual-spacing") {
        out.push_str(&format!("<w:contextualSpacing{}/>", if v == "true" { "" } else { r#" w:val="0""# }));
    }
    if !lists {
        let mut ind = String::new();
        if let Some(v) = para.get("margin-left").and_then(|s| twips(s)) {
            ind.push_str(&format!(r#" w:left="{v}""#));
        }
        if let Some(v) = para.get("margin-right").and_then(|s| twips(s)) {
            ind.push_str(&format!(r#" w:right="{v}""#));
        }
        if let Some(v) = para.get("text-indent").and_then(|s| twips(s)) {
            if v >= 0 {
                ind.push_str(&format!(r#" w:firstLine="{v}""#));
            } else {
                ind.push_str(&format!(r#" w:hanging="{}""#, -v));
            }
        }
        for (key, attr_name) in [("chars-left", "leftChars"), ("chars-right", "rightChars"), ("chars-first", "firstLineChars")] {
            if let Some(v) = para.get(key).and_then(|v| v.parse::<i32>().ok()) {
                // A hanging count is negative: Word's `hangingChars`.
                if key == "chars-first" && v < 0 {
                    ind.push_str(&format!(r#" w:hangingChars="{}""#, -v));
                } else {
                    ind.push_str(&format!(r#" w:{attr_name}="{v}""#));
                }
            }
        }
        if !ind.is_empty() {
            out.push_str(&format!("<w:ind{ind}/>"));
        }
    }
    match para.get("text-align").map(String::as_str) {
        Some("center") => out.push_str(r#"<w:jc w:val="center"/>"#),
        Some("end") | Some("right") => out.push_str(r#"<w:jc w:val="right"/>"#),
        // The last line justified too, a word alone spread out: Word's distributed alignment.
        Some("justify") if para.get("text-align-last").map(String::as_str) == Some("justify") && para.get("justify-single-word").map(String::as_str) == Some("true") => out.push_str(r#"<w:jc w:val="distribute"/>"#),
        Some("justify") => out.push_str(r#"<w:jc w:val="both"/>"#),
        Some("start") | Some("left") => out.push_str(r#"<w:jc w:val="left"/>"#),
        _ => {}
    }
    // No line numbers on the paragraph, no hyphenation, right to left.
    match para.get("number-lines").map(String::as_str) {
        Some("false") => out.push_str("<w:suppressLineNumbers/>"),
        Some("true") => out.push_str(r#"<w:suppressLineNumbers w:val="0"/>"#),
        _ => {}
    }
    match para.get("hyphenate").map(String::as_str) {
        Some("false") => out.push_str("<w:suppressAutoHyphens/>"),
        Some("true") => out.push_str(r#"<w:suppressAutoHyphens w:val="0"/>"#),
        _ => {}
    }
    match para.get("writing-mode").map(String::as_str) {
        Some("rl-tb") | Some("rl") => out.push_str("<w:bidi/>"),
        _ => {}
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------------------
// lists

#[derive(Clone)]
struct ListLevel {
    number: bool,
    format: String,
    prefix: String,
    suffix: String,
    start: i64,
    display_levels: usize,
    bullet: String,
    rpr_xml: String,
    left: i64,
    hanging: i64,
    followed_by: String,
    tab_pos: Option<i64>,
    /// `fo:text-align` of the list level's properties: where the label sits in the space it has (`w:lvlJc`).
    align: &'static str,
    /// An image level's picture (its path in the package) and size (`fo:width`, `fo:height`, EMU), and the number of its `w:numPicBullet` once it is one.
    image: Option<(String, Option<(i64, i64)>)>,
    pic_bullet: Option<usize>,
}

fn list_levels(style: Node, styles: &Styles) -> Vec<ListLevel> {
    let mut parsed: Vec<(usize, ListLevel)> = Vec::new();
    for l in style.children().filter(|c| is(*c, "list-level-style-number") || is(*c, "list-level-style-bullet") || is(*c, "list-level-style-image")) {
        let Some(level) = attr(l, "level").and_then(|v| v.parse::<usize>().ok()).filter(|v| *v >= 1) else { continue };
        let number = is(l, "list-level-style-number");
        let props = l.children().find(|c| is(*c, "list-level-properties"));
        let (mut left, mut hanging) = (0, 0);
        let mut followed_by = "listtab".to_string();
        let mut tab_pos = None;
        if let Some(p) = props {
            if let Some(la) = p.children().find(|c| is(*c, "list-level-label-alignment")) {
                left = attr(la, "margin-left").and_then(twips).unwrap_or(0);
                hanging = -attr(la, "text-indent").and_then(twips).unwrap_or(0);
                followed_by = attr(la, "label-followed-by").unwrap_or("listtab").to_string();
                tab_pos = attr(la, "list-tab-stop-position").and_then(twips);
            } else {
                // The old way: space before the label and the label's width.
                let before = attr(p, "space-before").and_then(twips).unwrap_or(0);
                let width = attr(p, "min-label-width").and_then(twips).unwrap_or(0);
                left = before + width;
                hanging = width;
            }
        }
        let align = match props.and_then(|p| attr(p, "text-align")) {
            Some("end") | Some("right") => "right",
            Some("center") => "center",
            _ => "left",
        };
        let mut tp = Props::new();
        if let Some(sname) = attr(l, "style-name") {
            let mut chain = Vec::new();
            let mut cur = styles.get("text", sname);
            while let Some(c) = cur.filter(|_| chain.len() < 16) {
                chain.push(c);
                cur = c.parent.as_deref().and_then(|p| styles.get("text", p));
            }
            for c in chain.into_iter().rev() {
                tp.extend(c.text.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
        }
        if l.children().any(|c| is(c, "text-properties")) {
            tp.extend(props_of(l, "text-properties"));
        }
        let mut rpr_xml = rpr(&tp, styles);
        if !number && rpr_xml.contains("<w:rFonts ") && !rpr_xml.contains("w:hint=") {
            rpr_xml = rpr_xml.replacen("<w:rFonts ", r#"<w:rFonts w:hint="default" "#, 1);
        }
        let image = is(l, "list-level-style-image").then(|| attr(l, "href")).flatten().map(|href| {
            let size = props.and_then(|p| Some((attr(p, "width").and_then(emu)?, attr(p, "height").and_then(emu)?)));
            (href.trim_start_matches("./").to_string(), size)
        });
        parsed.push((
            level,
            ListLevel {
                number,
                format: attr(l, "num-format").unwrap_or("1").to_string(),
                prefix: attr(l, "num-prefix").unwrap_or("").to_string(),
                suffix: attr(l, "num-suffix").unwrap_or("").to_string(),
                start: attr(l, "start-value").and_then(|v| v.parse().ok()).unwrap_or(1),
                display_levels: attr(l, "display-levels").and_then(|v| v.parse().ok()).unwrap_or(1),
                bullet: attr(l, "bullet-char").unwrap_or("\u{2022}").to_string(),
                image,
                pic_bullet: None,
                rpr_xml,
                left,
                hanging,
                followed_by,
                tab_pos,
                align,
            },
        ));
    }
    parsed.sort_by_key(|(l, _)| *l);
    let Some(first) = parsed.first().map(|(_, lv)| lv.clone()) else {
        return Vec::new();
    };
    // Keep 1-based ODF `text:level` aligned to 0-based OOXML `w:ilvl` (capped to 9 levels) so sparse definitions like `text:level="2"` sit at `ilvl="1"`.
    let max_idx = parsed.iter().filter_map(|(l, _)| l.checked_sub(1).filter(|i| *i < 9)).max().unwrap_or(0);
    // limit-ok: max_idx < 9 (OOXML numbering has at most 9 list levels, w:ilvl 0..=8)
    let mut out = vec![first; max_idx + 1];
    for (l, lv) in parsed {
        if let Some(idx) = l.checked_sub(1).filter(|i| *i < 9) {
            out[idx] = lv;
        }
    }
    out
}

fn num_fmt(format: &str) -> &'static str {
    match format {
        "1" => "decimal",
        "a" => "lowerLetter",
        "A" => "upperLetter",
        "i" => "lowerRoman",
        "I" => "upperRoman",
        "" => "none",
        f if f.contains('\u{4e00}') => "japaneseCounting",
        // Full-width kana as they are written (K0278: Word's `aiueo` is the half-width one).
        f if f.contains('\u{3042}') || f.contains('\u{30a2}') => "aiueoFullWidth",
        f if f.contains('\u{30ed}') => "irohaFullWidth",
        f if f.contains('\u{ff11}') => "decimalFullWidth",
        _ => "decimal",
    }
}

fn abstract_num(id: usize, levels: &[ListLevel], link: &str) -> String {
    let mut s = format!(r#"<w:abstractNum w:abstractNumId="{id}"><w:multiLevelType w:val="multilevel"/>{link}"#);
    for (i, l) in levels.iter().enumerate().take(9) {
        let text = if l.number {
            let mut t = esc(&l.prefix);
            let from = (i + 1).saturating_sub(l.display_levels.max(1));
            for k in from..=i {
                if k > from {
                    t.push('.');
                }
                t.push_str(&format!("%{}", k + 1));
            }
            t.push_str(&esc(&l.suffix));
            t
        } else {
            esc(&l.bullet)
        };
        let fmt = if l.number { num_fmt(&l.format) } else { "bullet" };
        let pic = l.pic_bullet.map(|k| format!(r#"<w:lvlPicBulletId w:val="{k}"/>"#)).unwrap_or_default();
        let suff = match l.followed_by.as_str() {
            "space" => "space",
            "nothing" => "nothing",
            _ => "tab",
        };
        s.push_str(&format!(r#"<w:lvl w:ilvl="{i}"><w:start w:val="{}"/><w:numFmt w:val="{fmt}"/><w:suff w:val="{suff}"/><w:lvlText w:val="{text}"/>{pic}<w:lvlJc w:val="{}"/><w:pPr>"#, l.start, l.align));
        if let (Some(tp), "listtab") = (l.tab_pos, l.followed_by.as_str()) {
            s.push_str(&format!(r#"<w:tabs><w:tab w:val="num" w:pos="{tp}"/></w:tabs>"#));
        }
        s.push_str(&format!(r#"<w:ind w:left="{}" w:hanging="{}"/></w:pPr>"#, l.left, l.hanging.max(0)));
        if !l.rpr_xml.is_empty() {
            s.push_str(&format!("<w:rPr>{}</w:rPr>", l.rpr_xml));
        }
        s.push_str("</w:lvl>");
    }
    s.push_str("</w:abstractNum>");
    s
}

struct NumInstance {
    abstract_id: usize,
    style_name: String,
    restart: bool,
    start_overrides: Vec<(usize, i64)>,
}

// ---------------------------------------------------------------------------------------------------------------------------------
// the body

struct Image {
    name: String,
    bytes: Vec<u8>,
}

struct Ctx<'a> {
    styles: &'a Styles,
    archive: &'a Archive<'a>,
    list_styles: HashMap<String, usize>,
    list_nodes: HashMap<String, Node<'a, 'a>>,
    abstract_defs: Vec<(Vec<ListLevel>, String)>,
    nums: Vec<NumInstance>,
    last_num: HashMap<String, usize>,
    links: Vec<(String, String)>,
    images: Vec<Image>,
    /// The picture bullets of the lists read so far: the picture's file in `word/media/` and its size (EMU).
    pic_bullets: Vec<(String, Option<(i64, i64)>)>,
    /// The charts read from chart objects (`draw:object`), as `c:chartSpace` parts (`word/charts/chartN.xml`).
    charts: Vec<String>,
    drawing_id: u32,
    /// The graphic style and the anchor type of the group being read: its shapes are placed as the group is (Word reads the position of a
    /// shape of a group, which has no frame of its own, from the group's style: a group related to the page puts its shapes by the page).
    group: Option<(Props, Option<String>)>,
    bookmark_id: u32,
    /// The shapes of the group being read (`draw:g`): place and size, and the shape's own element (`wps:wsp`, `pic:pic`), made into one `wpg:wgp` when the group ends.
    group_collect: Option<Vec<(i64, i64, i64, i64, String)>>,
    /// The tracked changes (`text:changed-region`): the id, and the kind (insertion or deletion), the author, the date and the deleted text of each.
    changes: HashMap<String, (u8, String, String, String)>,
    /// Structured `<text:deletion>` nodes keyed by `text:id`, preserving headings, multiple paragraphs, and run formatting.
    deletion_nodes: HashMap<String, (String, String, Node<'a, 'a>)>,
    /// True while expanding a `<text:deletion>`: nested `<text:change/>` references are ignored to prevent deep-chain stack overflow,
    /// exponential DAG expansion, cyclic recursion, and invalid nested `<w:del>` elements.
    in_deletion: bool,
    /// The part of a paragraph of the text that `paragraph_inner` writes as a paragraph of its own (`break_deletion`): its nodes, and the deletion of its mark.
    segment: Option<Segment<'a>>,
    /// Tracked paragraph formatting changes (`<ibis:before-para>` inside `<text:format-change>`): id -> `(author, date, inner_ppr_xml)`.
    para_format_changes: HashMap<String, (String, String, String)>,
    /// Tracked table formatting changes (`<ibis:before-table>` inside `<text:format-change>`): id -> `(author, date, before_table_node)`.
    table_format_changes: HashMap<String, (String, String, Node<'a, 'a>)>,
    /// Guard against nested `<ibis:before-table>` recursion.
    in_table_format_change: bool,
    /// Tracked page setup formatting changes (`<ibis:before-page>` inside `<text:format-change>`):
    /// keyed by `section_idx` (consumed once per section in O(1)), plus `last_page_format_change` for `ibis:section-last="true"`.
    page_format_changes: HashMap<usize, (String, String, Page)>,
    last_page_format_change: Option<(String, String, Page)>,
    /// Default body width (page width minus left and right margins, in twips) for relative-width tables without `style:width`.
    default_body_width: i64,
    change_id: u32,
    /// The bodies of the footnotes (`w:footnote` paragraphs), in the order their references appear (id = index + 1).
    footnotes: Vec<String>,
    /// The same for the endnotes (`w:endnote` paragraphs; Word saves an endnote of an .odt like a footnote: a `w:endnoteRef` first run and a final empty paragraph, measured with todocx).
    endnotes: Vec<String>,
    /// Depth of table cells being read (a page break before a paragraph in a cell is not kept).
    in_cell: usize,
    /// A page break before the next paragraph (a table whose style breaks the page before it).
    pending_break: bool,
    /// The first reason the file is refused (a table that expands too large), set while the blocks are written.
    error: Option<String>,
    /// The watermarks and 原稿用紙 found in the headers (K0135 T21, T22): the header's paragraph has a marker `<!--ibis-behind N-->` where each is, made into Word's
    /// own run when the page they are on is known (see [`behind_runs`]).
    behind: Vec<Behind>,
    /// The subdocuments of a master document: the relationship id and the file of each.
    subdocs: Vec<(String, String)>,
    /// The comments (`w:comment` elements, id = index), and for each the `w14:paraId` of its last paragraph, the name of the comment it answers and whether it is done.
    comments: Vec<String>,
    comment_ex: Vec<(String, Option<String>, bool)>,
    /// The comments by their names, and the names that have an `office:annotation-end` (a range).
    comment_names: HashMap<String, u32>,
    annotation_ends: std::collections::HashSet<String>,
}

/// A watermark or a 原稿用紙 of a header (see [`Ctx::behind`]).
enum Behind {
    Watermark(ibis_doc_model::Watermark),
    Genko(ibis_doc_model::GenkoPaper),
}

/// The header `xml` with each marker of a watermark or a 原稿用紙 replaced by Word's run of it (as the .docx writer writes them) for the page `page`.
fn behind_runs(xml: String, behind: &[Behind], page: &Page) -> String {
    if !xml.contains("<!--ibis-behind ") {
        return xml;
    }
    let emu = |twips: i64| twips * 635;
    let mut setup = ibis_doc_model::flow::PageSetup::default();
    setup.size = ibis_doc_model::EmuSize::new(emu(page.width), emu(page.height));
    (setup.top, setup.bottom, setup.left, setup.right, setup.gutter) = (emu(page.top), emu(page.bottom), emu(page.left), emu(page.right), 0);
    if page.vertical {
        setup.direction = ibis_doc_model::CellDirection::TbRl;
    }
    let area = ((page.width - page.left - page.right) as f32 / 20.0, (page.height - page.top - page.bottom) as f32 / 20.0);
    let mut out = xml;
    for (i, b) in behind.iter().enumerate() {
        let marker = format!("<!--ibis-behind {i}-->");
        if !out.contains(&marker) {
            continue;
        }
        let run = match b {
            Behind::Watermark(w) => ibis_formats::save::docx::watermark_xml(w, area, i),
            Behind::Genko(g) => ibis_formats::save::docx::genko_xml(g, &setup, 0x0A00_0000 + i as u64 * 1000),
        };
        out = out.replace(&marker, &run);
    }
    out
}

impl<'a> Ctx<'a> {
    fn num_for(&mut self, style: &str, restart: bool) -> Option<usize> {
        if !restart {
            if let Some(n) = self.last_num.get(style) {
                return Some(*n);
            }
        }
        let abs = if let Some(a) = self.list_styles.get(style) {
            *a
        } else {
            let node = *self.list_nodes.get(style)?;
            let mut levels = list_levels(node, self.styles);
            if levels.is_empty() {
                return None;
            }
            // The pictures of the image levels: each a `w:numPicBullet` of numbering.xml, its picture in the media.
            for l in levels.iter_mut() {
                let Some((href, size)) = l.image.clone() else { continue };
                let Ok(Some(bytes)) = self.archive.read(&href) else { continue };
                let ext = href.rsplit('.').next().unwrap_or("png").to_lowercase();
                let file = format!("image{}.{ext}", self.images.len() + 1);
                self.images.push(Image { name: file.clone(), bytes });
                let k = self.pic_bullets.len();
                self.pic_bullets.push((file, size));
                l.pic_bullet = Some(k);
            }
            let id = self.abstract_defs.len();
            // A list that is a numbering style's (the writer's `ibis:num-style-link`): `w:numStyleLink`.
            let link = attr(node, "num-style-link").map(|l| format!(r#"<w:numStyleLink w:val="{}"/>"#, esc(l))).unwrap_or_default();
            self.abstract_defs.push((levels, link));
            self.list_styles.insert(style.to_string(), id);
            id
        };
        self.nums.push(NumInstance { abstract_id: abs, style_name: style.to_string(), restart, start_overrides: Vec::new() });
        let n = self.nums.len();
        self.last_num.insert(style.to_string(), n);
        Some(n)
    }

    fn num_style_name(&self, num_id: usize) -> Option<&str> {
        self.nums.get(num_id.checked_sub(1)?).map(|n| n.style_name.as_str())
    }

    fn ensure_level_depth(&mut self, num_id: usize, depth: usize) {
        let Some(abs_id) = self.nums.get(num_id.wrapping_sub(1)).map(|n| n.abstract_id) else { return };
        let Some((levels, _)) = self.abstract_defs.get_mut(abs_id) else { return };
        let target = (depth + 1).min(9);
        if levels.len() < target
            && let Some(template) = levels.last().cloned()
        {
            while levels.len() < target {
                levels.push(template.clone());
            }
        }
    }

    fn num_with_start_override(&mut self, base_num: usize, depth: usize, start: i64) -> Option<usize> {
        let base = self.nums.get(base_num.checked_sub(1)?)?;
        let abs = base.abstract_id;
        let style = base.style_name.clone();
        self.nums.push(NumInstance {
            abstract_id: abs,
            style_name: style.clone(),
            restart: false,
            start_overrides: vec![(depth.min(8), start)],
        });
        let n = self.nums.len();
        self.last_num.insert(style, n);
        Some(n)
    }
}

/// The most spaces one `text:s` may stand for (more is refused: it would be a file that expands to gigabytes).
const MAX_SPACES: usize = 100_000;
/// The most rows one `table:table-row` may repeat, and the most columns one cell or column may repeat (more is refused).
const MAX_ROW_REPEAT: usize = 100_000;
const MAX_COLUMN_REPEAT: usize = 256;

/// Whether the element is of an OpenDocument namespace (or of none, in the flat test documents), not an extension's.
fn odf_element(n: Node) -> bool {
    n.tag_name().namespace().is_none_or(|ns| ns.starts_with("urn:oasis:names:tc:opendocument:xmlns:"))
}

/// Whether the section, row group or row is shown: not `text:display="none"`/`"condition"` (a condition is not evaluated here),
/// not `table:display="false"`, not `table:visibility` `collapse`/`filter`.
fn is_shown(n: Node) -> bool {
    !matches!(attr(n, "display"), Some("none" | "condition" | "false")) && !matches!(attr(n, "visibility"), Some("collapse" | "filter"))
}

fn spaces_text(count: usize) -> String {
    " ".repeat(count)
}

struct RunBuilder {
    xml: String,
    /// Whether the text so far ends with a space (or is empty): the next white space is dropped.
    at_space: bool,
    /// Direct run properties of every run (the text properties of the paragraph's automatic style).
    base_rpr: String,
    /// Name of the paragraph style (family `paragraph`), for the sizes and the language a ruby takes from it.
    para_style: Option<String>,
    /// The tracked insertions open here (`text:change-start`): the change and where in `xml` it begins.
    open_changes: Vec<(String, usize)>,
}

/// The text property `key` of the style `name` of `family`, or of the nearest parent that has it; else of the default paragraph style.
fn text_prop(styles: &Styles, family: &str, name: Option<&str>, key: &str) -> Option<String> {
    let mut cur = name.and_then(|n| styles.get(family, n));
    let mut guard = 0;
    while let Some(s) = cur {
        if let Some(v) = s.text.get(key) {
            return Some(v.clone());
        }
        guard += 1;
        if guard > 16 {
            break;
        }
        cur = s.parent.as_deref().and_then(|p| styles.get(family, p));
    }
    None
}

/// `text_prop` of a size in half points (`fo:font-size="6pt"` is 12).
fn half_points(v: Option<String>) -> Option<u32> {
    let pt = v?.strip_suffix("pt")?.parse::<f64>().ok()?;
    Some((pt * 2.0).round() as u32)
}

/// The raise (negative: lowering) in percent of the font size of `style:text-position="P% 100%"` (or `P%`): a number with no change of
/// size, other than 0.
fn raise_percent(pos: &str) -> Option<f64> {
    let mut it = pos.split_whitespace();
    let first = it.next()?.strip_suffix('%')?.parse::<f64>().ok()?;
    let size = match it.next() {
        None => 100.0,
        Some(t) => t.strip_suffix('%')?.parse::<f64>().ok()?,
    };
    (first != 0.0 && size == 100.0).then_some(first)
}

fn run(rb: &mut RunBuilder, style_id: Option<&str>, body: &str) {
    rb.xml.push_str("<w:r>");
    if style_id.is_some() || !rb.base_rpr.is_empty() {
        let r = style_id.map(|s| format!(r#"<w:rStyle w:val="{s}"/>"#)).unwrap_or_default();
        rb.xml.push_str(&format!("<w:rPr>{r}{}</w:rPr>", rb.base_rpr));
    }
    rb.xml.push_str(body);
    rb.xml.push_str("</w:r>");
}

fn text_run(rb: &mut RunBuilder, style_id: Option<&str>, text: &str) {
    if text.is_empty() {
        return;
    }
    // In ODF a letter takes the complex text properties by its script alone; in WordprocessingML it takes `w:bCs`, `w:iCs` and `w:szCs` in a run marked `w:rtl` (a right to left script) or `w:cs`.
    let marked = ["<w:rtl", "<w:cs/", "<w:cs "].iter().any(|mark| rb.base_rpr.contains(mark));
    for (part, mark) in if marked { vec![(text, "")] } else { by_script(text) } {
        let body = format!(r#"<w:t xml:space="preserve">{}</w:t>"#, esc(part));
        if mark.is_empty() {
            run(rb, style_id, &body);
        } else {
            let base = rb.base_rpr.clone();
            rb.base_rpr.insert_str(0, mark);
            run(rb, style_id, &body);
            rb.base_rpr = base;
        }
    }
}

/// `text` cut where its script changes between the right to left ones (`<w:rtl/>`), the other complex ones (Thai, Devanagari …: `<w:cs/>`) and the rest (nothing), with that mark; the signs and
/// spaces between two letters go with the one before them.
fn by_script(text: &str) -> Vec<(&str, &'static str)> {
    let mut parts = Vec::new();
    let (mut start, mut now) = (0, None);
    for (i, c) in text.char_indices() {
        let mark = if ibis_doc_model::is_right_to_left_script(c) {
            "<w:rtl/>"
        } else if ibis_doc_model::is_complex_script(c) {
            "<w:cs/>"
        } else if c.is_alphabetic() {
            ""
        } else {
            continue;
        };
        if now.is_some_and(|now| now != mark) {
            parts.push((&text[start..i], now.unwrap_or("")));
            start = i;
        }
        now = Some(mark);
    }
    parts.push((&text[start..], now.unwrap_or("")));
    parts
}

fn runs_to_del_text(xml: &str) -> String {
    xml.replace("<w:t>", "<w:delText>").replace("<w:t ", "<w:delText ").replace("</w:t>", "</w:delText>")
}

fn deletion_blocks<'a>(del: Node<'a, 'a>) -> Vec<Node<'a, 'a>> {
    del.children().filter(|c| c.is_element() && odf_element(*c) && !is(*c, "change-info")).collect()
}

/// A part of a paragraph of the text, between deleted breaks (`break_deletion`).
struct Segment<'a> {
    children: Vec<Node<'a, 'a>>,
    /// The author and date of the deletion of its mark, `None` for the last part.
    mark_deleted: Option<(String, String)>,
}

/// The deletion that `child` marks, if it deletes only breaks between paragraphs: its paragraphs are all empty (ODF 1.3 §5.5.4: a deletion of n paragraphs takes
/// n - 1 breaks with it, the first joining the text before the change and the last the text after it). How the writer has a paragraph's mark deleted (#249 T21),
/// and LibreOffice the join of two paragraphs. Its paragraphs (author, date, the empty paragraphs).
fn break_deletion<'a>(child: Node<'a, 'a>, ctx: &Ctx<'a>) -> Option<(String, String, Vec<Node<'a, 'a>>)> {
    if ctx.in_deletion || !is(child, "change") {
        return None;
    }
    let (author, date, del) = ctx.deletion_nodes.get(attr(child, "change-id")?)?;
    let blocks = deletion_blocks(*del);
    let empty = |b: &Node| matches!(b.tag_name().name(), "p" | "h") && b.children().all(|c| c.is_text() && c.text().unwrap_or("").trim().is_empty());
    (blocks.len() >= 2 && blocks.iter().all(empty)).then(|| (author.clone(), date.clone(), blocks))
}

fn is_block_deletion(del: Node<'_, '_>) -> bool {
    let blocks = deletion_blocks(del);
    blocks.len() > 1 || blocks.iter().any(|c| !is(*c, "p"))
}

fn inline_content<'a>(node: Node<'a, 'a>, ctx: &mut Ctx<'a>, rb: &mut RunBuilder, style_id: Option<&str>) {
    for child in node.children() {
        inline_child(child, ctx, rb, style_id);
    }
}

fn inline_child<'a>(child: Node<'a, 'a>, ctx: &mut Ctx<'a>, rb: &mut RunBuilder, style_id: Option<&str>) {
        if child.is_text() {
            let raw = child.text().unwrap_or("");
            let mut out = String::new();
            let mut prev_space = rb.at_space;
            for ch in raw.chars() {
                if matches!(ch, ' ' | '\t' | '\n' | '\r') {
                    if !prev_space {
                        out.push(' ');
                        prev_space = true;
                    }
                } else {
                    out.push(ch);
                    prev_space = false;
                }
            }
            rb.at_space = prev_space;
            text_run(rb, style_id, &out);
            return;
        }
        if !child.is_element() {
            return;
        }
        match child.tag_name().name() {
            "span" => {
                let sid = attr(child, "style-name").and_then(|n| ctx.styles.id("text", n));
                // A field (`ibis:field`, decision D1): the result is the content of the span, the instruction its attribute.
                let field = child.attributes().find(|a| a.name() == "field" && a.namespace() == Some("urn:ibis:office")).map(|a| a.value().to_string());
                // A content control (`ibis:sdt`): a check box or a drop-down list or combo box, as `w:sdt` (decision D1).
                let ibis_attr = |name: &str| child.attributes().find(|a| a.name() == name && a.namespace() == Some("urn:ibis:office")).map(|a| a.value().to_string());
                // An `EQ \o` field with the sizes of its enclosure and character (`ibis:enclosure-sizes`): a complex field whose code is in runs of those sizes.
                let enclosure = field.as_deref().and_then(|instr| ibis_attr("enclosure-sizes").and_then(|v| enclosure_code_runs(instr, &v)));
                if let Some(instr) = &field {
                    let locked = if ibis_attr("field-locked").as_deref() == Some("true") { r#" w:fldLock="1""# } else { "" };
                    match &enclosure {
                        Some(code) => rb.xml.push_str(&format!(r#"<w:r><w:fldChar w:fldCharType="begin"{locked}/></w:r>{code}<w:r><w:fldChar w:fldCharType="separate"/></w:r>"#)),
                        None => rb.xml.push_str(&format!(r#"<w:fldSimple w:instr="{}"{locked}>"#, esc(instr))),
                    }
                }
                // What the control says of itself (`ibis:control-title`, `-tag`, `-lock`): `w:alias`, `w:tag` and `w:lock`, first in its `w:sdtPr`.
                let mut info = String::new();
                if let Some(t) = ibis_attr("control-title") {
                    info.push_str(&format!(r#"<w:alias w:val="{}"/>"#, esc(&t)));
                }
                if let Some(t) = ibis_attr("control-tag") {
                    info.push_str(&format!(r#"<w:tag w:val="{}"/>"#, esc(&t)));
                }
                if let Some(l) = ibis_attr("control-lock").filter(|l| l.chars().all(|c| c.is_ascii_alphabetic())) {
                    info.push_str(&format!(r#"<w:lock w:val="{l}"/>"#));
                }
                if ibis_attr("control-multi-line").as_deref() == Some("true") {
                    info.push_str(r#"<w:text w:multiLine="1"/>"#);
                }
                let sdt = ibis_attr("sdt");
                if let Some(kind) = &sdt {
                    if kind == "form" {
                        // A legacy form field: the field characters and the data of the field (`w:ffData`), the result what the span holds.
                        let enabled = ibis_attr("form-enabled").as_deref() != Some("false");
                        let calc = ibis_attr("form-calc").as_deref() == Some("true");
                        let on = |n: &str| ibis_attr(n).as_deref() == Some("true");
                        let (code, data) = match ibis_attr("form-kind").as_deref() {
                            Some("check") => {
                                let size_xml = if on("form-size-auto") {
                                    "<w:sizeAuto/>".to_string()
                                } else if let Some(sz) = ibis_attr("form-size").filter(|s| !s.is_empty()) {
                                    format!(r#"<w:size w:val="{}"/>"#, esc(&sz))
                                } else {
                                    String::new()
                                };
                                ("FORMCHECKBOX", format!(r#"<w:checkBox><w:default w:val="{}"/><w:checked w:val="{}"/>{size_xml}</w:checkBox>"#, on("form-default") as u8, on("checked") as u8))
                            }
                            Some("drop") => (
                                "FORMDROPDOWN",
                                format!(
                                    r#"<w:ddList><w:default w:val="{}"/><w:result w:val="{}"/>{}</w:ddList>"#,
                                    esc(&ibis_attr("form-default").unwrap_or_default()),
                                    esc(&ibis_attr("selected").unwrap_or_default()),
                                    ibis_attr("items").unwrap_or_default().split('\u{E000}').filter(|i| !i.is_empty()).map(|i| format!(r#"<w:listEntry w:val="{}"/>"#, esc(i))).collect::<String>()
                                ),
                            ),
                            _ => ("FORMTEXT", format!(r#"<w:textInput><w:default w:val="{}"/><w:maxLength w:val="{}"/></w:textInput>"#, esc(&ibis_attr("form-default").unwrap_or_default()), esc(&ibis_attr("form-max").unwrap_or_default()))),
                        };
                        rb.xml.push_str(&format!(
                            r#"<w:r><w:fldChar w:fldCharType="begin"><w:ffData><w:name w:val="{}"/><w:enabled w:val="{}"/><w:calcOnExit w:val="{}"/>{data}</w:ffData></w:fldChar></w:r><w:r><w:instrText xml:space="preserve"> {code} </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#,
                            esc(&ibis_attr("form-name").unwrap_or_default()),
                            enabled as u8,
                            calc as u8
                        ));
                    } else if kind == "repeating" {
                        let items: String = ibis_attr("items")
                            .unwrap_or_default()
                            .split('\u{E000}')
                            .map(|i| format!(r#"<w:sdt><w:sdtPr><w15:repeatingSectionItem/></w:sdtPr><w:sdtContent><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:sdtContent></w:sdt>"#, esc(i)))
                            .collect();
                        rb.xml.push_str(&format!(
                            r#"<w:sdt xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml"><w:sdtPr><w15:repeatingSection><w15:sectionTitle w15:val="{}"/>{}</w15:repeatingSection></w:sdtPr><w:sdtContent>{items}</w:sdtContent></w:sdt>"#,
                            esc(&ibis_attr("title").unwrap_or_default()),
                            if ibis_attr("no-insert").as_deref() == Some("true") { "<w15:doNotAllowInsertDelete/>" } else { "" }
                        ));
                    } else if kind == "picture" {
                        rb.xml.push_str(&format!(r#"<w:sdt><w:sdtPr>{info}{}<w:picture/></w:sdtPr><w:sdtContent>"#, if ibis_attr("placeholder").as_deref() == Some("true") { "<w:showingPlcHdr/>" } else { "" }));
                    }
                    let pr = match kind.as_str() {
                        "form" | "repeating" | "picture" => String::new(),
                        "checkbox" => format!(
                            r#"<w14:checkbox><w14:checked w14:val="{}"/><w14:checkedState w14:val="{}"/><w14:uncheckedState w14:val="{}"/></w14:checkbox>"#,
                            if ibis_attr("checked").as_deref() == Some("true") { "1" } else { "0" },
                            esc(&ibis_attr("checked-char").unwrap_or_default()),
                            esc(&ibis_attr("unchecked-char").unwrap_or_default())
                        ),
                        k => {
                            let items: String = ibis_attr("items")
                                .unwrap_or_default()
                                .split('\u{E000}')
                                .filter(|i| !i.is_empty())
                                .map(|i| {
                                    let (d, v) = i.split_once('\u{E001}').unwrap_or((i, i));
                                    format!(r#"<w:listItem w:displayText="{}" w:value="{}"/>"#, esc(d), esc(v))
                                })
                                .collect();
                            let tag = if k == "combo" { "comboBox" } else { "dropDownList" };
                            format!("<w:{tag}>{items}</w:{tag}>")
                        }
                    };
                    if !matches!(kind.as_str(), "form" | "repeating" | "picture") {
                        rb.xml.push_str(&format!(r#"<w:sdt xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:sdtPr>{info}{pr}</w:sdtPr><w:sdtContent>"#));
                    }
                }
                let combine = attr(child, "style-name").and_then(|n| ctx.styles.get("text", n)).map(|s| combine_xml(&s.text)).unwrap_or_default();
                let keep = rb.base_rpr.len();
                rb.base_rpr.push_str(&combine);
                // An automatic style's own properties: direct formatting of the span's runs (`Styles::id` gives its named parent).
                if let Some(n) = attr(child, "style-name") {
                    let own = ctx.styles.automatic_rpr("text", n);
                    rb.base_rpr.push_str(&own);
                }
                // Word writes the raise of `style:text-position="P% 100%"` as `w:position` in half points: P% of the font size (measured with
                // -SaveAs todocx: -60% of 12 pt is -14, 12.5% of 8 pt is 2, 14.2% of 7 pt is 2).
                if let Some(pct) = attr(child, "style-name").and_then(|n| text_prop(ctx.styles, "text", Some(n), "text-position")).and_then(|p| raise_percent(&p)) {
                    let st = &*ctx.styles;
                    let name = attr(child, "style-name");
                    let size = half_points(text_prop(st, "text", name, "font-size"))
                        .or_else(|| half_points(text_prop(st, "paragraph", rb.para_style.as_deref(), "font-size")))
                        .or_else(|| half_points(st.default_para.as_ref().and_then(|d| d.text.get("font-size").cloned())));
                    if let Some(size) = size {
                        let v = (pct / 100.0 * size as f64).round() as i64;
                        if v != 0 {
                            rb.base_rpr.push_str(&format!(r#"<w:position w:val="{v}"/>"#));
                        }
                    }
                }
                if sdt.as_deref() != Some("repeating") {
                    inline_content(child, ctx, rb, sid.as_deref().or(style_id));
                }
                rb.base_rpr.truncate(keep);
                if enclosure.is_some() {
                    rb.xml.push_str(r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#);
                } else if field.is_some() {
                    rb.xml.push_str("</w:fldSimple>");
                }
                match sdt.as_deref() {
                    Some("form") => rb.xml.push_str(r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#),
                    // The items of a repeating section were written; what the span held is not again.
                    Some("repeating") => {}
                    Some(_) => rb.xml.push_str("</w:sdtContent></w:sdt>"),
                    None => {}
                }
            }
            "s" => {
                let c = attr(child, "c").and_then(|v| v.parse().ok()).unwrap_or(1);
                if c > MAX_SPACES {
                    let reason = if ctx.in_cell > 0 { TABLE_TOO_LARGE } else { "ODT の空白の繰り返しが大きすぎます" }; // i18n-ok（読めないファイルの理由）
                    ctx.error.get_or_insert_with(|| reason.to_string());
                } else {
                    text_run(rb, style_id, &spaces_text(c));
                }
                rb.at_space = true;
            }
            "tab" => {
                run(rb, style_id, "<w:tab/>");
                rb.at_space = true;
            }
            "line-break" => {
                run(rb, style_id, "<w:br/>");
                rb.at_space = true;
            }
            "a" => {
                let href = attr(child, "href").unwrap_or("");
                let sid = attr(child, "style-name").and_then(|n| ctx.styles.id("text", n));
                if href.starts_with('#') {
                    rb.xml.push_str(&format!(r#"<w:hyperlink w:anchor="{}">"#, esc(&href[1..])));
                } else {
                    let rid = format!("rIdL{}", ctx.links.len() + 1);
                    ctx.links.push((rid.clone(), href.to_string()));
                    rb.xml.push_str(&format!(r#"<w:hyperlink r:id="{rid}">"#));
                }
                inline_content(child, ctx, rb, sid.as_deref().or(style_id));
                rb.xml.push_str("</w:hyperlink>");
            }
            "bookmark-start" | "bookmark" => {
                if let Some(name) = attr(child, "name") {
                    ctx.bookmark_id += 1;
                    rb.xml.push_str(&format!(r#"<w:bookmarkStart w:id="{}" w:name="{}"/>"#, ctx.bookmark_id, esc(name)));
                    if child.tag_name().name() == "bookmark" {
                        rb.xml.push_str(&format!(r#"<w:bookmarkEnd w:id="{}"/>"#, ctx.bookmark_id));
                    }
                }
            }
            "bookmark-end" => {}
            "note" => {
                let endnote = attr(child, "note-class") == Some("endnote");
                // ODF 1.3 6.3.2: `text:note-body` holds the footnote's paragraphs. Word writes the reference mark (`w:footnoteRef`)
                // as the first run of the footnote and the reference as a superscript run in the text.
                if let Some(body_node) = child.children().find(|c| is(*c, "note-body")) {
                    let mut body = String::new();
                    blocks(body_node, ctx, None, &mut body);
                    if !body.starts_with("<w:p>") {
                        body.insert_str(0, "<w:p/>");
                    }
                    let mark = if endnote { r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:endnoteRef/></w:r>"# } else { r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:footnoteRef/></w:r>"# };
                    if let Some(i) = body.find("</w:pPr>").filter(|i| body.find("</w:p>").is_none_or(|e| *i < e)) {
                        body.insert_str(i + "</w:pPr>".len(), mark);
                    } else if body.starts_with("<w:p>") {
                        body.insert_str("<w:p>".len(), mark);
                    }
                    // Word's reader of an .odt ends every footnote with one more, empty paragraph (measured: all 25 footnotes of a saved
                    // .odt are `w:footnote` with a final empty `w:p`; dropping them shortens the layout by a page).
                    body.push_str("<w:p/>");
                    let (list, tag) = if endnote { (&mut ctx.endnotes, "endnoteReference") } else { (&mut ctx.footnotes, "footnoteReference") };
                    list.push(body);
                    let id = list.len();
                    let custom = child.attributes().any(|a| a.name() == "custom-mark" && a.namespace() == Some("urn:ibis:office") && a.value() == "true");
                    let custom = if custom { r#" w:customMarkFollows="1""# } else { "" };
                    rb.xml.push_str(&format!(r#"<w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:{tag} w:id="{id}"{custom}/></w:r>"#));
                }
            }
            "math" if child.tag_name().namespace() == Some("urn:ibis:office") => {
                // A formula (`ibis:math`): the markup of Word's, put back as it is.
                if let Some(m) = child.children().find(|c| c.is_element()) {
                    rb.xml.push_str(&m.document().input_text()[m.range()]);
                }
            }
            "change-start" => {
                if let Some(id) = attr(child, "change-id").filter(|id| ctx.changes.get(*id).is_some_and(|c| c.0 != 1)) {
                    rb.open_changes.push((id.to_string(), rb.xml.len()));
                    // A change of formatting: the runs in it say what their formatting was (`w:rPrChange`).
                    if let Some((2, author, date, before)) = ctx.changes.get(id).cloned() {
                        ctx.change_id += 1;
                        rb.base_rpr.push_str(&format!(r#"<w:rPrChange w:id="{}" w:author="{}" w:date="{}"><w:rPr>{before}</w:rPr></w:rPrChange>"#, ctx.change_id, esc(&author), esc(&date)));
                    }
                }
            }
            "change-end" => {
                if let Some(id) = attr(child, "change-id")
                    && let Some(at) = rb.open_changes.iter().rposition(|(c, _)| c == id)
                {
                    let (_, start) = rb.open_changes.remove(at);
                    let (kind, author, date, _) = ctx.changes.get(id).cloned().unwrap_or_default();
                    if kind == 2 {
                        // The `w:rPrChange` the runs carried goes with the end of the change.
                        if let Some(at) = rb.base_rpr.rfind("<w:rPrChange ") {
                            rb.base_rpr.truncate(at);
                        }
                    } else {
                        ctx.change_id += 1;
                        let inner = rb.xml.split_off(start);
                        rb.xml.push_str(&format!(r#"<w:ins w:id="{}" w:author="{}" w:date="{}">{inner}</w:ins>"#, ctx.change_id, esc(&author), esc(&date)));
                    }
                }
            }
            "change" => {
                // A deletion: render the deleted inline runs (preserving spans/formatting) inside `w:del` with `w:delText`.
                // Nested `<text:change/>` encountered while already expanding a deletion is dropped (avoids chain/DAG blowup and nested `<w:del>`).
                if !ctx.in_deletion
                    && let Some(id) = attr(child, "change-id")
                    && let Some((author, date, del_node)) = ctx.deletion_nodes.get(id).cloned()
                {
                    ctx.in_deletion = true;
                    let blocks = deletion_blocks(del_node);
                    let mut del_rb = RunBuilder {
                        xml: String::new(),
                        at_space: rb.at_space,
                        base_rpr: rb.base_rpr.clone(),
                        para_style: rb.para_style.clone(),
                        open_changes: Vec::new(),
                    };
                    for b in &blocks {
                        let saved_base = del_rb.base_rpr.clone();
                        if let Some(sname) = attr(*b, "style-name")
                            && let Some(s) = ctx.styles.get("paragraph", sname)
                            && s.automatic
                            && !s.text.is_empty()
                        {
                            del_rb.base_rpr = rpr(&s.text, ctx.styles);
                        }
                        inline_content(*b, ctx, &mut del_rb, style_id);
                        del_rb.base_rpr = saved_base;
                    }
                    ctx.in_deletion = false;
                    if !del_rb.xml.is_empty() {
                        ctx.change_id += 1;
                        let del_xml = runs_to_del_text(&del_rb.xml);
                        rb.xml.push_str(&format!(r#"<w:del w:id="{}" w:author="{}" w:date="{}">{del_xml}</w:del>"#, ctx.change_id, esc(&author), esc(&date)));
                        // The white space of the text goes on collapsing past the deletion, as if it were not there (its text is in the region, not the
                        // paragraph): "Inline <change/> tail" has one space between the words, as Word shows it (#249 T24), not two once the deletion is accepted.
                    }
                }
            }
            // A comment (ODF 1.3 14.1 `office:annotation`): Word's `w:comment`, its range from here to the `office:annotation-end` of its name (none: the comment is at a point), whether it is
            // done and which it answers (the writer's `ibis:done`/`ibis:parent` and LibreOffice's `loext:resolved`/`loext:parent-name`) in commentsExtended.xml by the `w14:paraId` of its last paragraph.
            "annotation" => {
                let id = ctx.comments.len() as u32;
                let field = |name: &str| child.children().find(|c| is(*c, name)).and_then(|c| c.text()).unwrap_or("").to_string();
                let (author, date, initials) = (field("creator"), field("date"), field("creator-initials"));
                let mut body = String::new();
                blocks(child, ctx, None, &mut body);
                if body.is_empty() {
                    body.push_str("<w:p/>");
                }
                let para_id = format!("{:08X}", 0x1000_0000 + id);
                if let Some(at) = [body.rfind("<w:p>"), body.rfind("<w:p/>"), body.rfind("<w:p ")].into_iter().flatten().max() {
                    body.insert_str(at + "<w:p".len(), &format!(r#" w14:paraId="{para_id}""#));
                }
                let date = if date.is_empty() { String::new() } else { format!(r#" w:date="{}""#, esc(&date)) };
                ctx.comments.push(format!(r#"<w:comment w:id="{id}" w:author="{}" w:initials="{}"{date}>{body}</w:comment>"#, esc(&author), esc(&initials)));
                let parent = attr(child, "parent").or_else(|| attr(child, "parent-name")).map(str::to_string);
                let resolved = attr(child, "done") == Some("true")
                    || attr(child, "resolved") == Some("true")
                    || child.children().any(|c| is(c, "resolved") && c.text().map(str::trim) == Some("true"));
                ctx.comment_ex.push((para_id, parent, resolved));
                let name = attr(child, "name");
                if let Some(n) = name {
                    ctx.comment_names.insert(n.to_string(), id);
                }
                if name.is_some_and(|n| ctx.annotation_ends.contains(n)) {
                    rb.xml.push_str(&format!(r#"<w:commentRangeStart w:id="{id}"/>"#));
                } else {
                    rb.xml.push_str(&format!(r#"<w:commentRangeStart w:id="{id}"/><w:commentRangeEnd w:id="{id}"/><w:r><w:commentReference w:id="{id}"/></w:r>"#));
                }
            }
            "annotation-end" => {
                if let Some(id) = attr(child, "name").and_then(|n| ctx.comment_names.get(n)).copied() {
                    rb.xml.push_str(&format!(r#"<w:commentRangeEnd w:id="{id}"/><w:r><w:commentReference w:id="{id}"/></w:r>"#));
                }
            }
            "soft-page-break" | "tracked-changes" => {}
            "page-number" => field(rb, style_id, "PAGE", child),
            "page-count" => field(rb, style_id, "NUMPAGES", child),
            "frame" | "connector" | "line" | "custom-shape" | "g" | "rect" | "ellipse" => drawing(child, ctx, rb),
            "ruby" => {
                // `text:ruby` is `w:ruby` (the ruby text in `w:rt`, in its own character style; the size, the raise and the base size are
                // taken from the runs as for a .docx without `w:hps`). `style:ruby-align` is `w:rubyAlign` (ODF 1.3 §20.348 and
                // ECMA-376 §17.3.3.26 name the same five values).
                let align = attr(child, "style-name").and_then(|n| ctx.styles.get("ruby", n)).and_then(|s| s.ruby.get("ruby-align")).map(|a| match a.as_str() {
                    "left" => "left",
                    "right" => "right",
                    "distribute-letter" => "distributeLetter",
                    "distribute-space" => "distributeSpace",
                    _ => "center",
                });
                let mut base = RunBuilder { xml: String::new(), at_space: rb.at_space, base_rpr: rb.base_rpr.clone(), para_style: rb.para_style.clone(), open_changes: Vec::new() };
                for part in child.children().filter(|c| is(*c, "ruby-base")) {
                    inline_content(part, ctx, &mut base, style_id);
                }
                let mut text = RunBuilder { xml: String::new(), at_space: true, base_rpr: rb.base_rpr.clone(), para_style: rb.para_style.clone(), open_changes: Vec::new() };
                let mut rt_style: Option<&str> = None;
                for part in child.children().filter(|c| is(*c, "ruby-text")) {
                    let sid = attr(part, "style-name").and_then(|n| ctx.styles.id("text", n));
                    rt_style = attr(part, "style-name");
                    inline_content(part, ctx, &mut text, sid.as_deref().or(style_id));
                }
                if text.xml.is_empty() {
                    rb.xml.push_str(&base.xml);
                } else {
                    // `w:rubyPr` has five required children (CT_RubyPr). Word writes them as measured by todocx on 034 (five rubies, base
                    // 12 pt / ruby 6 pt and base 9 pt / ruby 4.5 pt): `hps` is the size of the ruby text in half points (the ruby-text style's
                    // font size), `hpsBaseText` the size of the base (the span in the base, else the paragraph style, else the default style),
                    // `hpsRaise` is the base size less 2 (22 for 24, 16 for 18; this is also the raise the docx reader takes without it), and
                    // `lid` the Asian language of the base (the default style has ja / JP: `ja-JP`).
                    let base_span = child.children().find(|c| is(*c, "ruby-base")).and_then(|b| b.children().find(|c| is(*c, "span"))).and_then(|sp| attr(sp, "style-name"));
                    let styles = &*ctx.styles;
                    let default = |key: &str| styles.default_para.as_ref().and_then(|d| d.text.get(key).cloned());
                    let size = |first: Option<&str>, family: &str, key: &str| {
                        first
                            .and_then(|n| half_points(text_prop(styles, "text", Some(n), key).or_else(|| text_prop(styles, family, Some(n), key))))
                            .or_else(|| half_points(text_prop(styles, "paragraph", rb.para_style.as_deref(), key)))
                            .or_else(|| half_points(default(key)))
                    };
                    let base_half = size(base_span, "text", "font-size-asian").or_else(|| size(base_span, "text", "font-size")).unwrap_or(20);
                    let rt_half = size(rt_style, "text", "font-size-asian").or_else(|| size(rt_style, "text", "font-size")).unwrap_or(base_half / 2);
                    let lang = |first: Option<&str>, key: &str| {
                        first
                            .and_then(|n| text_prop(styles, "text", Some(n), key))
                            .or_else(|| text_prop(styles, "paragraph", rb.para_style.as_deref(), key))
                            .or_else(|| default(key))
                    };
                    let lid = match (lang(base_span, "language-asian"), lang(base_span, "country-asian")) {
                        (Some(l), Some(c)) if l != "none" => format!("{l}-{c}"),
                        (Some(l), None) if l != "none" => l,
                        _ => "ja-JP".to_string(),
                    };
                    let align = align.unwrap_or("center");
                    let pr = format!(
                        r#"<w:rubyPr><w:rubyAlign w:val="{align}"/><w:hps w:val="{rt_half}"/><w:hpsRaise w:val="{}"/><w:hpsBaseText w:val="{base_half}"/><w:lid w:val="{lid}"/></w:rubyPr>"#,
                        base_half.saturating_sub(2)
                    );
                    rb.xml.push_str(&format!("<w:r><w:ruby>{pr}<w:rt>{}</w:rt><w:rubyBase>{}</w:rubyBase></w:ruby></w:r>", text.xml, base.xml));
                }
                rb.at_space = base.at_space;
            }
            _ => inline_content(child, ctx, rb, style_id),
        }
}

fn field(rb: &mut RunBuilder, style_id: Option<&str>, instr: &str, node: Node) {
    let shown: String = node.descendants().filter(|d| d.is_text()).filter_map(|d| d.text()).collect();
    let shown = if shown.trim().is_empty() { "1".to_string() } else { shown };
    run(rb, style_id, r#"<w:fldChar w:fldCharType="begin"/>"#);
    run(rb, style_id, &format!(r#"<w:instrText xml:space="preserve"> {instr} </w:instrText>"#));
    run(rb, style_id, r#"<w:fldChar w:fldCharType="separate"/>"#);
    text_run(rb, style_id, &shown);
    run(rb, style_id, r#"<w:fldChar w:fldCharType="end"/>"#);
    rb.at_space = false;
}

// ---------------------------------------------------------------------------------------------------------------------------------
// drawing objects: frames (pictures, text boxes), connectors and lines, anchored to a paragraph, the page or a character

fn percent_alpha(v: Option<&String>) -> String {
    match v.and_then(|s| s.trim_end_matches('%').parse::<f64>().ok()) {
        Some(p) if p < 100.0 => format!(r#"<a:alpha val="{}"/>"#, (p * 1000.0).round() as i64),
        _ => String::new(),
    }
}

fn fill_xml(g: &Props) -> String {
    match g.get("fill").map(String::as_str) {
        Some("solid") => {
            let c = g.get("fill-color").map(|c| c.trim_start_matches('#').to_uppercase()).unwrap_or_else(|| "729FCF".into());
            format!(r#"<a:solidFill><a:srgbClr val="{c}">{}</a:srgbClr></a:solidFill>"#, percent_alpha(g.get("opacity")))
        }
        _ => "<a:noFill/>".to_string(),
    }
}

/// The outline of a text box from the graphic style's `fo:border` ("0.04in double #000000"). Word reads that border as the shape's outline
/// (a Word-written ODF with `fo:border="0.03999in double #000000"` is `a:ln w="36566" cmpd="dbl"` in the docx Word saves from it; measured
/// by saving the ODT as docx); `none` or a border of width 0 is no outline.
fn border_line_xml(g: &Props) -> Option<String> {
    let border = g.get("border")?;
    let mut parts = border.split_whitespace();
    let (w, style, color) = (parts.next()?, parts.next()?, parts.next()?);
    let w = emu(w)?;
    if w <= 0 || style == "none" || style == "hidden" {
        return None;
    }
    let cmpd = if style == "double" { r#" cmpd="dbl""# } else { "" };
    let dash = match style {
        "dashed" => r#"<a:prstDash val="dash"/>"#,
        "dotted" => r#"<a:prstDash val="sysDot"/>"#,
        _ => r#"<a:prstDash val="solid"/>"#,
    };
    Some(format!(r#"<a:ln w="{w}"{cmpd}><a:solidFill><a:srgbClr val="{}"/></a:solidFill>{dash}</a:ln>"#, color.trim_start_matches('#').to_uppercase()))
}

fn line_xml(g: &Props) -> String {
    match g.get("stroke").map(String::as_str) {
        Some("none") | None => "<a:ln><a:noFill/></a:ln>".to_string(),
        Some(kind) => {
            let w = g.get("stroke-width").and_then(|v| emu(v)).unwrap_or(9525).max(1);
            let c = g.get("stroke-color").map(|c| c.trim_start_matches('#').to_uppercase()).unwrap_or_else(|| "000000".into());
            let dash = if kind == "dash" { r#"<a:prstDash val="dash"/>"# } else { "" };
            let cap = match g.get("stroke-linecap").map(String::as_str) {
                Some("round") => r#" cap="rnd""#,
                Some("square") => r#" cap="sq""#,
                _ => "",
            };
            format!(r#"<a:ln w="{w}"{cap}><a:solidFill><a:srgbClr val="{c}">{}</a:srgbClr></a:solidFill>{dash}</a:ln>"#, percent_alpha(g.get("stroke-opacity")))
        }
    }
}

/// `wp:anchor` (or `wp:inline`) holding `graphic`, placed as the graphic style `g` and the anchor type say.
#[allow(clippy::too_many_arguments)]
fn anchored(ctx: &mut Ctx, node: Node, g: &Props, x: i64, y: i64, cx: i64, cy: i64, graphic: &str, name: &str) -> String {
    // A shape of a group is not anchored by itself: the group is.
    if let Some(collect) = ctx.group_collect.as_mut() {
        for (open, close) in [("<wps:wsp>", "</wps:wsp>"), ("<pic:pic>", "</pic:pic>")] {
            if let (Some(a), Some(b)) = (graphic.find(open), graphic.rfind(close)) {
                let inner = graphic[a..b + close.len()].replacen(r#"<a:off x="0" y="0"/>"#, &format!(r#"<a:off x="{x}" y="{y}"/>"#), 1);
                collect.push((x, y, cx, cy, inner));
                break;
            }
        }
        return String::new();
    }
    ctx.drawing_id += 1;
    let id = ctx.drawing_id;
    let name = esc(name);
    let anchor_type = attr(node, "anchor-type").or_else(|| ctx.group.as_ref().and_then(|(_, a)| a.as_deref())).unwrap_or("paragraph");
    if anchor_type == "as-char" {
        return format!(r#"<w:drawing><wp:inline distT="0" distB="0" distL="0" distR="0"><wp:extent cx="{cx}" cy="{cy}"/><wp:docPr id="{id}" name="{name}"/><wp:cNvGraphicFramePr/>{graphic}</wp:inline></w:drawing>"#);
    }
    let rel_h = match g.get("horizontal-rel").map(String::as_str).unwrap_or(if anchor_type == "page" { "page" } else { "paragraph" }) {
        "page" | "page-start-margin" | "page-end-margin" => "page",
        "page-content" => "margin",
        "char" => "character",
        _ => "column",
    };
    let rel_v = match g.get("vertical-rel").map(String::as_str).unwrap_or(if anchor_type == "page" { "page" } else { "paragraph" }) {
        "page" | "page-start-margin" | "page-end-margin" => "page",
        "page-content" => "margin",
        "line" | "char" | "text" | "baseline" => "line",
        _ => "paragraph",
    };
    let pos_h = match g.get("horizontal-pos").map(String::as_str) {
        Some("center") => "<wp:align>center</wp:align>".to_string(),
        Some("right") | Some("outside") => "<wp:align>right</wp:align>".to_string(),
        Some("left") | Some("inside") => "<wp:align>left</wp:align>".to_string(),
        _ => format!("<wp:posOffset>{x}</wp:posOffset>"),
    };
    let pos_v = match g.get("vertical-pos").map(String::as_str) {
        Some("middle") => "<wp:align>center</wp:align>".to_string(),
        Some("bottom") => "<wp:align>bottom</wp:align>".to_string(),
        Some("top") => "<wp:align>top</wp:align>".to_string(),
        _ => format!("<wp:posOffset>{y}</wp:posOffset>"),
    };
    let wrap_mode = g.get("wrap").map(String::as_str);
    let square = matches!(wrap_mode, Some("left" | "right" | "biggest" | "parallel" | "dynamic"));
    // ODF 1.3 §20.390 `style:wrap`: `left`/`right`/`biggest`/`parallel`/`dynamic` map to `wp:wrapSquare` with matching `wrapText`,
    // `none` (no text beside the frame) maps to `wp:wrapTopAndBottom`, and `run-through` maps to `wp:wrapNone`.
    let wrap = match wrap_mode {
        Some("left") => r#"<wp:wrapSquare wrapText="left"/>"#,
        Some("right") => r#"<wp:wrapSquare wrapText="right"/>"#,
        Some("biggest") => r#"<wp:wrapSquare wrapText="largest"/>"#,
        Some("parallel") | Some("dynamic") => r#"<wp:wrapSquare wrapText="bothSides"/>"#,
        Some("none") => "<wp:wrapTopAndBottom/>",
        _ => "<wp:wrapNone/>",
    };
    let behind = g.get("run-through").map(String::as_str) == Some("background") && !square;
    // ODF 1.3 §20.198..201 `fo:margin-*` (with `fo:margin` shorthand fallback): distance from text in EMU (`distT`/`distB`/`distL`/`distR`).
    let shorthand: Vec<i64> = g.get("margin").map(|v| v.split_whitespace().filter_map(emu).collect()).unwrap_or_default();
    let (sh_t, sh_r, sh_b, sh_l) = match shorthand.as_slice() {
        [all] => (Some(*all), Some(*all), Some(*all), Some(*all)),
        [v, h] => (Some(*v), Some(*h), Some(*v), Some(*h)),
        [t, h, b] => (Some(*t), Some(*h), Some(*b), Some(*h)),
        [t, r, b, l, ..] => (Some(*t), Some(*r), Some(*b), Some(*l)),
        _ => (None, None, None, None),
    };
    let dist_t = g.get("margin-top").and_then(|v| emu(v)).or(sh_t).unwrap_or(0).max(0);
    let dist_b = g.get("margin-bottom").and_then(|v| emu(v)).or(sh_b).unwrap_or(0).max(0);
    let dist_l = g.get("margin-left").and_then(|v| emu(v)).or(sh_l).unwrap_or(114_300).max(0);
    let dist_r = g.get("margin-right").and_then(|v| emu(v)).or(sh_r).unwrap_or(114_300).max(0);
    let z = attr(node, "z-index").and_then(|v| v.parse::<i64>().ok()).unwrap_or(id as i64).rem_euclid(4_000_000_000);
    format!(
        r#"<w:drawing><wp:anchor distT="{dist_t}" distB="{dist_b}" distL="{dist_l}" distR="{dist_r}" simplePos="0" relativeHeight="{z}" behindDoc="{}" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="{rel_h}">{pos_h}</wp:positionH><wp:positionV relativeFrom="{rel_v}">{pos_v}</wp:positionV><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="0" t="0" r="0" b="0"/>{wrap}<wp:docPr id="{id}" name="{name}"/><wp:cNvGraphicFramePr/>{graphic}</wp:anchor></w:drawing>"#,
        if behind { 1 } else { 0 }
    )
}

/// The position and the `a:xfrm` attribute of the turn of an object of `cx` x `cy` whose `draw:transform` says where it is (Word writes
/// `translate(-w/2 -h/2) rotate(a) translate(cx cy)` for a turned shape and takes `svg:x`/`svg:y` off).
fn transformed(node: Node, x: i64, y: i64, cx: i64, cy: i64, mirrored_once: bool) -> (i64, i64, String) {
    let Some(t) = attr(node, "transform") else { return (x, y, String::new()) };
    let (mx, my, angle) = crate::odp_shape::placed_box(t, cx as f64, cy as f64, emu);
    let rot = crate::odp_shape::flip_ooxml_rotation(crate::odp_shape::ooxml_rotation(angle), mirrored_once);
    (((mx - cx as f64 / 2.0).round()) as i64, ((my - cy as f64 / 2.0).round()) as i64, if rot != 0 { format!(r#" rot="{rot}""#) } else { String::new() })
}

/// The `vert`, `anchor` and `anchorCtr` attributes of a shape's `wps:bodyPr`, from the shape's `style:writing-mode` (its
/// `style:paragraph-properties`) and the text area's `draw:textarea-vertical-align` / `-horizontal-align`. Measured with -SaveAs todocx on
/// text boxes and custom shapes (all 3 x 3 aligns of lr-tb, tb-rl, sideways-rl, rl-tb, tb-lr and lr; frames and shapes alike): `tb-rl` is
/// `eaVert`, `sideways-rl` is `vert`, every other mode is `horz`. In `horz` the anchor is the vertical align (top `t`, middle `ctr`, bottom
/// `b`) and `anchorCtr` is 1 for a centred horizontal align. In the vertical modes the two swap their axes: the anchor is the horizontal
/// align (right `t`, centre `ctr`, left `b`) and `anchorCtr` is 1 for a middle vertical align. The last is the autofit child.
fn body_pr_direction(ctx: &Ctx, node: Node, g: &Props) -> (String, &'static str, &'static str, &'static str) {
    let mode = attr(node, "style-name").and_then(|n| ctx.styles.graphic_writing_mode(n));
    let vert = match mode.as_deref() {
        Some("tb-rl") => r#" vert="eaVert""#,
        Some("sideways-rl") => r#" vert="vert""#,
        _ => "",
    };
    let va = g.get("textarea-vertical-align").map(String::as_str);
    let ha = g.get("textarea-horizontal-align").map(String::as_str);
    let (anchor, centred) = if vert.is_empty() {
        (
            match va {
                Some("middle") => "ctr",
                Some("bottom") => "b",
                _ => "t",
            },
            ha == Some("center"),
        )
    } else {
        (
            match ha {
                Some("center") => "ctr",
                Some("left") => "b",
                _ => "t",
            },
            va == Some("middle"),
        )
    };
    // `draw:auto-grow-height` is the autofit child: `true` is `a:spAutoFit` (the shape grows to its text), `false` is `a:noAutofit` (measured:
    // 4 text boxes true, 97 shapes and boxes false; an unset one has no child).
    let autofit = match g.get("auto-grow-height").map(String::as_str) {
        Some("true") => "<a:spAutoFit/>",
        Some("false") => "<a:noAutofit/>",
        _ => "",
    };
    (vert.to_string(), anchor, if centred { r#" anchorCtr="1""# } else { "" }, autofit)
}

/// The formula of a formula object (`draw:object` whose `content.xml` is MathML: a `math` element, or the `math:math` of an office document), as Word's markup of it.
fn formula_of(ctx: &Ctx, object: Node) -> Option<String> {
    let dir = attr(object, "href")?.trim_start_matches("./").trim_end_matches('/').to_string();
    let bytes = ctx.archive.read(&format!("{dir}/content.xml")).ok().flatten()?;
    let text = String::from_utf8(bytes).ok()?;
    let doc = crate::parse_lenient(&text, false)?;
    let math = doc.descendants().find(|n| n.is_element() && n.tag_name().name() == "math" && n.tag_name().namespace() == Some(ibis_formats::mathml::MATHML_NS))?;
    let (m, display) = ibis_formats::mathml::read_mathml(math);
    Some(if display { ibis_formats::math_xml::write_math(&m) } else { ibis_formats::math_xml::write_math_inline(&m) })
}

// limit-ok: the nodes are those of a content.xml whose element nesting past MAX_ELEMENT_NESTING was refused at the start of the reading (`check_nesting`, lib.rs)
fn drawing<'a>(node: Node<'a, 'a>, ctx: &mut Ctx<'a>, rb: &mut RunBuilder) {
    // Only an object anchored as a character is part of the text (ODF 1.3 §6.1.2 collapses white space between characters). One anchored to the paragraph, the page or a
    // character floats outside the line, so the white space around it in the XML (the line break and the indent after a frame at a paragraph's start) collapses as if it
    // were not there: Word drops it (#249 T15), and a frame at the start leaves the paragraph's start without a space.
    let as_char = attr(node, "anchor-type").or_else(|| ctx.group.as_ref().and_then(|(_, a)| a.as_deref())).unwrap_or("paragraph") == "as-char";
    let mut g = attr(node, "style-name").map(|n| ctx.styles.graphic(n)).unwrap_or_default();
    if let Some((group, _)) = &ctx.group {
        for k in ["horizontal-rel", "vertical-rel", "horizontal-pos", "vertical-pos", "wrap", "run-through"] {
            if !g.contains_key(k) {
                if let Some(v) = group.get(k) {
                    g.insert(k.to_string(), v.clone());
                }
            }
        }
    }
    // A picture's own name (the writer's `ibis:picture-name`: Word's names need not be one each, as `draw:name` must), else the frame's.
    let name = attr(node, "picture-name").or_else(|| attr(node, "name")).unwrap_or("Shape").to_string();
    // Word's watermark and 原稿用紙 in a header (as the .odt writer writes them: a Fontwork shape named `PowerPlusWaterMarkObject…`, a group named `Genko:…`) are the document's.
    if ctx.group.is_none() {
        let found = match node.tag_name().name() {
            "custom-shape" if name.starts_with("PowerPlusWaterMarkObject") => {
                let text: String = node.children().filter(|c| is(*c, "p")).map(|p| p.descendants().filter(|t| t.is_text()).map(|t| t.text().unwrap_or("")).collect::<String>()).collect::<Vec<_>>().join("\n");
                let font = attr(node, "text-style-name").and_then(|n| ctx.styles.get("paragraph", n)).and_then(|s| s.text.get("font-family").cloned()).map(|f| f.trim_matches(|c| c == '\'' || c == '"').to_string()).unwrap_or_default();
                let color = g.get("fill-color").and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok()).map_or(ibis_doc_model::Rgb(0xC0C0C0), ibis_doc_model::Rgb);
                let semitransparent = g.get("opacity").and_then(|o| o.trim_end_matches('%').parse::<f32>().ok()).is_some_and(|o| o < 99.0);
                let (cx, cy) = (attr(node, "width").and_then(emu).unwrap_or(0), attr(node, "height").and_then(emu).unwrap_or(0));
                let rotation = attr(node, "transform").map(|t| crate::odp_shape::placed_box(t, cx as f64, cy as f64, emu).2).map_or(0, |a| (crate::odp_shape::ooxml_rotation(a) as f64 / 60_000.0).round() as i32);
                let size = (cx > 0 && cy > 0).then(|| (((cx as f64) / 127.0).round() as u32, ((cy as f64) / 127.0).round() as u32));
                Some(Behind::Watermark(ibis_doc_model::Watermark { text, font, color, semitransparent, rotation, size }))
            }
            "g" if name.starts_with("Genko:") => {
                let color = node
                    .children()
                    .filter(|c| c.is_element())
                    .find_map(|c| attr(c, "style-name").map(|n| ctx.styles.graphic(n)).and_then(|p| p.get("stroke-color").cloned()))
                    .and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok())
                    .map_or(ibis_doc_model::GenkoPaper::DEFAULT_COLOR, ibis_doc_model::Rgb);
                ibis_doc_model::GenkoPaper::from_name(&name, color).map(Behind::Genko)
            }
            _ => None,
        };
        if let Some(b) = found {
            rb.xml.push_str(&format!("<!--ibis-behind {}-->", ctx.behind.len()));
            ctx.behind.push(b);
            return;
        }
    }
    let xml = match node.tag_name().name() {
        "frame" => {
            let (Some(cx), Some(cy)) = (attr(node, "width").and_then(emu), attr(node, "height").and_then(emu)) else { return };
            let x = attr(node, "x").and_then(emu).unwrap_or(0);
            let y = attr(node, "y").and_then(emu).unwrap_or(0);
            let (x, y, rot) = transformed(node, x, y, cx, cy, false);
            if let Some(image) = node.children().find(|c| is(*c, "image")) {
                let Some(href) = attr(image, "href") else { return };
                let Ok(Some(bytes)) = ctx.archive.read(href) else { return };
                let ext = href.rsplit('.').next().unwrap_or("png").to_lowercase();
                let file = format!("image{}.{}", ctx.images.len() + 1, ext);
                ctx.images.push(Image { name: file, bytes });
                let rid = format!("rIdI{}", ctx.images.len());
                let id = ctx.drawing_id + 1;
                // `fo:clip="rect(top, right, bottom, left)"` is the crop, in lengths of the picture at its own size (its pixels at its
                // density): Word writes it as `a:srcRect` in 1/100000 of that size (t 10654 for 1.14778 in of a 2370 px picture of 220 dpi).
                let src_rect = {
                    let inner = g.get("clip").and_then(|c| c.trim().strip_prefix("rect(")?.strip_suffix(')'));
                    let sides: Vec<i64> = inner.map(|i| i.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()).filter_map(emu).collect()).unwrap_or_default();
                    let size = ctx.images.last().and_then(|i| crate::odp_shape::picture_size(&i.bytes));
                    match (size, sides.len()) {
                        (Some((pw, ph)), 4) => {
                            let frac = |v: i64, total: f64| ((v as f64 / (total * 12_700.0)) * 100_000.0).round().clamp(0.0, 99_000.0) as i64;
                            let (t, r, b, l) = (frac(sides[0], ph), frac(sides[1], pw), frac(sides[2], ph), frac(sides[3], pw));
                            [("l", l), ("t", t), ("r", r), ("b", b)].iter().filter(|(_, v)| *v != 0).fold(String::new(), |mut a, (k, v)| {
                                a.push_str(&format!(r#" {k}="{v}""#));
                                a
                            })
                        }
                        _ => String::new(),
                    }
                };
                let src_rect = if src_rect.is_empty() { String::new() } else { format!("<a:srcRect{src_rect}/>") };
                // `draw:image-opacity` (ODF 1.3 20.110): the picture's transparency, `a:alphaModFix` (GitHub issue #365).
                let blip = crate::odp_style::blip(&rid, g.get("image-opacity").and_then(|v| crate::odp_style::percent(v)));
                // The picture's look as a `.docx` has it (the writer's `ibis:look-*`, DrawingML): each a well-formed fragment of `a:` elements, else left out.
                let look = |name: &str| attr(node, name).filter(|v| drawingml_fragment(v)).unwrap_or("");
                let xfrm_attrs = attr(node, "look-xfrm").filter(|v| v.split_whitespace().all(|w| w.split_once('=').is_some_and(|(k, v)| matches!(k, "rot" | "flipH" | "flipV") && v.trim_matches('"').chars().all(|c| c.is_ascii_digit() || c == '-')))).unwrap_or("");
                let src_rect = match look("look-src-rect") {
                    "" => src_rect,
                    v => v.to_string(),
                };
                let blip = match look("look-blip") {
                    "" => blip,
                    v if blip.ends_with("/>") => format!("{}>{v}</a:blip>", &blip[..blip.len() - 2]),
                    v => blip.replacen("</a:blip>", &format!("{v}</a:blip>"), 1),
                };
                let sp_pr = match look("look-sp-pr") {
                    "" => r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.to_string(),
                    v => v.to_string(),
                };
                let (mirror_h, mirror_v) = crate::odp_style::parse_image_mirror(g.get("mirror").map(String::as_str));
                let mirror = format!("{}{}", if mirror_h { r#" flipH="1""# } else { "" }, if mirror_v { r#" flipV="1""# } else { "" });
                // When `ibis:look-xfrm` is present it already carries the full `rot`/`flipH`/`flipV` of `PictureLook`, so do not re-apply `style:mirror`.
                let rot = if xfrm_attrs.is_empty() { format!("{rot}{mirror}") } else { format!(" {xfrm_attrs}") };
                let graphic = format!(
                    r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{id}" name="{0}"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill>{blip}{src_rect}<a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>{sp_pr}</pic:spPr></pic:pic></a:graphicData></a:graphic>"#,
                    esc(&name)
                );
                let mut drawing = anchored(ctx, node, &g, x, y, cx, cy, &graphic.replacen("<pic:spPr><a:xfrm>", &format!("<pic:spPr><a:xfrm{rot}>"), 1), &name);
                // Decorative (`a1611:decorative` in `wp:docPr`) and the room its effects take (`wp:effectExtent`), as Word has them.
                if attr(node, "decorative") == Some("true")
                    && let Some(at) = drawing.find("<wp:docPr ").and_then(|i| drawing[i..].find("/>").map(|e| i + e))
                {
                    drawing.replace_range(at..at + 2, r#"><a:extLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:ext uri="{C183D7F6-B498-43B3-948B-1728B52AA6E4}"><a1611:decorative xmlns:a1611="http://schemas.microsoft.com/office/drawing/2016/11/main" val="1"/></a:ext></a:extLst></wp:docPr>"#);
                }
                if let Some([l, t, r, b]) = attr(node, "effect-extent").and_then(|v| v.split_whitespace().map(|n| n.parse::<i64>().ok()).collect::<Option<Vec<_>>>()).and_then(|v| <[i64; 4]>::try_from(v).ok()) {
                    let extent = format!(r#"<wp:effectExtent l="{l}" t="{t}" r="{r}" b="{b}"/>"#);
                    match drawing.find("<wp:effectExtent ").and_then(|i| drawing[i..].find("/>").map(|e| (i, i + e + 2))) {
                        Some((s, e)) => drawing.replace_range(s..e, &extent),
                        None => {
                            if let Some(i) = drawing.find("<wp:extent ").and_then(|i| drawing[i..].find("/>").map(|e| i + e + 2)) {
                                drawing.insert_str(i, &extent);
                            }
                        }
                    }
                }
                drawing
            } else if let Some(m) = node.children().find(|c| is(*c, "object")).and_then(|o| formula_of(ctx, o)) {
                // A formula object (MathML): Word's formula in the line (`m:oMath`), or on a line of its own (`m:oMathPara`).
                rb.xml.push_str(&m);
                return;
            } else if let Some(obj) = node.children().find(|c| is(*c, "object")) {
                // A chart object (`Object N/content.xml`): the same reader and `c:chartSpace` writer as the charts of a presentation.
                let Some(href) = attr(obj, "href") else { return };
                let dir = href.trim_start_matches("./").trim_end_matches('/');
                let Ok(Some(bytes)) = ctx.archive.read(&format!("{dir}/content.xml")) else { return };
                let Some(content) = String::from_utf8(bytes).ok() else { return };
                // The chart as the document had it (`ibis-chart.xml`, decision D1), where the file has it; else what ODF's chart says.
                let exact = ctx.archive.read(&format!("{dir}/ibis-chart.xml")).ok().flatten().and_then(|b| String::from_utf8(b).ok());
                let xml = match exact {
                    Some(x) => x,
                    None => {
                        let Some(chart) = crate::ods::chart::read_chart(&content, &[]) else { return };
                        ibis_formats::xls_chart::chart_xml(&chart, &crate::ods::chart::OdsCells { tables: Vec::new(), formats: Default::default() }, &|n| format!("Series{n}"))
                    }
                };
                ctx.charts.push(xml);
                let rid = format!("rIdC{}", ctx.charts.len());
                let id = ctx.drawing_id + 1;
                let name = attr(node, "name").map(str::to_string).unwrap_or_else(|| format!("Chart {id}"));
                let graphic = format!(r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="{rid}"/></a:graphicData></a:graphic>"#);
                anchored(ctx, node, &g, x, y, cx, cy, &graphic, &name)
            } else if let Some(tb) = node.children().find(|c| is(*c, "text-box")) {
                let mut body = String::new();
                blocks(tb, ctx, None, &mut body);
                if body.is_empty() {
                    body.push_str("<w:p/>");
                }
                let pad = |side: &str| g.get(&format!("padding-{side}")).or(g.get("padding")).and_then(|v| emu(v)).unwrap_or(0);
                // A text box without `draw:fill` is filled with its `fo:background-color` (Word saving an ODT as docx: 47 text boxes, `#ffffff` 45,
                // `#00b050`, `#f2f2f2` give `a:solidFill` of that colour; `transparent` 25 give `a:noFill`).
                let fill = match (g.get("fill"), g.get("background-color")) {
                    (None, Some(c)) if c.starts_with('#') && c.len() == 7 => {
                        format!(r#"<a:solidFill><a:srgbClr val="{}">{}</a:srgbClr></a:solidFill>"#, c[1..].to_uppercase(), percent_alpha(g.get("opacity")))
                    }
                    _ => fill_xml(&g),
                };
                let line = border_line_xml(&g).unwrap_or_else(|| line_xml(&g));
                let (vert, anchor, anchor_ctr, autofit) = body_pr_direction(ctx, node, &g);
                let graphic = format!(
                    r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr txBox="1"/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom>{fill}{line}</wps:spPr><wps:txbx><w:txbxContent>{body}</w:txbxContent></wps:txbx><wps:bodyPr{vert} lIns="{}" tIns="{}" rIns="{}" bIns="{}" anchor="{anchor}"{anchor_ctr}>{autofit}</wps:bodyPr></wps:wsp></a:graphicData></a:graphic>"#,
                    pad("left"),
                    pad("top"),
                    pad("right"),
                    pad("bottom")
                );
                anchored(ctx, node, &g, x, y, cx, cy, &graphic.replacen("<wps:spPr><a:xfrm>", &format!("<wps:spPr><a:xfrm{rot}>"), 1), &name)
            } else {
                return;
            }
        }
        "custom-shape" => {
            let (Some(cx), Some(cy)) = (attr(node, "width").and_then(emu), attr(node, "height").and_then(emu)) else { return };
            let x = attr(node, "x").and_then(emu).unwrap_or(0);
            let y = attr(node, "y").and_then(emu).unwrap_or(0);
            let eg = node.children().find(|c| is(*c, "enhanced-geometry"));
            // The shape mirrored (`draw:mirror-horizontal`, `-vertical` of its geometry) is flipped.
            let mirror_h = eg.and_then(|e| attr(e, "mirror-horizontal")) == Some("true");
            let mirror_v = eg.and_then(|e| attr(e, "mirror-vertical")) == Some("true");
            let (x, y, rot) = transformed(node, x, y, cx, cy, mirror_h != mirror_v);
            let mirror = format!("{}{}", if mirror_h { r#" flipH="1""# } else { "" }, if mirror_v { r#" flipV="1""# } else { "" });
            // The geometry as the equations and the path of the file give it for the shape's size (in 1/100 mm).
            let geometry = eg.and_then(|eg| crate::enhanced_geometry::evaluate_in(eg, (cx as f64 / 360.0, cy as f64 / 360.0), true));
            let (geom_xml, text_rect) = match &geometry {
                // Word reads an equation-free path that is exactly the rectangle of the view box (what it writes for
                // `prstGeom rect`) as the preset rectangle, not as a custom path (measured with its ODT -> DOCX save).
                _ if eg.is_some_and(is_plain_rect_path) => (r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.to_string(), None),
                Some(geo) => {
                    let rect = geo.text_area.map(|(l, t, r, b)| {
                        let f = |v: f64, e: i64| (v * e as f64).round() as i64;
                        format!(r#"<a:rect l="{}" t="{}" r="{}" b="{}"/>"#, f(l, cx), f(t, cy), f(r, cx), f(b, cy))
                    });
                    (format!(r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/>{}<a:pathLst>{}</a:pathLst></a:custGeom>"#, rect.as_deref().unwrap_or(r#"<a:rect l="0" t="0" r="r" b="b"/>"#), geo.paths), rect)
                }
                None => (r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.to_string(), None),
            };
            let _ = text_rect;
            let has_text = node.children().any(|c| is(c, "p") || is(c, "h") || is(c, "list"));
            let mut body = String::new();
            if has_text {
                blocks(node, ctx, None, &mut body);
            }
            let pad = |side: &str| g.get(&format!("padding-{side}")).or(g.get("padding")).and_then(|v| emu(v)).unwrap_or(0);
            let (fill, line) = (fill_xml(&g), line_xml(&g));
            let (vert, anchor, anchor_ctr, autofit) = body_pr_direction(ctx, node, &g);
            let txbx = if body.is_empty() { String::new() } else { format!("<wps:txbx><w:txbxContent>{body}</w:txbxContent></wps:txbx>") };
            let graphic = format!(
                r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>{geom_xml}{fill}{line}</wps:spPr>{txbx}<wps:bodyPr{vert} lIns="{}" tIns="{}" rIns="{}" bIns="{}" anchor="{anchor}"{anchor_ctr}>{autofit}</wps:bodyPr></wps:wsp></a:graphicData></a:graphic>"#,
                pad("left"),
                pad("top"),
                pad("right"),
                pad("bottom")
            );
            anchored(ctx, node, &g, x, y, cx, cy, &graphic.replacen("<wps:spPr><a:xfrm>", &format!("<wps:spPr><a:xfrm{rot}{mirror}>"), 1), &name)
        }
        "connector" | "line" => {
            let get = |k: &str| attr(node, k).and_then(emu);
            let (Some(x1), Some(y1), Some(x2), Some(y2)) = (get("x1"), get("y1"), get("x2"), get("y2")) else { return };
            let (x, y) = (x1.min(x2), y1.min(y2));
            let (cx, cy) = ((x2 - x1).abs(), (y2 - y1).abs());
            let flip = format!("{}{}", if x2 < x1 { r#" flipH="1""# } else { "" }, if y2 < y1 { r#" flipV="1""# } else { "" });
            let line = line_xml(&g);
            let graphic = format!(
                r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvCnPr/><wps:spPr><a:xfrm{flip}><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="line"><a:avLst/></a:prstGeom>{line}</wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic>"#
            );
            anchored(ctx, node, &g, x, y, cx, cy, &graphic, &name)
        }
        "g" => {
            let outer = ctx.group.take();
            let anchor = attr(node, "anchor-type").map(str::to_string).or_else(|| outer.as_ref().and_then(|(_, a)| a.clone()));
            ctx.group = Some((g.clone(), anchor));
            // A group inside a group is part of the group; the outermost makes the `wpg:wgp`.
            let outermost = ctx.group_collect.is_none();
            if outermost {
                ctx.group_collect = Some(Vec::new());
            }
            for child in node.children().filter(|c| c.is_element()) {
                drawing(child, ctx, rb);
            }
            let collected = if outermost { ctx.group_collect.take() } else { None };
            let own_group = ctx.group.take();
            ctx.group = outer;
            if let Some(members) = collected.filter(|m| !m.is_empty()) {
                let (x0, y0) = (members.iter().map(|m| m.0).min().unwrap_or(0), members.iter().map(|m| m.1).min().unwrap_or(0));
                let (x1, y1) = (members.iter().map(|m| m.0 + m.2).max().unwrap_or(0), members.iter().map(|m| m.1 + m.3).max().unwrap_or(0));
                let (w, h) = ((x1 - x0).max(1), (y1 - y0).max(1));
                let inner: String = members.into_iter().map(|m| m.4).collect();
                let graphic = format!(
                    r#"<a:graphic><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"><wpg:wgp xmlns:wpg="http://schemas.microsoft.com/office/word/2010/wordprocessingGroup"><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x="{x0}" y="{y0}"/><a:ext cx="{w}" cy="{h}"/><a:chOff x="{x0}" y="{y0}"/><a:chExt cx="{w}" cy="{h}"/></a:xfrm></wpg:grpSpPr>{inner}</wpg:wgp></a:graphicData></a:graphic>"#
                );
                let name = attr(node, "name").unwrap_or("Group").to_string();
                let gprops = own_group.map(|(p, _)| p).unwrap_or_default();
                let xml = anchored(ctx, node, &gprops, x0, y0, w, h, &graphic, &name);
                run(rb, None, &xml);
                if as_char {
                    rb.at_space = false;
                }
            }
            return;
        }
        _ => return,
    };
    // A picture that is the result of an `INCLUDEPICTURE` field (the writer's `ibis:linked-file`): in that field again.
    let linked = attr(node, "linked-file").filter(|_| node.tag_name().name() == "frame" && !xml.is_empty());
    if let Some(file) = linked {
        run(rb, None, r#"<w:fldChar w:fldCharType="begin"/>"#);
        run(rb, None, &format!(r#"<w:instrText xml:space="preserve"> INCLUDEPICTURE "{}" \d </w:instrText>"#, esc(file)));
        run(rb, None, r#"<w:fldChar w:fldCharType="separate"/>"#);
    }
    run(rb, None, &xml);
    if linked.is_some() {
        run(rb, None, r#"<w:fldChar w:fldCharType="end"/>"#);
    }
    if as_char || linked.is_some() {
        rb.at_space = false;
    }
}

/// The code of an `EQ \o` field as the runs of `w:instrText` a .docx has it in, from the sizes of its enclosure and its character (`sizes`: hundredths of a point, the writer's
/// `ibis:enclosure-sizes`): the code is cut where the enclosure's first character and the character's first appear, and each piece from there has that size, so that the
/// reader finds them again (`enclosure_sizes` of ibis-formats: the size of the first run with the character in it). `None` when the code is not such a field.
fn enclosure_code_runs(instr: &str, sizes: &str) -> Option<String> {
    let mut it = sizes.split_whitespace().map(|v| v.parse::<u32>().ok());
    let (a, b) = (it.next()??, it.next()??);
    let (enclosure, inner) = ibis_doc_model::field_format::enclosed(instr).or_else(|| match ibis_doc_model::field_format::overstrike(instr) {
        Some((ibis_doc_model::field_format::OverstrikeAlign::Center, args)) if args.len() >= 2 => Some((args[0].0.clone(), args[1].0.clone())),
        _ => None,
    })?;
    let first = |t: &str| t.chars().find(|c| !c.is_whitespace()).and_then(|c| instr.find(c));
    let (at_a, at_b) = (first(&enclosure)?, first(&inner)?);
    let mut cuts: Vec<(usize, u32)> = vec![(0, a), (at_a, a), (at_b, b)];
    cuts.sort_by_key(|(at, _)| *at);
    cuts.dedup_by_key(|(at, _)| *at);
    let mut out = String::new();
    for (k, (at, size)) in cuts.iter().enumerate() {
        let end = cuts.get(k + 1).map_or(instr.len(), |(e, _)| *e);
        // The piece the enclosure's or the character's first appearance starts takes that size (`at_b` after `at_a` when they are one place).
        let size = if *at == at_b { b } else if *at == at_a { a } else { *size };
        out.push_str(&format!(r#"<w:r><w:rPr><w:sz w:val="{}"/></w:rPr><w:instrText xml:space="preserve">{}</w:instrText></w:r>"#, size / 50, esc(&instr[*at..end])));
    }
    Some(out)
}

/// Whether `xml` is a run of whole elements of DrawingML (`a:` and nothing else at its top), as the writer's `ibis:look-*` are.
fn drawingml_fragment(xml: &str) -> bool {
    let wrapped = format!(r#"<x xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{xml}</x>"#);
    crate::parse_lenient(&wrapped, false).is_some_and(|d| d.root_element().children().all(|c| c.is_element() && c.tag_name().namespace() == Some("http://schemas.openxmlformats.org/drawingml/2006/main")))
}

// limit-ok: the nodes are those of a content.xml whose element nesting past MAX_ELEMENT_NESTING was refused at the start of the reading (`check_nesting`, lib.rs)
fn paragraph<'a>(node: Node<'a, 'a>, ctx: &mut Ctx<'a>, list: Option<(usize, usize)>, out: &mut String) {
    paragraph_inner(node, ctx, list, None, out);
}

/// What the `w:fldChar` that begins a field spanning paragraphs says of it (the writer's `ibis:field-dirty`, `-locked`).
fn field_marks(node: Node) -> String {
    let mark = |k: &str, w: &str| if attr(node, k) == Some("true") { format!(r#" w:{w}="1""#) } else { String::new() };
    mark("field-dirty", "dirty") + &mark("field-locked", "fldLock")
}

// limit-ok: the nodes are those of a content.xml whose element nesting past MAX_ELEMENT_NESTING was refused at the start of the reading (`check_nesting`, lib.rs)
fn paragraph_inner<'a>(node: Node<'a, 'a>, ctx: &mut Ctx<'a>, list: Option<(usize, usize)>, deleted: Option<(&str, &str)>, out: &mut String) {
    let segment = ctx.segment.take();
    // A paragraph of the text with deleted breaks in it is the paragraphs it was. Each takes the kind and style of the deletion's paragraph that stands for it
    // (the first, of the first deletion's first paragraph; a middle one, of the deletion's paragraph it starts with), and the last of the paragraph of the
    // text itself: a deleted mark joins its paragraph to the next, which keeps its own mark, as Word has it (#249 T24). The marks of all but the last are deleted.
    if segment.is_none() && deleted.is_none() && node.children().any(|c| break_deletion(c, ctx).is_some()) {
        let mut parts: Vec<(Node<'a, 'a>, Segment<'a>)> = Vec::new();
        let mut props: Option<Node<'a, 'a>> = None;
        let mut children = Vec::new();
        for child in node.children() {
            let Some((author, date, blocks)) = break_deletion(child, ctx) else {
                children.push(child);
                continue;
            };
            let mark = Some((author, date));
            // The first part: the deletion's first paragraph, if it has a style (LibreOffice's may not: the paragraph of the text then).
            let first = props.unwrap_or_else(|| if attr(blocks[0], "style-name").is_some() { blocks[0] } else { node });
            parts.push((first, Segment { children: std::mem::take(&mut children), mark_deleted: mark.clone() }));
            for b in &blocks[1..blocks.len() - 1] {
                parts.push((*b, Segment { children: Vec::new(), mark_deleted: mark.clone() }));
            }
            props = Some(blocks[blocks.len() - 1]);
        }
        parts.push((node, Segment { children, mark_deleted: None }));
        for (props, part) in parts {
            ctx.segment = Some(part);
            paragraph_inner(props, ctx, list, None, out);
        }
        return;
    }
    let style = attr(node, "style-name").and_then(|n| ctx.styles.get("paragraph", n));
    let heading = node.tag_name().name() == "h";
    let level = attr(node, "outline-level").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1).clamp(1, 9);
    // A heading whose style is not one of the file's heading styles (an automatic style of its own, or none) is the built-in heading of
    // its level, its own paragraph properties set on the paragraph.
    // A heading in a style of the file that is not a heading style (Word writes `text:h` in its Normal style, or an automatic style
    // of it, for a paragraph that only has an outline level) is formatted by that style alone; one without a style is the built-in heading.
    // A style whose parent chain reaches `Heading N` (ODF's default heading styles, whose names the spec's office applications use for
    // outline levels; the parent may be named without being defined in the file) is a heading style: the built-in heading again.
    let builtin = heading && style.is_none_or(|s| ctx.styles.is_heading(s));
    let mut head = String::new();
    let mut after_num = String::new();
    if builtin {
        head.push_str(&format!(r#"<w:pStyle w:val="Heading{}"/>"#, level.min(6)));
        if let Some(s) = style {
            after_num.push_str(&ppr(&s.para, &s.tabs, list.is_some(), if list.is_some() { 0 } else { ctx.styles.chain_margin_left(s) }));
        }
    } else if let Some(s) = style {
        head.push_str(&format!(r#"<w:pStyle w:val="{}"/>"#, ctx.styles.id("paragraph", &s.name).unwrap_or_default()));
    }
    // An automatic style is direct formatting of the paragraph on its named parent style: the paragraphs of an ODF written by Word each
    // have an automatic style of their own, but Word reads them as one style (so contextual spacing leaves no space between them: 016's
    // title and date lines), and writes the paragraph properties and the text properties straight into the paragraph and its runs.
    let list_ind: Option<(i64, i64)> = if list.is_none() {
        style.and_then(|s| {
            let ls = ctx.styles.chain_list_style(s)?.to_string();
            if ctx.styles.chain_has_para(s, "margin-left") || ctx.styles.chain_has_para(s, "text-indent") {
                return None;
            }
            let node = ctx.list_nodes.get(&ls).copied()?;
            list_levels(node, ctx.styles).first().map(|l| (l.left, l.hanging.max(0)))
        })
    } else {
        None
    };
    let mut base_rpr = String::new();
    let mut auto_direct = String::new();
    let mut column_break = false;
    if !builtin {
        if let Some(s) = style.filter(|s| s.automatic) {
            let mut chain = Vec::new();
            let mut cur = Some(s);
            while let Some(c) = cur.filter(|c| c.automatic && chain.len() < 16) {
                chain.push(c);
                cur = c.parent.as_deref().and_then(|p| ctx.styles.get(&c.family, p));
            }
            let mut para = Props::new();
            let mut text = Props::new();
            let mut tabs: Vec<Tab> = Vec::new();
            let mut effective: Vec<Tab> = cur.map(|r| r.tabs.clone()).unwrap_or_default();
            let mut clears = ctx.styles.inherited_clears("paragraph", cur.and_then(|r| r.parent.as_deref()));
            if effective.is_empty() && cur.is_some_and(|r| !r.tabs_cleared) {
                effective = clears.iter().map(|t| Tab { kind: "left".into(), ..t.clone() }).collect();
            }
            clears.clear();
            for c in chain.iter().rev() {
                para.extend(c.para.iter().map(|(k, v)| (k.clone(), v.clone())));
                text.extend(c.text.iter().map(|(k, v)| (k.clone(), v.clone())));
                if !c.tabs.is_empty() {
                    // A style's tab stops replace the inherited ones: Word writes `clear` for each inherited stop at another position
                    // (005's footer: `clear 8504`, `right 9070`; its empty paragraph: `clear 4252`, `clear 8504`, `left 5160`), in position order.
                    tabs = c.tabs.clone();
                    let dropped: Vec<Tab> = effective
                        .iter()
                        .filter(|e| !c.tabs.iter().any(|t| t.position == e.position))
                        .map(|t| Tab { kind: "clear".into(), leader: None, ..t.clone() })
                        .collect();
                    if !dropped.is_empty() {
                        tabs.extend(dropped);
                        tabs.sort_by_key(|t| t.position);
                    }
                    effective = c.tabs.clone();
                } else if c.tabs_cleared {
                    // Word writes `<w:tab w:val="clear">` for every tab stop it drops (034: 34 paragraphs, measured with -SaveAs todocx).
                    tabs = effective.iter().map(|t| Tab { kind: "clear".into(), leader: None, ..t.clone() }).collect();
                    effective.clear();
                }
            }
            head.clear();
            if let Some(root) = cur {
                head.push_str(&format!(r#"<w:pStyle w:val="{}"/>"#, ctx.styles.id("paragraph", &root.name).unwrap_or_default()));
            }
            if let Some((l, h)) = list_ind {
                para.insert("margin-left".into(), format!("{}pt", l as f64 / 20.0));
                para.insert("text-indent".into(), format!("{}pt", -(h as f64) / 20.0));
            }
            // Not in a list, so the list style gives no indent: the paragraph's own indent is written out.
            column_break = para.get("break-before").map(String::as_str) == Some("column");
            auto_direct = ppr(&para, &tabs, false, para.get("margin-left").and_then(|v| twips(v)).unwrap_or_else(|| style.map_or(0, |s| ctx.styles.chain_margin_left(s))));
            base_rpr = rpr(&text, ctx.styles);
        }
    }
    let mut direct = String::new();
    if std::mem::take(&mut ctx.pending_break) {
        direct.push_str("<w:pageBreakBefore/>");
    }
    if let Some((ilvl, num)) = list {
        direct.push_str(&format!(r#"<w:numPr><w:ilvl w:val="{ilvl}"/><w:numId w:val="{num}"/></w:numPr>"#));
    }
    // A paragraph outside any `text:list` whose style has a list style is not numbered: Word reads it with `w:numId 0` (measured with
    // -SaveAs todocx: Word writes numId 0 there) and takes the indent of the list style's first level when the style chain sets no
    // `fo:margin-left` itself (846 / 420 twips for a level of margin-left 0.5875in and text-indent -0.2916in).
    if list.is_none() && style.is_some_and(|s| ctx.styles.chain_list_style(s).is_some()) {
        direct.push_str(r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="0"/></w:numPr>"#);
    }
    if auto_direct.is_empty() {
        if let Some((l, h)) = list_ind {
            direct.push_str(&format!(r#"<w:ind w:left="{l}" w:hanging="{h}"/>"#));
        }
    }
    direct.push_str(&after_num);
    direct.push_str(&auto_direct);
    // The paragraph whose style names a master page starts a section (the section break is its page break): Word's .docx of an .odt
    // has no `w:pageBreakBefore` on it (measured with -SaveAs todocx on a document with 4 master pages and 6 `fo:break-before="page"`:
    // the 4 paragraphs that name a master page have no `w:pageBreakBefore`, the 2 that only break have it; ours had 6 and 2 pages more).
    if ctx.in_cell > 0 || master_of(node, ctx.styles).is_some() {
        // Word reads `fo:break-before="page"` of a paragraph in a table cell as no page break (measured with -SaveAs todocx: the .docx
        // has no `w:pageBreakBefore` in the cells whose ODF paragraph styles break before).
        direct = direct.replace("<w:pageBreakBefore/>", "");
        if style.is_some_and(|s| !s.automatic && s.para.get("break-before").map(String::as_str) == Some("page")) {
            direct.push_str(r#"<w:pageBreakBefore w:val="0"/>"#);
        }
    }
    if heading {
        direct.push_str(&format!(r#"<w:outlineLvl w:val="{}"/>"#, level - 1));
    }
    // The paragraph mark has the text properties too (an empty paragraph is as high as its mark's font).
    // The mark deleted as a tracked change (the writer's `ibis:mark-deleted`, or a paragraph inside `<text:deletion>`): `w:del` in the mark's properties, last as `CT_ParaRPr` has it.
    let mark_del = if let Some((author, date)) = deleted.or_else(|| segment.as_ref().and_then(|s| s.mark_deleted.as_ref()).map(|(a, d)| (a.as_str(), d.as_str()))) {
        ctx.change_id += 1;
        Some(format!(r#"<w:del w:id="{}" w:author="{}" w:date="{}"/>"#, ctx.change_id, esc(author), esc(date)))
    } else {
        attr(node, "mark-deleted").map(|author| format!(r#"<w:del w:id="0" w:author="{}" w:date="{}"/>"#, esc(author), esc(attr(node, "mark-deleted-date").unwrap_or(""))))
    };
    let mark = match (base_rpr.is_empty(), &mark_del) {
        (true, None) => String::new(),
        _ => format!("<w:rPr>{base_rpr}{}</w:rPr>", mark_del.unwrap_or_default()),
    };
    let para_change = if deleted.is_none()
        && let Some(cid) = attr(node, "para-format-change")
        && let Some((author, date, inner_ppr)) = ctx.para_format_changes.remove(cid)
    {
        ctx.change_id += 1;
        format!(r#"<w:pPrChange w:id="{}" w:author="{}" w:date="{}"><w:pPr>{inner_ppr}</w:pPr></w:pPrChange>"#, ctx.change_id, esc(&author), esc(&date))
    } else {
        String::new()
    };
    let ppr_all = format!("{head}{direct}{mark}{para_change}");
    // If this paragraph directly contains a block-level `<text:change>` (a `<text:deletion>` with `<text:h>` or multiple `<text:p>`),
    // split around it so each deleted heading/paragraph keeps its own `<w:p>` and formatting instead of collapsing into one line.
    let has_block_del = deleted.is_none()
        && segment.is_none()
        && !ctx.in_deletion
        && node.children().any(|c| {
            is(c, "change")
                && attr(c, "change-id")
                    .and_then(|id| ctx.deletion_nodes.get(id))
                    .is_some_and(|(_, _, dn)| is_block_deletion(*dn))
        });
    if has_block_del {
        let mut rb = RunBuilder { xml: String::new(), at_space: true, base_rpr: base_rpr.clone(), para_style: style.map(|s| s.name.clone()), open_changes: Vec::new() };
        let mut emitted_any = false;
        let mut first_segment = true;
        if column_break && ctx.in_cell == 0 && master_of(node, ctx.styles).is_none() {
            run(&mut rb, None, r#"<w:br w:type="column"/>"#);
        }
        for child in node.children() {
            if !ctx.in_deletion
                && is(child, "change")
                && let Some(id) = attr(child, "change-id")
                && let Some((author, date, del_node)) = ctx.deletion_nodes.get(id).cloned()
                && is_block_deletion(del_node)
            {
                if !rb.xml.is_empty() {
                    ctx.change_id += 1;
                    let seg_mark = format!(r#"<w:rPr>{base_rpr}<w:del w:id="{}" w:author="{}" w:date="{}"/></w:rPr>"#, ctx.change_id, esc(&author), esc(&date));
                    let seg_ppr = format!("{head}{direct}{seg_mark}");
                    out.push_str("<w:p>");
                    if !seg_ppr.is_empty() {
                        out.push_str(&format!("<w:pPr>{seg_ppr}</w:pPr>"));
                    }
                    out.push_str(&rb.xml);
                    out.push_str("</w:p>");
                    rb.xml.clear();
                    rb.at_space = true;
                    first_segment = false;
                }
                ctx.in_deletion = true;
                emit_deleted_blocks(del_node, &author, &date, ctx, list, out);
                ctx.in_deletion = false;
                emitted_any = true;
                continue;
            }
            inline_child(child, ctx, &mut rb, None);
        }
        if !rb.xml.is_empty() || !emitted_any {
            out.push_str("<w:p>");
            if !ppr_all.is_empty() {
                out.push_str(&format!("<w:pPr>{ppr_all}</w:pPr>"));
            }
            if first_segment
                && let Some(instr) = attr(node, "field-start")
            {
                let marks = field_marks(node);
                out.push_str(&format!(r#"<w:r><w:fldChar w:fldCharType="begin"{marks}/></w:r><w:r><w:instrText xml:space="preserve">{}</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#, esc(instr)));
            }
            out.push_str(&rb.xml);
            if attr(node, "field-end") == Some("true") {
                out.push_str(r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#);
            }
            out.push_str("</w:p>");
        }
        return;
    }
    let mut rb = RunBuilder { xml: String::new(), at_space: true, base_rpr, para_style: style.map(|s| s.name.clone()), open_changes: Vec::new() };
    // `fo:break-before="column"` is a column break as the first run of the paragraph (measured with todocx on 083: `<w:br w:type="column"/>`;
    // the section has one column, so Word breaks the page there). Table cells are left as they were (not measured).
    // A paragraph that names a master page starts a section and has none (025: Word's docx has no column break there).
    if column_break && ctx.in_cell == 0 && master_of(node, ctx.styles).is_none() {
        run(&mut rb, None, r#"<w:br w:type="column"/>"#);
    }
    match &segment {
        Some(part) => {
            for child in part.children.clone() {
                inline_child(child, ctx, &mut rb, None);
            }
        }
        None => inline_content(node, ctx, &mut rb, None),
    }
    out.push_str("<w:p>");
    if !ppr_all.is_empty() {
        out.push_str(&format!("<w:pPr>{ppr_all}</w:pPr>"));
    }
    // A subdocument of a master document (the writer's `ibis:subdoc-*`): Word's `w:subDoc`, its file a relationship of the document.
    if let Some(target) = attr(node, "subdoc-target") {
        let rid = format!("rIdSub{}", ctx.subdocs.len() + 1);
        ctx.subdocs.push((rid.clone(), target.to_string()));
        let flag = |k: &str| if attr(node, k) == Some("true") { "1" } else { "0" };
        let lines: String = attr(node, "subdoc-paragraphs").filter(|v| !v.is_empty()).map(|v| v.split('\u{E000}').take(64).enumerate().map(|(i, l)| format!(r#" w:subPara{i}="{}""#, esc(l))).collect()).unwrap_or_default();
        out.push_str(&format!(r#"<w:subDoc r:id="{rid}" w:title="{}" w:expanded="{}" w:locked="{}"{lines}/>"#, esc(attr(node, "subdoc-title").unwrap_or("")), flag("subdoc-expanded"), flag("subdoc-locked")));
    }
    // A field spanning paragraphs (the writer's `ibis:field-start`, `-dirty`, `-end`): its beginning and code first in the paragraph, its end last.
    if let Some(instr) = attr(node, "field-start") {
        let marks = field_marks(node);
        out.push_str(&format!(r#"<w:r><w:fldChar w:fldCharType="begin"{marks}/></w:r><w:r><w:instrText xml:space="preserve">{}</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>"#, esc(instr)));
    }
    if let Some((author, date)) = deleted {
        if !rb.xml.is_empty() {
            ctx.change_id += 1;
            let del_xml = runs_to_del_text(&rb.xml);
            out.push_str(&format!(r#"<w:del w:id="{}" w:author="{}" w:date="{}">{del_xml}</w:del>"#, ctx.change_id, esc(author), esc(date)));
        }
    } else {
        out.push_str(&rb.xml);
    }
    if attr(node, "field-end") == Some("true") {
        out.push_str(r#"<w:r><w:fldChar w:fldCharType="end"/></w:r>"#);
    }
    out.push_str("</w:p>");
}

fn emit_deleted_blocks<'a>(del_node: Node<'a, 'a>, author: &str, date: &str, ctx: &mut Ctx<'a>, list: Option<(usize, usize)>, out: &mut String) {
    blocks_inner(del_node, ctx, list, Some((author, date)), out);
}

fn blocks<'a>(parent: Node<'a, 'a>, ctx: &mut Ctx<'a>, list: Option<(usize, usize)>, out: &mut String) {
    blocks_inner(parent, ctx, list, None, out);
}

// limit-ok: the nodes are those of a content.xml whose element nesting past MAX_ELEMENT_NESTING was refused at the start of the reading (`check_nesting`, lib.rs)
fn blocks_inner<'a>(parent: Node<'a, 'a>, ctx: &mut Ctx<'a>, list: Option<(usize, usize)>, deleted: Option<(&str, &str)>, out: &mut String) {
    for child in parent.children().filter(|c| c.is_element() && odf_element(*c)) {
        match child.tag_name().name() {
            "p" | "h" => paragraph_inner(child, ctx, list, deleted, out),
            "change" => {
                if !ctx.in_deletion
                    && let Some(id) = attr(child, "change-id")
                    && let Some((author, date, del_node)) = ctx.deletion_nodes.get(id).cloned()
                {
                    ctx.in_deletion = true;
                    blocks_inner(del_node, ctx, list, Some((&author, &date)), out);
                    ctx.in_deletion = false;
                }
            }
            "list" => list_block_inner(child, ctx, list, deleted, out),
            // Past `MAX_TABLE_NESTING` (one limit for every format, GitHub issue #351): the table's paragraphs, in order, not the nest.
            "table" if child.ancestors().skip(1).filter(|n| n.is_element() && n.tag_name().name() == "table").count() >= ibis_doc_model::MAX_TABLE_NESTING => {
                for p in child.descendants().filter(|n| n.is_element() && odf_element(*n) && matches!(n.tag_name().name(), "p" | "h")) {
                    paragraph_inner(p, ctx, list, deleted, out);
                }
            }
            "table" => table(child, ctx, out),
            "section" if !is_shown(child) => {}
            "numbered-paragraph" | "section" | "index-body" | "table-of-content" | "alphabetical-index" | "illustration-index" | "table-index" | "user-index" | "bibliography" | "index-title" => {
                blocks_inner(child, ctx, list, deleted, out);
            }
            _ => {}
        }
    }
}

fn list_block<'a>(node: Node<'a, 'a>, ctx: &mut Ctx<'a>, outer: Option<(usize, usize)>, out: &mut String) {
    list_block_inner(node, ctx, outer, None, out);
}

fn list_block_inner<'a>(node: Node<'a, 'a>, ctx: &mut Ctx<'a>, outer: Option<(usize, usize)>, deleted: Option<(&str, &str)>, out: &mut String) {
    let (depth, num) = match outer {
        Some((d, n)) => {
            let depth = (d + 1).min(8);
            // Nested `<text:list text:style-name="S">` with a different list style switches to `S` at this depth instead of inheriting the outer list's style.
            let outer_style = ctx.num_style_name(n).map(str::to_string);
            if let Some(ns) = attr(node, "style-name")
                && outer_style.as_deref() != Some(ns)
                && ctx.list_nodes.contains_key(ns)
            {
                let cont = attr(node, "continue-numbering") == Some("true") || attr(node, "continue-list").is_some();
                (depth, ctx.num_for(ns, !cont))
            } else {
                (depth, Some(n))
            }
        }
        None => {
            let style = attr(node, "style-name").unwrap_or("");
            let cont = attr(node, "continue-numbering") == Some("true") || attr(node, "continue-list").is_some();
            (0, ctx.num_for(style, !cont))
        }
    };
    let Some(mut cur_num) = num else {
        for item in node.children().filter(|c| is(*c, "list-item") || is(*c, "list-header")) {
            blocks_inner(item, ctx, None, deleted, out);
        }
        return;
    };
    ctx.ensure_level_depth(cur_num, depth);
    for item in node.children().filter(|c| is(*c, "list-item") || is(*c, "list-header")) {
        let header = is(item, "list-header");
        // ODF 1.3 §19.869 `<text:list-item text:start-value="N">`: restart this level at `N` via a new `w:numId` with `w:startOverride` and carry it to following items.
        if !header
            && let Some(sv) = attr(item, "start-value").and_then(|v| v.parse::<i64>().ok())
            && let Some(new_num) = ctx.num_with_start_override(cur_num, depth, sv)
        {
            cur_num = new_num;
        }
        blocks_inner(item, ctx, if header { None } else { Some((depth, cur_num)) }, deleted, out);
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// tables

const TABLE_TOO_LARGE: &str = "ODT の表を展開すると大きすぎます"; // i18n-ok（読めないファイルの理由）

fn table<'a>(node: Node<'a, 'a>, ctx: &mut Ctx<'a>, out: &mut String) {
    // A table whose every row is hidden is not in the document.
    // limit-ok: the nodes are those of a content.xml whose element nesting past MAX_ELEMENT_NESTING was refused at the start of the reading (`check_nesting`, lib.rs)
    fn has_shown_row(n: Node) -> bool {
        n.children().filter(|c| c.is_element() && odf_element(*c)).any(|c| match c.tag_name().name() {
            "table-header-rows" | "table-rows" | "table-row-group" => is_shown(c) && has_shown_row(c),
            "table-row" => is_shown(c),
            _ => false,
        })
    }
    if !has_shown_row(node) {
        return;
    }
    let tstyle = attr(node, "style-name").and_then(|n| ctx.styles.get("table", n));
    if tstyle.is_some_and(|t| t.table.get("break-before").map(String::as_str) == Some("page")) {
        ctx.pending_break = true;
    }
    // Columns: fixed `style:column-width` and/or proportional `style:rel-column-width` (`N*`, ODF 1.3 §19.512).
    struct ColSpec {
        fixed: Option<i64>,
        rel: Option<f64>,
    }
    fn parse_rel_weight(s: &str) -> Option<f64> {
        let v = s.trim().strip_suffix('*')?.trim().parse::<f64>().ok()?;
        (v.is_finite() && v > 0.0).then_some(v)
    }
    let mut specs: Vec<ColSpec> = Vec::new();
    // Whether each column has `style:use-optimal-column-width` (its own style, else the default style of the family, else false).
    let mut optimal: Vec<bool> = Vec::new();
    // limit-ok: the nodes are those of a content.xml whose element nesting past MAX_ELEMENT_NESTING was refused at the start of the reading (`check_nesting`, lib.rs)
    fn collect_cols<'a>(n: Node<'a, 'a>, ctx: &Ctx<'a>, specs: &mut Vec<ColSpec>, optimal: &mut Vec<bool>) {
        for c in n.children().filter(|c| c.is_element()) {
            match c.tag_name().name() {
                "table-column" => {
                    let repeat = attr(c, "number-columns-repeated").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).min(1024);
                    let col_style = attr(c, "style-name").and_then(|s| ctx.styles.get("table-column", s));
                    let fixed = col_style.and_then(|s| s.column.get("column-width")).and_then(|w| twips(w)).filter(|w| *w > 0);
                    let rel = col_style.and_then(|s| s.column.get("rel-column-width")).and_then(|w| parse_rel_weight(w));
                    let opt = col_style
                        .and_then(|s| s.column.get("use-optimal-column-width"))
                        .map(|v| v == "true")
                        .or(ctx.styles.default_optimal_column)
                        .unwrap_or(false);
                    for _ in 0..repeat {
                        specs.push(ColSpec { fixed, rel });
                        optimal.push(opt);
                    }
                }
                "table-columns" | "table-header-columns" => collect_cols(c, ctx, specs, optimal),
                _ => {}
            }
        }
    }
    collect_cols(node, ctx, &mut specs, &mut optimal);
    let mut cols: Vec<i64> = Vec::with_capacity(specs.len());
    let has_rel = specs.iter().any(|c| c.fixed.is_none() && c.rel.is_some());
    if has_rel {
        let target_width = tstyle
            .and_then(|t| t.table.get("width"))
            .and_then(|w| twips(w))
            .filter(|w| *w > 0)
            .or_else(|| {
                tstyle
                    .and_then(|t| t.table.get("rel-width"))
                    .and_then(|w| w.trim().strip_suffix('%'))
                    .and_then(|p| p.trim().parse::<f64>().ok())
                    .filter(|p| p.is_finite() && *p > 0.0)
                    .map(|p| (ctx.default_body_width as f64 * p / 100.0).round() as i64)
            })
            .unwrap_or(ctx.default_body_width)
            .max(1);
        let fixed_sum: i64 = specs
            .iter()
            .filter_map(|c| c.fixed.or_else(|| if c.rel.is_none() { Some(2000) } else { None }))
            .sum();
        let rel_sum: f64 = specs.iter().filter(|c| c.fixed.is_none()).filter_map(|c| c.rel).sum();
        let rem = (target_width - fixed_sum).max(0);
        let mut acc_w = 0.0_f64;
        let mut assigned = 0_i64;
        for c in &specs {
            if let Some(f) = c.fixed {
                cols.push(f);
            } else if let Some(r) = c.rel {
                acc_w += r;
                let target_cum = if rel_sum > 0.0 { (rem as f64 * (acc_w / rel_sum)).round() as i64 } else { assigned };
                let col_w = (target_cum - assigned).max(1);
                cols.push(col_w);
                assigned += col_w;
            } else {
                cols.push(2000);
            }
        }
    } else {
        for c in &specs {
            cols.push(c.fixed.unwrap_or(2000));
        }
    }
    if cols.is_empty() {
        // No `table:table-column`: as many columns as the widest row has cells (a repeated cell or covered cell counts as many).
        fn widest(n: Node) -> usize {
            n.children()
                .filter(|c| c.is_element() && odf_element(*c))
                .map(|c| match c.tag_name().name() {
                    "table-header-rows" | "table-rows" | "table-row-group" => widest(c),
                    "table-row" => c
                        .children()
                        .filter(|k| is(*k, "table-cell") || is(*k, "covered-table-cell"))
                        .map(|k| attr(k, "number-columns-repeated").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).clamp(1, MAX_COLUMN_REPEAT))
                        .sum(),
                    _ => 0,
                })
                .max()
                .unwrap_or(0)
        }
        for _ in 0..widest(node).clamp(1, MAX_COLUMN_REPEAT) {
            cols.push(2000);
            optimal.push(false);
        }
    }
    let total: i64 = cols.iter().sum();
    let tbl_start = out.len();
    out.push_str("<w:tbl><w:tblPr>");
    // The table's style (the writer's `ibis:table-style`: the id of a style of styles.xml), which parts of it the style formats apart and the bands' sizes.
    let table_style = attr(node, "table-style").map(|id| ctx.styles.id("table", &crate::odt_write::style_name(id)).unwrap_or_else(|| id.to_string()));
    if let Some(id) = &table_style {
        out.push_str(&format!(r#"<w:tblStyle w:val="{}"/>"#, esc(id)));
    }
    // A floating table (`ibis:float` of the table: its anchors, place and distance from the text; ODF has no floating table).
    if let Some(f) = attr(node, "float") {
        let t: Vec<&str> = f.split_whitespace().collect();
        if let [ha, va, x, xs, y, ys, l, r, tp, bt] = t[..] {
            let spec = |axis: &str, v: &str| match (axis, v) {
                (_, "-") => String::new(),
                ("x", "start") => r#" w:tblpXSpec="left""#.to_string(),
                ("x", "end") => r#" w:tblpXSpec="right""#.to_string(),
                ("y", "start") => r#" w:tblpYSpec="top""#.to_string(),
                ("y", "end") => r#" w:tblpYSpec="bottom""#.to_string(),
                ("x", v) => format!(r#" w:tblpXSpec="{v}""#),
                (_, v) => format!(r#" w:tblpYSpec="{v}""#),
            };
            out.push_str(&format!(r#"<w:tblpPr w:leftFromText="{l}" w:rightFromText="{r}" w:topFromText="{tp}" w:bottomFromText="{bt}" w:vertAnchor="{va}" w:horzAnchor="{ha}"{} w:tblpX="{x}"{} w:tblpY="{y}"/>"#, spec("x", xs), spec("y", ys)));
        }
    }
    let width = tstyle.and_then(|t| t.table.get("width")).and_then(|w| twips(w)).unwrap_or(total);
    // The table's preferred width and layout exactly (`ibis:tbl-w`, `ibis:tbl-layout`) and the space between its cells (`ibis:cell-spacing`), which ODF does not say.
    match attr(node, "tbl-w").and_then(preferred_width) {
        Some((kind, w)) => out.push_str(&format!(r#"<w:tblW w:w="{w}" w:type="{kind}"/>"#)),
        None => out.push_str(&format!(r#"<w:tblW w:w="{width}" w:type="dxa"/>"#)),
    }
    if let Some(sp) = attr(node, "cell-spacing").and_then(|v| v.parse::<i64>().ok()) {
        out.push_str(&format!(r#"<w:tblCellSpacing w:w="{sp}" w:type="dxa"/>"#));
    }
    let ind = tstyle.and_then(|t| t.table.get("margin-left")).and_then(|w| twips(w)).unwrap_or(0);
    if matches!(tstyle.and_then(|t| t.table.get("writing-mode")).map(String::as_str), Some("rl-tb" | "rl")) {
        out.push_str("<w:bidiVisual/>");
    }
    match tstyle.and_then(|t| t.table.get("align")).map(String::as_str) {
        Some("center") => out.push_str(r#"<w:jc w:val="center"/>"#),
        Some("right") => out.push_str(r#"<w:jc w:val="right"/>"#),
        _ => {
            if ind != 0 {
                out.push_str(&format!(r#"<w:tblInd w:w="{ind}" w:type="dxa"/>"#));
            }
        }
    }
    // Word reads a table as autofit when every column is `use-optimal-column-width` and as fixed when any column is not (measured with
    // todocx: all `true` -> autofit; one `false` or unset (no default style) among them -> fixed; the default style of the
    // table-column family that Word writes into styles.xml is `true`, so its tables without the attribute are autofit).
    match attr(node, "tbl-layout") {
        Some("fixed") => out.push_str(r#"<w:tblLayout w:type="fixed"/>"#),
        Some("autofit") => {}
        _ if !optimal.iter().all(|o| *o) => out.push_str(r#"<w:tblLayout w:type="fixed"/>"#),
        _ => {}
    }
    // The table's default cell margins are 10 twips left and right, top and bottom 0 (the docx Word saves from any ODT table: 459 of 459
    // tables have `w:left`/`w:right` 10 in `w:tblCellMar`, and a `w:tblPrEx` of top and bottom 0 on their rows); a cell with its own
    // padding has `w:tcMar`.
    if table_style.is_some() {
        for (name, element) in [("row-band", "tblStyleRowBandSize"), ("col-band", "tblStyleColBandSize")] {
            if let Some(n) = attr(node, name).and_then(|v| v.parse::<u32>().ok()) {
                out.push_str(&format!(r#"<w:{element} w:val="{n}"/>"#));
            }
        }
    }
    out.push_str(r#"<w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="10" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="10" w:type="dxa"/></w:tblCellMar>"#);
    if table_style.is_some() {
        let on = |name: &str| u8::from(attr(node, name) == Some("true"));
        out.push_str(&format!(
            r#"<w:tblLook w:firstRow="{}" w:lastRow="{}" w:firstColumn="{}" w:lastColumn="{}" w:noHBand="{}" w:noVBand="{}"/>"#,
            on("use-first-row-styles"),
            on("use-last-row-styles"),
            on("use-first-column-styles"),
            on("use-last-column-styles"),
            1 - on("use-banding-rows-styles"),
            1 - on("use-banding-columns-styles")
        ));
    }
    out.push_str("</w:tblPr><w:tblGrid>");
    for w in &cols {
        out.push_str(&format!(r#"<w:gridCol w:w="{w}"/>"#));
    }
    out.push_str("</w:tblGrid>");
    // ODF 1.3 §20.312 `style:may-break-between-rows="false"`: prevent row splitting across pages (`w:cantSplit` on every row).
    let table_cant_split = tstyle.is_some_and(|t| t.table.get("may-break-between-rows").map(String::as_str) == Some("false"));
    // vertical spans still running: per column (rows left, width in columns).
    let mut vspan: Vec<(usize, usize, String)> = vec![(0, 1, String::new()); cols.len() + 1];
    fn rows<'a>(n: Node<'a, 'a>, ctx: &mut Ctx<'a>, cols: &[i64], vspan: &mut Vec<(usize, usize, String)>, header: bool, table_cant_split: bool, out: &mut String) {
        for r in n.children().filter(|c| c.is_element()) {
            match r.tag_name().name() {
                "table-header-rows" | "table-rows" | "table-row-group" if !is_shown(r) => {}
                "table-header-rows" | "table-rows" | "table-row-group" => rows(r, ctx, cols, vspan, header || r.tag_name().name() == "table-header-rows", table_cant_split, out),
                "table-row" if !is_shown(r) => {}
                "table-row" => {
                    let repeat = attr(r, "number-rows-repeated").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
                    if repeat > MAX_ROW_REPEAT {
                        ctx.error.get_or_insert_with(|| TABLE_TOO_LARGE.to_string());
                    }
                    let repeat = repeat.min(256);
                    for _ in 0..repeat {
                        row(r, ctx, cols, vspan, header, table_cant_split, out);
                    }
                }
                _ => {}
            }
        }
    }
    fn row<'a>(r: Node<'a, 'a>, ctx: &mut Ctx<'a>, cols: &[i64], vspan: &mut Vec<(usize, usize, String)>, header: bool, table_cant_split: bool, out: &mut String) {
        out.push_str("<w:tr><w:trPr>");
        let mut cant_split = table_cant_split;
        if let Some(s) = attr(r, "style-name").and_then(|s| ctx.styles.get("table-row", s)) {
            if let Some(h) = s.row.get("row-height").and_then(|v| twips(v)) {
                out.push_str(&format!(r#"<w:trHeight w:val="{h}" w:hRule="exact"/>"#));
            } else if let Some(h) = s.row.get("min-row-height").and_then(|v| twips(v)).filter(|h| *h > 0) {
                out.push_str(&format!(r#"<w:trHeight w:val="{h}" w:hRule="atLeast"/>"#));
            }
            if s.row.get("keep-together").map(String::as_str) == Some("always") {
                cant_split = true;
            }
        }
        if cant_split {
            out.push_str("<w:cantSplit/>");
        }
        if header {
            out.push_str("<w:tblHeader/>");
        }
        out.push_str("</w:trPr>");
        let mut col = 0usize;
        let mut skip = 0usize;
        // Each cell as many times as it repeats (a covered cell too: the columns it covers count), the cells of a row at most one per column.
        let mut cells: Vec<Node> = Vec::new();
        for c in r.children().filter(|c| is(*c, "table-cell") || is(*c, "covered-table-cell")) {
            let repeat = attr(c, "number-columns-repeated").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1);
            if repeat > MAX_COLUMN_REPEAT {
                ctx.error.get_or_insert_with(|| TABLE_TOO_LARGE.to_string());
            }
            cells.extend(std::iter::repeat_n(c, repeat.min(MAX_COLUMN_REPEAT)));
        }
        let mut cells = cells.into_iter();
        while col < cols.len() {
            // A cell below a vertical span: continue it.
            if vspan[col].0 > 0 && skip == 0 {
                let (left, w, props) = vspan[col].clone();
                let width: i64 = cols[col..(col + w).min(cols.len())].iter().sum();
                // Word writes the borders, margins and vertical alignment of the span's first cell into each cell below it as well
                // (the covered cells of the .odt carry no style; measured by saving an .odt as .docx in Word: every continuation cell
                // has the first cell's `w:tcBorders`, `w:tcMar` and `w:vAlign`, and the table's outer border shows along the span).
                out.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/>{}<w:vMerge/>{props}</w:tcPr><w:p/></w:tc>"#, if w > 1 { format!(r#"<w:gridSpan w:val="{w}"/>"# ) } else { String::new() }));
                for k in col..(col + w).min(cols.len()) {
                    vspan[k].0 = left - 1;
                    vspan[k].2 = props.clone();
                }
                // The covered cells of this span in the row are in the file; take them.
                for _ in 0..w {
                    cells.next();
                }
                col += w;
                continue;
            }
            let Some(cell) = cells.next() else { break };
            if is(cell, "covered-table-cell") {
                // The columns of a horizontal span are already counted with its cell; a covered cell outside one is a column.
                if skip > 0 {
                    skip -= 1;
                } else {
                    col += 1;
                }
                continue;
            }
            let cs = attr(cell, "number-columns-spanned").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1);
            let rs = attr(cell, "number-rows-spanned").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1);
            if col >= cols.len() {
                break;
            }
            let span = cs.min(cols.len() - col);
            let width: i64 = cols[col..col + span].iter().sum();
            // The cell's preferred width exactly, in a table fitted to its content (`ibis:tc-w`).
            match attr(cell, "tc-w").and_then(preferred_width) {
                Some((kind, w)) => out.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="{kind}"/>"#)),
                None => out.push_str(&format!(r#"<w:tc><w:tcPr><w:tcW w:w="{width}" w:type="dxa"/>"#)),
            }
            if span > 1 {
                out.push_str(&format!(r#"<w:gridSpan w:val="{span}"/>"#));
            }
            if rs > 1 {
                out.push_str(r#"<w:vMerge w:val="restart"/>"#);
            }
            let mut vprops = String::new();
            if let Some(s) = attr(cell, "style-name").and_then(|s| ctx.styles.get("table-cell", s)) {
                let mut b = borders(&s.cell, "tcBorders");
                // The diagonal lines (`style:diagonal-tl-br`, `style:diagonal-bl-tr`; each exactly in `ibis:w-diagonal-*`).
                let mut diagonals = String::new();
                for (name, tag) in [("tl-br", "tl2br"), ("bl-tr", "tr2bl")] {
                    let a = s.cell.get(&format!("w-diagonal-{name}")).and_then(|v| exact_border(v)).or_else(|| s.cell.get(&format!("diagonal-{name}")).and_then(|v| border_attrs(v)));
                    if let Some(a) = a {
                        diagonals.push_str(&format!("<w:{tag} {a}/>"));
                    }
                }
                if !diagonals.is_empty() {
                    b = if b.is_empty() { format!("<w:tcBorders>{diagonals}</w:tcBorders>") } else { b.replacen("</w:tcBorders>", &format!("{diagonals}</w:tcBorders>"), 1) };
                }
                out.push_str(&b);
                vprops.push_str(&b);
                // A fill that is the table style's (the writer's `ibis:style-fill`, K0135 E6) is not the cell's own: the table style gives it again.
                if s.cell.get("style-fill").map(String::as_str) != Some("true") {
                    out.push_str(&shade(&s.cell));
                }
                if s.cell.get("wrap-option").map(String::as_str) == Some("no-wrap") {
                    out.push_str("<w:noWrap/>");
                }
                if s.cell.get("hide-mark").map(String::as_str) == Some("true") {
                    out.push_str("<w:hideMark/>");
                }
                // The text's direction exactly (`ibis:direction`, Word's name); else `style:writing-mode="tb-rl"` of a cell is `w:textDirection tbRlV` (measured: Word saving an .odt as .docx).
                let direction = s.cell.get("direction").filter(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_alphanumeric())).map(String::as_str).or((s.cell.get("writing-mode").map(String::as_str) == Some("tb-rl")).then_some("tbRlV"));
                if let Some(d) = direction {
                    out.push_str(&format!(r#"<w:textDirection w:val="{d}"/>"#));
                    vprops.push_str(&format!(r#"<w:textDirection w:val="{d}"/>"#));
                }
                match s.cell.get("vertical-align").map(String::as_str) {
                    Some("middle") => out.push_str(r#"<w:vAlign w:val="center"/>"#),
                    Some("bottom") => out.push_str(r#"<w:vAlign w:val="bottom"/>"#),
                    _ => {}
                }
                let pad = |side: &str| s.cell.get(&format!("padding-{side}")).or(s.cell.get("padding")).and_then(|v| twips(v));
                let mut mar = String::new();
                for (side, tag) in [("top", "top"), ("left", "left"), ("bottom", "bottom"), ("right", "right")] {
                    if let Some(v) = pad(side) {
                        mar.push_str(&format!(r#"<w:{tag} w:w="{v}" w:type="dxa"/>"#));
                    }
                }
                if !mar.is_empty() {
                    out.push_str(&format!("<w:tcMar>{mar}</w:tcMar>"));
                    vprops.push_str(&format!("<w:tcMar>{mar}</w:tcMar>"));
                }
                match s.cell.get("vertical-align").map(String::as_str) {
                    Some("middle") => vprops.push_str(r#"<w:vAlign w:val="center"/>"#),
                    Some("bottom") => vprops.push_str(r#"<w:vAlign w:val="bottom"/>"#),
                    _ => {}
                }
            }
            if rs > 1 {
                for k in col..col + span {
                    vspan[k] = (rs - 1, span, vprops.clone());
                }
            }
            out.push_str("</w:tcPr>");
            let mut body = String::new();
            ctx.in_cell += 1;
            blocks(cell, ctx, None, &mut body);
            ctx.in_cell -= 1;
            if body.is_empty() || !body.ends_with("</w:p>") {
                body.push_str("<w:p/>");
            }
            out.push_str(&body);
            out.push_str("</w:tc>");
            col += span;
            skip = cs - 1;
        }
        out.push_str("</w:tr>");
    }
    rows(node, ctx, &cols, &mut vspan, false, table_cant_split, out);
    out.push_str("</w:tbl>");
    if !ctx.in_table_format_change
        && let Some(cid) = attr(node, "table-format-change")
        && let Some((author, date, before_tbl_node)) = ctx.table_format_changes.remove(cid)
    {
        let mut before_xml = String::new();
        ctx.in_table_format_change = true;
        table(before_tbl_node, ctx, &mut before_xml);
        ctx.in_table_format_change = false;
        let now_xml = out.split_off(tbl_start);
        out.push_str(&inject_table_format_changes(&now_xml, &before_xml, &author, &date, &mut ctx.change_id));
    }
    // Two tables one after the other would be one table in the .docx: a paragraph keeps them apart.
    if !ctx.in_table_format_change && node.next_siblings().skip(1).find(|n| n.is_element()).is_some_and(|n| is(n, "table")) {
        out.push_str("<w:p/>");
    }
}

/// Inject `<w:tblPrChange>`, `<w:tblGridChange>`, `<w:trPrChange>`, and `<w:tcPrChange>` into `now_tbl_xml`
/// using the rendered `<w:tbl>` of `<ibis:before-table>` (`#249` ODF-T5).
fn inject_table_format_changes(now_tbl_xml: &str, before_tbl_xml: &str, author: &str, date: &str, change_id: &mut u32) -> String {
    let wrap = |s: &str| format!(r#"<w:body {DOC_NS}>{s}</w:body>"#);
    let now_wrapped = wrap(now_tbl_xml);
    let before_wrapped = wrap(before_tbl_xml);
    let (Some(now_doc), Some(before_doc)) = (crate::parse_lenient(&now_wrapped, false), crate::parse_lenient(&before_wrapped, false)) else {
        return now_tbl_xml.to_string();
    };
    let prefix_len = now_wrapped.len() - now_tbl_xml.len() - "</w:body>".len();
    fn child_el<'a, 'b>(n: Node<'a, 'b>, name: &str) -> Option<Node<'a, 'b>> {
        n.children().find(|c| c.is_element() && c.tag_name().name() == name)
    }
    let after_open_tag = |n: Node| -> Option<usize> {
        let s = &now_wrapped[n.range()];
        let gt = s.find('>')?;
        (!s[..gt].ends_with('/')).then_some(n.range().start + gt + 1 - prefix_len)
    };
    let Some(now_tbl) = child_el(now_doc.root_element(), "tbl") else { return now_tbl_xml.to_string() };
    let Some(before_tbl) = child_el(before_doc.root_element(), "tbl") else { return now_tbl_xml.to_string() };

    let mut inserts: Vec<(usize, String)> = Vec::new();
    let author_esc = esc(author);
    let date_esc = esc(date);

    // 1. `<w:tblPrChange>` inside `<w:tblPr>` (always emitted so `author`/`date` are preserved even if only grid/row/cell changed).
    if let (Some(now_pr), Some(before_pr)) = (child_el(now_tbl, "tblPr"), child_el(before_tbl, "tblPr"))
        && let Some(pos) = now_wrapped[now_pr.range()].rfind("</w:tblPr>")
    {
        *change_id += 1;
        let at = now_pr.range().start + pos - prefix_len;
        let inner = &before_wrapped[before_pr.range()];
        inserts.push((at, format!(r#"<w:tblPrChange w:id="{}" w:author="{author_esc}" w:date="{date_esc}">{inner}</w:tblPrChange>"#, *change_id)));
    }
    // 2. `<w:tblGridChange>` inside `<w:tblGrid>` when column widths changed.
    if let (Some(now_grid), Some(before_grid)) = (child_el(now_tbl, "tblGrid"), child_el(before_tbl, "tblGrid"))
        && now_wrapped[now_grid.range()] != before_wrapped[before_grid.range()]
        && let Some(pos) = now_wrapped[now_grid.range()].rfind("</w:tblGrid>")
    {
        *change_id += 1;
        let at = now_grid.range().start + pos - prefix_len;
        let inner = &before_wrapped[before_grid.range()];
        inserts.push((at, format!(r#"<w:tblGridChange w:id="{}">{inner}</w:tblGridChange>"#, *change_id)));
    }
    // 3. Per-row `<w:trPrChange>` and per-cell `<w:tcPrChange>` when row/cell properties differ (including added/removed `trPr`/`tcPr`).
    let now_rows = now_tbl.children().filter(|c| c.is_element() && c.tag_name().name() == "tr");
    let before_rows = before_tbl.children().filter(|c| c.is_element() && c.tag_name().name() == "tr");
    for (nr, br) in now_rows.zip(before_rows) {
        match (child_el(nr, "trPr"), child_el(br, "trPr")) {
            (Some(npr), Some(bpr)) if now_wrapped[npr.range()] != before_wrapped[bpr.range()] => {
                if let Some(pos) = now_wrapped[npr.range()].rfind("</w:trPr>") {
                    *change_id += 1;
                    let at = npr.range().start + pos - prefix_len;
                    let inner = &before_wrapped[bpr.range()];
                    inserts.push((at, format!(r#"<w:trPrChange w:id="{}" w:author="{author_esc}" w:date="{date_esc}">{inner}</w:trPrChange>"#, *change_id)));
                }
            }
            (Some(npr), None) => {
                if let Some(pos) = now_wrapped[npr.range()].rfind("</w:trPr>") {
                    *change_id += 1;
                    let at = npr.range().start + pos - prefix_len;
                    inserts.push((at, format!(r#"<w:trPrChange w:id="{}" w:author="{author_esc}" w:date="{date_esc}"><w:trPr/></w:trPrChange>"#, *change_id)));
                }
            }
            (None, Some(bpr)) => {
                if let Some(at) = after_open_tag(nr) {
                    *change_id += 1;
                    let inner = &before_wrapped[bpr.range()];
                    inserts.push((at, format!(r#"<w:trPr><w:trPrChange w:id="{}" w:author="{author_esc}" w:date="{date_esc}">{inner}</w:trPrChange></w:trPr>"#, *change_id)));
                }
            }
            _ => {}
        }
        let now_cells = nr.children().filter(|c| c.is_element() && c.tag_name().name() == "tc");
        let before_cells = br.children().filter(|c| c.is_element() && c.tag_name().name() == "tc");
        for (nc, bc) in now_cells.zip(before_cells) {
            match (child_el(nc, "tcPr"), child_el(bc, "tcPr")) {
                (Some(ncpr), Some(bcpr)) if now_wrapped[ncpr.range()] != before_wrapped[bcpr.range()] => {
                    if let Some(pos) = now_wrapped[ncpr.range()].rfind("</w:tcPr>") {
                        *change_id += 1;
                        let at = ncpr.range().start + pos - prefix_len;
                        let inner = &before_wrapped[bcpr.range()];
                        inserts.push((at, format!(r#"<w:tcPrChange w:id="{}" w:author="{author_esc}" w:date="{date_esc}">{inner}</w:tcPrChange>"#, *change_id)));
                    }
                }
                (Some(ncpr), None) => {
                    if let Some(pos) = now_wrapped[ncpr.range()].rfind("</w:tcPr>") {
                        *change_id += 1;
                        let at = ncpr.range().start + pos - prefix_len;
                        inserts.push((at, format!(r#"<w:tcPrChange w:id="{}" w:author="{author_esc}" w:date="{date_esc}"><w:tcPr/></w:tcPrChange>"#, *change_id)));
                    }
                }
                (None, Some(bcpr)) => {
                    if let Some(at) = after_open_tag(nc) {
                        *change_id += 1;
                        let inner = &before_wrapped[bcpr.range()];
                        inserts.push((at, format!(r#"<w:tcPr><w:tcPrChange w:id="{}" w:author="{author_esc}" w:date="{date_esc}">{inner}</w:tcPrChange></w:tcPr>"#, *change_id)));
                    }
                }
                _ => {}
            }
        }
    }
    inserts.sort_by_key(|(at, _)| *at);
    let extra: usize = inserts.iter().map(|(_, s)| s.len()).sum();
    // limit-ok: `now_tbl_xml` and `inserts` are slices/fragments of already-parsed bounded ODT XML (and each `table-format-change` id is consumed once).
    let mut out = String::with_capacity(now_tbl_xml.len().saturating_add(extra));
    let mut cursor = 0usize;
    for (at, xml) in inserts {
        if at <= now_tbl_xml.len() && now_tbl_xml.is_char_boundary(at) {
            if at > cursor {
                out.push_str(&now_tbl_xml[cursor..at]);
                cursor = at;
            }
            out.push_str(&xml);
        }
    }
    out.push_str(&now_tbl_xml[cursor..]);
    out
}

// ---------------------------------------------------------------------------------------------------------------------------------

struct Page {
    width: i64,
    height: i64,
    landscape: bool,
    top: i64,
    bottom: i64,
    left: i64,
    right: i64,
    header_distance: i64,
    footer_distance: i64,
    gutter: i64,
    first_page: Option<u32>,
    grid: Option<(&'static str, i64, i64)>,
    /// `w:pgNumType` format of the page numbers (`style:num-format` of the page layout), none for the plain 1, 2, 3.
    num_fmt: Option<&'static str>,
    /// `w:cols` of the page's columns (`style:columns`, ODF 1.3 20.xxx): the number of columns, the gap, and the separator line.
    cols: Option<String>,
    /// `style:writing-mode="tb-rl"` of the page layout: the text runs top to bottom (`w:textDirection w:val="tbRl"`).
    vertical: bool,
    /// `w:lnNumType` of the line numbering (`text:linenumbering-configuration` of the styles).
    lines: Option<String>,
    /// `w:pgBorders` of the page's borders.
    borders: String,
    /// `w:vAlign` (`ibis:v-align`): where the body sits on the page.
    v_align: Option<String>,
    /// `w:pgNumType`'s format exactly (`ibis:page-number-format`) and chapter number (`ibis:page-chapter`: `chapStyle`, `chapSep`).
    num_fmt_exact: Option<String>,
    chapter: Option<(String, String)>,
    /// The page's colour (`fo:background-color` of the page layout, `RRGGBB`): Word's `w:background`, shown with `w:displayBackgroundShape`.
    background: Option<String>,
}

fn default_page() -> Page {
    Page {
        width: 11906,
        height: 16838,
        landscape: false,
        top: 1440,
        bottom: 1440,
        left: 1440,
        right: 1440,
        header_distance: 720,
        footer_distance: 720,
        gutter: 0,
        first_page: None,
        grid: None,
        num_fmt: None,
        cols: None,
        vertical: false,
        lines: None,
        borders: String::new(),
        v_align: None,
        num_fmt_exact: None,
        chapter: None,
        background: None,
    }
}

/// Populate `page` from a `<style:page-layout>` (or `<ibis:before-page>`) node containing `<style:page-layout-properties>`.
fn read_page_layout(l: Node, page: &mut Page) {
    let p = props_of(l, "page-layout-properties");
    let tw = |k: &str| p.get(k).and_then(|v| twips(v));
    page.width = tw("page-width").unwrap_or(page.width);
    page.height = tw("page-height").unwrap_or(page.height);
    page.landscape = p.get("print-orientation").map(String::as_str) == Some("landscape");
    page.background = p.get("background-color").and_then(|c| c.strip_prefix('#')).filter(|c| c.len() == 6 && c.chars().all(|c| c.is_ascii_hexdigit())).map(str::to_ascii_uppercase);
    page.vertical = p.get("writing-mode").map(String::as_str) == Some("tb-rl");
    // A negative `fo:margin-top` / `fo:margin-bottom` (Word writes a docx's negative, "exact" margin so) is not a valid
    // length for a margin: Word reads it as its default margin, 3.5 cm (1985 twips) at the top and 3.0 cm (1701) at the
    // bottom, and the header and the footer at 720 (measured: margin-top -1.5, -0.709, -0.4, -0.2 and -0.05 in all give
    // `w:pgMar w:top="1985" w:header="720"`; margin-bottom -1.5, -0.709 and -0.1 in give `w:bottom="1701"`; 0 gives 0).
    let (mut top, mut bottom) = (tw("margin-top").unwrap_or(0), tw("margin-bottom").unwrap_or(0));
    let (negative_top, negative_bottom) = (top < 0, bottom < 0);
    if negative_top {
        top = 1985;
    }
    if negative_bottom {
        bottom = 1701;
    }
    page.left = tw("margin-left").unwrap_or(page.left);
    page.right = tw("margin-right").unwrap_or(page.right);
    page.top = top;
    page.bottom = bottom;
    page.header_distance = if negative_top { 720 } else { top };
    page.footer_distance = if negative_bottom { 720 } else { bottom };
    if let Some(c) = l.children().find(|c| is(*c, "page-layout-properties")).and_then(|pp| pp.children().find(|c| is(*c, "columns"))) {
        let count = attr(c, "column-count").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
        if count > 1 {
            let sep = if c.children().any(|x| is(x, "column-sep")) { r#" w:sep="1""# } else { "" };
            let listed: Vec<Node> = c.children().filter(|x| is(*x, "column")).collect();
            let body_width = (page.width - page.left - page.right).max(1);
            if listed.len() == count && count > 0 {
                // Columns of their own widths: the relative width (`n*`) includes the column's padding.
                let rel = |x: &Node| attr(*x, "rel-width").and_then(|v| v.trim_end_matches('*').parse::<f64>().ok()).unwrap_or(1.0);
                let total: f64 = listed.iter().map(rel).sum::<f64>().max(1.0);
                let pad = |x: &Node, k: &str| attr(*x, k).and_then(twips).unwrap_or(0);
                let mut cols = String::new();
                for (i, x) in listed.iter().enumerate() {
                    let share = (body_width as f64 * rel(x) / total).round() as i64;
                    let width = (share - pad(x, "start-indent") - pad(x, "end-indent")).max(1);
                    let space = pad(x, "end-indent") + listed.get(i + 1).map_or(0, |n| pad(n, "start-indent"));
                    cols.push_str(&format!(r#"<w:col w:w="{width}" w:space="{space}"/>"#));
                }
                page.cols = Some(format!(r#"<w:cols w:num="{count}"{sep} w:equalWidth="0">{cols}</w:cols>"#));
            } else {
                let gap = attr(c, "column-gap").and_then(twips).unwrap_or(720);
                page.cols = Some(format!(r#"<w:cols w:num="{count}" w:space="{gap}"{sep}/>"#));
            }
        }
    }
    let hf = |tag: &str| l.children().find(|c| is(*c, tag)).map(|h| props_of(h, "header-footer-properties"));
    // A page layout without `style:header-style` (or `style:footer-style`) has Word's default header (footer) distance, 720
    // twips, and the margin stays the body's own (measured with -SaveAs todocx: a layout with margin-top 0.7875in and neither
    // style gives `w:top="1134" w:header="720"`; one with margin-top 0.5in, header-style min-height 0.0909in gives
    // `w:top="851" w:header="720"`).
    if hf("header-style").is_none() {
        page.header_distance = 720;
    }
    if hf("footer-style").is_none() {
        page.footer_distance = 720;
    }
    // Word writes the page's top and bottom margins as the distance of the header and of the footer from the page edge
    // (`fo:margin-top`, `fo:margin-bottom`), and the rest of them as the height of the header and of the footer
    // (`fo:min-height`, plus the gap `fo:margin-bottom` of the header and `fo:margin-top` of the footer), whether or not the
    // master page has a header or a footer: Word reads them back as the margins (its PDF of the file shows it).
    if let Some(h) = hf("header-style") {
        let min = h.get("min-height").and_then(|v| twips(v)).unwrap_or(0);
        let gap = h.get("margin-bottom").and_then(|v| twips(v)).unwrap_or(0);
        page.top = top + min + gap;
    }
    if let Some(f) = hf("footer-style") {
        let min = f.get("min-height").and_then(|v| twips(v)).unwrap_or(0);
        let gap = f.get("margin-top").and_then(|v| twips(v)).unwrap_or(0);
        page.bottom = bottom + min + gap;
    }
    // Exact distances / gutter / line-numbers carried on `<ibis:before-page>` (`#249` ODF-T5).
    if let Some(h) = tw("header-dist") {
        page.header_distance = h;
    }
    if let Some(f) = tw("footer-dist") {
        page.footer_distance = f;
    }
    if let Some(g) = tw("gutter") {
        page.gutter = g;
    }
    if let Some(fp) = p.get("first-page").and_then(|v| v.parse::<u32>().ok()) {
        page.first_page = Some(fp);
    }
    if let Some(ln) = p.get("line-numbers") {
        let t: Vec<&str> = ln.split_whitespace().collect();
        if let [cb, st, dist, rst] = t[..]
            && let (Ok(count_by), Ok(start), Ok(distance)) = (cb.parse::<u32>(), st.parse::<u32>(), dist.parse::<i64>())
            && matches!(rst, "newPage" | "newSection" | "continuous")
        {
            page.lines = Some(format!(r#"<w:lnNumType w:countBy="{}" w:start="{}" w:distance="{distance}" w:restart="{rst}"/>"#, count_by.max(1), start.saturating_sub(1)));
        }
    }
    // The page numbers' format is `w:pgNumType w:fmt` of the section (measured with -SaveAs todocx: `- 1 -, - 2 -, - 3 -, ...` of 47
    // layouts is `numberInDash`, `１, ２, ３, ...` is `decimalFullWidth`, `1` is no `w:pgNumType` format).
    if let Some(f) = p.get("num-format") {
        page.num_fmt = if f.trim_start().starts_with('-') && f.contains('1') { Some("numberInDash") } else { Some(num_fmt(f)).filter(|n| *n != "decimal") };
    }
    // The page's borders (whose distance is from the text with `ibis:page-borders-from`), where the body sits, and the page numbers' format exactly and chapter number.
    let b = borders(&p, "pgBorders");
    page.borders = if p.get("page-borders-from").map(String::as_str) == Some("text") { b.replacen("<w:pgBorders>", r#"<w:pgBorders w:offsetFrom="text">"#, 1) } else { b };
    page.v_align = p.get("v-align").filter(|v| matches!(v.as_str(), "center" | "bottom" | "both")).cloned();
    page.num_fmt_exact = p.get("page-number-format").filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric())).cloned();
    page.chapter = p.get("page-chapter").and_then(|v| v.split_once(' ')).filter(|(l, sep)| l.parse::<u32>().is_ok() && sep.chars().all(|c| c.is_ascii_alphabetic())).map(|(l, sep)| (l.to_string(), sep.to_string()));
    // The layout grid: lines (`line`) or lines and characters (`both`), the lines' pitch the page's height inside the page
    // layout's own margins (`fo:margin-top`, `fo:margin-bottom`; the header and the footer are inside them, ODF 1.3 20.219
    // `style:layout-grid-lines`: the number of lines per page) over the number of lines. Word reads the file so: the pitch of a
    // docx whose body is 38.77 lines of 18 pt is stored as 38 lines and comes back as 756.9 pt / 38 = 19.9 pt.
    if let Some(lines) = p.get("layout-grid-lines").and_then(|v| v.parse::<i64>().ok()).filter(|n| *n > 0) {
        let kind = match p.get("layout-grid-mode").map(String::as_str) {
            Some("line") => Some("lines"),
            Some("both") => Some("linesAndChars"),
            _ => None,
        };
        if let Some(kind) = kind {
            let height = page.height - top - bottom;
            let char_space = if kind == "linesAndChars" {
                p.get("layout-grid-base-width").and_then(|v| twips_f(v)).map(|t| (t * 635.0 + 1e-6).trunc() as i64).unwrap_or(0)
            } else {
                0
            };
            page.grid = Some((kind, height / lines, char_space));
        }
    }
    // The grid exactly as the document had it (`ibis:doc-grid` "type pitch charSpace", the numbers of `w:docGrid`): ODF's lines per page cannot say the pitch to the twip.
    if let Some(g) = p.get("doc-grid") {
        let t: Vec<&str> = g.split_whitespace().collect();
        if let [kind, pitch, cs] = t[..] {
            let kind = match kind {
                "lines" => "lines",
                "linesAndChars" => "linesAndChars",
                _ => "snapToChars",
            };
            if let (Ok(pitch), Ok(cs)) = (pitch.parse::<i64>(), cs.parse::<i64>()) {
                page.grid = Some((kind, pitch, cs));
            }
        }
    }
}

/// The page of a master page (the first one when `master_name` is none or unknown), and the master page's header and footer.
fn read_page<'a>(styles_doc: Option<&'a Document<'a>>, master_name: Option<&str>) -> (Page, Option<Node<'a, 'a>>, Option<Node<'a, 'a>>) {
    let mut page = default_page();
    let (mut header_node, mut footer_node): (Option<Node>, Option<Node>) = (None, None);
    if let Some(sd) = styles_doc {
        if let Some(n) = sd.descendants().find(|n| is(*n, "linenumbering-configuration")).filter(|n| attr(*n, "number-lines") != Some("false")) {
            let count_by = attr(n, "increment").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).max(1);
            let start = attr(n, "start").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1);
            let distance = attr(n, "offset").and_then(twips).unwrap_or(0);
            let restart = if attr(n, "restart-on-page") == Some("true") { "newPage" } else { "continuous" };
            page.lines = Some(format!(r#"<w:lnNumType w:countBy="{count_by}" w:start="{}" w:distance="{distance}" w:restart="{restart}"/>"#, start.saturating_sub(1)));
        }
        let master = sd
            .descendants()
            .filter(|n| is(*n, "master-page"))
            .find(|n| master_name.is_none_or(|m| attr(*n, "name") == Some(m)))
            .or_else(|| sd.descendants().find(|n| is(*n, "master-page")));
        if let Some(m) = master {
            header_node = m.children().find(|c| is(*c, "header"));
            footer_node = m.children().find(|c| is(*c, "footer"));
            let layout = attr(m, "page-layout-name").and_then(|ln| sd.descendants().find(|n| is(*n, "page-layout") && attr(*n, "name") == Some(ln)));
            if let Some(l) = layout {
                read_page_layout(l, &mut page);
            }
        }
    }
    (page, header_node, footer_node)
}

/// Shared inner XML of `<w:sectPr>` for both live sections and `<w:sectPrChange><w:sectPr>...</w:sectPr></w:sectPrChange>`.
fn page_sect_body(page: &Page, extra_right: i64, extra_left: i64, extra_cols: Option<&str>, start: Option<&str>, title_pg: bool) -> String {
    let pg_num = {
        let lines = page.lines.clone().unwrap_or_default();
        let fmt = page.num_fmt_exact.as_deref().or(page.num_fmt).map(|f| format!(r#" w:fmt="{f}""#)).unwrap_or_default();
        let start = start
            .map(|n| format!(r#" w:start="{n}""#))
            .or_else(|| page.first_page.map(|n| format!(r#" w:start="{n}""#)))
            .unwrap_or_default();
        let chapter = page.chapter.as_ref().map(|(l, sep)| format!(r#" w:chapStyle="{l}" w:chapSep="{sep}""#)).unwrap_or_default();
        if fmt.is_empty() && start.is_empty() && chapter.is_empty() { lines } else { format!("{lines}<w:pgNumType{fmt}{start}{chapter}/>") }
    };
    let cols = extra_cols.map(str::to_string).or_else(|| page.cols.clone()).unwrap_or_default();
    let v_align = page.v_align.as_ref().map(|v| format!(r#"<w:vAlign w:val="{v}"/>"#)).unwrap_or_default();
    let title = if title_pg { "<w:titlePg/>" } else { "" };
    let dir = if page.vertical { r#"<w:textDirection w:val="tbRl"/>"# } else { "" };
    let grid = page
        .grid
        .map(|(kind, pitch, cs)| {
            let cs = if cs != 0 { format!(r#" w:charSpace="{cs}""#) } else { String::new() };
            format!(r#"<w:docGrid w:type="{kind}" w:linePitch="{pitch}"{cs}/>"#)
        })
        .unwrap_or_default();
    format!(
        r#"<w:pgSz w:w="{}" w:h="{}"{}/><w:pgMar w:top="{}" w:right="{}" w:bottom="{}" w:left="{}" w:header="{}" w:footer="{}" w:gutter="{}"/>{}{}{}{}{}{}{}"#,
        page.width,
        page.height,
        if page.landscape { r#" w:orient="landscape""# } else { "" },
        page.top,
        page.right + extra_right,
        page.bottom,
        page.left + extra_left,
        page.header_distance,
        page.footer_distance,
        page.gutter,
        page.borders,
        pg_num,
        cols,
        v_align,
        title,
        dir,
        grid
    )
}

/// The master page that the style of a paragraph (or the style of a table) names, directly or through its parents.
fn master_of<'a>(node: Node<'a, 'a>, styles: &Styles) -> Option<String> {
    let (family, node) = match node.tag_name().name() {
        "p" | "h" => ("paragraph", node),
        "table" => ("table", node),
        "list" => ("paragraph", node.descendants().find(|n| is(*n, "p") || is(*n, "h"))?),
        _ => return None,
    };
    let mut cur = attr(node, "style-name").and_then(|n| styles.get(family, n));
    let mut guard = 0;
    while let Some(s) = cur {
        if let Some(m) = &s.master_page {
            return Some(m.clone());
        }
        guard += 1;
        if guard > 16 {
            break;
        }
        cur = s.parent.as_deref().and_then(|p| styles.get(family, p));
    }
    None
}

/// `style:page-number` of the style that names the master page of a block: the number the section's pages start at. Word's `.docx` of
/// such an ODT has it as `w:pgNumType w:start` of that section (measured with -SaveAs todocx on the corpus: 41 documents, every
/// numeric value of a block with a master page is the start of its section, `0` too; `auto` gives none; the same value on a
/// block without a master page, which starts no section, gives none: 144, 150, 151).
fn page_number_of(node: Node, styles: &Styles) -> Option<String> {
    let (family, node) = match node.tag_name().name() {
        "p" | "h" => ("paragraph", node),
        "table" => ("table", node),
        "list" => ("paragraph", node.descendants().find(|n| is(*n, "p") || is(*n, "h"))?),
        _ => return None,
    };
    let mut cur = attr(node, "style-name").and_then(|n| styles.get(family, n));
    let mut guard = 0;
    while let Some(s) = cur {
        if s.master_page.is_some() {
            let v = s.para.get("page-number").or_else(|| s.table.get("page-number"))?;
            return v.trim().parse::<i64>().ok().map(|n| n.to_string());
        }
        guard += 1;
        if guard > 16 {
            break;
        }
        cur = s.parent.as_deref().and_then(|p| styles.get(family, p));
    }
    None
}

/// The sections of the body: each starts at a block whose style names a master page (the first one at the first block).
struct Sections {
    /// Per section: the master page, where it begins in the body's XML, where its last paragraph begins, and the section's own
    /// properties when it comes from a `text:section` (or follows one).
    list: Vec<(Option<String>, usize, Option<usize>, Option<SecProps>)>,
    /// The next block starts a section after a `text:section`.
    pending: bool,
    /// `style:page-number` of the block a section begins at, by where the section begins in the body's XML.
    starts: HashMap<usize, String>,
}

/// What a `text:section` changes in the page of the section (ODF 1.3 20.xxx `style:section-properties`): Word writes a section of its
/// own, continuing on the same page, with the page margins plus the section's margins (measured: page left 340 + section
/// `fo:margin-left` 0.118in = 170 twips -> `w:pgMar w:left="510"`; page right 397 + (-0.0041in = -6) -> 391) and the section's columns.
#[derive(Clone, Default)]
struct SecProps {
    left: i64,
    right: i64,
    cols: Option<String>,
    continuous: bool,
}

// limit-ok: the nodes are those of a content.xml whose element nesting past MAX_ELEMENT_NESTING was refused at the start of the reading (`check_nesting`, lib.rs)
fn body_blocks<'a>(parent: Node<'a, 'a>, ctx: &mut Ctx<'a>, out: &mut String, st: &mut Sections) {
    for child in parent.children().filter(|c| c.is_element() && odf_element(*c)) {
        let name = child.tag_name().name();
        if name == "section" && !is_shown(child) {
            continue;
        }
        if name == "numbered-paragraph" {
            body_blocks(child, ctx, out, st);
            continue;
        }
        if name == "section" {
            let sec = attr(child, "style-name").and_then(|n| ctx.styles.get("section", n));
            // Word writes a section for every `text:section`, also one without margins or columns (corpus 098, 143, 020).
            let tw = |k: &str| sec.and_then(|s| s.section.get(k).and_then(|v| twips(v))).unwrap_or(0);
            let props = Some(SecProps { left: tw("margin-left"), right: tw("margin-right"), cols: sec.and_then(|s| s.section_cols.clone()), continuous: !st.list.is_empty() });
            if let Some(p) = props {
                let master = st.list.last().and_then(|e| e.0.clone());
                match st.list.last_mut() {
                    Some(last) if last.1 == out.len() => *last = (master, out.len(), None, Some(p)),
                    _ => st.list.push((master, out.len(), None, Some(p))),
                }
                st.pending = false;
                body_blocks(child, ctx, out, st);
                st.pending = true;
            } else {
                body_blocks(child, ctx, out, st);
            }
            continue;
        }
        if matches!(name, "index-body" | "table-of-content" | "alphabetical-index" | "illustration-index" | "table-index" | "user-index" | "bibliography" | "index-title") {
            body_blocks(child, ctx, out, st);
            continue;
        }
        if name == "change" {
            if !ctx.in_deletion
                && let Some(id) = attr(child, "change-id")
                && let Some((author, date, del_node)) = ctx.deletion_nodes.get(id).cloned()
            {
                if st.list.is_empty() {
                    st.list.push((None, out.len(), None, None));
                }
                ctx.in_deletion = true;
                emit_deleted_blocks(del_node, &author, &date, ctx, None, out);
                ctx.in_deletion = false;
                if let Some(last) = st.list.last_mut() {
                    last.2 = None;
                }
            }
            continue;
        }
        if !matches!(name, "p" | "h" | "list" | "table") {
            continue;
        }
        let m = master_of(child, ctx.styles);
        if m.is_some()
            && let Some(n) = page_number_of(child, ctx.styles)
        {
            st.starts.insert(out.len(), n);
        }
        if st.list.is_empty() {
            st.list.push((m, out.len(), None, None));
        } else if m.is_some() {
            match st.list.last_mut() {
                Some(last) if last.1 == out.len() && last.3.is_some() => last.0 = m,
                _ => st.list.push((m, out.len(), None, None)),
            }
        } else if st.pending {
            let master = st.list.last().and_then(|e| e.0.clone());
            st.list.push((master, out.len(), None, Some(SecProps { continuous: true, ..Default::default() })));
        }
        st.pending = false;
        let start = out.len();
        match name {
            "p" | "h" => {
                paragraph(child, ctx, None, out);
                if let Some(last) = st.list.last_mut() {
                    last.2 = Some(start);
                }
            }
            "list" => {
                list_block(child, ctx, None, out);
                if let Some(last) = st.list.last_mut() {
                    last.2 = None;
                }
            }
            _ => {
                table(child, ctx, out);
                if let Some(last) = st.list.last_mut() {
                    last.2 = None;
                }
            }
        }
    }
}

/// The text of the document as `.docx` package bytes.
pub fn import(data: &[u8]) -> Result<Vec<u8>, Error> {
    let archive = Archive::new(data).map_err(|e| Error::new(format!("ODT アーカイブを開けません: {e}")))?; // i18n-ok（読めないファイルの理由）
    let read = |name: &str| -> Result<Option<String>, Error> {
        match archive.read(name)? {
            Some(b) => Ok(Some(String::from_utf8(b).map_err(|e| Error::new(format!("ODT {name} UTF-8 エラー: {e}")))?)), // i18n-ok
            None => Ok(None),
        }
    };
    let content_text = read("content.xml")?.ok_or_else(|| Error::new("ODT に content.xml がありません"))?; // i18n-ok
    crate::check_nesting("content.xml", &content_text)?;
    let styles_text = read("styles.xml")?;
    if let Some(t) = &styles_text {
        crate::check_nesting("styles.xml", t)?;
    }
    let meta_text = read("meta.xml")?;
    let content = Document::parse(&content_text).map_err(|e| Error::new(format!("ODT content.xml 解析エラー: {e}")))?; // i18n-ok
    let styles_doc = match &styles_text {
        Some(t) => Some(Document::parse(t).map_err(|e| Error::new(format!("ODT styles.xml 解析エラー: {e}")))?), // i18n-ok
        None => None,
    };
    let mut docs: Vec<&Document> = Vec::new();
    if let Some(s) = &styles_doc {
        docs.push(s);
    }
    docs.push(&content);
    let styles = load_styles(&docs);

    let (base_page, _, _) = read_page(styles_doc.as_ref(), None);
    let default_body_width = (base_page.width - base_page.left - base_page.right).max(1);
    let mut ctx = Ctx {
        styles: &styles,
        archive: &archive,
        list_styles: HashMap::new(),
        list_nodes: HashMap::new(),
        abstract_defs: Vec::new(),
        nums: Vec::new(),
        last_num: HashMap::new(),
        links: Vec::new(),
        images: Vec::new(),
        pic_bullets: Vec::new(),
        charts: Vec::new(),
        group_collect: None,
        changes: HashMap::new(),
        deletion_nodes: HashMap::new(),
        in_deletion: false,
        segment: None,
        para_format_changes: HashMap::new(),
        table_format_changes: HashMap::new(),
        in_table_format_change: false,
        page_format_changes: HashMap::new(),
        last_page_format_change: None,
        default_body_width,
        change_id: 0,
        drawing_id: 0,
        group: None,
        bookmark_id: 0,
        footnotes: Vec::new(),
        endnotes: Vec::new(),
        in_cell: 0,
        pending_break: false,
        error: None,
        behind: Vec::new(),
        subdocs: Vec::new(),
        comments: Vec::new(),
        comment_ex: Vec::new(),
        comment_names: HashMap::new(),
        annotation_ends: content.descendants().filter(|n| is(*n, "annotation-end")).filter_map(|n| attr(n, "name").map(str::to_string)).collect(),
    };
    for doc in &docs {
        for n in doc.descendants().filter(|n| is(*n, "list-style")) {
            if let Some(name) = attr(n, "name") {
                ctx.list_nodes.insert(name.to_string(), n);
            }
        }
    }

    // The tracked changes: an insertion has its place in the text (`text:change-start` .. `text:change-end`), a deletion its text in the region.
    for region in content.descendants().filter(|n| is(*n, "changed-region")) {
        let Some(id) = attr(region, "id") else { continue };
        let Some(kind) = region.children().find(|c| is(*c, "insertion") || is(*c, "deletion") || is(*c, "format-change")) else { continue };
        let info = kind.children().find(|c| is(*c, "change-info"));
        let field = |name: &str| info.and_then(|i| i.children().find(|c| is(*c, name))).map(|c| c.text().unwrap_or("").to_string()).unwrap_or_default();
        let text: Vec<String> = kind.children().filter(|c| is(*c, "p")).map(|p| p.descendants().filter(|t| t.is_text()).map(|t| t.text().unwrap_or("")).collect::<String>()).collect();
        // A change of formatting keeps the formatting the text had before (`ibis:before`, its text properties).
        let (code, text) = if is(kind, "format-change") {
            let before: Props = kind
                .children()
                .find(|c| is(*c, "before"))
                .and_then(|b| b.children().find(|c| is(*c, "text-properties")))
                .map(|tp| tp.attributes().map(|a| (a.name().to_string(), a.value().to_string())).collect())
                .unwrap_or_default();
            (2u8, rpr(&before, &styles))
        } else if is(kind, "insertion") {
            (0u8, text.join("\n"))
        } else {
            (1u8, text.join("\n"))
        };
        let author = field("creator");
        let date = field("date");
        if is(kind, "format-change") {
            if !ctx.para_format_changes.contains_key(id)
                && let Some(bp) = kind.children().find(|c| is(*c, "before-para"))
            {
                let mut inner = String::new();
                if let Some(st) = attr(bp, "style") {
                    inner.push_str(&format!(r#"<w:pStyle w:val="{}"/>"#, esc(st)));
                }
                if attr(bp, "num-id").is_some() || attr(bp, "num-level").is_some() {
                    let lvl = attr(bp, "num-level").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                    let nid = attr(bp, "num-id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
                    inner.push_str(&format!(r#"<w:numPr><w:ilvl w:val="{lvl}"/><w:numId w:val="{nid}"/></w:numPr>"#));
                }
                let para_props = props_of(bp, "paragraph-properties");
                let para_tabs = read_tabs(bp);
                let ml = para_props.get("margin-left").and_then(|v| twips(v)).unwrap_or(0);
                inner.push_str(&ppr(&para_props, &para_tabs, false, ml));
                ctx.para_format_changes.insert(id.to_string(), (author.clone(), date.clone(), inner));
            }
            if !ctx.table_format_changes.contains_key(id)
                && let Some(bt) = kind.children().find(|c| is(*c, "before-table"))
                && let Some(tbl_node) = bt.children().find(|c| is(*c, "table"))
            {
                ctx.table_format_changes.insert(id.to_string(), (author.clone(), date.clone(), tbl_node));
            }
            if let Some(bpg) = kind.children().find(|c| is(*c, "before-page")) {
                let sec_idx = attr(bpg, "section").and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                let is_last = attr(bpg, "section-last") == Some("true");
                if is_last {
                    if ctx.last_page_format_change.is_none() {
                        let mut before_page = default_page();
                        read_page_layout(bpg, &mut before_page);
                        ctx.last_page_format_change = Some((author.clone(), date.clone(), before_page));
                    }
                } else if !ctx.page_format_changes.contains_key(&sec_idx) {
                    let mut before_page = default_page();
                    read_page_layout(bpg, &mut before_page);
                    ctx.page_format_changes.insert(sec_idx, (author.clone(), date.clone(), before_page));
                }
            }
        }
        if is(kind, "deletion") {
            ctx.deletion_nodes.insert(id.to_string(), (author.clone(), date.clone(), kind));
        }
        ctx.changes.insert(id.to_string(), (code, author, date, text));
    }

    // The sections and their pages: one page layout, header and footer per master page in use.
    let body = content.descendants().find(|n| is(*n, "text") && n.parent().is_some_and(|p| is(p, "body")));
    let mut body_xml = String::new();
    let mut sections = Sections { list: Vec::new(), pending: false, starts: HashMap::new() };
    let Some(b) = body else {
        return Err(Error::new("ODT に本文 (office:body/office:text) がありません")); // i18n-ok（読めないファイルの理由）
    };
    body_blocks(b, &mut ctx, &mut body_xml, &mut sections);
    if let Some(reason) = ctx.error.take() {
        return Err(Error::new(reason));
    }
    if sections.list.is_empty() {
        sections.list.push((None, 0, None, None));
    }
    if body_xml.is_empty() {
        body_xml.push_str("<w:p/>");
    }
    struct PageInfo {
        /// The master page that the name resolved to (an unknown name is the first master page, as `read_page` reads it): the key the
        /// pages are shared by, so that names that do not exist do not each expand the header and footer again (#342).
        master: Option<roxmltree::NodeId>,
        page: Page,
        header: Option<String>,
        footer: Option<String>,
        /// `style:header-first` / `style:footer-first` (the first page of the section): `w:titlePg` with `w:type="first"` parts.
        header_first: Option<String>,
        footer_first: Option<String>,
        /// `style:header-left` / `style:footer-left` (the even pages): `w:type="even"` parts and `w:evenAndOddHeaders`.
        header_left: Option<String>,
        footer_left: Option<String>,
    }
    let mut infos: Vec<PageInfo> = Vec::new();
    let mut info_of: Vec<usize> = Vec::new();
    for (m, _, _, _) in &sections.list {
        let master = styles_doc.as_ref().and_then(|sd| sd.descendants().find(|n| is(*n, "master-page") && m.as_deref().is_none_or(|m| attr(*n, "name") == Some(m))).or_else(|| sd.descendants().find(|n| is(*n, "master-page"))));
        let resolved = master.map(|n| n.id());
        let idx = match infos.iter().position(|i| i.master == resolved) {
            Some(i) => i,
            None => {
                let (page, hn, fnode) = read_page(styles_doc.as_ref(), m.as_deref());
                let mut header = None;
                let mut footer = None;
                if let Some(h) = hn {
                    let mut x = String::new();
                    blocks(h, &mut ctx, None, &mut x);
                    if x.is_empty() {
                        x.push_str("<w:p/>");
                    }
                    header = Some(x);
                }
                if let Some(f) = fnode {
                    let mut x = String::new();
                    blocks(f, &mut ctx, None, &mut x);
                    if x.is_empty() {
                        x.push_str("<w:p/>");
                    }
                    footer = Some(x);
                }
                // ODF 1.3 `style:header-first`/`style:footer-first`: Word's .docx of such a master page has the section's
                // `w:titlePg` and `w:headerReference w:type="first"` (measured with -SaveAs todocx: 3 master pages with a
                // `style:header` and a `style:header-first` each give 3 sections with titlePg and 2 header references).
                let mut first = |tag: &str| {
                    let node = master?.children().find(|c| is(*c, tag))?;
                    let mut x = String::new();
                    blocks(node, &mut ctx, None, &mut x);
                    if x.is_empty() {
                        x.push_str("<w:p/>");
                    }
                    Some(x)
                };
                let header_first = first("header-first");
                let footer_first = first("footer-first");
                // Word reads `style:header-left`/`style:footer-left` as the even page's header and footer (025: the even header of page
                // number 30 is on page 1; the settings get `w:evenAndOddHeaders`).
                let header_left = first("header-left");
                let footer_left = first("footer-left");
                let (header, header_first, header_left) = (header.map(|x| behind_runs(x, &ctx.behind, &page)), header_first.map(|x| behind_runs(x, &ctx.behind, &page)), header_left.map(|x| behind_runs(x, &ctx.behind, &page)));
                infos.push(PageInfo { master: resolved, page, header, footer, header_first, footer_first, header_left, footer_left });
                infos.len() - 1
            }
        };
        info_of.push(idx);
    }
    // The numbering and place of the notes (`text:notes-configuration` of styles.xml) as `w:footnotePr` and `w:endnotePr`.
    let notes_xml: String = styles_doc
        .as_ref()
        .map(|sd| {
            let mut out = String::new();
            for class in ["footnote", "endnote"] {
                let Some(n) = sd.descendants().find(|n| is(*n, "notes-configuration") && attr(*n, "note-class") == Some(class)) else { continue };
                let ibis_fmt = n.attributes().find(|a| a.name() == "num-format" && a.namespace() == Some("urn:ibis:office")).map(|a| a.value().to_string());
                let fmt = ibis_fmt.unwrap_or_else(|| {
                    match n.attributes().find(|a| a.name() == "num-format" && a.namespace() != Some("urn:ibis:office")).map(|a| a.value()) {
                        Some("I") => "upperRoman",
                        Some("i") => "lowerRoman",
                        Some("A") => "upperLetter",
                        Some("a") => "lowerLetter",
                        _ => "decimal",
                    }
                    .to_string()
                });
                let pos = if class == "footnote" { attr(n, "footnotes-position") } else { attr(n, "endnotes-position") };
                let pos = match pos {
                    Some("text") => "beneathText",
                    Some("section") => "sectEnd",
                    Some("document") => "docEnd",
                    _ => "pageBottom",
                };
                let restart = match attr(n, "start-numbering-at") {
                    Some("chapter") => "eachSect",
                    Some("page") => "eachPage",
                    _ => "continuous",
                };
                let start = attr(n, "start-value").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) + 1;
                out.push_str(&format!(r#"<w:{class}Pr><w:pos w:val="{pos}"/><w:numFmt w:val="{fmt}"/><w:numStart w:val="{start}"/><w:numRestart w:val="{restart}"/></w:{class}Pr>"#));
            }
            out
        })
        .unwrap_or_default();
    // The line above the footnotes and above the endnotes (the writer's `ibis:separator`): the mark in the separator note, Word's short line when it says nothing.
    let separators: [&str; 2] = ["footnote", "endnote"].map(|class| {
        let n = styles_doc.as_ref().and_then(|sd| sd.descendants().find(|n| is(*n, "notes-configuration") && attr(*n, "note-class") == Some(class)));
        match n.and_then(|n| attr(n, "separator")) {
            Some("full") => "<w:r><w:continuationSeparator/></w:r>",
            Some("none") => "",
            _ => "<w:r><w:separator/></w:r>",
        }
    });
    let standard = "<w:r><w:separator/></w:r>";
    let mut sect_of = |k: usize| -> String {
        let info = &infos[info_of[k]];
        let page = &info.page;
        let extra = sections.list[k].3.clone().unwrap_or_default();
        let mut sect = String::from("<w:sectPr>");
        if info.header.is_some() {
            sect.push_str(&format!(r#"<w:headerReference w:type="default" r:id="rIdHdr{}"/>"#, info_of[k] + 1));
        }
        if info.footer.is_some() {
            sect.push_str(&format!(r#"<w:footerReference w:type="default" r:id="rIdFtr{}"/>"#, info_of[k] + 1));
        }
        if info.header_first.is_some() {
            sect.push_str(&format!(r#"<w:headerReference w:type="first" r:id="rIdHdrF{}"/>"#, info_of[k] + 1));
        }
        if info.footer_first.is_some() {
            sect.push_str(&format!(r#"<w:footerReference w:type="first" r:id="rIdFtrF{}"/>"#, info_of[k] + 1));
        }
        if info.header_left.is_some() {
            sect.push_str(&format!(r#"<w:headerReference w:type="even" r:id="rIdHdrL{}"/>"#, info_of[k] + 1));
        }
        if info.footer_left.is_some() {
            sect.push_str(&format!(r#"<w:footerReference w:type="even" r:id="rIdFtrL{}"/>"#, info_of[k] + 1));
        }
        sect.push_str(&notes_xml);
        if extra.continuous {
            sect.push_str(r#"<w:type w:val="continuous"/>"#);
        }
        sect.push_str(&page_sect_body(
            page,
            extra.right,
            extra.left,
            extra.cols.as_deref(),
            sections.starts.get(&sections.list[k].1).map(String::as_str),
            info.header_first.is_some() || info.footer_first.is_some(),
        ));
        let is_last_section = k + 1 == sections.list.len();
        let page_change = if is_last_section {
            ctx.last_page_format_change.take().or_else(|| ctx.page_format_changes.remove(&k))
        } else {
            ctx.page_format_changes.remove(&k)
        };
        if let Some((author, date, before_page)) = page_change {
            ctx.change_id += 1;
            let before_inner = page_sect_body(&before_page, 0, 0, None, None, false);
            sect.push_str(&format!(
                r#"<w:sectPrChange w:id="{}" w:author="{}" w:date="{}"><w:sectPr>{before_inner}</w:sectPr></w:sectPrChange>"#,
                ctx.change_id,
                esc(&author),
                esc(&date)
            ));
        }
        sect.push_str("</w:sectPr>");
        sect
    };
    // A section ends with a section break in its last paragraph's properties (a table or a list at the end gets a paragraph of its own).
    for k in (0..sections.list.len().saturating_sub(1)).rev() {
        let sect = sect_of(k);
        match sections.list[k].2 {
            Some(start) => {
                if body_xml[start..].starts_with("<w:p><w:pPr>") {
                    let close = start + body_xml[start..].find("</w:pPr>").unwrap_or(0);
                    // Keep `<w:sectPr>` before `<w:pPrChange>` per OOXML `CT_PPr` child order.
                    let at = body_xml[start..close].find("<w:pPrChange ").map(|p| start + p).unwrap_or(close);
                    body_xml.insert_str(at, &sect);
                } else {
                    body_xml.insert_str(start + "<w:p>".len(), &format!("<w:pPr>{sect}</w:pPr>"));
                }
            }
            None => {
                let at = sections.list[k + 1].1;
                body_xml.insert_str(at, &format!("<w:p><w:pPr>{sect}</w:pPr></w:p>"));
            }
        }
    }
    let sect = sect_of(sections.list.len() - 1);

    let background = infos.first().and_then(|i| i.page.background.as_deref()).map(|c| format!(r#"<w:background w:color="{c}"/>"#)).unwrap_or_default();
    let document_xml = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {DOC_NS}>{background}<w:body>{body_xml}{sect}</w:body></w:document>"#);

    // Styles.
    let mut styles_xml = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="{W_NS}" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w:docDefaults>"#);
    let default_rpr = styles
        .default_para
        .as_ref()
        .map(|d| {
            let mut text = d.text.clone();
            text.entry("letter-kerning".to_string()).or_insert_with(|| "true".to_string());
            rpr(&text, &styles)
        })
        .unwrap_or_default();
    let default_ppr = styles.default_para.as_ref().map(|d| ppr(&d.para, &d.tabs, false, d.para.get("margin-left").and_then(|v| twips(v)).unwrap_or(0))).unwrap_or_default();
    styles_xml.push_str(&format!("<w:rPrDefault><w:rPr>{default_rpr}</w:rPr></w:rPrDefault><w:pPrDefault><w:pPr>{default_ppr}</w:pPr></w:pPrDefault></w:docDefaults>"));
    // Normal: the file's `Standard` with what it sets (`Styles::style_id`, written in the loop below), an empty one when it has none.
    if !(0..styles.all.len()).any(|i| styles.style_id(i) == "Normal") {
        styles_xml.push_str(r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#);
    }
    for (level, size) in [(1, 32), (2, 28), (3, 24), (4, 22), (5, 21), (6, 21)] {
        // The file's own style of the level takes the id.
        if (0..styles.all.len()).any(|i| styles.style_id(i) == format!("Heading{level}")) {
            continue;
        }
        styles_xml.push_str(&format!(r#"<w:style w:type="paragraph" w:styleId="Heading{level}"><w:name w:val="heading {level}"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="{}"/></w:pPr><w:rPr><w:b/><w:sz w:val="{size}"/></w:rPr></w:style>"#, level - 1));
    }
    for (i, s) in styles.all.iter().enumerate() {
        let (kind, based) = match s.family.as_str() {
            "paragraph" => ("paragraph", true),
            "text" => ("character", true),
            // A table style the writer wrote (it has the name of the model's); the tables' own automatic styles are their properties.
            "table" if s.model_name.is_some() => ("table", false),
            _ => continue,
        };
        // An automatic style is direct formatting, not a style of the document (`Styles::id`).
        if s.automatic {
            continue;
        }
        let id = styles.style_id(i);
        let normal = id == "Normal";
        let parent = s.parent.as_deref().and_then(|p| styles.id(&s.family, p)).filter(|p| *p != id);
        if normal {
            styles_xml.push_str(r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/>"#);
        } else {
            let default = if kind == "table" && s.default_table { r#" w:default="1""# } else { "" };
            styles_xml.push_str(&format!(r#"<w:style w:type="{kind}"{default} w:styleId="{id}"><w:name w:val="{}"/>"#, esc(&s.model_name.clone().unwrap_or_else(|| format!("{} ({})", strip_index(&s.display), i)))));
        }
        match parent {
            _ if normal => {}
            Some(p) => styles_xml.push_str(&format!(r#"<w:basedOn w:val="{p}"/>"#)),
            None if based && kind == "paragraph" => styles_xml.push_str(r#"<w:basedOn w:val="Normal"/>"#),
            None => {}
        }
        if let Some(next) = s.next.as_deref().and_then(|n| styles.id(&s.family, n)) {
            styles_xml.push_str(&format!(r#"<w:next w:val="{next}"/>"#));
        }
        if s.auto_update {
            styles_xml.push_str("<w:autoRedefine/>");
        }
        if let Some(u) = &s.ui_priority {
            styles_xml.push_str(&format!(r#"<w:uiPriority w:val="{}"/>"#, esc(u)));
        }
        if s.quick {
            styles_xml.push_str("<w:qFormat/>");
        }
        if kind == "paragraph" {
            let mut p = if s.tabs.is_empty() && s.tabs_cleared {
                ppr(&s.para, &styles.inherited_clears(&s.family, s.parent.as_deref()), s.list_style.is_some(), if s.list_style.is_some() { 0 } else { styles.chain_margin_left(s) })
            } else {
                ppr(&s.para, &s.tabs, s.list_style.is_some(), if s.list_style.is_some() { 0 } else { styles.chain_margin_left(s) })
            };
            if let Some(ls) = &s.list_style {
                if let Some(num) = ctx.num_for(ls, false) {
                    p = format!(r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{num}"/></w:numPr>{p}"#);
                }
            }
            if !p.is_empty() {
                styles_xml.push_str(&format!("<w:pPr>{p}</w:pPr>"));
            }
        }
        if kind == "table" {
            let p = ppr(&s.para, &s.tabs, false, 0);
            if !p.is_empty() {
                styles_xml.push_str(&format!("<w:pPr>{p}</w:pPr>"));
            }
        }
        let r = rpr(&s.text, &styles);
        if !r.is_empty() {
            styles_xml.push_str(&format!("<w:rPr>{r}</w:rPr>"));
        }
        // A table style's parts: `w:tblStylePr`, the paragraphs, the text and the cells' fill of each.
        for (region, fill, para, text) in &s.table_parts {
            styles_xml.push_str(&format!(r#"<w:tblStylePr w:type="{region}">"#));
            let p = ppr(para, &[], false, 0);
            if !p.is_empty() {
                styles_xml.push_str(&format!("<w:pPr>{p}</w:pPr>"));
            }
            let r = rpr(text, &styles);
            if !r.is_empty() {
                styles_xml.push_str(&format!("<w:rPr>{r}</w:rPr>"));
            }
            let shd = shade(fill);
            if !shd.is_empty() {
                styles_xml.push_str(&format!("<w:tcPr>{shd}</w:tcPr>"));
            }
            styles_xml.push_str("</w:tblStylePr>");
        }
        styles_xml.push_str("</w:style>");
    }
    styles_xml.push_str("</w:styles>");

    // Numbering.
    let mut numbering_xml = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:numbering xmlns:w="{W_NS}" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:r="{R_NS}" xmlns:v="urn:schemas-microsoft-com:vml">"#);
    // The pictures of the picture bullets (`w:numPicBullet`, before the lists), each a relationship of numbering.xml.
    let mut numbering_rels = String::new();
    for (k, (file, size)) in ctx.pic_bullets.iter().enumerate() {
        let style = size.map(|(w, h)| format!(r#" style="width:{}pt;height:{}pt""#, w as f64 / 12_700.0, h as f64 / 12_700.0)).unwrap_or_default();
        numbering_xml.push_str(&format!(r#"<w:numPicBullet w:numPicBulletId="{k}"><w:pict><v:shape{style}><v:imagedata r:id="rIdPB{k}"/></v:shape></w:pict></w:numPicBullet>"#));
        numbering_rels.push_str(&format!(r#"<Relationship Id="rIdPB{k}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{}"/>"#, esc(file)));
    }

    for (id, (levels, link)) in ctx.abstract_defs.iter().enumerate() {
        numbering_xml.push_str(&abstract_num(id, levels, link));
    }
    for (i, inst) in ctx.nums.iter().enumerate() {
        numbering_xml.push_str(&format!(r#"<w:num w:numId="{}"><w:abstractNumId w:val="{}"/>"#, i + 1, inst.abstract_id));
        if inst.restart {
            let level_starts = ctx.abstract_defs.get(inst.abstract_id).map(|(lvs, _)| lvs.as_slice()).unwrap_or(&[]);
            for l in 0..9 {
                let default_start = level_starts.get(l).map_or(1, |lv| lv.start);
                let val = inst.start_overrides.iter().find(|(lvl, _)| *lvl == l).map(|(_, v)| *v).unwrap_or(default_start);
                numbering_xml.push_str(&format!(r#"<w:lvlOverride w:ilvl="{l}"><w:startOverride w:val="{val}"/></w:lvlOverride>"#));
            }
        } else {
            for (l, val) in &inst.start_overrides {
                numbering_xml.push_str(&format!(r#"<w:lvlOverride w:ilvl="{l}"><w:startOverride w:val="{val}"/></w:lvlOverride>"#));
            }
        }
        numbering_xml.push_str("</w:num>");
    }
    numbering_xml.push_str("</w:numbering>");

    let part = |tag: &str, inner: &str| format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{tag} {DOC_NS}>{inner}</w:{tag}>"#);

    // What the file keeps in the set `ibisOffice` of settings.xml (decision D1): the flags and numbers of the document's settings.
    let mut ibis_settings = String::new();
    let mut compat_mode = String::from("15");
    let mut font_table = String::new();
    let mut theme_fonts: HashMap<String, String> = HashMap::new();
    let mut theme_lang = String::new();
    let (mut doc_vars, mut merge_type, mut merge_fields) = (String::new(), None::<String>, String::new());
    let mut attached_template = None::<String>;
    if let Some(text) = read("settings.xml")?
        && let Some(sd) = crate::parse_lenient(&text, false)
    {
        for item in sd.descendants().filter(|n| is(*n, "config-item")) {
            let (Some(name), value) = (attr(item, "name"), item.text().unwrap_or("").trim()) else { continue };
            let on = value == "true";
            if let Some(font) = name.strip_prefix("FontTable.") {
                let f: Vec<&str> = value.splitn(6, '|').collect();
                if let [charset, family, pitch, panose, csb0, alt] = f[..] {
                    font_table.push_str(&format!(r#"<w:font w:name="{}">"#, esc(font)));
                    if !alt.is_empty() {
                        font_table.push_str(&format!(r#"<w:altName w:val="{}"/>"#, esc(alt)));
                    }
                    if !panose.is_empty() {
                        font_table.push_str(&format!(r#"<w:panose1 w:val="{}"/>"#, esc(panose)));
                    }
                    if !charset.is_empty() {
                        font_table.push_str(&format!(r#"<w:charset w:val="{charset}"/>"#));
                    }
                    if !family.is_empty() {
                        font_table.push_str(&format!(r#"<w:family w:val="{}"/>"#, esc(family)));
                    }
                    if !pitch.is_empty() {
                        font_table.push_str(&format!(r#"<w:pitch w:val="{}"/>"#, esc(pitch)));
                    }
                    if !csb0.is_empty() {
                        font_table.push_str(&format!(r#"<w:sig w:usb0="00000000" w:usb1="00000000" w:usb2="00000000" w:usb3="00000000" w:csb0="{csb0}" w:csb1="00000000"/>"#));
                    }
                    font_table.push_str("</w:font>");
                }
            } else if let Some(k) = name.strip_prefix("ThemeFont.") {
                theme_fonts.insert(k.to_string(), value.to_string());
            } else if let Some(k) = name.strip_prefix("ThemeFontLang.") {
                theme_lang.push_str(&format!(r#" w:{k}="{}""#, esc(value)));
            } else if name == "TrackChanges" {
                if on {
                    ibis_settings.push_str("<w:trackRevisions/>");
                }
            } else if let Some((_, tag)) = [
                ("DrawingGridHorizontalSpacing", "drawingGridHorizontalSpacing"),
                ("DrawingGridVerticalSpacing", "drawingGridVerticalSpacing"),
                ("DrawingGridHorizontalOrigin", "drawingGridHorizontalOrigin"),
                ("DrawingGridVerticalOrigin", "drawingGridVerticalOrigin"),
                ("DrawingGridHorizontalEvery", "displayHorizontalDrawingGridEvery"),
                ("DrawingGridVerticalEvery", "displayVerticalDrawingGridEvery"),
            ]
            .iter()
            .find(|(n, _)| *n == name)
            {
                ibis_settings.push_str(&format!(r#"<w:{tag} w:val="{}"/>"#, esc(value)));
            } else if name == "DrawingGridOriginFromMargins" {
                if !on {
                    ibis_settings.push_str("<w:doNotUseMarginsForDrawingGridOrigin/>");
                }
            } else if name == "CompatibilityMode" {
                compat_mode = value.to_string();
            } else if name == "DefaultImageDpi" {
                ibis_settings.push_str(&format!(r#"<w14:defaultImageDpi w14:val="{}"/>"#, esc(value)));
            } else if let Some(k) = name.strip_prefix("DocVariable.") {
                doc_vars.push_str(&format!(r#"<w:docVar w:name="{}" w:val="{}"/>"#, esc(k), esc(value)));
            } else if name == "View" && value.chars().all(|c| c.is_ascii_alphabetic()) {
                ibis_settings.push_str(&format!(r#"<w:view w:val="{value}"/>"#));
            } else if name == "Protection" {
                if let Some((edit, formatting)) = value.split_once('|').filter(|(e, _)| e.chars().all(|c| c.is_ascii_alphabetic())) {
                    let edit = if edit == "none" { String::new() } else { format!(r#" w:edit="{edit}""#) };
                    let formatting = if formatting == "true" { r#" w:formatting="1""# } else { "" };
                    ibis_settings.push_str(&format!(r#"<w:documentProtection{edit}{formatting} w:enforcement="1"/>"#));
                }
            } else if let Some(tag) = [("NoLineBreaksBefore", "noLineBreaksBefore"), ("NoLineBreaksAfter", "noLineBreaksAfter")].iter().find(|(n, _)| *n == name).map(|(_, t)| *t) {
                ibis_settings.push_str(&format!(r#"<w:{tag} w:lang="ja-JP" w:val="{}"/>"#, esc(value)));
            } else if name == "AttachedTemplate" {
                attached_template = Some(value.to_string());
            } else if name == "MailMergeType" {
                merge_type = Some(value.to_string());
            } else if name.starts_with("MailMergeField.") {
                let f: Vec<&str> = value.splitn(3, '|').collect();
                if let [column, mapped, field] = f[..] {
                    merge_fields.push_str(&format!(r#"<w:fieldMapData><w:type w:val="dbColumn"/><w:name w:val="{}"/><w:mappedName w:val="{}"/><w:column w:val="{}"/></w:fieldMapData>"#, esc(field), esc(mapped), column.parse::<u32>().unwrap_or(0)));
                }
            } else if name == "BookFoldPrintingSheets" {
                ibis_settings.push_str(&format!(r#"<w:bookFoldPrintingSheets w:val="{}"/>"#, esc(value)));
            } else if name == "SaveFrequency" {
                ibis_settings.push_str(&format!(r#"<w:saveFrequency w:val="{}"/>"#, esc(value)));
            } else if on && let Some((_, _, tag)) = crate::odt_write::IBIS_FLAGS.iter().find(|(n, ..)| *n == name) {
                match tag.strip_prefix("characterSpacingControl:") {
                    Some(v) => ibis_settings.push_str(&format!(r#"<w:characterSpacingControl w:val="{v}"/>"#)),
                    None => ibis_settings.push_str(&format!("<{tag}/>")),
                }
            }
        }
    }
    if !doc_vars.is_empty() {
        ibis_settings.push_str(&format!("<w:docVars>{doc_vars}</w:docVars>"));
    }
    if merge_type.is_some() || !merge_fields.is_empty() {
        let kind = merge_type.map(|t| format!(r#"<w:mainDocumentType w:val="{}"/>"#, esc(&t))).unwrap_or_default();
        let odso = if merge_fields.is_empty() { String::new() } else { format!("<w:odso>{merge_fields}</w:odso>") };
        ibis_settings.push_str(&format!("<w:mailMerge>{kind}{odso}</w:mailMerge>"));
    }
    if !theme_lang.is_empty() {
        ibis_settings.push_str(&format!("<w:themeFontLang{theme_lang}/>"));
    }
    if let Some(tab) = styles.default_para.as_ref().and_then(|d| d.para.get("tab-stop-distance")).and_then(|v| twips(v)) {
        ibis_settings.push_str(&format!(r#"<w:defaultTabStop w:val="{tab}"/>"#));
    }
    let mut ct = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Default Extension="jpg" ContentType="image/jpeg"/><Default Extension="jpeg" ContentType="image/jpeg"/><Default Extension="gif" ContentType="image/gif"/><Default Extension="bmp" ContentType="image/bmp"/><Default Extension="emf" ContentType="image/x-emf"/><Default Extension="wmf" ContentType="image/x-wmf"/><Default Extension="svg" ContentType="image/svg+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/numbering.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#,
    );
    if !ctx.comments.is_empty() {
        ct.push_str(r#"<Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/><Override PartName="/word/commentsExtended.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.commentsExtended+xml"/>"#);
    }
    if !ctx.footnotes.is_empty() || separators[0] != standard {
        ct.push_str(r#"<Override PartName="/word/footnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml"/>"#);
    }
    if !ctx.endnotes.is_empty() || separators[1] != standard {
        ct.push_str(r#"<Override PartName="/word/endnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml"/>"#);
    }
    for (i, info) in infos.iter().enumerate() {
        if info.header.is_some() {
            ct.push_str(&format!(r#"<Override PartName="/word/header{0}.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>"#, i + 1));
        }
        if info.footer.is_some() {
            ct.push_str(&format!(r#"<Override PartName="/word/footer{0}.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>"#, i + 1));
        }
        if info.header_first.is_some() {
            ct.push_str(&format!(r#"<Override PartName="/word/headerF{0}.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>"#, i + 1));
        }
        if info.footer_first.is_some() {
            ct.push_str(&format!(r#"<Override PartName="/word/footerF{0}.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>"#, i + 1));
        }
        if info.header_left.is_some() {
            ct.push_str(&format!(r#"<Override PartName="/word/headerL{0}.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/>"#, i + 1));
        }
        if info.footer_left.is_some() {
            ct.push_str(&format!(r#"<Override PartName="/word/footerL{0}.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>"#, i + 1));
        }
    }
    for i in 0..ctx.charts.len() {
        ct.push_str(&format!(r#"<Override PartName="/word/charts/chart{}.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>"#, i + 1));
    }
    if !font_table.is_empty() {
        ct.push_str(r#"<Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/>"#);
    }
    if !theme_fonts.is_empty() {
        ct.push_str(r#"<Override PartName="/word/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>"#);
    }
    ct.push_str(r#"<Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>"#);
    ct.push_str("</Types>");
    let pkg_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/></Relationships>"#;
    let mut doc_rels = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdStyles" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/><Relationship Id="rIdNum" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering" Target="numbering.xml"/><Relationship Id="rIdSet" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/>"#,
    );
    for (i, info) in infos.iter().enumerate() {
        if info.header.is_some() {
            doc_rels.push_str(&format!(r#"<Relationship Id="rIdHdr{0}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header{0}.xml"/>"#, i + 1));
        }
        if info.footer.is_some() {
            doc_rels.push_str(&format!(r#"<Relationship Id="rIdFtr{0}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer{0}.xml"/>"#, i + 1));
        }
        if info.header_first.is_some() {
            doc_rels.push_str(&format!(r#"<Relationship Id="rIdHdrF{0}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="headerF{0}.xml"/>"#, i + 1));
        }
        if info.footer_first.is_some() {
            doc_rels.push_str(&format!(r#"<Relationship Id="rIdFtrF{0}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footerF{0}.xml"/>"#, i + 1));
        }
        if info.header_left.is_some() {
            doc_rels.push_str(&format!(r#"<Relationship Id="rIdHdrL{0}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="headerL{0}.xml"/>"#, i + 1));
        }
        if info.footer_left.is_some() {
            doc_rels.push_str(&format!(r#"<Relationship Id="rIdFtrL{0}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footerL{0}.xml"/>"#, i + 1));
        }
    }
    if !ctx.comments.is_empty() {
        doc_rels.push_str(r#"<Relationship Id="rIdCmt" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/><Relationship Id="rIdCmtEx" Type="http://schemas.microsoft.com/office/2011/relationships/commentsExtended" Target="commentsExtended.xml"/>"#);
    }
    if !ctx.footnotes.is_empty() || separators[0] != standard {
        doc_rels.push_str(r#"<Relationship Id="rIdFtn" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes" Target="footnotes.xml"/>"#);
    }
    if !ctx.endnotes.is_empty() || separators[1] != standard {
        doc_rels.push_str(r#"<Relationship Id="rIdEdn" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes" Target="endnotes.xml"/>"#);
    }
    for (rid, url) in &ctx.links {
        doc_rels.push_str(&format!(r#"<Relationship Id="{rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{}" TargetMode="External"/>"#, esc(url)));
    }
    for (rid, target) in &ctx.subdocs {
        doc_rels.push_str(&format!(r#"<Relationship Id="{rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/subDocument" Target="{}" TargetMode="External"/>"#, esc(target)));
    }
    for (i, img) in ctx.images.iter().enumerate() {
        doc_rels.push_str(&format!(r#"<Relationship Id="rIdI{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{}"/>"#, i + 1, img.name));
    }
    for i in 0..ctx.charts.len() {
        doc_rels.push_str(&format!(r#"<Relationship Id="rIdC{0}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="charts/chart{0}.xml"/>"#, i + 1));
    }
    if !font_table.is_empty() {
        doc_rels.push_str(r#"<Relationship Id="rIdFonts" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/>"#);
    }
    if !theme_fonts.is_empty() {
        doc_rels.push_str(r#"<Relationship Id="rIdTheme" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>"#);
    }
    doc_rels.push_str("</Relationships>");

    let title = meta_text
        .as_deref()
        .and_then(|t| crate::parse_lenient(t, false).and_then(|d| d.descendants().find(|n| is(*n, "title")).and_then(|n| n.text().map(str::to_string))))
        .unwrap_or_default();
    // The document's properties: ODF's meta.xml as the core and the extended properties.
    let (core_xml, app_xml, custom_xml) = {
        let meta_doc = meta_text.as_deref().and_then(|t| crate::parse_lenient(t, false));
        let field = |name: &str| meta_doc.as_ref().and_then(|d| d.descendants().find(|n| is(*n, name))).and_then(|n| n.text()).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
        let user = |name: &str| {
            meta_doc.as_ref().and_then(|d| d.descendants().find(|n| is(*n, "user-defined") && attr(*n, "name") == Some(name))).and_then(|n| n.text()).map(str::trim).filter(|t| !t.is_empty()).map(str::to_string)
        };
        let mut core = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">"#);
        let mut put = |tag: &str, v: Option<String>, date: bool| {
            if let Some(v) = v {
                if date {
                    core.push_str(&format!(r#"<{tag} xsi:type="dcterms:W3CDTF">{}</{tag}>"#, esc(&v)));
                } else {
                    core.push_str(&format!("<{tag}>{}</{tag}>", esc(&v)));
                }
            }
        };
        put("dc:title", Some(title.clone()).filter(|t| !t.is_empty()), false);
        put("dc:subject", field("subject"), false);
        put("dc:creator", field("initial-creator"), false);
        put("cp:keywords", field("keyword"), false);
        put("dc:description", field("description"), false);
        // The writer puts the last modifier in `dc:creator` and the date in `dc:date` of meta.xml (ODF's names); the reader finds them among the fields of the meta element.
        put("cp:lastModifiedBy", meta_doc.as_ref().and_then(|d| d.descendants().find(|n| is(*n, "creator") && n.parent().is_some_and(|p| is(p, "meta")))).and_then(|n| n.text()).map(str::to_string), false);
        put("cp:revision", field("editing-cycles"), false);
        put("cp:category", user("Category"), false);
        put("cp:contentStatus", user("ibis:content-status"), false);
        put("dcterms:created", field("creation-date"), true);
        put("dcterms:modified", meta_doc.as_ref().and_then(|d| d.descendants().find(|n| is(*n, "date") && n.parent().is_some_and(|p| is(p, "meta")))).and_then(|n| n.text()).map(str::to_string), true);
        put("cp:lastPrinted", field("print-date"), false);
        core.push_str("</cp:coreProperties>");
        let mut app = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">"#);
        if let Some(c) = user("Company") {
            app.push_str(&format!("<Company>{}</Company>", esc(&c)));
        }
        if let Some(m) = user("Manager") {
            app.push_str(&format!("<Manager>{}</Manager>", esc(&m)));
        }
        app.push_str("</Properties>");
        // The custom properties: every user-defined property of meta.xml but those that are core or extended properties above.
        let mut custom = String::new();
        let mut pid = 2;
        for n in meta_doc.iter().flat_map(|d| d.descendants()).filter(|n| is(*n, "user-defined")) {
            let Some(name) = attr(n, "name").filter(|n| !matches!(*n, "Category" | "ibis:content-status" | "Company" | "Manager")) else { continue };
            let v = n.text().unwrap_or("").trim();
            let value = match attr(n, "value-type") {
                Some("boolean") => format!("<vt:bool>{}</vt:bool>", if v == "true" { "true" } else { "false" }),
                Some("float") => format!("<vt:r8>{}</vt:r8>", esc(v)),
                Some("date") => format!("<vt:filetime>{}</vt:filetime>", esc(v)),
                _ => format!("<vt:lpwstr>{}</vt:lpwstr>", esc(v)),
            };
            custom.push_str(&format!(r#"<property fmtid="{{D5CDD505-2E9C-101B-9397-08002B2CF9AE}}" pid="{pid}" name="{}">{value}</property>"#, esc(name)));
            pid += 1;
        }
        let custom = (!custom.is_empty()).then(|| format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties" xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">{custom}</Properties>"#));
        (core, app, custom)
    };

    let mut w = Writer::new();
    let mut add = |name: &str, bytes: &[u8]| w.add(name, EntryMeta::new(), bytes).map_err(|e| Error::new(e.to_string()));
    let (ct, pkg_rels) = match &custom_xml {
        Some(_) => (
            ct.replacen("</Types>", r#"<Override PartName="/docProps/custom.xml" ContentType="application/vnd.openxmlformats-officedocument.custom-properties+xml"/></Types>"#, 1),
            pkg_rels.replacen("</Relationships>", r#"<Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/custom-properties" Target="docProps/custom.xml"/></Relationships>"#, 1),
        ),
        None => (ct, pkg_rels.to_string()),
    };
    add("[Content_Types].xml", ct.as_bytes())?;
    add("_rels/.rels", pkg_rels.as_bytes())?;
    add("word/_rels/document.xml.rels", doc_rels.as_bytes())?;
    add("word/document.xml", document_xml.as_bytes())?;
    add("word/styles.xml", styles_xml.as_bytes())?;
    add("word/numbering.xml", numbering_xml.as_bytes())?;
    if !numbering_rels.is_empty() {
        add("word/_rels/numbering.xml.rels", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{numbering_rels}</Relationships>"#).as_bytes())?;
    }
    // Word 2013 and later (compatibility mode 15): a table's indent is its edge, as Word reads the file.
    let even_odd = if infos.iter().any(|i| i.header_left.is_some() || i.footer_left.is_some()) { "<w:evenAndOddHeaders/>" } else { "" };
    let display_background = if background.is_empty() { "" } else { "<w:displayBackgroundShape/>" };
    // The attached template is a relationship of the settings (`w:attachedTemplate r:id`, its target the template's path).
    let attached = match &attached_template {
        Some(t) => {
            add(
                "word/_rels/settings.xml.rels",
                format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdTmpl" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/attachedTemplate" Target="{}" TargetMode="External"/></Relationships>"#, esc(t)).as_bytes(),
            )?;
            r#"<w:attachedTemplate r:id="rIdTmpl"/>"#
        }
        None => "",
    };
    // The notes' separators, which Word takes only where the settings name them.
    let named_separators: String = [("footnote", ctx.footnotes.is_empty()), ("endnote", ctx.endnotes.is_empty())]
        .iter()
        .zip(&separators)
        .filter(|((_, no_notes), separator)| !no_notes || **separator != standard)
        .map(|((class, _), _)| format!(r#"<w:{class}Pr><w:{class} w:id="-1"/><w:{class} w:id="0"/></w:{class}Pr>"#))
        .collect();
    let settings_xml = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml">{attached}{display_background}{even_odd}{ibis_settings}{named_separators}<w:compat><w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="{compat_mode}"/></w:compat></w:settings>"#);
    add("word/settings.xml", settings_xml.as_bytes())?;
    let part_rels = {
        let mut r = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);
        for (rid, url) in &ctx.links {
            r.push_str(&format!(r#"<Relationship Id="{rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="{}" TargetMode="External"/>"#, esc(url)));
        }
        for (i, img) in ctx.images.iter().enumerate() {
            r.push_str(&format!(r#"<Relationship Id="rIdI{}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/{}"/>"#, i + 1, img.name));
        }
        r.push_str("</Relationships>");
        r
    };
    for (i, info) in infos.iter().enumerate() {
        if let Some(h) = &info.header {
            add(&format!("word/header{}.xml", i + 1), part("hdr", h).as_bytes())?;
            add(&format!("word/_rels/header{}.xml.rels", i + 1), part_rels.as_bytes())?;
        }
        if let Some(f) = &info.footer {
            add(&format!("word/footer{}.xml", i + 1), part("ftr", f).as_bytes())?;
            add(&format!("word/_rels/footer{}.xml.rels", i + 1), part_rels.as_bytes())?;
        }
        if let Some(h) = &info.header_first {
            add(&format!("word/headerF{}.xml", i + 1), part("hdr", h).as_bytes())?;
            add(&format!("word/_rels/headerF{}.xml.rels", i + 1), part_rels.as_bytes())?;
        }
        if let Some(f) = &info.footer_first {
            add(&format!("word/footerF{}.xml", i + 1), part("ftr", f).as_bytes())?;
            add(&format!("word/_rels/footerF{}.xml.rels", i + 1), part_rels.as_bytes())?;
        }
        if let Some(h) = &info.header_left {
            add(&format!("word/headerL{}.xml", i + 1), part("hdr", h).as_bytes())?;
            add(&format!("word/_rels/headerL{}.xml.rels", i + 1), part_rels.as_bytes())?;
        }
        if let Some(f) = &info.footer_left {
            add(&format!("word/footerL{}.xml", i + 1), part("ftr", f).as_bytes())?;
            add(&format!("word/_rels/footerL{}.xml.rels", i + 1), part_rels.as_bytes())?;
        }
    }
    if !ctx.comments.is_empty() {
        add("word/comments.xml", part("comments", &ctx.comments.concat()).as_bytes())?;
        add("word/_rels/comments.xml.rels", part_rels.as_bytes())?;
        let para_of: HashMap<u32, &str> = ctx.comment_ex.iter().enumerate().map(|(i, (p, ..))| (i as u32, p.as_str())).collect();
        let mut ex = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w15:commentsEx xmlns:w15="http://schemas.microsoft.com/office/word/2012/wordml">"#);
        for (para, parent, done) in &ctx.comment_ex {
            let parent = parent.as_deref().and_then(|n| ctx.comment_names.get(n)).and_then(|i| para_of.get(i)).map(|p| format!(r#" w15:paraIdParent="{p}""#)).unwrap_or_default();
            ex.push_str(&format!(r#"<w15:commentEx w15:paraId="{para}"{parent} w15:done="{}"/>"#, if *done { 1 } else { 0 }));
        }
        ex.push_str("</w15:commentsEx>");
        add("word/commentsExtended.xml", ex.as_bytes())?;
    }
    // (As Word writes them: the separator's line without the Normal style's spacing.)
    const SINGLE: &str = r#"<w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/></w:pPr>"#;
    if !ctx.footnotes.is_empty() || separators[0] != standard {
        let mut inner = format!(r#"<w:footnote w:type="separator" w:id="-1"><w:p>{SINGLE}{}</w:p></w:footnote><w:footnote w:type="continuationSeparator" w:id="0"><w:p>{SINGLE}<w:r><w:continuationSeparator/></w:r></w:p></w:footnote>"#, separators[0]);
        for (i, f) in ctx.footnotes.iter().enumerate() {
            inner.push_str(&format!(r#"<w:footnote w:id="{}">{f}</w:footnote>"#, i + 1));
        }
        add("word/footnotes.xml", part("footnotes", &inner).as_bytes())?;
        add("word/_rels/footnotes.xml.rels", part_rels.as_bytes())?;
    }
    if !ctx.endnotes.is_empty() || separators[1] != standard {
        let mut inner = format!(r#"<w:endnote w:type="separator" w:id="-1"><w:p>{SINGLE}{}</w:p></w:endnote><w:endnote w:type="continuationSeparator" w:id="0"><w:p>{SINGLE}<w:r><w:continuationSeparator/></w:r></w:p></w:endnote>"#, separators[1]);
        for (i, f) in ctx.endnotes.iter().enumerate() {
            inner.push_str(&format!(r#"<w:endnote w:id="{}">{f}</w:endnote>"#, i + 1));
        }
        add("word/endnotes.xml", part("endnotes", &inner).as_bytes())?;
        add("word/_rels/endnotes.xml.rels", part_rels.as_bytes())?;
    }
    for img in &ctx.images {
        add(&format!("word/media/{}", img.name), &img.bytes)?;
    }
    for (i, c) in ctx.charts.iter().enumerate() {
        add(&format!("word/charts/chart{}.xml", i + 1), c.as_bytes())?;
    }
    add("docProps/core.xml", core_xml.as_bytes())?;
    add("docProps/app.xml", app_xml.as_bytes())?;
    if let Some(c) = &custom_xml {
        add("docProps/custom.xml", c.as_bytes())?;
    }
    if !font_table.is_empty() {
        let xml = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:fonts xmlns:w="{W_NS}">{font_table}</w:fonts>"#);
        add("word/fontTable.xml", xml.as_bytes())?;
    }
    if !theme_fonts.is_empty() {
        let set = |name: &str| {
            let f = |script: &str| theme_fonts.get(&format!("{name}.{script}")).map(|v| esc(v)).unwrap_or_default();
            format!(r#"<a:{name}Font><a:latin typeface="{}"/><a:ea typeface="{}"/><a:cs typeface="{}"/></a:{name}Font>"#, f("latin"), f("ea"), f("cs"))
        };
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:fontScheme name="Office">{}{}</a:fontScheme></a:themeElements></a:theme>"#,
            set("major"),
            set("minor")
        );
        add("word/theme/theme1.xml", xml.as_bytes())?;
    }
    w.finish().map_err(|e| Error::new(e.to_string()))
}

/// `draw:enhanced-geometry` whose path is the plain rectangle of its view box (`M 0 0 L w 0 w h 0 h Z N`), with no
/// equations, no modifiers and no text area of its own.
fn is_plain_rect_path(eg: Node) -> bool {
    let Some(path) = attr(eg, "enhanced-path") else { return false };
    if path.contains('?') || attr(eg, "modifiers").is_some() || attr(eg, "text-areas").is_some() || eg.children().any(|c| is(c, "equation")) {
        return false;
    }
    let nums: Vec<f64> = attr(eg, "viewBox").map(|v| v.split_whitespace().filter_map(|t| t.parse().ok()).collect()).unwrap_or_default();
    let [x, y, w, h] = nums[..] else { return false };
    if x != 0.0 || y != 0.0 {
        return false;
    }
    let toks: Vec<&str> = path.split_whitespace().collect();
    let expect = ["M", "0", "0", "L", &w.to_string(), "0", &w.to_string(), &h.to_string(), "0", &h.to_string(), "Z", "N"];
    toks == expect
}

#[cfg(test)]
mod by_script_tests {
    /// A letter of a complex script is in a run that takes the complex formatting in WordprocessingML, the signs go with the letter before them, and other text has no mark.
    #[test]
    fn text_is_cut_where_its_script_changes() {
        assert_eq!(super::by_script("abc, \u{5d0}\u{5d1}! \u{e01}\u{e34} 12 \u{3042}"), [("abc, ", ""), ("\u{5d0}\u{5d1}! ", "<w:rtl/>"), ("\u{e01}\u{e34} 12 ", "<w:cs/>"), ("\u{3042}", "")]);
        assert_eq!(super::by_script("12 \u{627}"), [("12 \u{627}", "<w:rtl/>")]);
        assert_eq!(super::by_script("12"), [("12", "")]);
    }
}

#[cfg(test)]
mod number_format_tests {
    /// Kana numbers are the full-width ones they are written with (K0278).
    #[test]
    fn kana_numbers_are_full_width() {
        assert_eq!(super::num_fmt("\u{30a2}, \u{30a4}, \u{30a6}, ..."), "aiueoFullWidth");
        assert_eq!(super::num_fmt("\u{30a4}, \u{30ed}, \u{30cf}, ..."), "irohaFullWidth");
    }
}
