// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The `.odt` writer (K0135): a `FlowDocument` written as OpenDocument 1.3 straight from the model (not through the conversion blocks, which drop what they do not keep).
//!
//! The package has `mimetype` first and stored, `META-INF/manifest.xml` listing every part, `content.xml` (the text with its automatic styles), `styles.xml` (the page layout, the master page with the
//! headers and footers, the document's styles), `meta.xml` (the properties) and `settings.xml`, and `Pictures/` for the pictures. A style that two paragraphs (or two runs) share is written once
//! (`Styles::get`), not once for each. What ODF has no element for goes in the `ibis:` namespace (`urn:ibis:office`) and in `settings.xml`'s `ibisOffice` set (decision D1 of the design).

use std::collections::HashMap;
use std::fmt::Write as _;

use ibis_doc_model::flow::*;
use ibis_doc_model::{Media, MediaFormat, MediaId};
use ibis_formats::docx_convert::xml_escape;
use ibis_formats::Error;
use ibis_ooxml::zip::{EntryMeta, Writer};

const EMU_PER_MM: f64 = 36_000.0;
const EMU_PER_PT: f64 = 12_700.0;

const NAMESPACES: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:config="urn:oasis:names:tc:opendocument:xmlns:config:1.0" xmlns:ibis="urn:ibis:office""#;

fn mm(emu: i64) -> String {
    let v = emu as f64 / EMU_PER_MM;
    format!("{}mm", trim(v, 3))
}

fn pt(emu: i64) -> String {
    format!("{}pt", trim(emu as f64 / EMU_PER_PT, 3))
}

/// A number with at most `places` decimals and no trailing zeros.
fn trim(v: f64, places: usize) -> String {
    let s = format!("{v:.places$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

fn hex(c: ibis_doc_model::Rgb) -> String {
    format!("#{:06X}", c.0 & 0xFF_FFFF)
}

/// The name an ODF style gets from the name of a style of the document: a space is `_20_`, any other character that a name cannot have is `_<hex>_` (as LibreOffice and Word write them).
pub fn style_name(id: &str) -> String {
    let mut out = String::new();
    for c in id.chars() {
        if c.is_alphanumeric() || c == '-' || c == '.' {
            out.push(c);
        } else if c == '_' {
            out.push('_');
        } else {
            let _ = write!(out, "_{:x}_", c as u32);
        }
    }
    if out.chars().next().is_none_or(|c| c.is_ascii_digit() || c == '-' || c == '.') {
        out.insert(0, 'S');
    }
    out
}

/// The heading level of a style id (`Heading1` … `Heading9`), where it is one.
fn heading_level(style: Option<&str>) -> Option<u32> {
    let s = style?;
    let rest = s.strip_prefix("Heading").or_else(|| s.strip_prefix("heading"))?;
    let rest = rest.trim();
    rest.parse::<u32>().ok().filter(|n| (1..=9).contains(n))
}

/// The heading level of the style `id` of the document: its id or its name (`heading 1`) says it.
fn heading_of(doc: &FlowDocument, id: &str) -> Option<u32> {
    heading_level(Some(id)).or_else(|| doc.styles.styles.get(id).and_then(|s| heading_level(Some(&s.name))))
}

/// The automatic styles of one part, each written once: a style is found by its family, parent and properties.
#[derive(Default)]
struct Styles {
    xml: String,
    names: HashMap<(String, String, String), String>,
    counts: HashMap<String, usize>,
}

impl Styles {
    /// The name of the style of `family` with `parent` and the properties `body` (the children of `style:style`), made if it is new.
    fn get(&mut self, family: &str, prefix: &str, parent: Option<&str>, attrs: &str, body: &str) -> String {
        let key = (format!("{family}|{attrs}"), parent.unwrap_or("").to_string(), body.to_string());
        if let Some(name) = self.names.get(&key) {
            return name.clone();
        }
        let n = self.counts.entry(prefix.to_string()).or_insert(0);
        *n += 1;
        let name = format!("{prefix}{n}");
        let parent_attr = parent.map(|p| format!(r#" style:parent-style-name="{}""#, xml_escape(p))).unwrap_or_default();
        let _ = write!(self.xml, r#"<style:style style:name="{name}" style:family="{family}"{parent_attr}{attrs}>{body}</style:style>"#);
        self.names.insert(key, name.clone());
        name
    }
}

struct Writer2<'a> {
    doc: &'a FlowDocument,
    media: &'a [Media],
    styles: Styles,
    fonts: Vec<String>,
    pictures: Vec<(MediaId, String, &'static str)>,
    notes_written: usize,
    comments_started: Vec<u32>,
    shape_notice: bool,
    /// The list styles written (the number of the list in the document, the name of its ODF style), and the XML of them.
    list_styles: HashMap<u32, String>,
    list_xml: String,
    lists_opened: Vec<u32>,
    listed: bool,
    /// A break the paragraph being written begins with (`page`, `column`): the part after a break run.
    break_before: Option<&'static str>,
    /// The shapes (text boxes, preset shapes, lines, pictures that float) written as the presentation writer writes them.
    shared: crate::odp_write::SharedShapes<'a>,
    /// The chart objects written: the name of the folder in the package and the `content.xml` in it.
    objects: Vec<(String, String, Option<String>)>,
    /// The formula objects written: the name of the folder in the package and its `content.xml` (MathML).
    formulas: Vec<(String, String)>,
    /// The paragraphs that begin a section after the first: the master page of the section (by the paragraph's number).
    section_starts: HashMap<u32, String>,
    /// The tables that begin a section after the first: the master page of the section (by the table's number).
    table_section_starts: HashMap<u32, String>,
    /// The number the pages start at again, by the id of the paragraph that begins the section.
    page_number_starts: HashMap<u32, u32>,
    /// Whether each section begins on the page it is on, and the master page each is on.
    continuous: Vec<bool>,
    /// The groups already written (indexes in `doc.shape_groups`).
    groups_done: std::collections::HashSet<usize>,
    /// Whether the runs of the paragraph being written keep their whole formatting (the paragraph is in a table with a style).
    whole_runs: bool,
    /// The tracked changes (`text:changed-region`) of the runs written so far, and how many.
    changes: String,
    change_count: usize,
    /// Guard against nested `FlowTable.format_revision` recursion when serializing `<ibis:before-table>`.
    in_table_format_change: bool,
    /// The group each shape belongs to (an index in `doc.shape_groups`): ODF here has no group of shapes anchored in text, so it is in the `ibis:group` attribute of each member.
    group_of: HashMap<u64, usize>,
    master_names: Vec<String>,
}

/// `run` with its complex text properties those it is drawn with, when it has letters of a complex script and is marked neither `w:rtl` nor `w:cs`: they go by `w:sz`, `w:b` and `w:i` then, and in
/// ODF such a letter takes the complex text properties by its script alone.
fn complex_text_as_seen(run: &FlowRun) -> Option<FlowRun> {
    let FlowRunKind::Text(text) = &run.kind else { return None };
    if run.style.uses_cs() || !text.chars().any(ibis_doc_model::is_complex_script) {
        return None;
    }
    let mut run = run.clone();
    (run.style.cs_size, run.style.cs_bold, run.style.cs_italic) = (Some(run.style.size), run.style.bold, run.style.italic);
    (run.format.cs_size, run.format.cs_bold, run.format.cs_italic) = (Some(run.style.size), Some(run.style.bold), Some(run.style.italic));
    Some(run)
}

impl<'a> Writer2<'a> {
    fn font(&mut self, name: &str) -> String {
        if !self.fonts.iter().any(|f| f == name) {
            self.fonts.push(name.to_string());
        }
        xml_escape(name)
    }

    // ---- character properties -------------------------------------------------------------------------------------------------------------

    fn text_props(&mut self, s: &FlowRunStyle) -> String {
        let mut p = String::new();
        let ascii = s.font.clone();
        let h_ansi = s.h_ansi_font.clone().or_else(|| s.font.clone());
        let east = s.east_asian_font.clone().or_else(|| s.font.clone());
        let complex = s.cs_font.clone().or_else(|| s.font.clone());
        if let Some(f) = h_ansi.or(ascii) {
            let f = self.font(&f);
            let _ = write!(p, r#" style:font-name="{f}""#);
        }
        if let Some(f) = east {
            let f = self.font(&f);
            let _ = write!(p, r#" style:font-name-asian="{f}""#);
        }
        if let Some(f) = complex {
            let f = self.font(&f);
            let _ = write!(p, r#" style:font-name-complex="{f}""#);
        }
        let size = format!("{}pt", trim(s.size as f64 / 100.0, 2));
        let _ = write!(p, r#" fo:font-size="{size}" style:font-size-asian="{size}""#);
        let cs = format!("{}pt", trim(s.cs_size.unwrap_or(s.size) as f64 / 100.0, 2));
        let _ = write!(p, r#" style:font-size-complex="{cs}""#);
        if s.bold {
            p.push_str(r#" fo:font-weight="bold" style:font-weight-asian="bold""#);
        }
        if s.cs_bold {
            p.push_str(r#" style:font-weight-complex="bold""#);
        }
        if s.italic {
            p.push_str(r#" fo:font-style="italic" style:font-style-asian="italic""#);
        }
        if s.cs_italic {
            p.push_str(r#" style:font-style-complex="italic""#);
        }
        if s.rtl {
            p.push_str(r#" ibis:rtl="true""#);
        }
        if s.complex_script {
            p.push_str(r#" ibis:complex-script="true""#);
        }
        if s.strike || s.double_strike {
            let kind = if s.double_strike { "double" } else { "single" };
            let _ = write!(p, r#" style:text-line-through-style="solid" style:text-line-through-type="{kind}""#);
        }
        if s.caps {
            p.push_str(r#" fo:text-transform="uppercase""#);
        }
        if s.small_caps {
            p.push_str(r#" fo:font-variant="small-caps""#);
        }
        if s.color_auto {
            p.push_str(r#" style:use-window-font-color="true""#);
        } else {
            let _ = write!(p, r#" fo:color="{}""#, hex(s.color));
        }
        if let Some(h) = s.highlight {
            let _ = write!(p, r#" fo:background-color="{}""#, hex(h));
        }
        match s.position {
            VerticalPosition::Superscript => p.push_str(r#" style:text-position="super 58%""#),
            VerticalPosition::Subscript => p.push_str(r#" style:text-position="sub 58%""#),
            VerticalPosition::Baseline => {}
        }
        if s.spacing != 0 {
            let _ = write!(p, r#" fo:letter-spacing="{}""#, pt(s.spacing));
        }
        if s.scale != 100 {
            let _ = write!(p, r#" style:text-scale="{}%""#, s.scale);
        }
        if s.hidden {
            p.push_str(r#" text:display="none""#);
        }
        RunExtras::of_style(s).write(&mut p);
        p
    }

    // ---- paragraph properties ---------------------------------------------------------------------------------------------------------------

    /// The paragraph properties of a paragraph: what it specifies itself (`direct`), not what it gets from its style, the list or the defaults, so that it follows its style when the style is changed. A
    /// paragraph in a table that has a style gets part of its formatting from the parts of the table style (`w:tblStylePr`), which ODF's table has no place for: it is written with its whole formatting,
    /// as Word and LibreOffice are to draw it (K0135 E6), and what it specifies itself is beside it (`own_props`).
    fn para_props(&mut self, p: &FlowParagraph, in_table: bool) -> String {
        if p.table_style.is_some() {
            let e = self.para_props_effective(p, in_table);
            return match frame_pr(&p.direct) {
                Some(fp) => e.replacen("<style:paragraph-properties", &format!(r#"<style:paragraph-properties ibis:frame-pr="{fp}""#), 1),
                None => e,
            };
        }
        self.para_props_direct(p)
    }

    /// What a paragraph specifies itself (`direct`): its paragraph properties as `para_props` writes them for a paragraph outside a table with a style.
    fn para_props_direct(&mut self, p: &FlowParagraph) -> String {
        let mut f = p.direct.clone();
        if self.listed {
            // The indents of a numbered paragraph are the list level's.
            f.left = None;
            f.first_line = None;
        }
        let mut extra = String::new();
        if let Some(kind) = self.break_before {
            let _ = write!(extra, r#" fo:break-before="{kind}""#);
            f.page_break_before = None;
        }
        self.style_para_props_with(&f, &extra)
    }

    fn para_props_effective(&mut self, p: &FlowParagraph, in_table: bool) -> String {
        let mut a = String::new();
        let align = match p.align {
            FlowAlign::Left => "start",
            FlowAlign::Center => "center",
            FlowAlign::Right => "end",
            FlowAlign::Justify | FlowAlign::Distribute => "justify",
        };
        let _ = write!(a, r#" fo:text-align="{align}""#);
        if p.align == FlowAlign::Distribute {
            a.push_str(r#" style:text-align-last="justify" style:justify-single-word="true""#);
        }
        if self.listed {
            // The indents of a numbered paragraph are the list level's (`text:list-level-label-alignment`).
            let _ = write!(a, r#" fo:margin-right="{}""#, mm(p.right));
        } else {
            let _ = write!(a, r#" fo:margin-left="{}" fo:margin-right="{}" fo:text-indent="{}""#, mm(p.left), mm(p.right), mm(p.first_line));
        }
        let no_html_auto = self.doc.do_not_use_html_paragraph_auto_spacing;
        let before = p.effective_space_before(no_html_auto);
        let after = p.effective_space_after(no_html_auto);
        if !in_table || before != 0 {
            let _ = write!(a, r#" fo:margin-top="{}""#, mm(before));
        }
        if !in_table || after != 0 {
            let _ = write!(a, r#" fo:margin-bottom="{}""#, mm(after));
        }
        match p.line {
            LineHeight::Auto(240) => {}
            LineHeight::Auto(n) => {
                let _ = write!(a, r#" fo:line-height="{}%""#, trim(n as f64 / 2.4, 1));
            }
            LineHeight::AtLeast(e) => {
                let _ = write!(a, r#" style:line-height-at-least="{}""#, pt(e));
            }
            LineHeight::Exact(e) => {
                let _ = write!(a, r#" fo:line-height="{}""#, pt(e));
            }
        }
        match self.break_before {
            Some(kind) => {
                let _ = write!(a, r#" fo:break-before="{kind}""#);
            }
            None if p.page_break_before => a.push_str(r#" fo:break-before="page""#),
            None => {}
        }
        if p.keep_with_next {
            a.push_str(r#" fo:keep-with-next="always""#);
        }
        if p.keep_lines {
            a.push_str(r#" fo:keep-together="always""#);
        }
        if p.widow_control {
            a.push_str(r#" fo:orphans="2" fo:widows="2""#);
        } else {
            a.push_str(r#" fo:orphans="0" fo:widows="0""#);
        }
        if p.suppress_line_numbers {
            a.push_str(r#" text:number-lines="false""#);
        }
        if p.suppress_auto_hyphens {
            a.push_str(r#" fo:hyphenate="false""#);
        }
        if p.bidi {
            a.push_str(r#" style:writing-mode="rl-tb""#);
        }
        if let Some(c) = p.shading_fill.or(p.shading) {
            let _ = write!(a, r#" fo:background-color="{}""#, hex(c));
        }
        borders_attrs(&mut a, &p.borders, BordersOf::Paragraph);
        between_attr(&mut a, p.border_between.as_ref());
        let mut inner = String::new();
        if !p.tabs.is_empty() {
            inner.push_str("<style:tab-stops>");
            for t in &p.tabs {
                tab_stop_xml(t.position, Some(t), &mut inner);
            }
            inner.push_str("</style:tab-stops>");
        }
        format!("<style:paragraph-properties{a}>{inner}</style:paragraph-properties>")
    }

    /// The text properties a style sets (`RunFormat`: what it does not set is not written, so the parent's and the default's show through).
    fn style_text_props(&mut self, r: &ibis_doc_model::RunFormat) -> String {
        let mut p = String::new();
        if let Some(f) = r.font.clone().or_else(|| r.h_ansi_font.clone()) {
            let f = self.font(&f);
            let _ = write!(p, r#" style:font-name="{f}""#);
        }
        if let Some(f) = r.east_asian_font.clone() {
            let f = self.font(&f);
            let _ = write!(p, r#" style:font-name-asian="{f}""#);
        }
        if let Some(f) = r.cs_font.clone() {
            let f = self.font(&f);
            let _ = write!(p, r#" style:font-name-complex="{f}""#);
        }
        if let Some(n) = r.size {
            let size = format!("{}pt", trim(n as f64 / 100.0, 2));
            let _ = write!(p, r#" fo:font-size="{size}" style:font-size-asian="{size}""#);
        }
        if let Some(n) = r.cs_size {
            let _ = write!(p, r#" style:font-size-complex="{}pt""#, trim(n as f64 / 100.0, 2));
        }
        if let Some(b) = r.bold {
            let w = if b { "bold" } else { "normal" };
            let _ = write!(p, r#" fo:font-weight="{w}" style:font-weight-asian="{w}""#);
        }
        if let Some(b) = r.cs_bold {
            let w = if b { "bold" } else { "normal" };
            let _ = write!(p, r#" style:font-weight-complex="{w}""#);
        }
        if let Some(i) = r.italic {
            let w = if i { "italic" } else { "normal" };
            let _ = write!(p, r#" fo:font-style="{w}" style:font-style-asian="{w}""#);
        }
        if let Some(i) = r.cs_italic {
            let w = if i { "italic" } else { "normal" };
            let _ = write!(p, r#" style:font-style-complex="{w}""#);
        }
        if let Some(v) = r.rtl {
            let _ = write!(p, r#" ibis:rtl="{v}""#);
        }
        if let Some(v) = r.complex_script {
            let _ = write!(p, r#" ibis:complex-script="{v}""#);
        }
        match (r.double_strike, r.strike) {
            (Some(true), _) => p.push_str(r#" style:text-line-through-style="solid" style:text-line-through-type="double""#),
            (_, Some(true)) => p.push_str(r#" style:text-line-through-style="solid" style:text-line-through-type="single""#),
            (_, Some(false)) => p.push_str(r#" style:text-line-through-style="none""#),
            _ => {}
        }
        if let Some(c) = r.caps {
            let _ = write!(p, r#" fo:text-transform="{}""#, if c { "uppercase" } else { "none" });
        }
        if let Some(c) = r.small_caps {
            let _ = write!(p, r#" fo:font-variant="{}""#, if c { "small-caps" } else { "normal" });
        }
        if r.color_auto && r.theme_color.is_none() {
            p.push_str(r#" style:use-window-font-color="true""#);
        } else if let Some(c) = r.color {
            let _ = write!(p, r#" fo:color="{}""#, hex(c));
        }
        match r.highlight {
            Some(Some(c)) => {
                let _ = write!(p, r#" fo:background-color="{}""#, hex(c));
            }
            Some(None) => p.push_str(r#" fo:background-color="transparent""#),
            None => {}
        }
        match r.position {
            Some(VerticalPosition::Superscript) => p.push_str(r#" style:text-position="super 58%""#),
            Some(VerticalPosition::Subscript) => p.push_str(r#" style:text-position="sub 58%""#),
            Some(VerticalPosition::Baseline) => p.push_str(r#" style:text-position="0% 100%""#),
            None => {}
        }
        if let Some(sp) = r.spacing {
            let _ = write!(p, r#" fo:letter-spacing="{}""#, pt(sp));
        }
        if let Some(sc) = r.scale {
            let _ = write!(p, r#" style:text-scale="{sc}%""#);
        }
        if let Some(h) = r.hidden {
            let _ = write!(p, r#" text:display="{}""#, if h { "none" } else { "true" });
        }
        // Kerning above a size, and which typeface an ambiguous character takes: ODF has the first as a switch only (the number is private), and not the second.
        if let Some(k) = r.kern {
            let _ = write!(p, r#" style:letter-kerning="{}" ibis:kern="{k}""#, k > 0);
        }
        if let Some(h) = r.east_asia_hint {
            let _ = write!(p, r#" ibis:east-asia-hint="{h}""#);
        }
        // The theme's typefaces and colour that the formatting refers to (the typeface and the colour they gave are written above).
        for (name, v) in [("font-theme", &r.font_theme), ("east-asian-font-theme", &r.east_asian_font_theme), ("h-ansi-font-theme", &r.h_ansi_font_theme), ("cs-font-theme", &r.cs_font_theme)] {
            if let Some(v) = v {
                let _ = write!(p, r#" ibis:{name}="{}""#, xml_escape(v));
            }
        }
        if let Some(c) = &r.theme_color {
            let _ = write!(p, r#" ibis:theme-color="{}|{}|{}""#, xml_escape(&c.name), c.tint.as_deref().unwrap_or(""), c.shade.as_deref().unwrap_or(""));
        }
        RunExtras::of_format(r).write(&mut p);
        if p.is_empty() { String::new() } else { format!("<style:text-properties{p}/>") }
    }

    /// The paragraph properties a style sets (`ParaFormat`: only what it sets).
    fn style_para_props(&self, f: &ibis_doc_model::ParaFormat) -> String {
        self.style_para_props_with(f, "")
    }

    fn style_para_props_with(&self, f: &ibis_doc_model::ParaFormat, extra: &str) -> String {
        let mut a = String::from(extra);
        if let Some(fp) = frame_pr(f) {
            let _ = write!(a, r#" ibis:frame-pr="{fp}""#);
        }
        if f.align == Some(FlowAlign::Distribute) {
            a.push_str(r#" style:text-align-last="justify" style:justify-single-word="true""#);
        }
        // What a paragraph says about the layout grid, the kinsoku rules and the spacing in lines or characters: ODF's names where it has them, the private ones (D1) where it has not.
        let on = |b: bool| if b { "true" } else { "false" };
        if let Some(b) = f.snap {
            let _ = write!(a, r#" style:snap-to-layout-grid="{}""#, on(b));
        }
        if let Some(b) = f.contextual_spacing {
            let _ = write!(a, r#" style:contextual-spacing="{}""#, on(b));
        }
        if let Some(b) = f.word_wrap {
            let _ = write!(a, r#" style:line-break="{}""#, if b { "strict" } else { "normal" });
        }
        if let Some(b) = f.overflow_punct {
            let _ = write!(a, r#" style:punctuation-wrap="{}""#, if b { "hanging" } else { "simple" });
        }
        if let Some(b) = f.auto_space_letters {
            let _ = write!(a, r#" style:text-autospace="{}""#, if b { "ideograph-alpha" } else { "none" });
        }
        for (name, v) in [("auto-space-dn", f.auto_space_digits), ("kinsoku", f.kinsoku), ("collapsed", f.collapsed), ("auto-before", f.auto_before), ("auto-after", f.auto_after)] {
            if let Some(b) = v {
                let _ = write!(a, r#" ibis:{name}="{}""#, on(b));
            }
        }
        if let Some(t) = f.text_alignment {
            let v = match t {
                ibis_doc_model::FontAlign::Top => "top",
                ibis_doc_model::FontAlign::Center => "center",
                ibis_doc_model::FontAlign::Bottom => "bottom",
                ibis_doc_model::FontAlign::Auto => "auto",
                _ => "baseline",
            };
            let _ = write!(a, r#" ibis:text-alignment="{v}""#);
        }
        for (name, v) in [("chars-left", f.left_chars), ("chars-right", f.right_chars), ("chars-first", f.first_line_chars), ("lines-before", f.before_lines), ("lines-after", f.after_lines)] {
            if let Some(n) = v {
                let _ = write!(a, r#" ibis:{name}="{n}""#);
            }
        }
        if let Some(b) = f.suppress_line_numbers {
            let _ = write!(a, r#" text:number-lines="{}""#, if b { "false" } else { "true" });
        }
        if let Some(b) = f.suppress_auto_hyphens {
            let _ = write!(a, r#" fo:hyphenate="{}""#, if b { "false" } else { "true" });
        }
        if let Some(b) = f.bidi {
            let _ = write!(a, r#" style:writing-mode="{}""#, if b { "rl-tb" } else { "lr-tb" });
        }
        if let Some(al) = f.align {
            let v = match al {
                FlowAlign::Left => "start",
                FlowAlign::Center => "center",
                FlowAlign::Right => "end",
                FlowAlign::Justify | FlowAlign::Distribute => "justify",
            };
            let _ = write!(a, r#" fo:text-align="{v}""#);
        }
        if let Some(v) = f.left {
            let _ = write!(a, r#" fo:margin-left="{}""#, mm(v));
        }
        if let Some(v) = f.right {
            let _ = write!(a, r#" fo:margin-right="{}""#, mm(v));
        }
        if let Some(v) = f.first_line {
            let _ = write!(a, r#" fo:text-indent="{}""#, mm(v));
        }
        if let Some(v) = f.before {
            let _ = write!(a, r#" fo:margin-top="{}""#, mm(v));
        }
        if let Some(v) = f.after {
            let _ = write!(a, r#" fo:margin-bottom="{}""#, mm(v));
        }
        match f.line {
            Some(LineHeight::Auto(n)) => {
                let _ = write!(a, r#" fo:line-height="{}%""#, trim(n as f64 / 2.4, 1));
            }
            Some(LineHeight::AtLeast(e)) => {
                let _ = write!(a, r#" style:line-height-at-least="{}""#, pt(e));
            }
            Some(LineHeight::Exact(e)) => {
                let _ = write!(a, r#" fo:line-height="{}""#, pt(e));
            }
            None => {}
        }
        if let Some(b) = f.keep_next {
            let _ = write!(a, r#" fo:keep-with-next="{}""#, if b { "always" } else { "auto" });
        }
        if let Some(b) = f.keep_lines {
            let _ = write!(a, r#" fo:keep-together="{}""#, if b { "always" } else { "auto" });
        }
        if let Some(true) = f.page_break_before {
            a.push_str(r#" fo:break-before="page""#);
        }
        if let Some(w) = f.widow_control {
            let n = if w { 2 } else { 0 };
            let _ = write!(a, r#" fo:orphans="{n}" fo:widows="{n}""#);
        }
        match f.shading_fill.or(f.shading) {
            Some(Some(c)) => {
                let _ = write!(a, r#" fo:background-color="{}""#, hex(c));
            }
            Some(None) => a.push_str(r#" fo:background-color="transparent""#),
            None => {}
        }
        if let (Some(Some(pattern)), Some(Some(color))) = (f.shading_pattern, f.shading_color) {
            let _ = write!(a, r#" ibis:shd-pattern="{} {}""#, pattern.ooxml(), hex(color).trim_start_matches('#'));
        }
        if f.borders.iter().any(Option::is_some) {
            let b: [Option<FlowBorder>; 4] = std::array::from_fn(|i| f.borders[i].clone().flatten());
            borders_attrs(&mut a, &b, BordersOf::Paragraph);
        }
        between_attr(&mut a, f.border_between.as_ref().and_then(Option::as_ref));
        let mut inner = String::new();
        if !f.tabs.is_empty() {
            inner.push_str("<style:tab-stops>");
            for t in &f.tabs {
                tab_stop_xml(t.position, t.stop.as_ref(), &mut inner);
            }
            inner.push_str("</style:tab-stops>");
        }
        if a.is_empty() && inner.is_empty() { String::new() } else { format!("<style:paragraph-properties{a}>{inner}</style:paragraph-properties>") }
    }

    // ---- the body, by sections ----

    /// The body: a section that begins on the page it is on is a `text:section` with its own margins and columns (the page's own, left alone, give the sections that begin a page).
    fn body(&mut self, blocks: &[Block], out: &mut String) {
        let mut start = 0;
        let mut k = 0usize;
        let mut page = self.doc.page.clone();
        for (i, b) in blocks.iter().enumerate() {
            if let Block::Paragraph(p) = b
                && let Some(sec) = &p.section
            {
                if !self.continuous[k] {
                    page = sec.page.clone();
                }
                let own = sec.page.clone();
                self.section_segment(&blocks[start..=i], k, Some(own), &page, out);
                start = i + 1;
                k += 1;
            }
        }
        if start < blocks.len() {
            if !self.continuous[k] {
                page = self.doc.page.clone();
            }
            self.section_segment(&blocks[start..], k, Some(self.doc.page.clone()), &page, out);
        }
    }

    fn section_segment(&mut self, blocks: &[Block], k: usize, own: Option<PageSetup>, page: &PageSetup, out: &mut String) {
        if !self.continuous[k] {
            self.blocks(blocks, out, false);
            return;
        }
        let own = own.unwrap_or_else(|| page.clone());
        let mut props = format!(r#" style:editable="false" fo:margin-left="{}" fo:margin-right="{}""#, mm(own.left - page.left), mm(own.right - page.right));
        props.push('>');
        let cols = &own.columns;
        if cols.count > 1 {
            let n = (cols.count as usize).min(PageColumns::MAX);
            let _ = write!(props, r#"<style:columns fo:column-count="{n}" fo:column-gap="{}">"#, mm(cols.space));
            for i in 0..(if cols.widths.is_some() { n } else { 0 }) {
                let (width, space) = match &cols.widths {
                    Some(w) => (w[i].0, if i + 1 < n { w[i].1 } else { 0 }),
                    None => (0, 0),
                };
                let _ = write!(props, r#"<style:column style:rel-width="{}*" fo:start-indent="0mm" fo:end-indent="{}"/>"#, (width + space) / 635, mm(space));
            }
            if cols.separator {
                props.push_str(r##"<style:column-sep style:style="solid" style:width="0.35mm" style:height="100%" style:color="#000000"/>"##);
            }
            props.push_str("</style:columns>");
        }
        let style = self.styles.get("section", "Sect", None, "", &format!("<style:section-properties{props}</style:section-properties>"));
        let _ = write!(out, r#"<text:section text:style-name="{style}" text:name="Section{}">"#, k + 1);
        self.blocks(blocks, out, false);
        out.push_str("</text:section>");
    }

    // ---- blocks -------------------------------------------------------------------------------------------------------------------------------

    fn blocks(&mut self, blocks: &[Block], out: &mut String, in_table: bool) {
        // The list open: (the number of the list, how many levels are open).
        let mut open: Option<(u32, usize)> = None;
        let mut i = 0;
        while i < blocks.len() {
            let b = &blocks[i];
            i += 1;
            match b {
                Block::Paragraph(p) => match self.listed_ref(p) {
                    Some(l) => self.list_item(p, l, &mut open, out, in_table),
                    None => {
                        close_lists(&mut open, out);
                        // The paragraphs after one whose mark is deleted, while they can share its paragraph of the text.
                        let mut joined: Vec<&FlowParagraph> = Vec::new();
                        let mut last = p;
                        while let Some(Block::Paragraph(q)) = blocks.get(i)
                            && self.joins_next(last, q)
                        {
                            joined.push(q);
                            last = q;
                            i += 1;
                        }
                        self.paragraph_joined(p, &joined, out, in_table);
                    }
                },
                Block::Table(t) => {
                    close_lists(&mut open, out);
                    self.table(t, out);
                }
            }
        }
        close_lists(&mut open, out);
    }

    /// The list `p` is numbered in, if its numbering is defined.
    fn listed_ref<'p>(&self, p: &'p FlowParagraph) -> Option<&'p ListRef> {
        p.list.as_ref().filter(|l| l.num_id != 0 && self.doc.styles.numbering.level(l.num_id, l.level).is_some())
    }

    /// Whether `q` is written in the paragraph of the text of `p`, the break between them a deletion (`paragraph_part`): `p`'s mark is deleted, and neither is in a
    /// list, nor has a page or column break, a field or a subdocument across its ends, a section or page number starting at it, or a change of its formatting,
    /// which the paragraph of the text has once. Otherwise `p` keeps its own paragraph, its mark's deletion in `ibis:mark-deleted`.
    fn joins_next(&self, p: &FlowParagraph, q: &FlowParagraph) -> bool {
        let deleted = p.mark_revision.as_ref().is_some_and(|r| r.kind == ibis_doc_model::flow::RevisionKind::Delete);
        let plain = |x: &FlowParagraph| {
            self.listed_ref(x).is_none()
                && x.subdoc.is_none()
                && !x.runs.iter().any(|r| matches!(r.kind, FlowRunKind::PageBreak | FlowRunKind::ColumnBreak))
                && x.field_start.is_none()
                && !x.field_end
                && x.format_revision.is_none()
                && !self.section_starts.contains_key(&x.id)
                && !self.page_number_starts.contains_key(&x.id)
        };
        deleted && plain(p) && plain(q)
    }

    /// A numbered paragraph: inside the `text:list` of its list, nested to its level (a level that comes after a deeper one closes the deeper ones).
    fn list_item(&mut self, p: &FlowParagraph, l: &ListRef, open: &mut Option<(u32, usize)>, out: &mut String, in_table: bool) {
        let style = self.list_style(l.num_id);
        let target = l.level as usize + 1;
        match *open {
            Some((num, depth)) if num == l.num_id => {
                let mut depth = depth;
                if target > depth {
                    while depth < target {
                        out.push_str("<text:list><text:list-item>");
                        depth += 1;
                    }
                } else {
                    while depth > target {
                        out.push_str("</text:list-item></text:list>");
                        depth -= 1;
                    }
                    out.push_str("</text:list-item><text:list-item>");
                }
                *open = Some((num, depth));
            }
            _ => {
                close_lists(open, out);
                let cont = if self.lists_opened.contains(&l.num_id) { r#" text:continue-numbering="true""# } else { "" };
                self.lists_opened.push(l.num_id);
                let _ = write!(out, r#"<text:list text:style-name="{style}"{cont}><text:list-item>"#);
                let mut depth = 1;
                while depth < target {
                    out.push_str("<text:list><text:list-item>");
                    depth += 1;
                }
                *open = Some((l.num_id, depth));
            }
        }
        self.listed = true;
        self.paragraph(p, out, in_table);
        self.listed = false;
    }

    /// The ODF list style of list `num_id` (written once): a level of it for each level of the list's abstract definition.
    fn list_style(&mut self, num_id: u32) -> String {
        if let Some(n) = self.list_styles.get(&num_id) {
            return n.clone();
        }
        let name = format!("L{}", self.list_styles.len() + 1);
        let numbering = &self.doc.styles.numbering;
        let levels = numbering.nums.get(&num_id).and_then(|n| numbering.abstracts.get(&n.abstract_id)).map(|a| a.levels.clone()).unwrap_or_default();
        let overrides = numbering.nums.get(&num_id).map(|n| n.start_overrides.clone()).unwrap_or_default();
        // A list whose definition is a numbering style's (`w:numStyleLink`) names it (`ibis:num-style-link`): ODF's list style is the definition itself.
        let link = numbering.nums.get(&num_id).and_then(|n| numbering.abstracts.get(&n.abstract_id)).and_then(|a| a.num_style_link.clone());
        let link = link.map(|l| format!(r#" ibis:num-style-link="{}""#, xml_escape(&l))).unwrap_or_default();
        let pic_bullets = numbering.pic_bullets.clone();
        let mut xml = format!(r#"<text:list-style style:name="{name}"{link}>"#);
        for (i, lv) in levels.iter().enumerate().take(9) {
            let start = overrides.get(&(i as u32)).copied().unwrap_or(lv.start);
            let n = i + 1;
            let mut run_fmt = lv.run.clone();
            if run_fmt.font.is_none() {
                run_fmt.font = lv.symbol.as_ref().map(|(f, _)| f.clone());
            }
            let level_text_props = self.style_text_props(&run_fmt);
            let suffix = match lv.suffix {
                ListSuffix::Tab => "listtab",
                ListSuffix::Space => "space",
                ListSuffix::Nothing => "nothing",
            };
            let indent = format!(
                r#"<style:list-level-properties text:list-level-position-and-space-mode="label-alignment" fo:text-align="{}"><style:list-level-label-alignment text:label-followed-by="{suffix}" fo:text-indent="{}" fo:margin-left="{}"/></style:list-level-properties>"#,
                match lv.align {
                    FlowAlign::Right => "end",
                    FlowAlign::Center => "center",
                    _ => "start",
                },
                mm(lv.para.first_line.unwrap_or(0)),
                mm(lv.para.left.unwrap_or(0))
            );
            // A picture bullet (`w:lvlPicBulletId`): ODF's image level, its picture and its size (`fo:width`, `fo:height`); the character Word has for it stays (`ibis:bullet-char`).
            let picture = lv.pic_bullet.and_then(|id| pic_bullets.get(&id).copied()).and_then(|(media, size)| Some((self.picture_path(media)?, size)));
            if let Some((href, size)) = picture {
                let size = size.map(|s| format!(r#" fo:width="{}pt" fo:height="{}pt""#, s.width as f64 / 12_700.0, s.height as f64 / 12_700.0)).unwrap_or_default();
                let indent = indent.replacen("<style:list-level-properties ", &format!("<style:list-level-properties{size} "), 1);
                let _ = write!(
                    xml,
                    r#"<text:list-level-style-image text:level="{n}" xlink:href="{href}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad" ibis:bullet-char="{}">{indent}</text:list-level-style-image>"#,
                    xml_escape(&lv.text)
                );
            } else if lv.format == "bullet" {
                let ch = lv.symbol.as_ref().map(|(_, c)| *c).or_else(|| lv.text.chars().next()).filter(|c| !('\u{E000}'..='\u{F8FF}').contains(c)).unwrap_or('\u{2022}');
                let _ = write!(xml, r#"<text:list-level-style-bullet text:level="{n}" text:bullet-char="{}">{indent}{level_text_props}</text:list-level-style-bullet>"#, xml_escape(&ch.to_string()));
            } else {
                // `%1.%2.` is two levels shown, `%1` the number, what is around it the prefix and the suffix.
                let marks: Vec<usize> = lv.text.match_indices('%').map(|(at, _)| at).collect();
                let (prefix, suffix_text) = match (marks.first(), marks.last()) {
                    (Some(first), Some(last)) => (lv.text[..*first].to_string(), lv.text[(*last + 2).min(lv.text.len())..].to_string()),
                    _ => (String::new(), lv.text.clone()),
                };
                let shown = marks.len().max(1);
                let fmt = odf_num_format(&lv.format);
                let _ = write!(
                    xml,
                    r#"<text:list-level-style-number text:level="{n}" style:num-format="{fmt}" text:start-value="{start}" text:display-levels="{shown}"{}{}>{indent}{level_text_props}</text:list-level-style-number>"#,
                    if prefix.is_empty() { String::new() } else { format!(r#" style:num-prefix="{}""#, xml_escape(&prefix)) },
                    if suffix_text.is_empty() { String::new() } else { format!(r#" style:num-suffix="{}""#, xml_escape(&suffix_text)) }
                );
            }
        }
        xml.push_str("</text:list-style>");
        self.list_xml.push_str(&xml);
        self.list_styles.insert(num_id, name.clone());
        name
    }

    fn paragraph(&mut self, p: &FlowParagraph, out: &mut String, in_table: bool) {
        self.paragraph_joined(p, &[], out, in_table);
    }

    /// `p`, and `joined` after it in the same paragraph of the text: each of them follows a paragraph whose mark is deleted as a tracked change (`joins_next`).
    fn paragraph_joined(&mut self, p: &FlowParagraph, joined: &[&FlowParagraph], out: &mut String, in_table: bool) {
        // A page or column break inside a paragraph ends the paragraph: what follows it is a paragraph of its own that begins a page (a column), as ODF has no break inside one.
        let mut start = 0;
        let mut pending: Option<&'static str> = None;
        let mut first = true;
        for (i, r) in p.runs.iter().enumerate() {
            let kind = match r.kind {
                FlowRunKind::PageBreak => "page",
                FlowRunKind::ColumnBreak => "column",
                _ => continue,
            };
            self.paragraph_part(p, &p.runs[start..i], pending, first, &[], out, in_table);
            first = false;
            pending = Some(kind);
            start = i + 1;
        }
        self.paragraph_part(p, &p.runs[start..], pending, first, joined, out, in_table);
    }

    /// The name of the automatic paragraph style of `p` (of its first part if `first`, with a page or column break before it if `break_before`).
    fn paragraph_style_name(&mut self, p: &FlowParagraph, break_before: Option<&'static str>, first: bool, in_table: bool) -> String {
        let heading = p.style.as_deref().and_then(|s| heading_of(self.doc, s));
        let parent = match (heading, p.style.as_deref()) {
            (Some(n), _) => Some(format!("Heading_20_{n}")),
            (None, Some(s)) if self.doc.styles.default_paragraph.as_deref() != Some(s) && self.doc.styles.styles.get(s).is_some_and(|st| st.kind == StyleKind::Paragraph) => Some(style_name(s)),
            _ => Some("Standard".to_string()),
        };
        self.break_before = break_before;
        let props = self.para_props(p, in_table);
        // A paragraph in a table with a style is written with its whole formatting (`para_props`); what it specifies itself, its own paragraph and mark properties, is in `ibis:own`, which the
        // reader takes instead, so that the formatting the table style gives is not read back as the paragraph's own (K0135 E6).
        let own = if p.table_style.is_some() { Some((self.para_props_direct(p), self.style_text_props(&p.mark_format))) } else { None };
        self.break_before = None;
        let mark = if p.table_style.is_some() {
            let t = self.text_props(&p.mark);
            format!("<style:text-properties{t}/>")
        } else {
            self.style_text_props(&p.mark_format)
        };
        let master_attr = if first { self.section_starts.get(&p.id).map(|m| format!(r#" style:master-page-name="{m}""#)).unwrap_or_default() } else { String::new() };
        let page_number = self.page_number_starts.get(&p.id).filter(|_| first).copied();
        let numbered = |props: String| match page_number {
            Some(n) if props.contains("<style:paragraph-properties") => props.replacen("<style:paragraph-properties", &format!(r#"<style:paragraph-properties style:page-number="{n}""#), 1),
            Some(n) => format!(r#"<style:paragraph-properties style:page-number="{n}"/>{props}"#),
            None => props,
        };
        let props = numbered(props);
        let own = own.map(|(para, text)| format!("<ibis:own>{}{text}</ibis:own>", numbered(para))).unwrap_or_default();
        self.styles.get("paragraph", "P", parent.as_deref(), &master_attr, &format!("{props}{mark}{own}"))
    }

    fn paragraph_part(&mut self, p: &FlowParagraph, runs: &[FlowRun], break_before: Option<&'static str>, first: bool, joined: &[&FlowParagraph], out: &mut String, in_table: bool) {
        let heading = p.style.as_deref().and_then(|s| heading_of(self.doc, s));
        let name = self.paragraph_style_name(p, break_before, first, in_table);
        // The names of the paragraphs joined after `p` (`joins_next`), and the paragraph of the text in the kind and style of the last of them: a paragraph whose mark
        // is deleted joins the next one and takes its mark, as Word has it (a heading removed before a paragraph leaves the paragraph, not a heading: #249 T24).
        let joined_names: Vec<String> = joined.iter().map(|q| self.paragraph_style_name(q, None, true, in_table)).collect();
        // Its style starts where `p` starts: the break before `p`, if any, goes with it.
        let (tag_heading, tag_name) = match joined.last() {
            Some(q) => (q.style.as_deref().and_then(|s| heading_of(self.doc, s)), self.paragraph_style_name(q, break_before, first, in_table)),
            None => (heading, name.clone()),
        };
        self.whole_runs = p.table_style.is_some();
        // A subdocument of a master document (Word's `w:subDoc`), which ODF's text has no place for on a paragraph (decision D1): its file, title, state and the lines it shows.
        let subdoc = match p.subdoc.as_ref().filter(|_| first) {
            Some(sd) => format!(
                r#" ibis:subdoc-target="{}" ibis:subdoc-title="{}" ibis:subdoc-expanded="{}" ibis:subdoc-locked="{}" ibis:subdoc-paragraphs="{}""#,
                xml_escape(&sd.target),
                xml_escape(&sd.title),
                sd.expanded,
                sd.locked,
                xml_escape(&sd.content_paragraphs.join("\u{E000}"))
            ),
            None => String::new(),
        };
        // What ODF's paragraph has no place for (decision D1): a field that spans paragraphs (a table of contents, an index) starting at its start (`ibis:field-start`, its
        // instruction; `ibis:field-dirty`, its result out of date; `ibis:field-locked`, never made again) or ending at its end (`ibis:field-end`), and its mark deleted as a tracked change (`ibis:mark-deleted`, author and date).
        let mut subdoc = subdoc;
        let last = std::ptr::eq(runs.as_ptr_range().end, p.runs.as_ptr_range().end);
        if first && let Some(instr) = &p.field_start {
            let _ = write!(subdoc, r#" ibis:field-start="{}""#, xml_escape(instr));
            if p.field_dirty {
                subdoc.push_str(r#" ibis:field-dirty="true""#);
            }
            if p.field_locked {
                subdoc.push_str(r#" ibis:field-locked="true""#);
            }
        }
        if last && p.field_end {
            subdoc.push_str(r#" ibis:field-end="true""#);
        }
        if first && let Some(rev) = &p.format_revision {
            self.change_count += 1;
            let cid = format!("ct{}", self.change_count);
            let info = format!(
                "<office:change-info><dc:creator>{}</dc:creator><dc:date>{}</dc:date></office:change-info>",
                xml_escape(&rev.author),
                xml_escape(&rev.date)
            );
            let mut extra_attrs = String::new();
            if let Some(st) = &rev.style {
                let _ = write!(extra_attrs, r#" ibis:style="{}""#, xml_escape(st));
            }
            if let Some(nid) = rev.direct.num_id {
                let _ = write!(extra_attrs, r#" ibis:num-id="{nid}""#);
            }
            if let Some(lvl) = rev.direct.level {
                let _ = write!(extra_attrs, r#" ibis:num-level="{lvl}""#);
            }
            let before_props = self.style_para_props(&rev.direct);
            let _ = write!(
                self.changes,
                r#"<text:changed-region text:id="{cid}"><text:format-change>{info}<ibis:before-para{extra_attrs}>{before_props}</ibis:before-para></text:format-change></text:changed-region>"#
            );
            let _ = write!(subdoc, r#" ibis:para-format-change="{cid}""#);
        }
        // The mark of the paragraph of the text is the last joined paragraph's (`tag_name`): its deletion, where it cannot join the next one.
        if last && let Some(rev) = joined.last().copied().unwrap_or(p).mark_revision.as_ref().filter(|r| r.kind == ibis_doc_model::flow::RevisionKind::Delete) {
            let _ = write!(subdoc, r#" ibis:mark-deleted="{}" ibis:mark-deleted-date="{}""#, xml_escape(&rev.author), xml_escape(&rev.date));
        }
        match tag_heading {
            Some(n) => {
                let _ = write!(out, r#"<text:h text:style-name="{tag_name}" text:outline-level="{n}"{subdoc}>"#);
            }
            None => {
                let _ = write!(out, r#"<text:p text:style-name="{tag_name}"{subdoc}>"#);
            }
        }
        self.runs(p, runs, first, out);
        if last {
            // A paragraph whose mark is deleted as a tracked change is one paragraph of the text with the next one, the break between them deleted: a `text:change`
            // there whose `text:deletion` holds two empty paragraphs (ODF 1.3 §5.5.4: a deletion of n paragraphs takes n - 1 breaks with it), each in the style of
            // its paragraph so that rejecting the change splits them again. Word reads it so (#249 T21); an attribute of ibisOffice's own left Word an empty paragraph.
            // An empty paragraph of the deletion: a heading as `text:h` of its level, as the paragraph is written.
            let doc = self.doc;
            let empty = |x: &FlowParagraph, name: &str| match x.style.as_deref().and_then(|s| heading_of(doc, s)) {
                Some(n) => format!(r#"<text:h text:style-name="{name}" text:outline-level="{n}"/>"#),
                None => format!(r#"<text:p text:style-name="{name}"/>"#),
            };
            let mut before = (p, name.clone());
            for (q, q_name) in joined.iter().zip(joined_names) {
                let Some(rev) = before.0.mark_revision.as_ref() else { break };
                self.change_count += 1;
                let id = format!("ct{}", self.change_count);
                let _ = write!(
                    self.changes,
                    r#"<text:changed-region text:id="{id}"><text:deletion><office:change-info><dc:creator>{}</dc:creator><dc:date>{}</dc:date></office:change-info>{}{}</text:deletion></text:changed-region>"#,
                    xml_escape(&rev.author),
                    xml_escape(&rev.date),
                    empty(before.0, &before.1),
                    empty(q, &q_name)
                );
                let _ = write!(out, r#"<text:change text:change-id="{id}"/>"#);
                self.whole_runs = q.table_style.is_some();
                self.runs(q, &q.runs, true, out);
                before = (q, q_name);
            }
        }
        out.push_str(if tag_heading.is_some() { "</text:h>" } else { "</text:p>" });
    }

    // limit-ok: sized by the bookmarks of one paragraph already in memory (the document the caller holds)
    fn runs(&mut self, p: &FlowParagraph, runs: &[FlowRun], with_bookmarks: bool, out: &mut String) {
        let mut offset = 0usize;
        let mut open_bookmarks: Vec<usize> = Vec::new();
        // A bookmark without its place (`bookmark_at` empty or shorter) starts at the paragraph's start, as the model says.
        let starts: Vec<(usize, &String)> = if with_bookmarks { p.bookmarks.iter().enumerate().map(|(i, b)| (p.bookmark_at.get(i).copied().unwrap_or(0), b)).collect() } else { Vec::new() };
        let mut started = vec![false; starts.len()];
        for run in runs {
            // Bookmarks that start here.
            for (i, (at, name)) in starts.iter().enumerate() {
                if !started[i] && *at <= offset {
                    started[i] = true;
                    open_bookmarks.push(i);
                    let _ = write!(out, r#"<text:bookmark-start text:name="{}"/>"#, xml_escape(name));
                }
            }
            let len = run.len();
            let a_link = run.link.as_ref();
            if let Some(l) = a_link {
                let href = match l {
                    Link::Url(u) => u.clone(),
                    Link::Anchor(a) => format!("#{a}"),
                };
                let _ = write!(out, r#"<text:a xlink:type="simple" xlink:href="{}">"#, xml_escape(&href));
            }
            if let FlowRunKind::Shape(sh) = &run.kind
                && let Some(&g) = self.group_of.get(&sh.id.0)
            {
                // The shapes of a group are a `draw:g`, written where the first of them is.
                if self.groups_done.insert(g) {
                    let members: Vec<&ibis_doc_model::Shape> = runs.iter().filter_map(|r| if let FlowRunKind::Shape(m) = &r.kind { Some(&**m).filter(|m| self.group_of.get(&m.id.0) == Some(&g) && !matches!(m.kind, ibis_doc_model::ShapeKind::Placeholder(_))) } else { None }).collect();
                    let (graphic, anchor, _) = self.placement(members[0]);
                    let style = self.styles.get("graphic", "gr", None, "", &format!("<style:graphic-properties {graphic}/>"));
                    // In the line (as a character) where its shapes are, else on the paragraph.
                    // (A SmartArt graphic that is in the line says so by its frame, which has no place of its own.)
                    let in_line = runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Shape(m) if self.group_of.get(&m.id.0) == Some(&g) && matches!(m.kind, ibis_doc_model::ShapeKind::Placeholder(_)) && m.floating.is_none()));
                    let anchor = if anchor.contains("as-char") || in_line { "as-char" } else { "paragraph" };
                    let _ = write!(out, r#"<draw:g draw:style-name="{style}" text:anchor-type="{anchor}">"#);
                    for m in members {
                        let (_, _, placed) = self.placement(m);
                        self.shared.shape(&placed, "", "", out);
                    }
                    out.push_str("</draw:g>");
                }
                offset += run.len();
                continue;
            }
            self.run(run, out);
            if a_link.is_some() {
                out.push_str("</text:a>");
            }
            offset += len;
        }
        for (i, (_, name)) in starts.iter().enumerate() {
            if !started[i] {
                let _ = write!(out, r#"<text:bookmark-start text:name="{}"/>"#, xml_escape(name));
            }
        }
        for name in p.bookmark_ends.iter().filter(|_| with_bookmarks).chain(starts.iter().map(|(_, n)| *n)) {
            let _ = write!(out, r#"<text:bookmark-end text:name="{}"/>"#, xml_escape(name));
        }
        let _ = open_bookmarks;
    }

    fn span(&mut self, run: &FlowRun, inner: &str, out: &mut String) {
        self.span_with(run, inner, "", out);
    }

    fn span_with(&mut self, run: &FlowRun, inner: &str, extra: &str, out: &mut String) {
        // What the run specifies itself (`format`), as a paragraph's; a run in a table that has a style keeps its whole formatting.
        // (Its own formatting beside it in `ibis:own`, which the reader takes: K0135 E6.)
        let as_seen = complex_text_as_seen(run);
        let run = as_seen.as_ref().unwrap_or(run);
        let props = if self.whole_runs { format!("<style:text-properties{}/><ibis:own>{}</ibis:own>", self.text_props(&run.style), self.style_text_props(&run.format)) } else { self.style_text_props(&run.format) };
        let parent = run.char_style.as_deref().filter(|c| self.doc.styles.styles.get(*c).is_some_and(|st| st.kind == StyleKind::Character)).map(style_name);
        let name = self.styles.get("text", "T", parent.as_deref(), "", &props);
        let _ = write!(out, r#"<text:span text:style-name="{name}"{extra}>{inner}</text:span>"#);
    }

    /// A run, with the tracked change it is in: an insertion is the run between `text:change-start` and `text:change-end`, a deletion is a `text:change` where it was and its text in the region.
    fn run(&mut self, run: &FlowRun, out: &mut String) {
        let Some(rev) = run.revision.as_ref() else {
            self.run_plain(run, out);
            return;
        };
        self.change_count += 1;
        let id = format!("ct{}", self.change_count);
        let info = format!("<office:change-info><dc:creator>{}</dc:creator><dc:date>{}</dc:date></office:change-info>", xml_escape(&rev.author), xml_escape(&rev.date));
        if let ibis_doc_model::flow::RevisionKind::Format(before) = &rev.kind {
            // A change of formatting: the text stays, and what its formatting was is kept beside the change.
            let props = self.style_text_props(before);
            let _ = write!(self.changes, r#"<text:changed-region text:id="{id}"><text:format-change>{info}<ibis:before>{props}</ibis:before></text:format-change></text:changed-region>"#);
            let _ = write!(out, r#"<text:change-start text:change-id="{id}"/>"#);
            self.run_plain(run, out);
            let _ = write!(out, r#"<text:change-end text:change-id="{id}"/>"#);
        } else if rev.kind.is_insert() {
            let _ = write!(self.changes, r#"<text:changed-region text:id="{id}"><text:insertion>{info}</text:insertion></text:changed-region>"#);
            let _ = write!(out, r#"<text:change-start text:change-id="{id}"/>"#);
            self.run_plain(run, out);
            let _ = write!(out, r#"<text:change-end text:change-id="{id}"/>"#);
        } else if let FlowRunKind::Text(t) = &run.kind {
            let _ = write!(self.changes, r#"<text:changed-region text:id="{id}"><text:deletion>{info}<text:p>{}</text:p></text:deletion></text:changed-region>"#, xml_escape(t));
            let _ = write!(out, r#"<text:change text:change-id="{id}"/>"#);
        } else {
            self.run_plain(run, out);
        }
    }

    fn run_plain(&mut self, run: &FlowRun, out: &mut String) {
        match &run.kind {
            FlowRunKind::Text(t) => {
                let mut inner = String::new();
                text_xml(t, &mut inner);
                self.span(run, &inner, out);
            }
            FlowRunKind::Tab | FlowRunKind::PositionalTab { .. } => self.span(run, "<text:tab/>", out),
            FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_) => self.span(run, "<text:line-break/>", out),
            FlowRunKind::PageNumber => self.span(run, "<text:page-number text:select-page=\"current\">1</text:page-number>", out),
            FlowRunKind::FileName(n) => self.span(run, &format!("<text:file-name text:display=\"name-and-extension\">{}</text:file-name>", xml_escape(n)), out),
            FlowRunKind::PageRef { bookmark, shown } => {
                self.span(run, &format!("<text:bookmark-ref text:reference-format=\"page\" text:ref-name=\"{}\">{}</text:bookmark-ref>", xml_escape(bookmark), xml_escape(shown)), out)
            }
            FlowRunKind::Field { instruction, shown } if !matches!(instruction.split_whitespace().next().unwrap_or("").to_ascii_uppercase().as_str(), "PAGE" | "NUMPAGES") => {
                // A field that ODF has no element for: the result is the text, the instruction is kept with it (decision D1) so that it is a field again.
                let mut inner = String::new();
                text_xml(shown, &mut inner);
                // A locked field (`w:fldLock`: F9 leaves its result as it is) says so (`ibis:field-locked`).
                let locked = if run.field_locked { r#" ibis:field-locked="true""# } else { "" };
                // An `EQ \o\ac` field's sizes of its enclosure and its character (`enclosure_sizes`, hundredths of a point): a .docx has them as the sizes of its code's runs, the
                // .odt's code is one string (`ibis:enclosure-sizes`, read back as the code's runs with those sizes, from which the reader works them out again).
                let sizes = run.format.enclosure_sizes.map(|(a, b)| format!(r#" ibis:enclosure-sizes="{a} {b}""#)).unwrap_or_default();
                self.span_with(run, &inner, &format!(r#" ibis:field="{}"{locked}{sizes}"#, xml_escape(instruction)), out);
            }
            FlowRunKind::Field { instruction, shown } => {
                let word = instruction.split_whitespace().next().unwrap_or("").to_ascii_uppercase();
                let inner = match word.as_str() {
                    "PAGE" => format!("<text:page-number text:select-page=\"current\">{}</text:page-number>", xml_escape(shown)),
                    "NUMPAGES" => format!("<text:page-count>{}</text:page-count>", xml_escape(shown)),
                    _ => {
                        let mut s = String::new();
                        text_xml(shown, &mut s);
                        s
                    }
                };
                self.span(run, &inner, out);
            }
            FlowRunKind::Ruby { base, text, .. } => {
                let inner = format!("<text:ruby><text:ruby-base>{}</text:ruby-base><text:ruby-text>{}</text:ruby-text></text:ruby>", xml_escape(base), xml_escape(text));
                self.span(run, &inner, out);
            }
            FlowRunKind::NoteRef { endnote, id } => self.note(*endnote, *id, out),
            // (The separators' line is written with the notes' configuration, `ibis:separator`.)
            FlowRunKind::NoteMark | FlowRunKind::NoteSeparatorLine { .. } => {}
            FlowRunKind::CommentStart(id) | FlowRunKind::CommentRef(id) => {
                if !self.comments_started.contains(id) {
                    self.comments_started.push(*id);
                    self.comment(*id, out);
                }
            }
            FlowRunKind::CommentEnd(id) => {
                let _ = write!(out, r#"<office:annotation-end office:name="cmt{id}"/>"#);
            }
            FlowRunKind::Picture { media, size, look } => self.picture(*media, size.width, size.height, &Some(look.alt_text.description.clone()), look.effects.opacity, (look.flip_h, look.flip_v), Some(look), out),
            FlowRunKind::Shape(shape) => match (&shape.kind, &shape.floating) {
                (ibis_doc_model::ShapeKind::Picture(p), None) => self.picture(p.media, shape.frame.width, shape.frame.height, &None, p.effects.opacity, (shape.flip_h, shape.flip_v), None, out),
                (ibis_doc_model::ShapeKind::Picture(_) | ibis_doc_model::ShapeKind::TextBox(_) | ibis_doc_model::ShapeKind::Auto(_) | ibis_doc_model::ShapeKind::Line(_), _) => self.anchored_shape(shape, out),
                (ibis_doc_model::ShapeKind::Chart(c), _) => self.chart_object(shape, c, out),
                // The frame of a SmartArt graphic draws nothing itself: its shapes (a group) are what is drawn.
                (ibis_doc_model::ShapeKind::Placeholder(ibis_doc_model::Placeholder::Diagram), _) => {}
                _ => self.shape_notice = true,
            },
            FlowRunKind::PageBreak | FlowRunKind::ColumnBreak => {}
            // Form controls and content controls that ODF's text has no element for: what they show stays as text; that they are controls is told (`odt_unkept`, `controls`).
            // The controls of a document whose own form elements ODF has no place for in a line of text (decision D1): what they show is the text; what they are is on the span (`ibis:sdt` and its attributes).
            FlowRunKind::CheckBox { checked, checked_char, unchecked_char } => {
                let c = if *checked { *checked_char } else { *unchecked_char };
                let extra = format!(r#" ibis:sdt="checkbox" ibis:checked="{checked}" ibis:checked-char="{:X}" ibis:unchecked-char="{:X}""#, *checked_char as u32, *unchecked_char as u32);
                self.span_with(run, &xml_escape(&c.to_string()), &(extra + &control_attrs(run)), out)
            }
            FlowRunKind::DropDownList { items, selected, combo } => {
                let shown = items.get(*selected).map(|(d, _)| d.clone()).unwrap_or_default();
                // The items: display text and value of each, the two parted by U+E001 and the items by U+E000 (private use characters, which a name or a value does not have).
                let list: Vec<String> = items.iter().map(|(d, v)| format!("{d}\u{E001}{v}")).collect();
                let extra = format!(r#" ibis:sdt="{}" ibis:items="{}""#, if *combo { "combo" } else { "dropdown" }, xml_escape(&list.join("\u{E000}")));
                self.span_with(run, &xml_escape(&shown), &(extra + &control_attrs(run)), out)
            }
            FlowRunKind::FormField(f) => {
                use ibis_doc_model::FormFieldKind;
                let mut extra = format!(r#" ibis:sdt="form" ibis:form-name="{}" ibis:form-enabled="{}" ibis:form-calc="{}""#, xml_escape(&f.name), f.enabled, f.calc_on_exit);
                let shown = match &f.kind {
                    FormFieldKind::TextInput { default, max_length, .. } => {
                        let _ = write!(extra, r#" ibis:form-kind="text" ibis:form-default="{}" ibis:form-max="{max_length}""#, xml_escape(default));
                        // (The result as the field shows it: an empty one is an empty result to the reader, which the blank a new field shows is not.)
                        f.kind.shown_text().to_string()
                    }
                    FormFieldKind::CheckBox { checked, default, size_auto, size } => {
                        let _ = write!(extra, r#" ibis:form-kind="check" ibis:checked="{checked}" ibis:form-default="{default}" ibis:form-size-auto="{size_auto}""#);
                        if let Some(sz) = size {
                            let _ = write!(extra, r#" ibis:form-size="{sz}""#);
                        }
                        if *checked { "\u{2612}".to_string() } else { "\u{2610}".to_string() }
                    }
                    FormFieldKind::DropDown { items, selected, default } => {
                        let _ = write!(extra, r#" ibis:form-kind="drop" ibis:items="{}" ibis:selected="{selected}" ibis:form-default="{default}""#, xml_escape(&items.join("\u{E000}")));
                        items.get(*selected).cloned().unwrap_or_default()
                    }
                };
                self.span_with(run, &xml_escape(&shown), &extra, out)
            }
            FlowRunKind::RepeatingSection { section_title, items, do_not_allow_insert_delete, .. } => {
                let extra = format!(r#" ibis:sdt="repeating" ibis:title="{}" ibis:items="{}" ibis:no-insert="{do_not_allow_insert_delete}""#, xml_escape(section_title), xml_escape(&items.join("\u{E000}")));
                self.span_with(run, &xml_escape(&items.join(" ")), &extra, out)
            }
            FlowRunKind::PictureControl { media, size, look, placeholder } => {
                // The picture is written as a picture; the control is on the span around it.
                let mut inner = String::new();
                self.picture(*media, size.width, size.height, &Some(look.alt_text.description.clone()), look.effects.opacity, (look.flip_h, look.flip_v), Some(look), &mut inner);
                self.span_with(run, &inner, &format!(r#" ibis:sdt="picture" ibis:placeholder="{placeholder}"{}"#, control_attrs(run)), out)
            }
            // A formula: ODF's formula object (a `draw:object` whose `content.xml` is MathML, ODF 1.3 part 1, 5 and part 3, 10.4.6), in the line.
            FlowRunKind::Math { math, display, .. } => {
                let name = format!("Object {}", self.objects.len() + self.formulas.len() + 1);
                self.formulas.push((name.clone(), format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{}", ibis_formats::mathml::write_mathml(math, *display))));
                // The frame's size is a first size only: the application that shows the formula lays it out and sizes its frame to it (as LibreOffice does with a formula object);
                // here an em of the run's size for each character of the formula's line of text, one em high.
                let em = i64::from(run.style.size.max(100)) * 127;
                let chars = math.linear().chars().count().max(1) as i64;
                let style = self.styles.get("graphic", "fr", None, "", r#"<style:graphic-properties style:vertical-pos="middle" style:vertical-rel="text" style:wrap="none"/>"#);
                let _ = write!(
                    out,
                    r#"<draw:frame draw:style-name="{style}" text:anchor-type="as-char" svg:width="{}" svg:height="{}"><draw:object xlink:href="./{name}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/></draw:frame>"#,
                    mm(em * chars),
                    mm(em)
                );
            }
            FlowRunKind::RichText { text, .. } | FlowRunKind::PlainText { text, .. } | FlowRunKind::BuildingBlockGallery { text, .. } | FlowRunKind::Group { text, .. } | FlowRunKind::DatePicker { text, .. } => {
                let mut s = String::new();
                text_xml(text, &mut s);
                self.span(run, &s, out);
            }
        }
    }

    /// A shape of its own: a text box, a preset shape, a line or a picture, anchored to the paragraph (or in the line, if it has no anchor), with how the text goes round it and where it is.
    fn anchored_shape(&mut self, shape: &ibis_doc_model::Shape, out: &mut String) {
        let (graphic, attrs, placed) = self.placement(shape);
        self.shared.shape(&placed, &graphic, &attrs, out);
    }

    /// How a shape is anchored and where: the properties of its graphic style, the attributes of its element, and the shape with its floating offset as its place.
    fn placement(&self, shape: &ibis_doc_model::Shape) -> (String, String, ibis_doc_model::Shape) {
        let mut graphic = String::new();
        let mut placed = shape.clone();
        let attrs = match &shape.floating {
            None => r#"text:anchor-type="as-char""#.to_string(),
            Some(f) => {
                placed.frame.x = f.offset_x;
                placed.frame.y = f.offset_y;
                let wrap = match f.wrap.as_str() {
                    "square" | "tight" | "through" => match f.wrap_text.as_deref() {
                        Some("left") => "left",
                        Some("right") => "right",
                        Some("largest") => "biggest",
                        _ => "parallel",
                    },
                    "topAndBottom" => "none",
                    _ => "run-through",
                };
                let _ = write!(graphic, r#"style:wrap="{wrap}""#);
                if matches!(f.wrap.as_str(), "tight" | "through") {
                    graphic.push_str(r#" style:wrap-contour="true""#);
                }
                let _ = write!(graphic, r#" style:run-through="{}""#, if f.behind_doc { "background" } else { "foreground" });
                let rel_h = match f.relative_h.as_str() {
                    "page" => "page",
                    "margin" => "page-content",
                    "character" => "char",
                    _ => "paragraph",
                };
                let rel_v = match f.relative_v.as_str() {
                    "page" => "page",
                    "margin" => "page-content",
                    "line" => "line",
                    _ => "paragraph",
                };
                let pos_h = match f.align_h.as_deref() {
                    Some("center") => "center",
                    Some("right") => "right",
                    Some("left") => "left",
                    _ => "from-left",
                };
                let pos_v = match f.align_v.as_deref() {
                    Some("center") => "middle",
                    Some("bottom") => "bottom",
                    Some("top") => "top",
                    _ => "from-top",
                };
                let _ = write!(graphic, r#" style:horizontal-rel="{rel_h}" style:horizontal-pos="{pos_h}" style:vertical-rel="{rel_v}" style:vertical-pos="{pos_v}""#);
                let _ = write!(graphic, r#" fo:margin-top="{}" fo:margin-bottom="{}" fo:margin-left="{}" fo:margin-right="{}""#, mm(f.dist_t), mm(f.dist_b), mm(f.dist_l), mm(f.dist_r));
                r#"text:anchor-type="paragraph""#.to_string()
            }
        };
        let attrs = match self.group_of.get(&shape.id.0) {
            Some(g) => format!(r#"{attrs} ibis:group="{g}""#),
            None => attrs,
        };
        (graphic, attrs, placed)
    }

    /// A chart: a frame with an embedded object, `Object N/` of the package (`odf_chart`).
    fn chart_object(&mut self, shape: &ibis_doc_model::Shape, chart: &ibis_doc_model::chart::Chart, out: &mut String) {
        let (graphic, attrs, placed) = self.placement(shape);
        let name = format!("Object {}", self.objects.len() + 1);
        let content = crate::odf_chart::chart_content(chart, NAMESPACES, &mm(placed.frame.width), &mm(placed.frame.height));
        // What ODF's chart cannot say (colours, axis scales, labels, ...) is kept in the chart as the document had it (decision D1), beside the ODF object.
        let exact = ibis_formats::chart_template::chart_to_xml(chart).ok();
        self.objects.push((name.clone(), content, exact));
        let style = self.styles.get("graphic", "fr", Some("standard"), "", &format!("<style:graphic-properties {graphic}/>"));
        let place = if shape.floating.is_some() { format!(r#" svg:x="{}" svg:y="{}""#, mm(placed.frame.x), mm(placed.frame.y)) } else { String::new() };
        let _ = write!(
            out,
            r#"<draw:frame draw:style-name="{style}" {attrs}{place} svg:width="{}" svg:height="{}"><draw:object xlink:href="./{name}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/></draw:frame>"#,
            mm(placed.frame.width),
            mm(placed.frame.height)
        );
    }

    /// The parts of a table style (`TableCondition`): each an `ibis:table-part` with the part's paragraph and text properties and its cells' fill.
    fn table_parts(&mut self, parts: &[ibis_doc_model::TableCondition]) -> String {
        let mut out = String::new();
        for ibis_doc_model::TableCondition { region, para, run, fill } in parts {
            let fill = fill.map(|c| format!(r#" fo:background-color="{}""#, hex(c))).unwrap_or_default();
            let _ = write!(out, r#"<ibis:table-part ibis:region="{}"{fill}>{}{}</ibis:table-part>"#, region.name(), self.style_para_props(para), self.style_text_props(run));
        }
        out
    }

    /// The path in the package of the picture `media` (put in `Pictures/` the first time), `None` for a kind of picture the package does not take.
    fn picture_path(&mut self, media: MediaId) -> Option<String> {
        let m = self.media.iter().find(|m| m.id == media)?;
        let (ext, media_type) = picture_extension(m.format)?;
        Some(match self.pictures.iter().find(|(id, _, _)| *id == media) {
            Some((_, n, _)) => n.clone(),
            None => {
                let n = format!("Pictures/image{}.{ext}", self.pictures.len() + 1);
                self.pictures.push((media, n.clone(), media_type));
                n
            }
        })
    }

    fn picture(&mut self, media: MediaId, w: i64, h: i64, alt: &Option<String>, opacity: Option<i32>, flip: (bool, bool), look: Option<&ibis_doc_model::PictureLook>, out: &mut String) {
        let Some(name) = self.picture_path(media) else { return };
        let title = alt.as_deref().filter(|a| !a.is_empty()).map(|a| format!("<svg:desc>{}</svg:desc>", xml_escape(a))).unwrap_or_default();
        // A translucent or mirrored picture's style says its `draw:image-opacity` (#365) and `style:mirror` (ODF 1.3 20.320, #249).
        let gp = format!("{}{}", crate::odp_style::image_opacity_attr(opacity), crate::odp_style::image_mirror_attr(flip.0, flip.1));
        let style = if gp.is_empty() { String::new() } else { format!(r#" draw:style-name="{}""#, self.styles.get("graphic", "fr", Some("standard"), "", &format!("<style:graphic-properties{gp}/>"))) };
        let _ = write!(
            out,
            r#"<draw:frame draw:name="Image{}"{style} text:anchor-type="as-char" svg:width="{}" svg:height="{}"{}><draw:image xlink:href="{name}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/>{title}</draw:frame>"#,
            self.pictures.len(),
            mm(w),
            mm(h),
            look.map(picture_look_attrs).unwrap_or_default()
        );
    }

    fn note(&mut self, endnote: bool, id: u32, out: &mut String) {
        let list = if endnote { &self.doc.endnotes } else { &self.doc.footnotes };
        let Some(note) = list.iter().find(|n| n.id == id) else { return };
        self.notes_written += 1;
        let class = if endnote { "endnote" } else { "footnote" };
        let number = list.iter().position(|n| n.id == id).map_or(1, |i| i + 1);
        let mut body = String::new();
        let mut blocks = note.blocks.clone();
        // The empty paragraph that ends a note read from an .odt is the one the reader adds to every footnote and endnote (`odt_import`, the `note` arm, as Word's
        // reader does): not written, so that the note's body is the paragraphs it had and an .odt opened and saved again has no more of them each time (Word 365's
        // run of #249 T24, t23). Read again, it comes back. A note of a .docx, or one typed, keeps an empty last paragraph of its own (`odt_reader_note_paragraphs`).
        let from_the_reader = self.doc.odt_reader_note_paragraphs[usize::from(endnote)].contains(&id);
        if from_the_reader && blocks.len() > 1 && matches!(blocks.last(), Some(Block::Paragraph(p)) if p.runs.is_empty()) {
            blocks.pop();
        }
        self.blocks(&blocks, &mut body, false);
        // A reference with a mark of its own (`w:customMarkFollows`: the text after it is the mark) says so (`ibis:custom-mark`); the mark stays the text it is.
        let custom = if note.custom_mark { r#" ibis:custom-mark="true""# } else { "" };
        let _ = write!(out, r#"<text:note text:id="{class}{id}" text:note-class="{class}"{custom}><text:note-citation>{number}</text:note-citation><text:note-body>{body}</text:note-body></text:note>"#);
    }

    fn comment(&mut self, id: u32, out: &mut String) {
        let Some(c) = self.doc.comments.iter().find(|c| c.id == id) else { return };
        let mut body = String::new();
        let blocks = c.blocks.clone();
        self.blocks(&blocks, &mut body, false);
        // Whether it is done and which comment it answers, which ODF 1.3 has no names for (decision D1).
        let mut extra = String::new();
        if c.done {
            extra.push_str(r#" ibis:done="true""#);
        }
        if let Some(p) = c.parent {
            let _ = write!(extra, r#" ibis:parent="cmt{p}""#);
        }
        let _ = write!(
            out,
            r#"<office:annotation office:name="cmt{id}"{extra}><dc:creator>{}</dc:creator><dc:date>{}</dc:date><meta:creator-initials>{}</meta:creator-initials>{body}</office:annotation>"#,
            xml_escape(&c.author),
            xml_escape(&c.date),
            xml_escape(&c.initials)
        );
    }

    // ---- tables ---------------------------------------------------------------------------------------------------------------------------------

    // limit-ok: `in_table_format_change` guards the self-call for `<ibis:before-table>` to depth 1, and cell table nesting is capped by `ibis_doc_model::MAX_TABLE_NESTING`
    fn table(&mut self, t: &FlowTable, out: &mut String) {
        let total: i64 = t.columns.iter().sum();
        let mut tprops = String::new();
        if total > 0 {
            let _ = write!(tprops, r#" style:width="{}""#, mm(total));
        }
        let align = match t.align {
            FlowAlign::Center => "center",
            FlowAlign::Right => "right",
            _ => "left",
        };
        let _ = write!(tprops, r#" table:align="{align}""#);
        if t.indent != 0 {
            let _ = write!(tprops, r#" fo:margin-left="{}""#, mm(t.indent));
        }
        if t.bidi_visual {
            tprops.push_str(r#" style:writing-mode="rl-tb""#);
        }
        let master_attr = if !self.in_table_format_change {
            self.table_section_starts.get(&t.id).map(|m| format!(r#" style:master-page-name="{m}""#)).unwrap_or_default()
        } else {
            String::new()
        };
        let table_style = self.styles.get("table", "Table", None, &master_attr, &format!("<style:table-properties{tprops}/>"));
        let id = self.styles.counts.get("Table").copied().unwrap_or(1);
        // ODF has no floating table: where it floats is in the `ibis:float` attribute (anchors, place and distance from the text, in twips).
        let float = t.floating.as_ref().map(|f| {
            use ibis_doc_model::{TableAlign, TableAnchor};
            let anchor = |a: TableAnchor| match a {
                TableAnchor::Margin => "margin",
                TableAnchor::Page => "page",
                TableAnchor::Text => "text",
            };
            let spec = |a: Option<TableAlign>| match a {
                None => "-",
                Some(TableAlign::Start) => "start",
                Some(TableAlign::Center) => "center",
                Some(TableAlign::End) => "end",
                Some(TableAlign::Inside) => "inside",
                Some(TableAlign::Outside) => "outside",
                Some(TableAlign::Inline) => "inline",
            };
            let tw = |e: i64| e / 635;
            format!(r#" ibis:float="{} {} {} {} {} {} {} {} {} {}""#, anchor(f.horz_anchor), anchor(f.vert_anchor), tw(f.x), spec(f.x_align), tw(f.y), spec(f.y_align), tw(f.distance[0]), tw(f.distance[1]), tw(f.distance[2]), tw(f.distance[3]))
        });
        // How Word lays the table out, which ODF does not say (decision D1): fixed or fitted to its content (`ibis:tbl-layout`), the table's preferred width (`ibis:tbl-w`: auto, nil, dxa in twips or
        // pct in fiftieths of a percent) and the space between its cells (`ibis:cell-spacing`, twips). A fitted table's cells have theirs in `ibis:tc-w`.
        let mut layout = String::new();
        let preferred = |w: PreferredWidth| match w {
            PreferredWidth::Auto => String::from("auto 0"),
            PreferredWidth::Nil => String::from("nil 0"),
            PreferredWidth::Fixed(e) => format!("dxa {}", e / 635),
            PreferredWidth::Percent(p) => format!("pct {p}"),
        };
        match (&t.autofit, t.fixed_percent) {
            (_, Some(p)) => {
                let _ = write!(layout, r#" ibis:tbl-layout="fixed" ibis:tbl-w="pct {p}""#);
            }
            (Some(a), None) => {
                let w = if t.fit_to_page && !matches!(a.width, PreferredWidth::Auto | PreferredWidth::Nil) { PreferredWidth::Auto } else { a.width };
                let _ = write!(layout, r#" ibis:tbl-layout="autofit" ibis:tbl-w="{}""#, preferred(w));
            }
            (None, None) => layout.push_str(r#" ibis:tbl-layout="fixed""#),
        }
        if let Some(sp) = t.cell_spacing {
            let _ = write!(layout, r#" ibis:cell-spacing="{}""#, sp / 635);
        }
        // The table's style (`ibis:table-style`: its id; the style is in styles.xml, `table_style_xml`), which parts of the table it formats apart (ODF's `table:use-…-styles`)
        // and the rows and columns in each band (`ibis:row-band`, `ibis:col-band`).
        if let Some(r) = &t.style {
            let TableLook { first_row, last_row, first_column, last_column, no_hband, no_vband } = t.look;
            let _ = write!(
                layout,
                r#" ibis:table-style="{}" table:use-first-row-styles="{first_row}" table:use-last-row-styles="{last_row}" table:use-first-column-styles="{first_column}" table:use-last-column-styles="{last_column}" table:use-banding-rows-styles="{}" table:use-banding-columns-styles="{}""#,
                xml_escape(&r.id),
                !no_hband,
                !no_vband
            );
            if r.row_band != 1 {
                let _ = write!(layout, r#" ibis:row-band="{}""#, r.row_band);
            }
            if r.col_band != 1 {
                let _ = write!(layout, r#" ibis:col-band="{}""#, r.col_band);
            }
        }
        if !self.in_table_format_change
            && let Some(rev) = &t.format_revision
        {
            self.change_count += 1;
            let cid = format!("ct{}", self.change_count);
            let info = format!(
                "<office:change-info><dc:creator>{}</dc:creator><dc:date>{}</dc:date></office:change-info>",
                xml_escape(&rev.author),
                xml_escape(&rev.date)
            );
            let mut before_xml = String::new();
            self.in_table_format_change = true;
            self.table(&rev.before, &mut before_xml);
            self.in_table_format_change = false;
            let _ = write!(
                self.changes,
                r#"<text:changed-region text:id="{cid}"><text:format-change>{info}<ibis:before-table>{before_xml}</ibis:before-table></text:format-change></text:changed-region>"#
            );
            let _ = write!(layout, r#" ibis:table-format-change="{cid}""#);
        }
        let tbl_name = if self.in_table_format_change {
            format!("Table{}_before", t.id.max(id as u32))
        } else {
            format!("Table{}", t.id.max(id as u32))
        };
        let _ = write!(out, r#"<table:table table:name="{tbl_name}" table:style-name="{table_style}"{}{layout}>"#, float.unwrap_or_default());
        if t.columns.is_empty() {
            let n = t.rows.iter().map(|r| r.cells.iter().map(|c| c.span.max(1) as usize).sum::<usize>()).max().unwrap_or(1);
            let _ = write!(out, r#"<table:table-column table:number-columns-repeated="{n}"/>"#);
        }
        for w in &t.columns {
            let cs = self.styles.get("table-column", "TableColumn", None, "", &format!(r#"<style:table-column-properties style:column-width="{}"/>"#, mm(*w)));
            let _ = write!(out, r#"<table:table-column table:style-name="{cs}"/>"#);
        }
        // How many rows each cell of a vertical merge covers: the start cell counts the continuing cells under it in the same column.
        let starts = |ri: usize, ci: usize| -> usize {
            let col: usize = t.rows[ri].cells[..ci].iter().map(|c| c.span.max(1) as usize).sum();
            let mut n = 1;
            for r in t.rows.iter().skip(ri + 1) {
                let mut at = 0;
                let mut found = false;
                for c in &r.cells {
                    if at == col {
                        found = c.merge == VerticalMerge::Continue;
                        break;
                    }
                    at += c.span.max(1) as usize;
                }
                if !found {
                    break;
                }
                n += 1;
            }
            n
        };
        let mut header_open = false;
        for (ri, row) in t.rows.iter().enumerate() {
            if row.header && !header_open {
                out.push_str("<table:table-header-rows>");
                header_open = true;
            }
            if !row.header && header_open {
                out.push_str("</table:table-header-rows>");
                header_open = false;
            }
            let mut rprops = String::new();
            match row.height {
                RowHeight::Auto => {}
                RowHeight::AtLeast(h) => {
                    let _ = write!(rprops, r#" style:min-row-height="{}""#, mm(h));
                }
                RowHeight::Exact(h) => {
                    let _ = write!(rprops, r#" style:row-height="{}""#, mm(h));
                }
            }
            if row.cant_split {
                rprops.push_str(r#" fo:keep-together="always""#);
            }
            let rs = self.styles.get("table-row", "TableRow", None, "", &format!("<style:table-row-properties{rprops}/>"));
            let _ = write!(out, r#"<table:table-row table:style-name="{rs}">"#);
            for (ci, cell) in row.cells.iter().enumerate() {
                if cell.merge == VerticalMerge::Continue {
                    for _ in 0..cell.span.max(1) {
                        out.push_str("<table:covered-table-cell/>");
                    }
                    continue;
                }
                let mut cprops = String::new();
                let anchor = match cell.anchor {
                    CellAnchor::Top => "top",
                    CellAnchor::Center => "middle",
                    CellAnchor::Bottom => "bottom",
                };
                let _ = write!(cprops, r#" style:vertical-align="{anchor}""#);
                if let Some(c) = cell.shading_fill.or(cell.shading).or(cell.style_fill) {
                    let _ = write!(cprops, r#" fo:background-color="{}""#, hex(c));
                    // The fill is the table style's (a part of it, `w:tblStylePr`), not the cell's own: written for Word and LibreOffice to draw, read back as no fill of the cell's (K0135 E6).
                    if cell.shading_fill.or(cell.shading).is_none() {
                        cprops.push_str(r#" ibis:style-fill="true""#);
                    }
                }
                let m = cell.margins;
                if m != [0; 4] {
                    let _ = write!(cprops, r#" fo:padding-top="{}" fo:padding-right="{}" fo:padding-bottom="{}" fo:padding-left="{}""#, mm(m[0]), mm(m[1]), mm(m[2]), mm(m[3]));
                }
                if cell.no_wrap {
                    cprops.push_str(r#" fo:wrap-option="no-wrap""#);
                }
                if cell.hide_mark {
                    cprops.push_str(r#" ibis:hide-mark="true""#);
                }
                if let (Some(pattern), Some(color)) = (cell.shading_pattern, cell.shading_color) {
                    let _ = write!(cprops, r#" ibis:shd-pattern="{} {}""#, pattern.ooxml(), hex(color).trim_start_matches('#'));
                }
                if cell.direction != CellDirection::LrTb {
                    let _ = write!(cprops, r#" ibis:direction="{}""#, cell.direction.name());
                }
                borders_attrs(&mut cprops, &cell.borders, BordersOf::Cell);
                // A side the cell says has no border, over the table's.
                for (i, side) in ["top", "right", "bottom", "left"].iter().enumerate() {
                    if cell.own_borders[i] == Some(None) {
                        let _ = write!(cprops, r#" fo:border-{side}="none""#);
                    }
                }
                // The diagonal lines (ODF's, and each exactly as a border is).
                for (d, name) in cell.diagonals.iter().zip(["tl-br", "bl-tr"]) {
                    if let Some(b) = d {
                        let _ = write!(cprops, r#" style:diagonal-{name}="{}""#, border_value(b));
                        let mut exact = String::new();
                        borders_attrs(&mut exact, &[Some(b.clone()), None, None, None], BordersOf::Cell);
                        if let Some(v) = exact.split(r#"ibis:w-border-top=""#).nth(1).and_then(|v| v.split('"').next()) {
                            let _ = write!(cprops, r#" ibis:w-diagonal-{name}="{v}""#);
                        }
                    }
                }
                let cs = self.styles.get("table-cell", "Cell", None, "", &format!("<style:table-cell-properties{cprops}/>"));
                let mut spans = String::new();
                if cell.span > 1 {
                    let _ = write!(spans, r#" table:number-columns-spanned="{}""#, cell.span);
                }
                if cell.merge == VerticalMerge::Start {
                    let n = starts(ri, ci);
                    if n > 1 {
                        let _ = write!(spans, r#" table:number-rows-spanned="{n}""#);
                    }
                }
                if let Some(w) = t.autofit.as_ref().and_then(|a| a.cells.get(ri)).and_then(|r| r.get(ci)) {
                    let _ = write!(spans, r#" ibis:tc-w="{}""#, preferred(*w));
                }
                let _ = write!(out, r#"<table:table-cell table:style-name="{cs}" office:value-type="string"{spans}>"#);
                let blocks = cell.blocks.clone();
                if blocks.is_empty() {
                    out.push_str("<text:p/>");
                } else {
                    self.blocks(&blocks, out, true);
                }
                out.push_str("</table:table-cell>");
                for _ in 1..cell.span.max(1) {
                    out.push_str("<table:covered-table-cell/>");
                }
            }
            out.push_str("</table:table-row>");
        }
        if header_open {
            out.push_str("</table:table-header-rows>");
        }
        out.push_str("</table:table>");
    }
}

fn close_lists(open: &mut Option<(u32, usize)>, out: &mut String) {
    if let Some((_, depth)) = open.take() {
        for _ in 0..depth {
            out.push_str("</text:list-item></text:list>");
        }
    }
}

/// The ODF `style:num-format` of a Word number format (`w:numFmt`).
fn odf_num_format(word: &str) -> &'static str {
    match word {
        "decimal" => "1",
        "lowerLetter" => "a",
        "upperLetter" => "A",
        "lowerRoman" => "i",
        "upperRoman" => "I",
        "none" => "",
        "japaneseCounting" | "ideographTraditional" | "chineseCounting" | "taiwaneseCounting" => "\u{4e00}, \u{4e8c}, \u{4e09}, ...",
        "aiueo" | "aiueoFullWidth" => "\u{30a2}, \u{30a4}, \u{30a6}, ...",
        "iroha" | "irohaFullWidth" => "\u{30a4}, \u{30ed}, \u{30cf}, ...",
        "decimalFullWidth" | "decimalFullWidth2" => "\u{ff11}, \u{ff12}, \u{ff13}, ...",
        _ => "1",
    }
}

/// `text` as the content of a paragraph or span: a run of spaces is a space and `text:s` for the rest (all of them at the start), tabs and line breaks are their elements, the characters XML cannot hold are left out.
fn text_xml(text: &str, out: &mut String) {
    let mut spaces = 0usize;
    let mut at_start = true;
    let flush = |spaces: &mut usize, at_start: bool, out: &mut String| {
        if *spaces > 0 {
            let rest = if at_start {
                *spaces
            } else {
                out.push(' ');
                *spaces - 1
            };
            match rest {
                0 => {}
                1 => out.push_str("<text:s/>"),
                n => {
                    let _ = write!(out, r#"<text:s text:c="{n}"/>"#);
                }
            }
            *spaces = 0;
        }
    };
    for c in text.chars() {
        if c == ' ' {
            spaces += 1;
            continue;
        }
        flush(&mut spaces, at_start, out);
        match c {
            '\t' => out.push_str("<text:tab/>"),
            '\n' => out.push_str("<text:line-break/>"),
            c if (c as u32) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => continue,
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
        at_start = false;
    }
    flush(&mut spaces, at_start, out);
}

/// A tab stop (`None`: the stop at `position` that a style has is cleared). ODF's kinds and leaders are fewer than Word's: the kind and the leader exactly are in `ibis:tab` and `ibis:leader`.
fn tab_stop_xml(position: i64, stop: Option<&TabStop>, out: &mut String) {
    let Some(t) = stop else {
        let _ = write!(out, r#"<style:tab-stop style:position="{}" ibis:tab="clear"/>"#, mm(position));
        return;
    };
    let kind = match t.align {
        TabAlign::Left | TabAlign::Num => "left",
        TabAlign::Center => "center",
        TabAlign::Right => "right",
        TabAlign::Decimal | TabAlign::Bar => "char",
    };
    let leader = match t.leader {
        TabLeader::None => "",
        TabLeader::Dot => r#" style:leader-style="dotted" style:leader-text=".""#,
        TabLeader::Hyphen => r#" style:leader-style="solid" style:leader-text="-""#,
        TabLeader::Underscore | TabLeader::Heavy => r#" style:leader-style="solid" style:leader-text="_""#,
        TabLeader::MiddleDot => r#" style:leader-style="solid" style:leader-text="·""#,
    };
    let ch = if kind == "char" { r#" style:char=".""# } else { "" };
    let exact_kind = if matches!(t.align, TabAlign::Bar | TabAlign::Num) { format!(r#" ibis:tab="{}""#, t.align.xml_name()) } else { String::new() };
    let exact_leader = t.leader.xml_name().filter(|_| matches!(t.leader, TabLeader::Heavy | TabLeader::MiddleDot)).map(|n| format!(r#" ibis:leader="{n}""#)).unwrap_or_default();
    let _ = write!(out, r#"<style:tab-stop style:position="{}" style:type="{kind}"{leader}{ch}{exact_kind}{exact_leader}/>"#, mm(position));
}

fn border_value(b: &FlowBorder) -> String {
    let style = match b.style {
        BorderStyle::Dotted => "dotted",
        BorderStyle::Dashed | BorderStyle::DashSmallGap | BorderStyle::DotDash | BorderStyle::DotDotDash | BorderStyle::DashDotStroked => "dashed",
        BorderStyle::Double => "double",
        _ => "solid",
    };
    let width = if b.width == 0 { 6350 } else { b.width };
    format!("{} {style} {}", pt(width), hex(b.color))
}

/// What a run's formatting has beyond ODF's plain text properties, whether the run says it (`RunFormat`, each `Some` when said) or has it (`FlowRunStyle`, the ones that are not the default):
/// the underline's kind and colour, the outline, shadow, relief, raise, patterned shading, fitted width, emphasis marks, two lines in one, horizontal in vertical text, proofing, languages, OpenType
/// features and border. ODF's names where it has them, `ibis:` (decision D1) for what it has not or says only in part.
#[derive(Default)]
struct RunExtras<'a> {
    underline: Option<(bool, UnderlineStyle)>,
    underline_color: Option<Option<ibis_doc_model::Rgb>>,
    spec_vanish: Option<bool>,
    web_hidden: Option<bool>,
    outline: Option<bool>,
    shadow: Option<bool>,
    emboss: Option<bool>,
    imprint: Option<bool>,
    raise: Option<i32>,
    shd_pattern: Option<Option<(ShadingPattern, ibis_doc_model::Rgb)>>,
    fit_text: Option<Option<(u32, u32)>>,
    emphasis: Option<EmphasisMark>,
    combine: Option<Option<Combine>>,
    tate_chu_yoko: Option<(bool, bool)>,
    no_proof: Option<bool>,
    lang: [Option<&'a str>; 3],
    ligatures: Option<Ligatures>,
    num_form: Option<NumberForm>,
    num_spacing: Option<NumberSpacing>,
    contextual_alternates: Option<bool>,
    border: Option<Option<&'a FlowBorder>>,
    effects: Option<&'a TextEffects>,
}

impl<'a> RunExtras<'a> {
    fn of_format(r: &'a ibis_doc_model::RunFormat) -> Self {
        RunExtras {
            underline: r.underline.map(|u| (u, r.underline_style.unwrap_or_default())),
            underline_color: r.underline_color,
            spec_vanish: r.spec_vanish,
            web_hidden: r.web_hidden,
            outline: r.outline,
            shadow: r.shadow,
            emboss: r.emboss,
            imprint: r.imprint,
            raise: r.raise,
            shd_pattern: r.shd_pattern,
            fit_text: r.fit_text,
            emphasis: r.emphasis,
            combine: r.combine,
            tate_chu_yoko: r.tate_chu_yoko.map(|t| (t, r.tate_chu_yoko_fit.unwrap_or(false))),
            no_proof: r.no_proof,
            lang: [r.lang.as_deref(), r.lang_east_asia.as_deref(), r.lang_bidi.as_deref()],
            ligatures: r.ligatures,
            num_form: r.num_form,
            num_spacing: r.num_spacing,
            contextual_alternates: r.contextual_alternates,
            border: r.border.as_ref().map(Option::as_ref),
            effects: r.effects.as_ref().and_then(|e| e.as_deref()),
        }
    }

    fn of_style(s: &'a FlowRunStyle) -> Self {
        let on = |b: bool| b.then_some(true);
        RunExtras {
            underline: s.underline.then_some((true, s.underline_style)),
            underline_color: s.underline.then_some(s.underline_color),
            spec_vanish: on(s.spec_vanish),
            web_hidden: on(s.web_hidden),
            outline: on(s.outline),
            shadow: on(s.shadow),
            emboss: on(s.emboss),
            imprint: on(s.imprint),
            raise: (s.raise != 0).then_some(s.raise),
            shd_pattern: s.shd_pattern.map(Some),
            fit_text: s.fit_text.map(Some),
            emphasis: (s.emphasis != EmphasisMark::None).then_some(s.emphasis),
            combine: s.combine.map(Some),
            tate_chu_yoko: s.tate_chu_yoko.then_some((true, s.tate_chu_yoko_fit)),
            no_proof: None,
            lang: [None; 3],
            ligatures: (s.ligatures != Ligatures::default()).then_some(s.ligatures),
            num_form: (s.num_form != NumberForm::default()).then_some(s.num_form),
            num_spacing: (s.num_spacing != NumberSpacing::default()).then_some(s.num_spacing),
            contextual_alternates: on(s.contextual_alternates),
            border: s.border.as_ref().map(Some),
            effects: s.effects.as_deref(),
        }
    }

    fn write(&self, p: &mut String) {
        let tf = |b: bool| if b { "true" } else { "false" };
        match self.underline {
            Some((true, u)) => {
                let (style, kind, width) = match u {
                    UnderlineStyle::Double => ("solid", "double", "auto"),
                    UnderlineStyle::Thick => ("solid", "single", "bold"),
                    UnderlineStyle::Dotted => ("dotted", "single", "auto"),
                    UnderlineStyle::DottedHeavy => ("dotted", "single", "bold"),
                    UnderlineStyle::Dash => ("dash", "single", "auto"),
                    UnderlineStyle::DashedHeavy => ("dash", "single", "bold"),
                    UnderlineStyle::DashLong => ("long-dash", "single", "auto"),
                    UnderlineStyle::DashLongHeavy => ("long-dash", "single", "bold"),
                    UnderlineStyle::DotDash => ("dot-dash", "single", "auto"),
                    UnderlineStyle::DashDotHeavy => ("dot-dash", "single", "bold"),
                    UnderlineStyle::DotDotDash => ("dot-dot-dash", "single", "auto"),
                    UnderlineStyle::DashDotDotHeavy => ("dot-dot-dash", "single", "bold"),
                    UnderlineStyle::Wave => ("wave", "single", "auto"),
                    UnderlineStyle::WavyHeavy => ("wave", "single", "bold"),
                    UnderlineStyle::WavyDouble => ("wave", "double", "auto"),
                    _ => ("solid", "single", "auto"),
                };
                let _ = write!(p, r#" style:text-underline-style="{style}" style:text-underline-type="{kind}" style:text-underline-width="{width}""#);
                if u == UnderlineStyle::Words {
                    p.push_str(r#" style:text-underline-mode="skip-white-space""#);
                }
                if u != UnderlineStyle::Single {
                    let _ = write!(p, r#" ibis:underline="{}""#, u.name());
                }
                match self.underline_color {
                    Some(Some(c)) => {
                        let _ = write!(p, r#" style:text-underline-color="{}""#, hex(c));
                    }
                    _ => p.push_str(r#" style:text-underline-color="font-color""#),
                }
            }
            Some((false, _)) => p.push_str(r#" style:text-underline-style="none""#),
            None => {}
        }
        if let Some(b) = self.spec_vanish {
            let _ = write!(p, r#" ibis:spec-vanish="{}""#, tf(b));
        }
        if let Some(b) = self.web_hidden {
            let _ = write!(p, r#" ibis:web-hidden="{}""#, tf(b));
        }
        if let Some(b) = self.outline {
            let _ = write!(p, r#" style:text-outline="{}""#, tf(b));
        }
        if let Some(b) = self.shadow {
            p.push_str(if b { r#" fo:text-shadow="1pt 1pt""# } else { r#" fo:text-shadow="none""# });
        }
        match (self.emboss, self.imprint) {
            (Some(true), _) => p.push_str(r#" style:font-relief="embossed""#),
            (_, Some(true)) => p.push_str(r#" style:font-relief="engraved""#),
            (Some(false), _) | (_, Some(false)) => p.push_str(r#" style:font-relief="none""#),
            _ => {}
        }
        if let Some(r) = self.raise {
            let _ = write!(p, r#" ibis:raise="{r}""#);
        }
        if let Some(Some((pattern, color))) = self.shd_pattern {
            let _ = write!(p, r#" ibis:shd-pattern="{} {}""#, pattern.ooxml(), hex(color).trim_start_matches('#'));
        }
        if let Some(Some((width, id))) = self.fit_text {
            let _ = write!(p, r#" ibis:fit-text="{width} {id}""#);
        }
        if let Some(e) = self.emphasis {
            let v = match e {
                EmphasisMark::None => "none",
                EmphasisMark::Dot => "dot above",
                EmphasisMark::Comma => "accent above",
                EmphasisMark::Circle => "circle above",
                EmphasisMark::UnderDot => "dot below",
            };
            let _ = write!(p, r#" style:text-emphasize="{v}""#);
        }
        if let Some(Some(c)) = self.combine {
            p.push_str(r#" style:text-combine="lines""#);
            if let Some((open, close)) = c.brackets() {
                let _ = write!(p, r#" style:text-combine-start-char="{}" style:text-combine-end-char="{}""#, xml_escape(&open.to_string()), xml_escape(&close.to_string()));
            }
        }
        if let Some((on, fit)) = self.tate_chu_yoko {
            let _ = write!(p, r#" ibis:tate-chu-yoko="{}{}""#, tf(on), if fit { " fit" } else { "" });
        }
        if let Some(b) = self.no_proof {
            let _ = write!(p, r#" ibis:no-proof="{}""#, tf(b));
        }
        for (tag, suffix) in self.lang.iter().zip(["", "-asian", "-complex"]) {
            let Some(tag) = tag.filter(|t| !t.is_empty()) else { continue };
            let (lang, country) = tag.split_once('-').unwrap_or((tag, ""));
            let (lang_attr, country_attr) = if suffix.is_empty() { ("fo:language", "fo:country") } else if suffix == "-asian" { ("style:language-asian", "style:country-asian") } else { ("style:language-complex", "style:country-complex") };
            let _ = write!(p, r#" {lang_attr}="{}" style:rfc-language-tag{suffix}="{}""#, xml_escape(lang), xml_escape(tag));
            if !country.is_empty() && !country.contains('-') {
                let _ = write!(p, r#" {country_attr}="{}""#, xml_escape(country));
            }
        }
        if let Some(l) = self.ligatures {
            let _ = write!(p, r#" ibis:ligatures="{}""#, l.to_ooxml());
        }
        if let Some(n) = self.num_form {
            let _ = write!(p, r#" ibis:num-form="{}""#, n.to_ooxml());
        }
        if let Some(n) = self.num_spacing {
            let _ = write!(p, r#" ibis:num-spacing="{}""#, n.to_ooxml());
        }
        if let Some(b) = self.contextual_alternates {
            let _ = write!(p, r#" ibis:contextual-alternates="{}""#, tf(b));
        }
        match self.border {
            Some(Some(b)) => borders_attrs(p, &[Some(b.clone()), None, None, None], BordersOf::Paragraph),
            Some(None) => p.push_str(r#" fo:border="none""#),
            None => {}
        }
        if let Some(e) = self.effects.map(text_effects_value).filter(|v| !v.is_empty()) {
            let _ = write!(p, r#" ibis:text-effects="{e}""#);
        }
    }
}

/// What a picture's look has that ODF's frame does not say (decision D1): its turn and flips, crop, colour effects, geometry, outline and effects as the DrawingML a `.docx`
/// has them in (`ibis:look-xfrm`, `-src-rect`, `-blip`, `-sp-pr`: `ibis_formats::save::docx::picture_look_xml`), whether it is decorative, the file an `INCLUDEPICTURE` field
/// names (`ibis:linked-file`) and the room its effects take around it (`ibis:effect-extent`, EMU: left, top, right, bottom).
fn picture_look_attrs(look: &ibis_doc_model::PictureLook) -> String {
    // The turn, flips, crop, colour effects, geometry, outline and effects are in the DrawingML.
    let ibis_doc_model::PictureLook { rotation: _, flip_h: _, flip_v: _, crop: _, stroke: _, luminance: _, duotone: _, soft_edge: _, reflection: _, clear: _, effects: _, geometry: _, decorative, linked_file, effect_extent, .. } = look;
    let mut out = String::new();
    if let Ok(xml) = ibis_formats::save::docx::picture_look_xml(look) {
        let plain = look.geometry.is_none() && look.stroke.is_none() && look.shadow.is_none() && look.reflection.is_none() && look.soft_edge.is_none();
        for (name, v) in [("look-xfrm", xml.xfrm_attrs.trim()), ("look-src-rect", &xml.src_rect), ("look-blip", &xml.blip), ("look-sp-pr", if plain { "" } else { &xml.sp_pr })] {
            if !v.is_empty() {
                let _ = write!(out, r#" ibis:{name}="{}""#, xml_escape(v));
            }
        }
    }
    if *decorative {
        out.push_str(r#" ibis:decorative="true""#);
    }
    if !look.name.is_empty() {
        let _ = write!(out, r#" ibis:picture-name="{}""#, xml_escape(&look.name));
    }
    if let Some(f) = linked_file {
        let _ = write!(out, r#" ibis:linked-file="{}""#, xml_escape(f));
    }
    if *effect_extent != [0; 4] {
        let [l, t, r, b] = effect_extent;
        let _ = write!(out, r#" ibis:effect-extent="{l} {t} {r} {b}""#);
    }
    out
}

/// What a content control says of itself (`w:alias`, `w:tag`, `w:lock`), on the span of the control (decision D1): `ibis:control-title`, `ibis:control-tag`
/// and `ibis:control-lock` (Word's name of the lock).
fn control_attrs(run: &FlowRun) -> String {
    let Some(info) = run.control.as_deref() else { return String::new() };
    let ControlInfo { title, tag, lock, multi_line, binding: _ } = info;
    let mut out = String::new();
    if !title.is_empty() {
        let _ = write!(out, r#" ibis:control-title="{}""#, xml_escape(title));
    }
    if !tag.is_empty() {
        let _ = write!(out, r#" ibis:control-tag="{}""#, xml_escape(tag));
    }
    if let Some(name) = lock.name() {
        let _ = write!(out, r#" ibis:control-lock="{name}""#);
    }
    if *multi_line {
        out.push_str(r#" ibis:control-multi-line="true""#);
    }
    out
}

/// A run's Word 2010 text effects (`w14:`; ODF has no names for them) as `ibis:text-effects` (decision D1): items split by `;`, each a name and its numbers
/// (lengths in EMU, angles in 60 000ths of a degree, opacities 0 to 255, colours as six hex digits, gradients' stops as `position:colour`).
fn text_effects_value(e: &TextEffects) -> String {
    let c = |rgb: ibis_doc_model::Rgb| format!("{:06X}", rgb.0 & 0xff_ffff);
    let stops = |(list, angle): &(Vec<(u32, ibis_doc_model::Rgb)>, i32)| {
        let mut v = angle.to_string();
        for (pos, rgb) in list {
            let _ = write!(v, " {pos}:{}", c(*rgb));
        }
        v
    };
    let TextEffects { outline, glow, shadow, gradient, gradient_path, solid_fill, no_fill, outline_dash, outline_gradient, reflection, bevel } = e;
    let mut out: Vec<String> = Vec::new();
    if let Some((width, rgb)) = outline {
        out.push(format!("outline {width} {}", c(*rgb)));
    }
    if let Some(dash) = outline_dash {
        out.push(format!("outline-dash {}", dash.name()));
    }
    if let Some(g) = outline_gradient {
        out.push(format!("outline-gradient {}", stops(g)));
    }
    if let Some((radius, rgb, alpha)) = glow {
        out.push(format!("glow {radius} {} {alpha}", c(*rgb)));
    }
    if let Some(TextShadow { blur, distance, direction, color, alpha, sx, sy, kx, ky, align }) = shadow {
        out.push(format!("shadow {blur} {distance} {direction} {} {alpha} {sx} {sy} {kx} {ky} {}", c(*color), align.name()));
    }
    if let Some(g) = gradient {
        out.push(format!("gradient {}", stops(g)));
    }
    if *gradient_path {
        out.push("gradient-path".into());
    }
    if let Some((rgb, alpha)) = solid_fill {
        out.push(format!("solid-fill {} {alpha}", c(*rgb)));
    }
    if *no_fill {
        out.push("no-fill".into());
    }
    if let Some(r) = reflection {
        out.push(format!(
            "reflection {} {} {} {} {} {} {} {} {} {} {} {} {}",
            r.blur, r.start_alpha, r.end_alpha, r.start_pos, r.end_pos, r.distance, r.direction, r.fade_direction, r.sx, r.sy, r.kx, r.ky, r.align.name()
        ));
    }
    if let Some(b) = bevel {
        out.push(format!("bevel {} {} {}", b.preset.as_str(), b.width, b.height));
    }
    out.join("; ")
}

/// The border attributes of a paragraph, a cell or a page: `[top, right, bottom, left]`. ODF's `fo:border` has four kinds of line; the line exactly is in `ibis:w-border-<side>` (decision D1):
/// the `ST_Border` name (an art border's name for a picture border), the width in eighths of a point (an art border of a page: in points, as `w:pgBorders` has it), the distance in points and the colour.
/// Whose borders `borders_attrs` writes: a page's art border has its width in points, and a cell's padding is its margins (its borders' distance is in `ibis:w-border-<side>` alone).
#[derive(Clone, Copy, PartialEq, Eq)]
enum BordersOf {
    Paragraph,
    Cell,
    Page,
}

fn borders_attrs(a: &mut String, borders: &[Option<FlowBorder>; 4], of: BordersOf) {
    let page = of == BordersOf::Page;
    for (i, name) in ["top", "right", "bottom", "left"].iter().enumerate() {
        if let Some(b) = &borders[i] {
            let _ = write!(a, r#" fo:border-{name}="{}""#, border_value(b));
            if b.space != 0 && of != BordersOf::Cell {
                let _ = write!(a, r#" fo:padding-{name}="{}""#, pt(b.space));
            }
            let (val, sz) = match b.art {
                Some(art) if page => (art.as_str(), b.width / 12_700),
                Some(art) => (art.as_str(), b.width * 8 / 12_700),
                None => (b.style.ooxml(), b.width * 8 / 12_700),
            };
            let _ = write!(a, r#" ibis:w-border-{name}="{val} {sz} {} {}""#, b.space / 12_700, hex(b.color).trim_start_matches('#'));
        }
    }
}

/// The line between paragraphs with the same borders (`w:pBdr/w:between`, #400): ODF 1.3 has none (its `style:join-border` joins the
/// borders of such paragraphs into one box, with no line between them), so it is kept in `ibis:w-border-between`, as `ibis:w-border-<side>`.
fn between_attr(a: &mut String, between: Option<&FlowBorder>) {
    let Some(b) = between else { return };
    let val = b.art.map_or(b.style.ooxml(), |art| art.as_str());
    let _ = write!(a, r#" ibis:w-border-between="{val} {} {} {}""#, b.width * 8 / 12_700, b.space / 12_700, hex(b.color).trim_start_matches('#'));
}

fn picture_extension(format: MediaFormat) -> Option<(&'static str, &'static str)> {
    Some(match format {
        MediaFormat::Png => ("png", "image/png"),
        MediaFormat::Jpeg => ("jpg", "image/jpeg"),
        MediaFormat::Gif => ("gif", "image/gif"),
        MediaFormat::Bmp => ("bmp", "image/bmp"),
        MediaFormat::Tiff => ("tif", "image/tiff"),
        MediaFormat::Webp => ("webp", "image/webp"),
        MediaFormat::Svg => ("svg", "image/svg+xml"),
        _ => return None,
    })
}

/// The attributes of the `w:framePr` of what a paragraph specifies: its drop cap, or its frame (`ibis:frame-pr`, decision D1: ODF has no frame that a paragraph is, and `style:drop-cap` does not say where the cap goes).
fn frame_pr(f: &ibis_doc_model::ParaFormat) -> Option<String> {
    use ibis_doc_model::{DropCapLocation, FrameHeightRule, FrameWrap, TableAlign, TableAnchor};
    let tw = |e: i64| e / 635;
    if let Some(Some(d)) = f.drop_cap {
        let loc = match d.location {
            DropCapLocation::Margin => "margin",
            _ => "drop",
        };
        return Some(format!("w:dropCap={loc} w:lines={} w:hSpace={}", d.lines, tw(d.space)));
    }
    let anchor = |a: TableAnchor| match a {
        TableAnchor::Margin => "margin",
        TableAnchor::Page => "page",
        TableAnchor::Text => "text",
    };
    let spec = |a: Option<TableAlign>| match a {
        None => None,
        Some(TableAlign::Start) => Some("left"),
        Some(TableAlign::Center) => Some("center"),
        Some(TableAlign::End) => Some("right"),
        Some(TableAlign::Inside) => Some("inside"),
        Some(TableAlign::Outside) => Some("outside"),
        Some(TableAlign::Inline) => Some("inline"),
    };
    let resolved = f.frame_patch.and_then(|p| p.resolve()).or(f.frame);
    match &resolved {
        Some(fr) => {
            let mut a = format!("w:w={} w:hAnchor={} w:vAnchor={} w:x={} w:y={} w:hSpace={} w:vSpace={}", tw(fr.width), anchor(fr.float.horz_anchor), anchor(fr.float.vert_anchor), tw(fr.float.x), tw(fr.float.y), tw(fr.float.distance[0]), tw(fr.float.distance[2]));
            if let Some(x) = spec(fr.float.x_align) {
                a.push_str(&format!(" w:xAlign={x}"));
            }
            if let Some(y) = spec(fr.float.y_align) {
                // `w:yAlign` has top and bottom where the horizontal one has left and right.
                let y = match y {
                    "left" => "top",
                    "right" => "bottom",
                    o => o,
                };
                a.push_str(&format!(" w:yAlign={y}"));
            }
            a.push_str(match fr.wrap {
                FrameWrap::Around => " w:wrap=around",
                FrameWrap::NotBeside => " w:wrap=notBeside",
                FrameWrap::None => " w:wrap=none",
            });
            if fr.height > 0 {
                a.push_str(&format!(" w:h={}", tw(fr.height)));
            }
            a.push_str(match fr.height_rule {
                FrameHeightRule::Auto => " w:hRule=auto",
                FrameHeightRule::AtLeast => " w:hRule=atLeast",
                FrameHeightRule::Exact => " w:hRule=exact",
            });
            Some(a)
        }
        None if f.framed == Some(true) => Some(String::from("w:framed=true")),
        None => None,
    }
}

/// The flags of a document that ODF has no name for (decision D1), each as an item of the set `ibisOffice` of settings.xml and what the reader makes of it (the element of the .docx settings, as `ibis_formats` reads it).
pub(crate) const IBIS_FLAGS: &[(&str, fn(&FlowDocument) -> bool, &str)] = &[
    ("BalanceSingleDoubleByteWidth", |d| d.balance_single_double_byte_width, "w:balanceSingleByteDoubleByteWidth"),
    ("UlTrailSpace", |d| d.ul_trail_space, "w:ulTrailSpace"),
    ("AdjustLineHeightInTable", |d| d.adjust_line_height_in_table, "w:adjustLineHeightInTable"),
    ("DoNotUseHtmlParagraphAutoSpacing", |d| d.do_not_use_html_paragraph_auto_spacing, "w:doNotUseHTMLParagraphAutoSpacing"),
    ("SplitPgBreakAndParaMark", |d| d.split_pg_break_and_para_mark, "w:splitPgBreakAndParaMark"),
    ("UseFeLayout", |d| d.use_fe_layout, "w:useFELayout"),
    ("DoNotExpandShiftReturn", |d| d.do_not_expand_shift_return, "w:doNotExpandShiftReturn"),
    ("StrictFirstAndLastChars", |d| d.strict_first_and_last_chars, "w:strictFirstAndLastChars"),
    ("DoNotCompressImages", |d| d.do_not_compress_images, "w:doNotAutoCompressPictures"),
    ("DiscardImageEditingData", |d| d.discard_image_editing_data, "w14:discardImageEditingData"),
    ("UpdateFields", |d| d.update_fields, "w:updateFields"),
    ("ReadOnlyRecommended", |d| d.read_only_recommended, "w:readOnlyRecommended"),
    ("EmbedTrueTypeFonts", |d| d.embed_true_type_fonts, "w:embedTrueTypeFonts"),
    ("EmbedSystemFonts", |d| d.embed_system_fonts, "w:embedSystemFonts"),
    ("SaveSubsetFonts", |d| d.save_subset_fonts, "w:saveSubsetFonts"),
    ("CompressPunctuation", |d| d.compress_punctuation, "characterSpacingControl:compressPunctuation"),
    ("CompressKana", |d| d.compress_kana, "characterSpacingControl:compressPunctuationAndJapaneseKana"),
    // The pages in print (複数ページ): facing pages, a booklet, or two on a sheet.
    ("MirrorMargins", |d| d.page.mirror_margins || d.page.multiple_pages == ibis_doc_model::MultiplePages::MirrorMargins, "w:mirrorMargins"),
    ("BookFoldPrinting", |d| d.page.multiple_pages == ibis_doc_model::MultiplePages::BookFold, "w:bookFoldPrinting"),
    ("BookFoldRevPrinting", |d| d.page.multiple_pages == ibis_doc_model::MultiplePages::ReverseBookFold, "w:bookFoldRevPrinting"),
    ("PrintTwoOnOne", |d| d.page.multiple_pages == ibis_doc_model::MultiplePages::TwoOnOne, "w:printTwoOnOne"),
    ("LinkStyles", |d| d.link_styles, "w:linkStyles"),
    ("DoNotShadeFormData", |d| d.do_not_shade_form_data, "w:doNotShadeFormData"),
    ("WpJustification", |d| d.wp_justification, "w:wpJustification"),
    ("DoNotDisplayPageBoundaries", |d| d.do_not_display_page_boundaries, "w:doNotDisplayPageBoundaries"),
];

/// What `export` leaves out of a document, as the keys of the words that name each (`docx.odt-unkept.<key>`): nothing of the text, the formatting of runs and paragraphs, the page, the headers and footers, the
/// notes, the comments, the tables, the pictures, the shapes, the controls and the tracked formatting changes (`pPrChange`, `tblPrChange`, `sectPrChange`); still out: shapes of a kind the .odt has no drawing for (`shapes`),
/// and the lines an Ichitaro document draws inside a table's rows (`row-lines`). A table style
/// (its parts, the table's options and bands) is written since K0135 E1 (`ibis:table-part`, `ibis:table-style`).
/// Each key pushed here has its words in every language (`docx.odt-unkept.<key>` of `i18n/*/docx.tsv`), and no other key of that name is there (`e5_the_odt_loss_notice_is_only_for_what_is_really_left`).
pub fn unkept(doc: &FlowDocument) -> Vec<&'static str> {
    // limit-ok: the nesting of a table in a table is at most ibis_doc_model::MAX_TABLE_NESTING (every reader refuses more)
    fn walk(blocks: &[Block], shapes: &mut bool) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    for r in &p.runs {
                        match &r.kind {
                            FlowRunKind::Shape(s) if !matches!(s.kind, ibis_doc_model::ShapeKind::Picture(_) | ibis_doc_model::ShapeKind::TextBox(_) | ibis_doc_model::ShapeKind::Auto(_) | ibis_doc_model::ShapeKind::Line(_) | ibis_doc_model::ShapeKind::Chart(_) | ibis_doc_model::ShapeKind::Placeholder(ibis_doc_model::Placeholder::Diagram)) => *shapes = true,
                            _ => {}
                        }
                    }
                }
                Block::Table(t) => {
                    for c in t.rows.iter().flat_map(|r| &r.cells) {
                        walk(&c.blocks, shapes);
                    }
                }
            }
        }
    }
    let mut shapes = false;
    for blocks in [&doc.body, &doc.header, &doc.footer, &doc.header_first, &doc.footer_first, &doc.header_even, &doc.footer_even] {
        walk(blocks, &mut shapes);
    }
    // The lines an Ichitaro document (or a PlantUML table) draws inside a table's rows (`FlowRow.lines`) are not written: a .docx keeps them nowhere either, and kept in the .odt
    // alone they would go on the way .odt → .docx → .odt, each format keeping them differently. To keep them, the .docx and the .odt are to take them together (one private element of both).
    fn row_lines(blocks: &[Block]) -> bool {
        // limit-ok: the nesting of a table in a table is at most ibis_doc_model::MAX_TABLE_NESTING (every reader refuses more)
        blocks.iter().any(|b| match b {
            Block::Paragraph(_) => false,
            Block::Table(t) => t.rows.iter().any(|r| !r.lines.is_empty() || r.cells.iter().any(|c| row_lines(&c.blocks))),
        })
    }
    let mut out = Vec::new();
    if shapes {
        out.push("shapes");
    }
    if [&doc.body, &doc.header, &doc.footer, &doc.header_first, &doc.footer_first, &doc.header_even, &doc.footer_even].into_iter().any(|b| row_lines(b)) {
        out.push("row-lines");
    }
    out
}

/// The page layout and the master page of a section: `page` with the parts of its headers and footers (header, footer, first-page and even-page ones, in the order of `PartKind`).
/// The page numbers of a section: their format (`w:pgNumType/@w:fmt`) and the chapter number in them (`@w:chapStyle`, `@w:chapSep`).
struct PageNumbers<'a> {
    format: Option<&'a str>,
    chapter: Option<&'a (u32, String)>,
}

#[allow(clippy::too_many_arguments)]
/// What Word draws behind the text of every page from the headers: the watermark and the 原稿用紙 (K0135 T21, T22).
#[derive(Clone, Copy, Default)]
struct Behind<'a> {
    watermark: Option<&'a ibis_doc_model::Watermark>,
    genko: Option<&'a ibis_doc_model::GenkoPaper>,
}

/// The drawings of `behind` for a page of `page`, anchored to a paragraph of a header and placed on the page, in ODF's own elements as LibreOffice writes them:
/// the watermark a Fontwork shape (`draw:custom-shape` of `draw:type="fontwork-plain-text"`, named `PowerPlusWaterMarkObject` as Word and LibreOffice name it) in the
/// background, the 原稿用紙 a group (`draw:g`, named as Word names its drawing, `Genko:<paper>:<chars>:<lines>:<L|P>:<style>::`) of its squares and lines.
fn behind_xml(w: &mut Writer2, page: &PageSetup, page_color: Option<ibis_doc_model::Rgb>, behind: Behind) -> String {
    let mut out = String::new();
    let left = page.left + if page.gutter_at_top { 0 } else { page.gutter };
    let top = page.top + if page.gutter_at_top { page.gutter } else { 0 };
    let (area_w, area_h) = ((page.size.width - left - page.right).max(1), (page.size.height - top - page.bottom).max(1));
    if let Some(wm) = behind.watermark {
        let (wpt, hpt) = wm.size_in(area_w as f32 / 12_700.0, area_h as f32 / 12_700.0);
        let (cx, cy) = ((wpt as f64 * EMU_PER_PT).round() as i64, (hpt as f64 * EMU_PER_PT).round() as i64);
        let opacity = if wm.semitransparent { r#" draw:opacity="50%""# } else { "" };
        let graphic = w.styles.get(
            "graphic",
            "gr",
            None,
            "",
            &format!(r#"<style:graphic-properties draw:stroke="none" draw:fill="solid" draw:fill-color="{}"{opacity} style:wrap="run-through" style:run-through="background" style:horizontal-pos="from-left" style:horizontal-rel="page" style:vertical-pos="from-top" style:vertical-rel="page"/>"#, hex(wm.color)),
        );
        let font = w.font(&wm.font);
        let text_style = w.styles.get("paragraph", "P", None, "", &format!(r#"<style:paragraph-properties fo:text-align="center"/><style:text-properties style:font-name="{font}" fo:font-family="{font}" style:font-name-asian="{font}" style:font-name-complex="{font}"/>"#));
        // Centred on the text area, turned about its centre (ODF turns about the corner, counterclockwise, then moves; Word's rotation is clockwise).
        let (mx, my) = (left as f64 + area_w as f64 / 2.0, top as f64 + area_h as f64 / 2.0);
        let (hw, hh) = (cx as f64 / 2.0, cy as f64 / 2.0);
        let place = if wm.rotation.rem_euclid(360) == 0 {
            format!(r#" svg:x="{}" svg:y="{}""#, mm((mx - hw).round() as i64), mm((my - hh).round() as i64))
        } else {
            let angle = -(f64::from(wm.rotation.rem_euclid(360))).to_radians();
            let (cos, sin) = (angle.cos(), angle.sin());
            let (tx, ty) = (mx - (hw * cos + hh * sin), my - (-hw * sin + hh * cos));
            format!(r#" draw:transform="rotate ({angle:.6}) translate ({} {})""#, mm(tx.round() as i64), mm(ty.round() as i64))
        };
        // Word's 自動 size (none given) is the size for this page, as Word writes it into a .docx too (its reader then has that size).
        let size = match wm.size {
            Some((sw, sh)) => format!(r#" svg:width="{}pt" svg:height="{}pt""#, trim(sw as f64 / 100.0, 2), trim(sh as f64 / 100.0, 2)),
            None => format!(r#" svg:width="{}" svg:height="{}""#, mm(cx), mm(cy)),
        };
        let _ = write!(
            out,
            r#"<draw:custom-shape text:anchor-type="paragraph" draw:z-index="0" draw:name="PowerPlusWaterMarkObject" draw:style-name="{graphic}" draw:text-style-name="{text_style}"{size}{place}><text:p text:style-name="{text_style}">{}</text:p><draw:enhanced-geometry svg:viewBox="0 0 21600 21600" draw:text-areas="0 0 21600 21600" draw:text-path="true" draw:text-path-mode="shape" draw:text-path-scale="shape" draw:text-path-same-letter-heights="false" draw:type="fontwork-plain-text" draw:enhanced-path="M 0 0 L 21600 0 N M 0 21600 L 21600 21600 N"/></draw:custom-shape>"#,
            xml_escape(&wm.text)
        );
    }
    if let Some(g) = behind.genko {
        let vertical = page.direction == CellDirection::TbRl;
        let group = w.styles.get("graphic", "gr", None, "", r#"<style:graphic-properties style:wrap="run-through" style:run-through="foreground" style:horizontal-pos="from-left" style:horizontal-rel="page" style:vertical-pos="from-top" style:vertical-rel="page"/>"#);
        let gap_color = hex(page_color.unwrap_or(ibis_doc_model::Rgb::WHITE));
        let line = |w: &mut Writer2, thick: bool, fill_gap: bool| {
            let fill = if fill_gap { format!(r#" draw:fill="solid" draw:fill-color="{gap_color}""#) } else { r#" draw:fill="none""#.to_string() };
            w.styles.get("graphic", "gr", None, "", &format!(r#"<style:graphic-properties draw:stroke="solid" svg:stroke-width="{}" svg:stroke-color="{}"{fill}/>"#, pt(if thick { 12_700 } else { 6_350 }), hex(g.color)))
        };
        let _ = write!(out, r#"<draw:g text:anchor-type="paragraph" draw:z-index="0" draw:name="{}" draw:style-name="{group}">"#, xml_escape(&g.name(vertical)));
        for part in g.parts(area_w, area_h, vertical) {
            match part {
                ibis_doc_model::GenkoPart::Rect { x, y, w: pw, h: ph, thick, fill_gap } => {
                    let style = line(w, thick, fill_gap);
                    let _ = write!(out, r#"<draw:rect draw:style-name="{style}" svg:x="{}" svg:y="{}" svg:width="{}" svg:height="{}"/>"#, mm(left + x), mm(top + y), mm(pw), mm(ph));
                }
                ibis_doc_model::GenkoPart::Line { x, y, w: pw, h: ph } => {
                    let style = line(w, false, false);
                    let _ = write!(out, r#"<draw:line draw:style-name="{style}" svg:x1="{}" svg:y1="{}" svg:x2="{}" svg:y2="{}"/>"#, mm(left + x), mm(top + y), mm(left + x + pw), mm(top + y + ph));
                }
            }
        }
        out.push_str("</draw:g>");
    }
    out
}

/// `inner` (a header's paragraphs) with `extra` at the start of its first paragraph; an empty header is one paragraph of it.
fn into_first_paragraph(inner: &str, extra: &str) -> String {
    if extra.is_empty() {
        return inner.to_string();
    }
    let at = [inner.find("<text:p"), inner.find("<text:h")].into_iter().flatten().min();
    let Some(at) = at else { return format!("<text:p>{extra}</text:p>{inner}") };
    let Some(end) = inner[at..].find('>').map(|e| at + e) else { return format!("<text:p>{extra}</text:p>{inner}") };
    let tag = if inner[at..].starts_with("<text:p") { "text:p" } else { "text:h" };
    if inner[..end].ends_with('/') {
        format!("{}>{extra}</{tag}>{}", &inner[..end - 1], &inner[end + 1..])
    } else {
        format!("{}{extra}{}", &inner[..=end], &inner[end + 1..])
    }
}

fn page_style(w: &mut Writer2, page: &PageSetup, numbers: PageNumbers, parts: [&[Block]; 6], title_page: bool, even_and_odd: bool, page_color: Option<ibis_doc_model::Rgb>, behind: Behind, layout_name: &str, master_name: &str) -> (String, String) {
    let mut master = String::new();
    let extra = behind_xml(w, page, page_color, behind);
    let part = |w: &mut Writer2, blocks: &[Block], tag: &str, out: &mut String| {
        let extra = if tag.starts_with("header") { extra.as_str() } else { "" };
        if blocks.is_empty() && extra.is_empty() {
            return;
        }
        let mut inner = String::new();
        w.blocks(blocks, &mut inner, false);
        let inner = into_first_paragraph(&inner, extra);
        let _ = write!(out, "<style:{tag}>{inner}</style:{tag}>");
    };
    let [header, footer, header_first, footer_first, header_even, footer_even] = parts;
    part(w, header, "header", &mut master);
    if even_and_odd {
        part(w, header_even, "header-left", &mut master);
    }
    if title_page {
        part(w, header_first, "header-first", &mut master);
    }
    part(w, footer, "footer", &mut master);
    if even_and_odd {
        part(w, footer_even, "footer-left", &mut master);
    }
    if title_page {
        part(w, footer_first, "footer-first", &mut master);
    }
    let has_header = !header.is_empty() || !extra.is_empty() || (even_and_odd && !header_even.is_empty()) || (title_page && !header_first.is_empty());
    let has_footer = !footer.is_empty() || (even_and_odd && !footer_even.is_empty()) || (title_page && !footer_first.is_empty());
    let layout = page_layout_body(page, numbers, has_header, has_footer, page_color, true, "");

    (
        format!(r#"<style:page-layout style:name="{layout_name}">{layout}</style:page-layout>"#),
        format!(r#"<style:master-page style:name="{master_name}" style:page-layout-name="{layout_name}">{master}</style:master-page>"#),
    )
}

/// Shared `<style:page-layout-properties>` (+ optional header/footer styles) serializer for both master page layouts and `<ibis:before-page>` page revisions.
fn page_layout_body(
    page: &ibis_doc_model::PageSetup,
    numbers: PageNumbers<'_>,
    has_header: bool,
    has_footer: bool,
    page_color: Option<ibis_doc_model::Rgb>,
    fold_gutter_into_left: bool,
    extra_attrs: &str,
) -> String {
    let pg = page;
    let (width, height) = (pg.size.width, pg.size.height);
    let orientation = if width > height { "landscape" } else { "portrait" };
    let top_margin = if has_header { pg.header.min(pg.top) } else { pg.top };
    let bottom_margin = if has_footer { pg.footer.min(pg.bottom) } else { pg.bottom };
    let left_margin = if fold_gutter_into_left { pg.left + if pg.gutter_at_top { 0 } else { pg.gutter } } else { pg.left };
    let mut layout = format!(
        r#"<style:page-layout-properties fo:page-width="{}" fo:page-height="{}" style:print-orientation="{orientation}" fo:margin-top="{}" fo:margin-bottom="{}" fo:margin-left="{}" fo:margin-right="{}"{extra_attrs}"#,
        mm(width),
        mm(height),
        mm(top_margin),
        mm(bottom_margin),
        mm(left_margin),
        mm(pg.right)
    );
    if let Some(c) = page_color {
        let _ = write!(layout, r#" fo:background-color="{}""#, hex(c));
    }
    if page.direction != CellDirection::LrTb {
        let mode = match page.direction {
            CellDirection::TbRl | CellDirection::TbRlV => "tb-rl",
            CellDirection::BtLr => "bt-lr",
            _ => "lr-tb",
        };
        let _ = write!(layout, r#" style:writing-mode="{mode}""#);
    }
    // The page's borders (ODF's lines, and each exactly with whether its distance is from the text), where the body sits on the page (`ibis:v-align`: ODF has no such property), and the page numbers'
    // format (ODF's, and Word's name exactly) and chapter number.
    borders_attrs(&mut layout, &page.borders, BordersOf::Page);
    if page.borders_from_text && page.borders.iter().any(Option::is_some) {
        layout.push_str(r#" ibis:page-borders-from="text""#);
    }
    if page.v_align != ibis_doc_model::PageVAlign::Top {
        let _ = write!(layout, r#" ibis:v-align="{}""#, page.v_align.ooxml());
    }
    if page.multiple_pages.is_mirrored() || page.mirror_margins {
        layout.push_str(r#" style:page-usage="mirrored""#);
    }
    if let Some(f) = numbers.format {
        let _ = write!(layout, r#" style:num-format="{}" ibis:page-number-format="{}""#, xml_escape(odf_num_format(f)), xml_escape(f));
    }
    if let Some((level, sep)) = numbers.chapter {
        let _ = write!(layout, r#" ibis:page-chapter="{level} {}""#, xml_escape(sep));
    }
    // The layout grid: ODF's own lines per page, and the grid exactly (`ibis:doc-grid`, the numbers of `w:docGrid`).
    if page.doc_grid_type != ibis_doc_model::DocGridType::Default
        && let Some(pitch) = page.line_pitch.filter(|p| *p > 0)
    {
        let text_height = (height - top_margin - bottom_margin).max(pitch);
        let mode = if page.doc_grid_type == ibis_doc_model::DocGridType::Lines { "line" } else { "both" };
        let _ = write!(layout, r#" style:layout-grid-mode="{mode}" style:layout-grid-lines="{}" style:layout-grid-base-height="{}""#, (text_height / pitch).max(1), mm(pitch));
        let raw_char_space = page.char_space.map(|e| (e * 4096 + 6350).div_euclid(12700)).unwrap_or(0);
        let _ = write!(layout, r#" ibis:doc-grid="{} {} {raw_char_space}""#, page.doc_grid_type.ooxml(), pitch / 635);
    }
    layout.push('>');
    let cols = &page.columns;
    if cols.count > 1 {
        let n = (cols.count as usize).min(PageColumns::MAX);
        let _ = write!(layout, r#"<style:columns fo:column-count="{n}" fo:column-gap="{}">"#, mm(cols.space));
        // Columns of the same width are the count and the gap alone (as the writers of ODF say them); only columns of widths of their own are listed.
        for i in 0..(if cols.widths.is_some() { n } else { 0 }) {
            // A column's relative width includes the space after it (`fo:end-indent`), the last has none.
            let (width, space) = match &cols.widths {
                Some(w) => (w[i].0, if i + 1 < n { w[i].1 } else { 0 }),
                None => (0, 0),
            };
            let _ = write!(layout, r#"<style:column style:rel-width="{}*" fo:start-indent="0mm" fo:end-indent="{}"/>"#, (width + space) / 635, mm(space));
        }
        if cols.separator {
            layout.push_str(r##"<style:column-sep style:style="solid" style:width="0.35mm" style:height="100%" style:color="#000000"/>"##);
        }
        layout.push_str("</style:columns>");
    }
    layout.push_str("</style:page-layout-properties>");
    if has_header {
        let _ = write!(layout, r#"<style:header-style><style:header-footer-properties fo:min-height="{}" fo:margin-bottom="0mm"/></style:header-style>"#, mm((pg.top - pg.header).max(0)));
    }
    if has_footer {
        let _ = write!(layout, r#"<style:footer-style><style:header-footer-properties fo:min-height="{}" fo:margin-top="0mm"/></style:footer-style>"#, mm((pg.bottom - pg.footer).max(0)));
    }
    layout
}

pub fn export(doc: &FlowDocument, media: &[Media]) -> Result<Vec<u8>, Error> {
    let mut shapes_host = ibis_doc_model::Presentation::empty(ibis_doc_model::EmuSize::new(0, 0));
    shapes_host.media = media.to_vec();
    let mut w = Writer2 { doc, media, styles: Styles::default(), fonts: Vec::new(), pictures: Vec::new(), notes_written: 0, comments_started: Vec::new(), shape_notice: false, list_styles: HashMap::new(), list_xml: String::new(), lists_opened: Vec::new(), listed: false, break_before: None, shared: crate::odp_write::SharedShapes::new(&shapes_host), objects: Vec::new(), formulas: Vec::new(), section_starts: HashMap::new(), table_section_starts: HashMap::new(), page_number_starts: HashMap::new(), group_of: doc.shape_groups.iter().enumerate().flat_map(|(i, g)| g.leaf_shape_ids().into_iter().map(move |id| (id.0, i))).collect(), whole_runs: false, groups_done: Default::default(), changes: String::new(), change_count: 0, in_table_format_change: false, continuous: Vec::new(), master_names: Vec::new() };
    // The sections. Section `k` is what ends at the k-th paragraph that has a section (the last is the rest of the document); the break that begins it is the one on the paragraph before. A section that begins on the
    // same page (continuous, or a new column) is a `text:section` of the page it is on (its columns and margins); every other begins a page: a master page and a page layout of its own.
    let endings: Vec<&FlowParagraph> = doc.body.iter().filter_map(|b| if let Block::Paragraph(p) = b { p.section.as_ref().map(|_| p) } else { None }).collect();
    let n_sections = endings.len();
    // The break on the paragraph that ends a section says where the NEXT section starts (the model's `section_break`), so section k begins as the break of the one before it says.
    w.continuous = (0..=n_sections).map(|k| k > 0 && matches!(endings[k - 1].section_break, SectionBreak::Continuous | SectionBreak::NextColumn)).collect();
    {
        let mut name = String::from("Standard");
        let mut pages = 0usize;
        for k in 0..=n_sections {
            if k > 0 && !w.continuous[k] {
                pages += 1;
                name = format!("Section{pages}");
            }
            w.master_names.push(name.clone());
        }
    }
    {
        // Where each section's page numbers start again (`style:page-number` of the paragraph that begins it: a section that begins on the page of the one before cannot start them).
        let restart = |k: usize| -> Option<u32> {
            match endings.get(k).and_then(|p| p.section.as_ref()) {
                Some(s) => s.restart_numbering.then_some(s.page.first_page),
                None => doc.restart_numbering.then_some(doc.page.first_page),
            }
        };
        let (mut first_in_section, mut k) = (true, 0usize);
        for b in &doc.body {
            match b {
                Block::Paragraph(p) => {
                    if first_in_section && !w.continuous[k] && (k > 0 || restart(k).is_some()) {
                        w.section_starts.insert(p.id, w.master_names[k].clone());
                        if let Some(n) = restart(k) {
                            w.page_number_starts.insert(p.id, n);
                        }
                    }
                    first_in_section = false;
                    if p.section.is_some() {
                        k += 1;
                        first_in_section = true;
                    }
                }
                Block::Table(t) => {
                    if first_in_section && !w.continuous[k] && k > 0 {
                        w.table_section_starts.insert(t.id, w.master_names[k].clone());
                    }
                    first_in_section = false;
                }
            }
        }
    }
    let mut body = String::new();
    w.body(&doc.body, &mut body);
    if body.is_empty() {
        body.push_str("<text:p/>");
    }

    // The page layout and the master page of each section that begins a page.
    let section_setups: Vec<std::sync::Arc<SectionSetup>> = endings.iter().filter_map(|p| p.section.clone()).collect();
    let doc_parts: [&[Block]; 6] = [&doc.header, &doc.footer, &doc.header_first, &doc.footer_first, &doc.header_even, &doc.footer_even];
    // A section's watermark (by the id of the paragraph that ends it, 0 the last's) where the sections have watermarks of their own, else the document's.
    let watermark_of = |id: u32| -> Option<&ibis_doc_model::Watermark> {
        if doc.section_watermarks.is_empty() {
            return doc.watermark.as_ref();
        }
        doc.section_watermarks.iter().find(|(i, _)| *i == id).and_then(|(_, w)| w.as_ref())
    };
    let mut layouts = String::new();
    let mut master = String::new();
    let mut add = |(l, m): (String, String)| {
        layouts.push_str(&l);
        master.push_str(&m);
    };
    for (k, sec) in section_setups.iter().enumerate() {
        if w.continuous[k] {
            continue;
        }
        let parts: [&[Block]; 6] = std::array::from_fn(|i| sec.parts[i].as_deref().unwrap_or(doc_parts[i]));
        let name = w.master_names[k].clone();
        let behind = Behind { watermark: watermark_of(endings[k].id), genko: doc.genko.as_ref() };
        add(page_style(&mut w, &sec.page, PageNumbers { format: sec.page_number_format.as_deref(), chapter: sec.page_chapter.as_ref() }, parts, sec.title_page, doc.even_and_odd, doc.page_color, behind, &format!("pm{}", k + 1), &name));
    }
    let last = section_setups.len();
    let name = w.master_names[last].clone();
    // A last section that goes on on the page of the one before has no master page of its own.
    if !w.continuous[last] {
        let behind = Behind { watermark: watermark_of(0), genko: doc.genko.as_ref() };
        add(page_style(&mut w, &doc.page, PageNumbers { format: doc.page_number_format.as_deref(), chapter: doc.page_chapter.as_ref() }, doc_parts, doc.title_page, doc.even_and_odd, doc.page_color, behind, &format!("pm{}", last + 1), &name));
    }

    // Tracked changes of page setup (`SectionSetup.page_revision` and `FlowDocument.page_revision`, #396 S6 / #249 ODF-T5):
    // each recorded as a `text:format-change` region holding `<ibis:before-page>` with the previous `PageSetup`.
    for k in 0..=section_setups.len() {
        let rev = if k < section_setups.len() {
            section_setups[k].page_revision.as_ref()
        } else {
            doc.page_revision.as_ref()
        };
        if let Some(rev) = rev {
            w.change_count += 1;
            let cid = format!("ct{}", w.change_count);
            let info = format!(
                "<office:change-info><dc:creator>{}</dc:creator><dc:date>{}</dc:date></office:change-info>",
                xml_escape(&rev.author),
                xml_escape(&rev.date)
            );
            let mut extra = format!(
                r#" ibis:header-dist="{}" ibis:footer-dist="{}" ibis:gutter="{}""#,
                mm(rev.before.header),
                mm(rev.before.footer),
                mm(rev.before.gutter)
            );
            if rev.before.first_page != 1 {
                let _ = write!(extra, r#" ibis:first-page="{}""#, rev.before.first_page);
            }
            if let Some(ln) = &rev.before.line_numbers {
                let restart = match ln.restart {
                    ibis_doc_model::LineNumberRestart::NewPage => "newPage",
                    ibis_doc_model::LineNumberRestart::NewSection => "newSection",
                    ibis_doc_model::LineNumberRestart::Continuous => "continuous",
                };
                let _ = write!(extra, r#" ibis:line-numbers="{} {} {} {restart}""#, ln.count_by, ln.start, ln.distance / 635);
            }
            let before_layout = page_layout_body(&rev.before, PageNumbers { format: None, chapter: None }, false, false, None, false, &extra);
            let last_attr = if k == section_setups.len() { r#" ibis:section-last="true""# } else { "" };
            let _ = write!(
                w.changes,
                r#"<text:changed-region text:id="{cid}"><text:format-change>{info}<ibis:before-page ibis:section="{k}"{last_attr}>{before_layout}</ibis:before-page></text:format-change></text:changed-region>"#
            );
        }
    }

    // The styles of the document (the names and the inheritance; what each sets is in the paragraphs and runs that use it).
    let mut doc_styles = String::new();
    let tab = doc.default_tab_stop.map(|t| format!(r#" style:tab-stop-distance="{}""#, mm(t))).unwrap_or_default();
    let defaults_para = w.style_para_props_with(&doc.styles.defaults_para, "");
    let defaults_para = match defaults_para.find("<style:paragraph-properties") {
        Some(_) if !tab.is_empty() => defaults_para.replacen("<style:paragraph-properties", &format!("<style:paragraph-properties{tab}"), 1),
        Some(_) => defaults_para,
        None => format!("<style:paragraph-properties{tab}/>"),
    };
    // The document's default typefaces: a script that has none of its own is set in the Latin one (as ODF's own writers do), so that a reader that has a default of its own for East Asian text (Word's, for
    // the punctuation and the quotes that belong to no script) does not use it.
    let defaults_text = {
        let mut r = doc.styles.defaults_run.clone();
        if r.east_asian_font.is_none() {
            r.east_asian_font = r.font.clone();
        }
        w.style_text_props(&r)
    };
    let _ = write!(doc_styles, r#"<style:default-style style:family="paragraph">{defaults_para}{defaults_text}</style:default-style>"#);
    // The style of a paragraph that names none is `Standard`: the document's default paragraph style.
    let standard_style = doc.styles.default_paragraph.as_deref().and_then(|id| doc.styles.styles.get(id));
    let standard_body = standard_style.map(|st| format!("{}{}", w.style_para_props(&st.para), w.style_text_props(&st.run))).unwrap_or_default();
    let _ = write!(doc_styles, r#"<style:style style:name="Standard" style:family="paragraph" style:class="text">{standard_body}</style:style>"#);
    // The graphic style the shapes' own styles are based on (as the presentation writer has it).
    doc_styles.push_str(r#"<style:style style:name="standard" style:family="graphic"/>"#);
    let mut heading_written: Vec<String> = Vec::new();
    for n in (1..=9).filter(|n| !doc.styles.styles.keys().any(|id| heading_of(doc, id) == Some(*n))) {
        let _ = write!(doc_styles, r#"<style:style style:name="Heading_20_{n}" style:display-name="Heading {n}" style:family="paragraph" style:parent-style-name="Standard" style:next-style-name="Standard" style:default-outline-level="{n}" style:class="text"/>"#);
    }
    if let Some(n) = &doc.page.line_numbers {
        let restart = match n.restart {
            LineNumberRestart::NewPage => "true",
            _ => "false",
        };
        let _ = write!(
            doc_styles,
            r#"<text:linenumbering-configuration text:number-lines="true" text:increment="{}" text:offset="{}" text:restart-on-page="{restart}" style:num-format="1" text:number-position="left" text:count-empty-lines="true" ibis:start="{}"/>"#,
            n.count_by.max(1),
            mm(n.distance),
            n.start
        );
    }
    // How the footnotes and the endnotes are numbered and where they stand (the document's; a format ODF has no name for is in `ibis:num-format`).
    for (i, (class, n)) in [("footnote", &doc.page.footnotes), ("endnote", &doc.page.endnotes)].into_iter().enumerate() {
        use ibis_doc_model::{NoteFormat, NotePosition, NoteRestart, NoteSeparator};
        let (fmt, private) = match n.format {
            NoteFormat::Decimal => ("1", String::new()),
            NoteFormat::UpperRoman => ("I", String::new()),
            NoteFormat::LowerRoman => ("i", String::new()),
            NoteFormat::UpperLetter => ("A", String::new()),
            NoteFormat::LowerLetter => ("a", String::new()),
            other => ("1", format!(r#" ibis:num-format="{}""#, other.ooxml())),
        };
        let position = match n.position {
            NotePosition::PageBottom => "page",
            NotePosition::BeneathText => "text",
            NotePosition::SectionEnd => "section",
            NotePosition::DocumentEnd => "document",
        };
        let restart = match n.restart {
            NoteRestart::Continuous => "document",
            NoteRestart::EachSection => "chapter",
            NoteRestart::EachPage => "page",
        };
        let pos_attr = if class == "footnote" { format!(r#" text:footnotes-position="{position}""#) } else { format!(r#" ibis:endnotes-position="{position}""#) };
        // The line above the notes (`note_separators`) when it is not Word's short line: across the text or none (`ibis:separator`; ODF draws the footnotes' own line by the page).
        let separator = match doc.note_separators[i] {
            NoteSeparator::Standard => "",
            NoteSeparator::Full => r#" ibis:separator="full""#,
            NoteSeparator::Hidden => r#" ibis:separator="none""#,
        };
        let _ = write!(doc_styles, r#"<text:notes-configuration text:note-class="{class}" style:num-format="{fmt}" text:start-value="{}" text:start-numbering-at="{restart}"{pos_attr}{private}{separator}/>"#, n.start.saturating_sub(1));
    }
    // Each style with what it sets (a property it does not set is not written: it comes from the parent style or the default).
    let default_id = doc.styles.default_paragraph.clone();
    let name_of = |id: &str| match heading_of(doc, id) {
        Some(n) => format!("Heading_20_{n}"),
        None if default_id.as_deref() == Some(id) => "Standard".to_string(),
        None => style_name(id),
    };
    for (id, style) in doc.styles.styles.iter() {
        let family = match style.kind {
            StyleKind::Paragraph => "paragraph",
            StyleKind::Character => "text",
            StyleKind::Table => "table",
            _ => continue,
        };
        let name = name_of(id);
        if name == "Standard" || (heading_of(doc, id).is_some() && heading_written.contains(&name)) {
            continue;
        }
        if heading_of(doc, id).is_some() {
            heading_written.push(name.clone());
        }
        // The parent is a style of the same family that the document has.
        let parent = style
            .based_on
            .as_deref()
            .filter(|b| doc.styles.styles.get(*b).is_some_and(|p| p.kind == style.kind))
            .map(|b| format!(r#" style:parent-style-name="{}""#, name_of(b)))
            .unwrap_or_else(|| if family == "paragraph" { r#" style:parent-style-name="Standard""#.to_string() } else { String::new() });
        let next = style.next.as_deref().filter(|n| doc.styles.styles.contains_key(*n)).map(|n| format!(r#" style:next-style-name="{}""#, name_of(n))).unwrap_or_default();
        let auto = if style.auto_update { r#" style:auto-update="true""# } else { "" };
        let outline = heading_of(doc, id).map(|n| format!(r#" style:default-outline-level="{n}""#)).unwrap_or_default();
        let outline = format!("{outline}{}{}", style.ui_priority.map(|u| format!(r#" ibis:ui-priority="{u}""#)).unwrap_or_default(), if style.quick { r#" ibis:quick="true""# } else { "" });
        let body = format!("{}{}", if family != "text" { w.style_para_props(&style.para) } else { String::new() }, w.style_text_props(&style.run));
        // A table style: what it gives each part of a table (`ibis:table-part`: the paragraphs, the text and the cells' fill of the part, `w:tblStylePr`; ODF's table
        // templates name cell styles of a few parts only), and whether it is the document's default (`ibis:default-table`).
        let (body, outline) = if family == "table" { (format!("{body}{}", w.table_parts(&style.conditional)), format!("{outline}{}", if doc.styles.default_table.as_deref() == Some(id.as_str()) { r#" ibis:default-table="true""# } else { "" })) } else { (body, outline) };
        // A name the reader of an .odt made (`<name> (N)`, the style's id `S<number>`, the reader's, or `Heading<N>`: the number in the name is the style's place in the file it was read from, which is not the id's after another round) is written as the name it came from, and the name the model has is kept beside it (`ibis:model-name`).
        let (display, model) = match style.name.rsplit_once(" (") {
            Some((base, rest)) if rest.strip_suffix(')').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) && (id.strip_prefix('S').is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) || id.starts_with("Heading"))) => (base.to_string(), format!(r#" ibis:model-name="{}""#, xml_escape(&style.name))),
            // The name the model has is kept beside the display name for every style, not only for one the reader numbered: read again, a style keeps its name (`heading 5` stays `heading 5`, not `heading 5 (10)`), so the heading is a heading (K0144 F2).
            _ => (style.name.clone(), format!(r#" ibis:model-name="{}""#, xml_escape(&style.name))),
        };
        let _ = write!(doc_styles, r#"<style:style style:name="{name}" style:display-name="{}" style:family="{family}"{parent}{next}{auto}{outline}{model}>{body}</style:style>"#, xml_escape(&display));
    }

    let font_decls: String = w.fonts.iter().chain(w.shared.fonts()).map(|f| format!(r#"<style:font-face style:name="{0}" svg:font-family="&apos;{0}&apos;"/>"#, xml_escape(f))).collect();
    let font_block = if font_decls.is_empty() { String::new() } else { format!("<office:font-face-decls>{font_decls}</office:font-face-decls>") };

    let tracked = if w.changes.is_empty() { String::new() } else { format!("<text:tracked-changes>{}</text:tracked-changes>", w.changes) };
    let content_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-content {NAMESPACES} office:version="1.3">{font_block}<office:automatic-styles>{}{}{}</office:automatic-styles><office:body><office:text>{tracked}{body}</office:text></office:body></office:document-content>"#,
        w.styles.xml, w.list_xml, w.shared.automatic_styles()
    );
    let styles_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles {NAMESPACES} office:version="1.3">{font_block}<office:styles>{doc_styles}{}</office:styles><office:automatic-styles>{layouts}{}{}{}</office:automatic-styles><office:master-styles>{master}</office:master-styles></office:document-styles>"#,
        w.shared.named_styles(),
        // The automatic styles again: the headers and footers of the master pages use them, and a style of styles.xml can only name the styles of styles.xml (ODF 1.3 part 3, 3.15.3).
        w.styles.xml,
        w.list_xml,
        w.shared.automatic_styles()
    );

    let mut meta = String::new();
    let p = &doc.properties;
    let mut tag = |name: &str, v: &Option<String>| {
        if let Some(v) = v.as_ref().filter(|v| !v.is_empty()) {
            let _ = write!(meta, "<{name}>{}</{name}>", xml_escape(v));
        }
    };
    tag("dc:title", &p.title);
    tag("dc:subject", &p.subject);
    tag("dc:description", &p.description);
    tag("meta:initial-creator", &p.creator);
    tag("meta:keyword", &p.keywords);
    tag("meta:creation-date", &p.created);
    tag("dc:creator", &p.last_modified_by);
    tag("dc:date", &p.modified);
    tag("meta:print-date", &p.last_printed);
    tag("meta:editing-cycles", &p.revision);
    for (name, v) in [("Category", &p.category), ("ibis:content-status", &p.content_status), ("Company", &p.company), ("Manager", &p.manager)] {
        if let Some(v) = v.as_ref().filter(|v| !v.is_empty()) {
            let _ = write!(meta, r#"<meta:user-defined meta:name="{name}">{}</meta:user-defined>"#, xml_escape(v));
        }
    }
    // The custom properties, each with its type (a document marked as final has the property `_MarkAsFinal`, as Word keeps it).
    let mut custom = p.custom.clone();
    if doc.mark_as_final && !custom.iter().any(|c| c.name == "_MarkAsFinal") {
        custom.push(ibis_doc_model::CustomProperty { name: "_MarkAsFinal".into(), value: ibis_doc_model::CustomPropertyValue::Bool(true) });
    }
    for c in custom.iter().filter(|c| !matches!(c.name.as_str(), "Category" | "ibis:content-status" | "Company" | "Manager")) {
        let (kind, v) = match &c.value {
            ibis_doc_model::CustomPropertyValue::Text(t) => ("string", t.clone()),
            ibis_doc_model::CustomPropertyValue::Number(n) => ("float", n.clone()),
            ibis_doc_model::CustomPropertyValue::Bool(b) => ("boolean", b.to_string()),
            ibis_doc_model::CustomPropertyValue::DateTime(d) => ("date", d.clone()),
        };
        let _ = write!(meta, r#"<meta:user-defined meta:name="{}" meta:value-type="{kind}">{}</meta:user-defined>"#, xml_escape(&c.name), xml_escape(&v));
    }
    let meta_xml = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-meta {NAMESPACES} office:version="1.3"><office:meta>{meta}</office:meta></office:document-meta>"#);
    // What ODF has no name for (decision D1): the flags and numbers of the document that Word keeps in its settings, as the items of the set `ibisOffice`.
    let mut items = String::new();
    let mut flag = |name: &str, on: bool| {
        let _ = write!(items, r#"<config:config-item config:name="{name}" config:type="boolean">{on}</config:config-item>"#);
    };
    flag("TrackChanges", doc.track_changes);
    for (name, on) in IBIS_FLAGS.iter().map(|(n, get, _)| (*n, get(doc))) {
        flag(name, on);
    }
    // The font table of the document (its fallback names, character set, family, pitch, panose and code pages), and the theme's typefaces and languages.
    for (name, e) in &doc.font_table {
        let v = format!(
            "{}|{}|{}|{}|{}|{}",
            e.charset.map(|c| format!("{c:02X}")).unwrap_or_default(),
            e.family,
            e.pitch,
            e.panose,
            e.csb0.map(|c| format!("{c:08X}")).unwrap_or_default(),
            e.alt_names.join(",")
        );
        let _ = write!(items, r#"<config:config-item config:name="FontTable.{}" config:type="string">{}</config:config-item>"#, xml_escape(name), xml_escape(&v));
    }
    if let Some(t) = &doc.theme_fonts {
        for (set, f) in [("major", &t.major), ("minor", &t.minor)] {
            for (script, v) in [("latin", &f.latin), ("ea", &f.east_asian), ("cs", &f.complex)] {
                if let Some(v) = v {
                    let _ = write!(items, r#"<config:config-item config:name="ThemeFont.{set}.{script}" config:type="string">{}</config:config-item>"#, xml_escape(v));
                }
            }
        }
    }
    if let Some(l) = &doc.theme_font_lang {
        for (k, v) in [("val", &l.val), ("eastAsia", &l.east_asia), ("bidi", &l.bidi)] {
            if let Some(v) = v {
                let _ = write!(items, r#"<config:config-item config:name="ThemeFontLang.{k}" config:type="string">{}</config:config-item>"#, xml_escape(v));
            }
        }
    }
    // The drawing grid of the document (its spacing, how often a line is drawn, where it starts), in twips.
    {
        let g = &doc.page.drawing_grid;
        for (name, v) in [
            ("DrawingGridHorizontalSpacing", g.horizontal_spacing / 635),
            ("DrawingGridVerticalSpacing", g.vertical_spacing / 635),
            ("DrawingGridHorizontalOrigin", g.horizontal_origin / 635),
            ("DrawingGridVerticalOrigin", g.vertical_origin / 635),
            ("DrawingGridHorizontalEvery", g.horizontal_every as i64),
            ("DrawingGridVerticalEvery", g.vertical_every as i64),
        ] {
            let _ = write!(items, r#"<config:config-item config:name="{name}" config:type="int">{v}</config:config-item>"#);
        }
        let _ = write!(items, r#"<config:config-item config:name="DrawingGridOriginFromMargins" config:type="boolean">{}</config:config-item>"#, g.origin_from_margins);
    }
    let mut number = |name: &str, v: Option<u32>| {
        if let Some(v) = v {
            let _ = write!(items, r#"<config:config-item config:name="{name}" config:type="int">{v}</config:config-item>"#);
        }
    };
    number("CompatibilityMode", doc.compatibility_mode.or(doc.compat_mode));
    number("DefaultImageDpi", doc.default_image_dpi);
    number("SaveFrequency", doc.save_frequency);
    number("BookFoldPrintingSheets", doc.page.book_fold_sheets);
    // The rest of Word's settings that ODF has no name for: the document's variables, how it is viewed and protected, the kinsoku lists, and the mail merge.
    let mut text = |name: &str, v: &str| {
        let _ = write!(items, r#"<config:config-item config:name="{}" config:type="string">{}</config:config-item>"#, xml_escape(name), xml_escape(v));
    };
    for (k, v) in &doc.doc_variables {
        text(&format!("DocVariable.{k}"), v);
    }
    let saved_view = doc.effective_saved_view_mode();
    if doc.view_mode != ibis_doc_model::DocumentViewMode::default() && saved_view != ibis_doc_model::DocumentViewMode::default() {
        text("View", saved_view.as_wval());
    }
    let edit = doc.protection.as_wedit().or(doc.lock_tracking.then_some("trackedChanges"));
    if edit.is_some() || doc.formatting_protection {
        text("Protection", &format!("{}|{}", edit.unwrap_or("none"), doc.formatting_protection));
    }
    if let Some(v) = &doc.no_line_start {
        text("NoLineBreaksBefore", v);
    }
    if let Some(v) = &doc.no_line_end {
        text("NoLineBreaksAfter", v);
    }
    if let Some(v) = &doc.mail_merge_type {
        text("MailMergeType", v);
    }
    // The template the document is attached to (`w:attachedTemplate`'s target): ODF names none.
    if let Some(v) = &doc.attached_template {
        text("AttachedTemplate", v);
    }
    for (i, f) in doc.mail_merge_field_map.iter().enumerate() {
        text(&format!("MailMergeField.{i}"), &format!("{}|{}|{}", f.column, f.mapped_name, f.name));
    }
    let settings_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-settings {NAMESPACES} office:version="1.3"><office:settings><config:config-item-set config:name="ibisOffice">{items}</config:config-item-set></office:settings></office:document-settings>"#
    );

    let mut picture_entries: String = w.pictures.iter().map(|(_, name, ty)| format!("<manifest:file-entry manifest:full-path=\"{name}\" manifest:media-type=\"{ty}\"/>\n")).collect();
    for (name, _, exact) in &w.objects {
        picture_entries.push_str(&format!("<manifest:file-entry manifest:full-path=\"{name}/\" manifest:media-type=\"{}\"/>\n<manifest:file-entry manifest:full-path=\"{name}/content.xml\" manifest:media-type=\"text/xml\"/>\n", crate::odf_chart::CHART_MIME));
        if exact.is_some() {
            picture_entries.push_str(&format!("<manifest:file-entry manifest:full-path=\"{name}/ibis-chart.xml\" manifest:media-type=\"text/xml\"/>\n"));
        }
    }
    for (name, _) in &w.formulas {
        picture_entries.push_str(&format!("<manifest:file-entry manifest:full-path=\"{name}/\" manifest:media-type=\"application/vnd.oasis.opendocument.formula\"/>\n<manifest:file-entry manifest:full-path=\"{name}/content.xml\" manifest:media-type=\"text/xml\"/>\n"));
    }
    for (name, _) in w.shared.pictures() {
        let ty = match name.rsplit('.').next().unwrap_or("") {
            "png" => "image/png",
            "jpg" => "image/jpeg",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            "tif" => "image/tiff",
            "svg" => "image/svg+xml",
            "emf" => "image/x-emf",
            "wmf" => "image/x-wmf",
            _ => "application/octet-stream",
        };
        picture_entries.push_str(&format!("<manifest:file-entry manifest:full-path=\"{name}\" manifest:media-type=\"{ty}\"/>\n"));
    }
    let manifest_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3">
<manifest:file-entry manifest:full-path="/" manifest:version="1.3" manifest:media-type="application/vnd.oasis.opendocument.text"/>
<manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/>
<manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/>
<manifest:file-entry manifest:full-path="meta.xml" manifest:media-type="text/xml"/>
<manifest:file-entry manifest:full-path="settings.xml" manifest:media-type="text/xml"/>
{picture_entries}</manifest:manifest>"#
    );

    let mut zip = Writer::new();
    // The `mimetype` first and stored, as the specification asks.
    const MIME: &[u8] = b"application/vnd.oasis.opendocument.text";
    zip.add_raw("mimetype", EntryMeta::new(), ibis_ooxml::zip::STORED, ibis_ooxml::zip::crc32(MIME), MIME.len(), MIME).map_err(|e| Error::new(e.to_string()))?;
    for (name, content) in [
        ("META-INF/manifest.xml", manifest_xml.as_bytes()),
        ("content.xml", content_xml.as_bytes()),
        ("styles.xml", styles_xml.as_bytes()),
        ("meta.xml", meta_xml.as_bytes()),
        ("settings.xml", settings_xml.as_bytes()),
    ] {
        zip.add(name, EntryMeta::new(), content).map_err(|e| Error::new(e.to_string()))?;
    }
    for (id, name, _) in &w.pictures {
        if let Some(m) = media.iter().find(|m| m.id == *id) {
            zip.add(name, EntryMeta::new(), &m.data).map_err(|e| Error::new(e.to_string()))?;
        }
    }
    for (name, data) in w.shared.pictures() {
        zip.add(name, EntryMeta::new(), data).map_err(|e| Error::new(e.to_string()))?;
    }
    for (name, content) in &w.formulas {
        zip.add(&format!("{name}/content.xml"), EntryMeta::new(), content.as_bytes()).map_err(|e| Error::new(e.to_string()))?;
    }
    for (name, content, exact) in &w.objects {
        zip.add(&format!("{name}/content.xml"), EntryMeta::new(), content.as_bytes()).map_err(|e| Error::new(e.to_string()))?;
        if let Some(x) = exact {
            zip.add(&format!("{name}/ibis-chart.xml"), EntryMeta::new(), x.as_bytes()).map_err(|e| Error::new(e.to_string()))?;
        }
    }
    zip.finish().map_err(|e| Error::new(e.to_string()))
}
