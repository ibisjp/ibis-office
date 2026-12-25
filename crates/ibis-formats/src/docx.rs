// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! WordprocessingML (`.docx`) to a [`FlowDocument`]: paragraphs, runs and
//! tables with their styles resolved, the default header and footer, and
//! the page setup of the (last) section.
//!
//! Formatting is folded in the order Word applies it: document defaults,
//! the table's style, the paragraph's style (and the styles it is based
//! on), the run's character style, then direct formatting.

use std::collections::HashMap;
use std::sync::Arc;

use ibis_doc_model::{
    AbstractList, ArtBorder, AutoFit, AutoShape, Block, BorderStyle, CellAnchor, Comment, DropCap, DropCapLocation, EmuRect, EmuSize, Fill, FlowAlign, FlowBorder, FlowCell, FlowDocument, FlowParagraph, FlowRow, FlowRun,
    FlowRunKind, FlowStyle, FlowStyles, FlowTable, FontAlign, Insets, LineCap, LineDash, LineHeight, Link, ListInstance, ListLevel, ListSuffix, MediaFormat, MediaId,
    Note, Numbering, PageSetup, Paragraph, PageColumns, ParaFormat, PartKind, PreferredWidth, Presentation, Revision, RevisionKind, Rgb, RowHeight, Run, RunFormat, RunStyle, SectionBreak,
    SectionSetup, ShadingPattern, Shape, ShapeId, ShapeKind, Slide, Stroke, StyleKind, TabAlign, TabChange, TabLeader, TabStop, TextBody, TextAlign, TextStyle, UnderlineStyle, VerticalAnchor,
    VerticalMerge, VerticalPosition,
};
use roxmltree::{Document, Node};

use ibis_doc_model::bound_controls::BoundTo;

use crate::Error;
use crate::save::docx::{AtomSource, ParaSource, SourceMap, TableSource};
use crate::package::{Package, REL_OFFICE_DOCUMENT, Relationship};
use crate::theme::Theme;
use crate::xml::{attr, attr_bool, attr_i64, child, children, drawing_i64, elements};

type Rels = HashMap<String, Relationship>;

/// EMU per twentieth of a point (twip).
const EMU_PER_TWIP: i64 = 635;
/// The side margin of a table's cells where no Normal Table (default table style) is in effect and nothing says one: 0.48 pt (see `table`).
const NO_TABLE_STYLE_SIDE_MARGIN: i64 = 48 * 12_700 / 100;

/// A row or a cell inserted or deleted as a tracked change, from its properties `pr` and the names of its deletion and insertion there (a row's `w:trPr/w:del` and
/// `w:ins`, #393; a cell's `w:tcPr/w:cellDel` and `w:cellIns`, #400); deleted wins where it says both.
fn tracked_revision(pr: Node, deleted: &str, inserted: &str) -> Option<ibis_doc_model::flow::Revision> {
    let (kind, e) = child(pr, deleted).map(|d| (RevisionKind::Delete, d)).or_else(|| child(pr, inserted).map(|i| (RevisionKind::Insert, i)))?;
    Some(ibis_doc_model::flow::Revision { kind, author: wattr(e, "author").unwrap_or_default().to_string(), date: wattr(e, "date").unwrap_or_default().to_string(), also: None })
}

/// WordprocessingML qualifies attributes by URI, independently of prefix (Transitional or Strict, #400).
/// The `val` of a setting, in whichever namespace (`w:val`, `w14:val`).
fn any_val<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == "val").map(|a| a.value())
}

fn wattr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == name && crate::package::is_word_ns(a.namespace())).map(|a| a.value())
}

/// Relationship attributes use their own URI; Word attributes are separate (Transitional or Strict, #400).
fn rattr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == name && crate::package::is_rel_ns(a.namespace())).map(|a| a.value())
}

/// An attribute of a `w14:` element by its name (they have their own URI).
fn w14attr<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes().find(|a| a.name() == name).map(|a| a.value())
}

/// The colour in a `w14:` colour element (`w14:srgbClr`, `w14:schemeClr`, `w14:prstClr`, `w14:sysClr`, with the `lumMod`, `lumOff`, `tint`, `shade`, `alpha`... children
/// they carry as DrawingML's do) and its opacity (0 to 255). A theme colour is the document's theme's, through the colour map's `bg1`, `tx1`... (GitHub issue #309: the
/// shadows, glows, outlines and gradients of Word's text effects name `accent4` and the like, which were left out).
fn w14color(node: Node, theme: &Theme) -> Option<(Rgb, u8)> {
    let c = node.children().filter(Node::is_element).find(|c| matches!(c.tag_name().name(), "srgbClr" | "schemeClr" | "prstClr" | "sysClr"))?;
    let val = w14attr(c, "val");
    let base = match c.tag_name().name() {
        "srgbClr" => val.and_then(hex)?,
        "schemeClr" => {
            let name = match val? {
                "text1" => "tx1",
                "text2" => "tx2",
                "background1" => "bg1",
                "background2" => "bg2",
                other => other,
            };
            crate::theme::Colors::new(theme, None, &[]).scheme(name)?
        }
        "prstClr" => crate::theme::preset_color(val?),
        _ => w14attr(c, "lastClr").and_then(hex).or_else(|| val.and_then(hex))?,
    };
    let mods: Vec<(&str, f32)> = c.children().filter(Node::is_element).map(|m| (m.tag_name().name(), w14attr(m, "val").and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0))).collect();
    let color = ibis_doc_model::apply_color_modifiers(ibis_doc_model::Color::opaque(base), &mods);
    Some((color.rgb, color.alpha.u8()))
}

/// A run's `w14:` text effects (outline, glow, shadow, gradient fill), `None` when it has none.
fn text_effects(rpr: Node, theme: &Theme) -> Option<ibis_doc_model::TextEffects> {
    let mut e = ibis_doc_model::TextEffects::default();
    if let Some(o) = child(rpr, "textOutline") {
        if let Some((color, _)) = child(o, "solidFill").and_then(|f| w14color(f, theme)) {
            e.outline = Some((w14attr(o, "w").and_then(|w| w.parse().ok()).unwrap_or(9525), color));
        }
    }
    if let Some(g) = child(rpr, "glow") {
        if let Some((color, alpha)) = w14color(g, theme) {
            e.glow = Some((w14attr(g, "rad").and_then(|w| w.parse().ok()).unwrap_or(0), color, alpha));
        }
    }
    if let Some(s) = child(rpr, "shadow") {
        if let Some((color, alpha)) = w14color(s, theme) {
            let num = |n: &str| w14attr(s, n).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            e.shadow = Some(ibis_doc_model::TextShadow {
                blur: num("blurRad"),
                distance: num("dist"),
                direction: num("dir") as i32,
                color,
                alpha,
                sx: w14attr(s, "sx").and_then(|v| v.parse().ok()).unwrap_or(100_000),
                sy: w14attr(s, "sy").and_then(|v| v.parse().ok()).unwrap_or(100_000),
                kx: num("kx") as i32,
                ky: num("ky") as i32,
                align: w14attr(s, "algn").map_or(ibis_doc_model::TileAlign::TopLeft, ibis_doc_model::TileAlign::parse),
            });
        }
    }
    if let Some(o) = child(rpr, "textOutline") {
        if let Some(grad) = child(o, "gradFill") {
            let stops: Vec<(u32, Rgb)> = child(grad, "gsLst").into_iter().flat_map(|l| children(l, "gs")).filter_map(|gs| Some((w14attr(gs, "pos")?.parse().ok()?, w14color(gs, theme)?.0))).collect();
            if stops.len() >= 2 {
                if e.outline.is_none() {
                    e.outline = Some((w14attr(o, "w").and_then(|w| w.parse().ok()).unwrap_or(9525), stops[0].1));
                }
                e.outline_gradient = Some((stops, child(grad, "lin").and_then(|l| w14attr(l, "ang")).and_then(|a| a.parse().ok()).unwrap_or(0)));
            }
        }
        e.outline_dash = child(o, "prstDash").and_then(|d| w14attr(d, "val")).and_then(ibis_doc_model::LineDash::parse).filter(|d| *d != ibis_doc_model::LineDash::Solid);
    }
    if let Some(fill) = child(rpr, "textFill") {
        if child(fill, "noFill").is_some() {
            e.no_fill = true;
        }
        if let Some(c) = child(fill, "solidFill").and_then(|f| w14color(f, theme)) {
            e.solid_fill = Some(c);
        }
        e.gradient_path = child(fill, "gradFill").is_some_and(|g| child(g, "path").is_some());
    }
    if let Some(r) = child(rpr, "reflection") {
        let num = |n: &str, d: i64| w14attr(r, n).and_then(|v| v.parse::<i64>().ok()).unwrap_or(d);
        e.reflection = Some(ibis_doc_model::Reflection {
            blur: num("blurRad", 0),
            start_alpha: num("stA", 100_000) as i32,
            end_alpha: num("endA", 0) as i32,
            start_pos: num("stPos", 0) as i32,
            end_pos: num("endPos", 100_000) as i32,
            distance: num("dist", 0),
            direction: num("dir", 0) as i32,
            fade_direction: num("fadeDir", 5_400_000) as i32,
            sx: num("sx", 100_000) as i32,
            sy: num("sy", 100_000) as i32,
            kx: num("kx", 0) as i32,
            ky: num("ky", 0) as i32,
            align: w14attr(r, "algn").map_or(ibis_doc_model::TileAlign::Bottom, ibis_doc_model::TileAlign::parse),
            rot_with_shape: false,
        });
    }
    if let Some(b) = child(rpr, "props3d").and_then(|p| child(p, "bevelT")) {
        let num = |n: &str, d: i64| w14attr(b, n).and_then(|v| v.parse::<i64>().ok()).unwrap_or(d);
        let preset = w14attr(b, "prst").and_then(ibis_doc_model::BevelPreset::parse).unwrap_or(ibis_doc_model::BevelPreset::Circle);
        e.bevel = Some(ibis_doc_model::Bevel::new(preset, num("w", 76_200), num("h", 76_200)));
    }
    if let Some(grad) = child(rpr, "textFill").and_then(|f| child(f, "gradFill")) {
        let stops: Vec<(u32, Rgb)> = child(grad, "gsLst").into_iter().flat_map(|l| children(l, "gs")).filter_map(|gs| Some((w14attr(gs, "pos")?.parse().ok()?, w14color(gs, theme)?.0))).collect();
        if stops.len() >= 2 {
            e.gradient = Some((stops, child(grad, "lin").and_then(|l| w14attr(l, "ang")).and_then(|a| a.parse().ok()).unwrap_or(0)));
        }
    }
    (e != ibis_doc_model::TextEffects::default()).then_some(e)
}

/// A content control's title, tag, lock (`w:alias`, `w:tag`, `w:lock`) and plain-text multi-line flag (`w:text/@w:multiLine`).
fn control_info(sdt: Node) -> Option<Box<ibis_doc_model::ControlInfo>> {
    let pr = child(sdt, "sdtPr")?;
    let title = child(pr, "alias").and_then(|x| wattr(x, "val")).unwrap_or("").to_string();
    let tag = child(pr, "tag").and_then(|x| wattr(x, "val")).unwrap_or("").to_string();
    let lock = child(pr, "lock").and_then(|x| wattr(x, "val")).map_or(ibis_doc_model::ControlLock::None, ibis_doc_model::ControlLock::from_name);
    let multi_line = child(pr, "text").is_some_and(|t| wattr(t, "multiLine").is_some_and(|v| !matches!(v, "0" | "false" | "off")));
    if title.is_empty() && tag.is_empty() && lock == ibis_doc_model::ControlLock::None && !multi_line {
        return None;
    }
    Some(Box::new(ibis_doc_model::ControlInfo { title, tag, lock, multi_line, binding: None }))
}

/// `control_info` of a control bound to `to`.
fn bound_control_info(sdt: Node, to: Option<BoundTo>) -> Option<Box<ibis_doc_model::ControlInfo>> {
    let info = control_info(sdt);
    if to.is_none() {
        return info;
    }
    Some(Box::new(ibis_doc_model::ControlInfo { binding: to, ..info.map(|c| *c).unwrap_or_default() }))
}

/// The largest font size Word takes: 1638 pt, 3276 half-points (Word's limit; GitHub issue #339: `w:sz="4294967295"` overflowed the product with 50).
pub(crate) const MAX_FONT_HALF_POINTS: u32 = 3276;

/// The number of grid columns `name` (`w:gridSpan`, `w:gridBefore`, `w:gridAfter`) of `pr` says, held to the most a table has (a file can say any number, and the grid is made as long).
fn column_number(pr: Option<Node>, name: &str) -> Option<u32> {
    pr.and_then(|p| wval(p, name)).and_then(|v| v.parse::<u32>().ok()).map(|n| n.min(ibis_doc_model::MAX_TABLE_COLUMNS))
}

fn wval<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(node, name).and_then(|n| wattr(n, "val"))
}

/// Upper bound on a parsed `ST_UniversalMeasure` / twips dimension in EMU
/// (1e11 EMU ≈ 7.87M pt ≈ 109,361 in; comfortably above Word's 22 in page limit
/// while rejecting malformed extreme values like `"999999999pt"` before overflow).
const MAX_UNIVERSAL_MEASURE_EMU: f64 = 1.0e11;

/// Parse an OOXML `ST_UniversalMeasure` (ECMA-376 Part 1 §22.9.2.15) or unitless
/// twips attribute value into EMU.
///
/// Supports `pt`, `in`, `cm`, `mm`, `pc`, `pi` (ASCII case-insensitive), decimals,
/// signed values, and unitless twips. Returns `None` for empty, non-finite,
/// unrecognized-unit, or out-of-range values.
pub fn parse_universal_measure_emu(raw: &str) -> Option<i64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let bytes = s.as_bytes();
    let (num_str, emu_per_unit) = if bytes.len() >= 2 && bytes[bytes.len() - 2].is_ascii_alphabetic() && bytes[bytes.len() - 1].is_ascii_alphabetic() {
        let unit = [bytes[bytes.len() - 2].to_ascii_lowercase(), bytes[bytes.len() - 1].to_ascii_lowercase()];
        let factor = match &unit {
            b"pt" => ibis_doc_model::EMU_PER_POINT as f64,
            b"in" => ibis_doc_model::EMU_PER_INCH as f64,
            b"cm" => ibis_doc_model::EMU_PER_INCH as f64 / 2.54,
            b"mm" => ibis_doc_model::EMU_PER_INCH as f64 / 25.4,
            b"pc" | b"pi" => 12.0 * ibis_doc_model::EMU_PER_POINT as f64,
            _ => return None,
        };
        (s[..s.len() - 2].trim(), factor)
    } else {
        (s, EMU_PER_TWIP as f64)
    };
    let val = num_str.parse::<f64>().ok()?;
    if !val.is_finite() {
        return None;
    }
    // Twips are whole numbers (`ST_TwipsMeasure`): Word drops a fraction a file writes ("275.9999942779541" is 275), whole twips toward zero (`fractional_twips`).
    let val = if emu_per_unit == EMU_PER_TWIP as f64 { fractional_twips(val) } else { val };
    let emu = val * emu_per_unit;
    if !emu.is_finite() || emu.abs() > MAX_UNIVERSAL_MEASURE_EMU {
        return None;
    }
    Some(emu.round() as i64)
}

/// The whole twips Word takes for a value written with a fraction: the fraction dropped (Windows Word 16.0.20625's PDFs of `test/fixtures/k0192-0814/frac-*.docx`,
/// 2026-12-19: auto line spacing, space before, a left indent and exact line spacing of 360.7, 200.7, 1000.7 and 300.7 lay out as 360, 200, 1000 and 300, those of
/// 359.3, 199.3, 999.3 and 299.3 as 359, 199, 999 and 299; #400 `d23`'s `w:line="275.9999942779541"` is 275, 13.99 pt a line of Calibri 10 pt). Negative values are not measured: toward zero, as a cast.
fn fractional_twips(value: f64) -> f64 {
    value.trunc()
}

fn twips(node: Node, name: &str) -> Option<i64> {
    wattr(node, name).and_then(parse_universal_measure_emu)
}

/// Convert a `<w:br>` element into its corresponding [`FlowRunKind`], preserving
/// `w:type` (`page` / `column` / `textWrapping`) and `w:clear` (`left` / `right` / `all`).
fn break_kind(node: Node) -> FlowRunKind {
    match wattr(node, "type") {
        Some("page") => FlowRunKind::PageBreak,
        Some("column") => FlowRunKind::ColumnBreak,
        _ => match ibis_doc_model::BreakClear::from_xml(wattr(node, "clear")) {
            ibis_doc_model::BreakClear::None => FlowRunKind::LineBreak,
            clear => FlowRunKind::ClearBreak(clear),
        },
    }
}

/// An on/off property (`<w:b/>`, `<w:b w:val="0"/>`).
fn toggle(node: Node, name: &str) -> Option<bool> {
    child(node, name).map(|n| !matches!(wattr(n, "val"), Some("0" | "false" | "off")))
}

fn hex(value: &str) -> Option<Rgb> {
    if value == "auto" || value.len() != 6 {
        return None;
    }
    u32::from_str_radix(value, 16).ok().map(Rgb)
}

/// A font name as the file spells it, or what it was meant to be when a Shift_JIS name was saved as Windows-1252 text (`‚l‚r –¾’©`
/// for ＭＳ 明朝: Word reads those files with the Japanese code page).
fn font_name(name: &str) -> String {
    if name.is_ascii() || !name.chars().all(|c| (c as u32) < 0x100 || matches!(c as u32, 0x152 | 0x153 | 0x160 | 0x161 | 0x178 | 0x17d | 0x17e | 0x192 | 0x2c6 | 0x2dc | 0x2013..=0x2014 | 0x2018..=0x201e | 0x2020..=0x2022 | 0x2026 | 0x2030 | 0x2039 | 0x203a | 0x20ac | 0x2122)) {
        return name.to_string();
    }
    let (bytes, _, bad) = encoding_rs::WINDOWS_1252.encode(name);
    if bad {
        return name.to_string();
    }
    let (text, _, bad) = encoding_rs::SHIFT_JIS.decode(&bytes);
    if bad || !text.chars().any(|c| c as u32 >= 0x3000) {
        return name.to_string();
    }
    text.into_owned()
}

/// Run properties, each unset until some level sets it.
/// A run's properties as its `w:rPr` (or a style's) sets them.
fn run_format(rpr: Node, theme: &Theme) -> RunFormat {
    let mut f = RunFormat::default();
    if let Some(fonts) = child(rpr, "rFonts") {
        let pick = |plain: &str, themed: &str| -> Option<String> {
            if let Some(t) = wattr(fonts, themed) {
                if t.ends_with("EastAsia") {
                    return theme.word_east_asian_typeface(t.starts_with("major"));
                }
                if t.ends_with("Bidi") || t.ends_with("Cs") {
                    return theme.complex_typeface(t.starts_with("major"));
                }
                return theme.typeface(if t.starts_with("major") { "+mj-lt" } else { "+mn-lt" });
            }
            wattr(fonts, plain).map(font_name)
        };
        f.font = pick("ascii", "asciiTheme");
        f.east_asian_font = pick("eastAsia", "eastAsiaTheme");
        // The theme references are kept beside the typefaces they resolve to (K0086: a style that refers to the theme is saved as it was).
        let theme_ref = |themed: &str| wattr(fonts, themed).map(str::to_string);
        f.font_theme = theme_ref("asciiTheme");
        f.east_asian_font_theme = theme_ref("eastAsiaTheme");
        f.h_ansi_font_theme = theme_ref("hAnsiTheme");
        f.cs_font_theme = theme_ref("cstheme").or_else(|| theme_ref("csTheme"));
        // The hAnsi typeface (Word's own templates: ascii ＭＳ 明朝, hAnsi Courier New): the bullets in the geometric shapes are drawn in it.
        f.h_ansi_font = pick("hAnsi", "hAnsiTheme");
        f.cs_font = pick("cs", "cstheme").or_else(|| pick("cs", "csTheme"));
        if let Some(h) = wattr(fonts, "hint") {
            f.east_asia_hint = Some(h == "eastAsia");
        }
    }
    if let Some(l) = child(rpr, "lang") {
        f.lang = wattr(l, "val").map(str::to_string);
        f.lang_east_asia = wattr(l, "eastAsia").map(str::to_string);
        f.lang_bidi = wattr(l, "bidi").map(str::to_string);
    }
    f.size = wval(rpr, "sz").and_then(|v| v.parse::<u32>().ok()).map(|sz| sz.min(MAX_FONT_HALF_POINTS) * 50);
    f.cs_size = wval(rpr, "szCs").and_then(|v| v.parse::<u32>().ok()).map(|sz| sz.min(MAX_FONT_HALF_POINTS) * 50);
    f.bold = toggle(rpr, "b");
    f.cs_bold = toggle(rpr, "bCs");
    f.italic = toggle(rpr, "i");
    f.cs_italic = toggle(rpr, "iCs");
    f.rtl = toggle(rpr, "rtl");
    f.complex_script = toggle(rpr, "cs");
    if let Some(u) = child(rpr, "u") {
        // ECMA-376 §17.3.2.40 / Word 365 (`pe05`): `<w:u>` without `@w:val` (e.g. `<w:u w:color="0000FF"/>` or bare `<w:u/>`)
        // does not turn underline on by itself; it leaves `underline` unset so inherited underline keeps its state while color applies.
        if let Some(val) = wattr(u, "val") {
            f.underline = Some(!val.is_empty() && val != "none");
            // A single line is the default (`None`), as an underline turned on
            // by the editor is.
            f.underline_style = UnderlineStyle::from_name(val).filter(|s| *s != UnderlineStyle::Single);
        }
        f.underline_color = if let Some(t) = wattr(u, "themeColor")
            && let Some(rgb) = theme_color(theme, t, wattr(u, "themeTint"), wattr(u, "themeShade"))
        {
            Some(Some(rgb))
        } else {
            wattr(u, "color").map(hex)
        };
    }
    f.strike = toggle(rpr, "strike");
    f.double_strike = toggle(rpr, "dstrike");
    f.caps = toggle(rpr, "caps");
    f.small_caps = toggle(rpr, "smallCaps");
    f.outline = toggle(rpr, "outline");
    f.shadow = toggle(rpr, "shadow");
    f.emboss = toggle(rpr, "emboss");
    f.imprint = toggle(rpr, "imprint");
    f.no_proof = toggle(rpr, "noProof");
    f.emphasis = wval(rpr, "em").and_then(ibis_doc_model::EmphasisMark::from_name);
    // 組み文字と縦中横 (`w:eastAsianLayout`).
    if let Some(layout) = child(rpr, "eastAsianLayout") {
        if wattr(layout, "combine").is_some_and(|v| matches!(v, "1" | "true" | "on")) {
            f.combine = Some(Some(ibis_doc_model::Combine::from_brackets(wattr(layout, "combineBrackets"))));
        }
        if wattr(layout, "vert").is_some_and(|v| matches!(v, "1" | "true" | "on" | "")) {
            f.tate_chu_yoko = Some(true);
            f.tate_chu_yoko_fit = Some(wattr(layout, "vertCompress").is_some_and(|v| matches!(v, "1" | "true" | "on" | "")));
        } else if wattr(layout, "vert").is_some_and(|v| matches!(v, "0" | "false" | "off")) {
            f.tate_chu_yoko = Some(false);
        }
    }
    if let Some(c) = child(rpr, "color") {
        let theme_color_attr = wattr(c, "themeColor");
        let tint_attr = wattr(c, "themeTint");
        let shade_attr = wattr(c, "themeShade");
        if let Some(t) = theme_color_attr {
            let tc = ibis_doc_model::FlowThemeColor::new(t, tint_attr, shade_attr);
            if let Some(rgb) = theme_color(theme, t, tint_attr, shade_attr) {
                f.color = Some(rgb);
                f.theme_color = Some(tc);
            } else {
                f.color = wattr(c, "val").and_then(hex);
                f.theme_color = Some(tc);
            }
        } else {
            f.color = wattr(c, "val").map(|v| hex(v).unwrap_or(Rgb::BLACK));
            f.theme_color = None;
        }
        // Word's automatic colour (`auto`, GitHub #473): black on a light background, white on a dark one; kept so it is drawn and saved as automatic.
        f.color_auto = f.color.is_some() && theme_color_attr.is_none() && wattr(c, "val").is_some_and(|v| v.eq_ignore_ascii_case("auto"));
    }
    // Word 2010's text effects.
    f.effects = text_effects(rpr, theme).map(|e| Some(std::sync::Arc::new(e)));
    let h = wval(rpr, "highlight");
    let h_color = h.and_then(highlight);
    let shd_color = child(rpr, "shd").and_then(|s| shading(s, theme));
    // A stripe or a grid: the fill is the highlight, the pattern is drawn over it.
    let shd_pattern = child(rpr, "shd").map(|s| shading_detail(s, theme)).and_then(|(fill, pattern, color)| Some((fill, pattern?, color)));
    if let Some(color) = h_color {
        f.highlight = Some(Some(color));
    } else if let Some((fill, pattern, color)) = shd_pattern {
        f.highlight = Some(Some(fill.unwrap_or(Rgb(0xffffff))));
        f.shd_pattern = Some(Some((pattern, color.unwrap_or(Rgb::BLACK))));
    } else if let Some(color) = shd_color {
        f.highlight = Some(Some(color));
    } else if h == Some("none") {
        f.highlight = Some(None);
    }
    f.position = wval(rpr, "vertAlign").map(|v| match v {
        "superscript" => VerticalPosition::Superscript,
        "subscript" => VerticalPosition::Subscript,
        _ => VerticalPosition::Baseline,
    });
    // Half-points (`ST_SignedHpsMeasure`); the strict schema's unit-suffixed form (`12pt`, `0.25in`, ...) converts via `parse_universal_measure_emu`.
    f.raise = wval(rpr, "position").and_then(|v| {
        let s = v.trim();
        let has_unit = s.len() >= 2 && s.as_bytes()[s.len() - 2].is_ascii_alphabetic() && s.as_bytes()[s.len() - 1].is_ascii_alphabetic();
        if has_unit {
            parse_universal_measure_emu(s).map(|emu| (emu as f64 * 2.0 / ibis_doc_model::EMU_PER_POINT as f64).round() as i32)
        } else {
            s.parse::<i32>().ok()
        }
    });
    f.spacing = child(rpr, "spacing").and_then(|s| twips(s, "val"));
    f.scale = wval(rpr, "w").and_then(|v| v.parse::<u32>().ok());
    f.fit_text = child(rpr, "fitText").and_then(|e| {
        let width = wattr(e, "val").and_then(|v| v.parse::<u32>().ok())?;
        let id = wattr(e, "id").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        Some(Some((width, id)))
    });
    f.hidden = toggle(rpr, "vanish");
    f.spec_vanish = toggle(rpr, "specVanish");
    f.web_hidden = toggle(rpr, "webHidden");
    f.border = child(rpr, "bdr").map(|b| border(b, Some(theme)));
    f.kern = wval(rpr, "kern").and_then(|v| v.parse::<u32>().ok());
    // OpenType features (w14:ligatures, w14:numForm, w14:numSpacing, w14:cntxtAlts).
    f.ligatures = child(rpr, "ligatures").and_then(|l| w14attr(l, "val")).and_then(ibis_doc_model::Ligatures::from_ooxml);
    f.num_form = child(rpr, "numForm").and_then(|n| w14attr(n, "val")).and_then(ibis_doc_model::NumberForm::from_ooxml);
    f.num_spacing = child(rpr, "numSpacing").and_then(|n| w14attr(n, "val")).and_then(ibis_doc_model::NumberSpacing::from_ooxml);
    if let Some(ca) = child(rpr, "cntxtAlts") {
        f.contextual_alternates = Some(!matches!(w14attr(ca, "val"), Some("0" | "false" | "off")));
    }
    f
}

fn highlight(name: &str) -> Option<Rgb> {
    Some(Rgb(match name {
        "yellow" => 0xffff00,
        "green" => 0x00ff00,
        "cyan" => 0x00ffff,
        "magenta" => 0xff00ff,
        "blue" => 0x0000ff,
        "red" => 0xff0000,
        "darkBlue" => 0x00008b,
        "darkCyan" => 0x008b8b,
        "darkGreen" => 0x006400,
        "darkMagenta" => 0x8b008b,
        "darkRed" => 0x8b0000,
        "darkYellow" => 0x808000,
        "darkGray" => 0xa9a9a9,
        "lightGray" => 0xd3d3d3,
        "black" => 0x000000,
        "white" => 0xffffff,
        _ => return None,
    }))
}

/// A paragraph's properties as its `w:pPr` (or a style's) sets them.
fn para_format(ppr: Node, theme: &Theme) -> ParaFormat {
    let mut f = ParaFormat::default();
    if let Some(jc) = wval(ppr, "jc") {
        f.align = Some(match jc {
            "center" => FlowAlign::Center,
            "right" | "end" => FlowAlign::Right,
            "both" | "mediumKashida" | "highKashida" | "lowKashida" => FlowAlign::Justify,
            "distribute" | "thaiDistribute" => FlowAlign::Distribute,
            _ => FlowAlign::Left,
        });
    }
    if let Some(ta) = wval(ppr, "textAlignment") {
        f.text_alignment = Some(match ta {
            "top" => FontAlign::Top,
            "center" => FontAlign::Center,
            "bottom" => FontAlign::Bottom,
            "auto" => FontAlign::Auto,
            _ => FontAlign::Baseline,
        });
    }
    if let Some(ind) = child(ppr, "ind") {
        let char_twips = child(ppr, "rPr")
            .and_then(|r| child(r, "sz"))
            .and_then(|s| wattr(s, "val"))
            .and_then(|v| v.parse::<f64>().ok())
            .map(|sz| sz * 10.0)
            .unwrap_or(210.0);
        // A count of 0 characters sets nothing: Word keeps the indent the style or the numbering gives.
        let char_units = |name: &str| -> Option<i64> {
            wattr(ind, name)
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| *v != 0.0)
                .map(|v| (v / 100.0 * char_twips * EMU_PER_TWIP as f64).round() as i64)
        };
        let chars_val = |name: &str| -> Option<i32> {
            wattr(ind, name).and_then(|v| v.parse::<i32>().ok()).filter(|v| *v != 0)
        };
        // (But beside a length, 0 says that the length is the indent: K0473.)
        let none = |lengths: [&str; 2], counts: [&str; 2]| (lengths.iter().any(|n| twips(ind, n).is_some()) && counts.iter().any(|n| wattr(ind, n).is_some())).then_some(0);
        f.left_chars = chars_val("startChars").or_else(|| chars_val("leftChars")).or_else(|| none(["start", "left"], ["startChars", "leftChars"]));
        f.right_chars = chars_val("endChars").or_else(|| chars_val("rightChars")).or_else(|| none(["end", "right"], ["endChars", "rightChars"]));
        f.first_line_chars = chars_val("hangingChars")
            .map(|v| -v)
            .or_else(|| chars_val("firstLineChars"))
            .or_else(|| none(["hanging", "firstLine"], ["hangingChars", "firstLineChars"]));
        f.left = twips(ind, "start")
            .or_else(|| twips(ind, "left"))
            // With `hangingChars`, `leftChars` is where the first line starts: the text's left is that and the hanging.
            .or_else(|| char_units("startChars").map(|l| l + char_units("hangingChars").unwrap_or(0)))
            .or_else(|| char_units("leftChars").map(|l| l + char_units("hangingChars").unwrap_or(0)));
        f.right = twips(ind, "end")
            .or_else(|| twips(ind, "right"))
            .or_else(|| char_units("endChars"))
            .or_else(|| char_units("rightChars"));
        f.first_line = twips(ind, "hanging").map(|v| -v)
            .or_else(|| twips(ind, "firstLine"))
            .or_else(|| char_units("hangingChars").map(|v| -v))
            .or_else(|| char_units("firstLineChars"));
    }
    if let Some(sp) = child(ppr, "spacing") {
        f.before = twips(sp, "before");
        f.after = twips(sp, "after");
        f.before_lines = wattr(sp, "beforeLines").and_then(|v| v.parse::<i32>().ok());
        f.after_lines = wattr(sp, "afterLines").and_then(|v| v.parse::<i32>().ok());
        // Keep `w:beforeAutospacing` / `w:afterAutospacing` separate from `w:before` / `w:after` so explicit `"0"` overrides
        // an inherited style's autospacing and restores inherited `w:before`/`w:after` (Word 365, #400 G5).
        let auto_attr = |name: &str| wattr(sp, name).map(|v| matches!(v, "1" | "true" | "on"));
        f.auto_before = auto_attr("beforeAutospacing");
        f.auto_after = auto_attr("afterAutospacing");
        match wattr(sp, "lineRule") {
            Some("exact") => {
                if let Some(emu) = twips(sp, "line") {
                    f.line = Some(LineHeight::Exact(emu));
                }
            }
            Some("atLeast") => {
                if let Some(emu) = twips(sp, "line") {
                    f.line = Some(LineHeight::AtLeast(emu));
                }
            }
            _ => {
                if let Some(line) = wattr(sp, "line").and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).map(fractional_twips) {
                    f.line = Some(LineHeight::Auto(line.clamp(0.0, u32::MAX as f64) as u32));
                }
            }
        }
    }
    f.snap = toggle(ppr, "snapToGrid");
    f.kinsoku = toggle(ppr, "kinsoku");
    f.word_wrap = toggle(ppr, "wordWrap");
    f.overflow_punct = toggle(ppr, "overflowPunct");
    f.auto_space_letters = toggle(ppr, "autoSpaceDE");
    f.auto_space_digits = toggle(ppr, "autoSpaceDN");
    f.bidi = toggle(ppr, "bidi");
    f.collapsed = child(ppr, "collapsed").map(|n| !matches!(attr(n, "val"), Some("0" | "false" | "off")));
    f.page_break_before = toggle(ppr, "pageBreakBefore");
    f.suppress_line_numbers = toggle(ppr, "suppressLineNumbers");
    f.suppress_auto_hyphens = toggle(ppr, "suppressAutoHyphens");
    f.contextual_spacing = toggle(ppr, "contextualSpacing");
    f.widow_control = toggle(ppr, "widowControl");
    f.keep_next = toggle(ppr, "keepNext");
    f.keep_lines = toggle(ppr, "keepLines");
    if let Some(frame) = child(ppr, "framePr") {
        let location = match wattr(frame, "dropCap") {
            Some("drop" | "dropped") => DropCapLocation::Drop,
            Some("margin") => DropCapLocation::Margin,
            _ => DropCapLocation::None,
        };
        if location != DropCapLocation::None {
            let lines = wattr(frame, "lines").and_then(|s| s.parse::<u32>().ok()).unwrap_or(3).clamp(1, 10);
            let space = twips(frame, "hSpace").or_else(|| twips(frame, "space")).unwrap_or(0);
            f.drop_cap = Some(Some(DropCap { location, lines, space }));
        } else {
            use ibis_doc_model::{FrameHeightRule, FrameWrap, TableAlign, TableAnchor, TextFramePatch};
            f.framed = Some(true);
            let anchor = |name: &str| match wattr(frame, name) {
                Some("margin") => Some(TableAnchor::Margin),
                Some("page") => Some(TableAnchor::Page),
                Some("text") => Some(TableAnchor::Text),
                _ => None,
            };
            let spec = |name: &str| match wattr(frame, name) {
                Some("left" | "top") => Some(TableAlign::Start),
                Some("center") => Some(TableAlign::Center),
                Some("right" | "bottom") => Some(TableAlign::End),
                Some("inside") => Some(TableAlign::Inside),
                Some("outside") => Some(TableAlign::Outside),
                Some("inline") => Some(TableAlign::Inline),
                _ => None,
            };
            let wrap = match wattr(frame, "wrap") {
                Some("notBeside") => Some(FrameWrap::NotBeside),
                Some("none") => Some(FrameWrap::None),
                Some("around" | "auto" | "tight" | "through") => Some(FrameWrap::Around),
                _ => None,
            };
            let height_rule = match wattr(frame, "hRule") {
                Some("exact") => Some(FrameHeightRule::Exact),
                Some("auto") => Some(FrameHeightRule::Auto),
                Some("atLeast") => Some(FrameHeightRule::AtLeast),
                _ => None,
            };
            let patch = TextFramePatch {
                width: twips(frame, "w"),
                horz_anchor: anchor("hAnchor"),
                vert_anchor: anchor("vAnchor"),
                x: twips(frame, "x"),
                x_align: spec("xAlign"),
                y: twips(frame, "y"),
                y_align: spec("yAlign"),
                h_space: twips(frame, "hSpace"),
                v_space: twips(frame, "vSpace"),
                wrap,
                height: twips(frame, "h"),
                height_rule,
            };
            f.frame_patch = Some(patch);
        }
    }
    if let Some(tabs) = child(ppr, "tabs") {
        for tab in children(tabs, "tab") {
            let Some(position) = twips(tab, "pos") else { continue };
            let stop = (wattr(tab, "val") != Some("clear")).then(|| {
                let align = wattr(tab, "val").and_then(TabAlign::from_xml).unwrap_or(TabAlign::Left);
                let leader = TabLeader::from_xml(wattr(tab, "leader"));
                TabStop { position, align, leader }
            });
            f.tabs.push(TabChange { position, stop });
        }
    }
    if let Some(shd) = child(ppr, "shd") {
        let (fill, pat, color) = shading_detail(shd, theme);
        f.shading = Some(shading(shd, theme));
        if pat.is_some() {
            f.shading_fill = fill.map(Some);
            f.shading_pattern = pat.map(Some);
            f.shading_color = color.map(Some);
        }
    }
    if let Some(bdr) = child(ppr, "pBdr") {
        for (i, (logical, physical)) in [("top", "top"), ("end", "right"), ("bottom", "bottom"), ("start", "left")].into_iter().enumerate() {
            if let Some(edge) = child(bdr, logical).or_else(|| child(bdr, physical)) {
                f.borders[i] = Some(border(edge, Some(theme)));
                // An edge set to `none` keeps its space as room though no line is drawn (`FlowParagraph::none_border_space`); `nil` and a line do not.
                let none_space = if wattr(edge, "val") == Some("none") { wattr(edge, "space").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0).max(0) * 12_700 } else { 0 };
                f.none_border_space[i] = Some(none_space);
            }
        }
        if let Some(edge) = child(bdr, "between") {
            f.border_between = Some(border(edge, Some(theme)));
        }
    }
    if let Some(num) = child(ppr, "numPr") {
        f.num_id = wval(num, "numId").and_then(|v| v.parse().ok());
        f.level = wval(num, "ilvl").and_then(|v| v.parse().ok());
    }
    f
}

/// A theme colour named as WordprocessingML names them (`accent1`,
/// `text1`, …), lightened by `tint` or darkened by `shade` (hex bytes).
fn theme_color(theme: &Theme, name: &str, tint: Option<&str>, shade: Option<&str>) -> Option<Rgb> {
    let key = match name {
        "text1" | "dark1" => "dk1",
        "background1" | "light1" => "lt1",
        "text2" | "dark2" => "dk2",
        "background2" | "light2" => "lt2",
        "hyperlink" => "hlink",
        "followedHyperlink" => "folHlink",
        other => other,
    };
    let base = theme.color(key)?;
    // Word's tint and shade are the model's (`FlowThemeColor::resolve`, measured against Word): the colour a file opens with is the one the
    // editor gives when the same square of the colour table is chosen (#290 T36: Grayscale's accent 1 lighter was EAEAEA read, EBEBEB chosen).
    ibis_doc_model::FlowThemeColor::new(key, tint, shade).resolve(&[(key.to_string(), base)])
}

/// The components of a shading (`w:shd`): (fill, pattern, pattern color).
fn shading_detail(shd: Node, theme: &Theme) -> (Option<Rgb>, Option<ShadingPattern>, Option<Rgb>) {
    let fill = match wattr(shd, "themeFill") {
        Some(t) => theme_color(theme, t, wattr(shd, "themeFillTint"), wattr(shd, "themeFillShade"))
            .or_else(|| wattr(shd, "fill").and_then(hex)),
        None => wattr(shd, "fill").and_then(hex),
    };
    // `themeColor="none"` makes the pattern colour automatic (black), whatever `w:color` is (DCMB-01791: a solid
    // shading with `w:color="808080"` and `themeColor="none"` is black in Word's PDF; ECMA-376 §17.18.78 ST_Shd:
    // solid is all of `w:color`). The sRGB value is only the fallback of a theme colour Word knows.
    let color = match wattr(shd, "themeColor") {
        Some("none") => None,
        Some(t) => theme_color(theme, t, wattr(shd, "themeTint"), wattr(shd, "themeShade"))
            .or_else(|| wattr(shd, "color").and_then(hex)),
        None => wattr(shd, "color").and_then(hex),
    };
    let val = wattr(shd, "val").unwrap_or("clear");
    let pattern = ShadingPattern::from_ooxml(val);
    (fill, pattern, color)
}

/// The colour of a shading (`w:shd`): the fill, with the pattern's
/// colour (`w:color`) over it in the pattern's share (a percentage, or a
/// stripe's or grid's share of the area). `None` for no shading.
fn shading(shd: Node, theme: &Theme) -> Option<Rgb> {
    let (fill, _, color) = shading_detail(shd, theme);
    let val = wattr(shd, "val").unwrap_or("clear");
    let share = match val {
        "nil" => return None,
        "clear" => 0.0,
        "solid" => 1.0,
        v if v.starts_with("pct") => v[3..].parse::<f32>().unwrap_or(0.0) / 100.0,
        "thinHorzStripe" | "thinVertStripe" | "thinReverseDiagStripe" | "thinDiagStripe" => 0.25,
        "thinHorzCross" | "thinDiagCross" => 0.4375,
        "horzStripe" | "vertStripe" | "reverseDiagStripe" | "diagStripe" => 0.5,
        "horzCross" | "diagCross" => 0.75,
        _ => 0.0,
    };
    if share == 0.0 {
        return fill;
    }
    // An automatic pattern colour is black; an automatic fill, white.
    let (c, f) = (color.unwrap_or(Rgb::BLACK), fill.unwrap_or(Rgb(0xffffff)));
    let mix = |shift: u32| {
        let (a, b) = (((c.0 >> shift) & 0xff) as f32, ((f.0 >> shift) & 0xff) as f32);
        ((a * share + b * (1.0 - share)).round() as u32) << shift
    };
    Some(Rgb(mix(16) | mix(8) | mix(0)))
}

/// A glyph of a symbol font (`Symbol`, `Wingdings`, `Wingdings 2`, `Wingdings 3`) as the Unicode character it shows (the tables of
/// [`crate::symbol_font`]). A code of a typeface with no such character (a hand, a clock) is `None`.
fn symbol_char(c: char, font: Option<&str>) -> Option<char> {
    let font = font.filter(|f| crate::symbol_font::is_known(f))?;
    match crate::symbol_font::stand_in(font, c) {
        Some(mapped) => Some(mapped),
        // A character that is no code of the typeface (a letter written in it) is itself.
        None if crate::symbol_font::code_of(c).is_none() && !(0xe000..=0xf8ff).contains(&(c as u32)) => Some(c),
        None => None,
    }
}

/// A bullet of a symbol font as the Unicode character it shows.
fn bullet_char(c: char, font: Option<&str>) -> char {
    if let Some(mapped) = symbol_char(c, font) {
        return mapped;
    }
    if font.is_some_and(|f| f.starts_with("Wingdings")) || (0xf000..=0xf0ff).contains(&(c as u32)) {
        '●'
    } else {
        c
    }
}

/// The lists of `numbering.xml`.
/// The pictures of the picture bullets (`w:numPicBullet`): id, the relationship
/// of the image and the size the bullet's shape says (EMU).
fn pic_bullet_sources(root: Node) -> Vec<(u32, String, Option<EmuSize>)> {
    let mut out = Vec::new();
    for bullet in children(root, "numPicBullet") {
        let Some(id) = wattr(bullet, "numPicBulletId").and_then(|v| v.parse().ok()) else { continue };
        let image = bullet.descendants().find(|n| n.is_element() && n.tag_name().name() == "imagedata").and_then(|n| rattr(n, "id"))
            .or_else(|| bullet.descendants().find(|n| n.is_element() && n.tag_name().name() == "blip").and_then(blip_embed));
        let Some(rid) = image else { continue };
        // v:shape's style="width:9pt;height:9pt".
        let style = bullet.descendants().find(|n| n.is_element() && n.tag_name().name() == "shape").and_then(|n| n.attribute("style"));
        let pt = |name: &str| style.and_then(|st| st.split(';').find_map(|kv| kv.trim().strip_prefix(&format!("{name}:")).map(str::to_string))).and_then(|v| v.trim().strip_suffix("pt").and_then(|n| n.trim().parse::<f64>().ok()));
        let size = pt("width").zip(pt("height")).map(|(w, h)| EmuSize::new((w * 12700.0) as i64, (h * 12700.0) as i64));
        out.push((id, rid.to_string(), size));
    }
    out
}

/// A list level's `w:numFmt`. Word writes a format of its own (001, 002…) as `w:val="custom"` with the pattern in `w:format`, in an `mc:AlternateContent` with a plain
/// number for the programs that do not know it (K0360).
fn number_format(lvl: Node) -> String {
    let choice = || child(lvl, "AlternateContent").and_then(|a| child(a, "Choice")).and_then(|c| child(c, "numFmt"));
    let fallback = || child(lvl, "AlternateContent").and_then(|a| child(a, "Fallback")).and_then(|c| wval(c, "numFmt"));
    let Some(own) = child(lvl, "numFmt").or_else(choice) else { return "decimal".into() };
    match (wattr(own, "val"), wattr(own, "format")) {
        (Some("custom"), Some(pattern)) => format!("{}{pattern}", ibis_doc_model::flow::CUSTOM_NUMBER_FORMAT),
        (Some("custom") | None, _) => fallback().unwrap_or("decimal").to_string(),
        (Some(format), _) => format.to_string(),
    }
}

fn read_list_level(lvl: Node, theme: &Theme) -> ListLevel {
    let run = child(lvl, "rPr").map(|r| run_format(r, theme)).unwrap_or_default();
    let format = number_format(lvl);
    let raw = wval(lvl, "lvlText").unwrap_or("");
    let mut text = String::new();
    for c in raw.chars() {
        if format != "bullet" {
            text.push(c);
            continue;
        }
        let stand_in = bullet_char(c, run.font.as_deref());
        text.push(stand_in);
        // A glyph of a symbol typeface is a plain shape: the text presentation selector keeps the hourglass and the zodiac signs
        // from being drawn as colour emoji.
        if run.font.as_deref().is_some_and(crate::symbol_font::is_known) && crate::symbol_font::emoji_by_default(stand_in) {
            text.push('\u{fe0e}');
        }
    }
    // The symbol typeface's character (U+F000 and the code), for the room it takes.
    let symbol = match (format.as_str(), run.font.as_deref(), raw.chars().next()) {
        ("bullet", Some(f), Some(c)) if crate::symbol_font::is_known(f) && raw.chars().count() == 1 => {
            let code = c as u32;
            char::from_u32(if code < 0x100 { 0xf000 + code } else { code }).map(|c| (f.to_string(), c))
        }
        _ => None,
    };
    // A symbol font's bullet is drawn as the Unicode character, in the paragraph's font (while its
    // original typeface stays in `symbol` for line-height metrics and saving).
    let mut run = run;
    if format == "bullet" && run.font.as_deref().is_some_and(crate::symbol_font::is_known) {
        // Every slot that names the symbol typeface goes with it (w:hAnsi and w:cs are written beside w:ascii); the model
        // of a new bullet list has none of them, so a hAnsi left behind would read back differently.
        let face = run.font.take();
        for slot in [&mut run.h_ansi_font, &mut run.cs_font, &mut run.east_asian_font] {
            if *slot == face {
                *slot = None;
            }
        }
        run.east_asia_hint = None;
    }
    ListLevel {
        start: wval(lvl, "start").and_then(|v| v.parse().ok()).unwrap_or(1),
        format,
        text,
        align: match wval(lvl, "lvlJc") {
            Some("center") => FlowAlign::Center,
            Some("right" | "end") => FlowAlign::Right,
            _ => FlowAlign::Left,
        },
        suffix: match wval(lvl, "suff") {
            Some("space") => ListSuffix::Space,
            Some("nothing") => ListSuffix::Nothing,
            _ => ListSuffix::Tab,
        },
        para: child(lvl, "pPr").map(|p| para_format(p, theme)).unwrap_or_default(),
        run,
        pic_bullet: wval(lvl, "lvlPicBulletId").and_then(|v| v.parse().ok()),
        symbol,
        lvl_restart: wval(lvl, "lvlRestart").and_then(|v| v.parse().ok()),
        is_lgl: toggle(lvl, "isLgl").unwrap_or(false),
    }
}

fn numbering(root: Node, theme: &Theme) -> Numbering {
    let mut out = Numbering::default();
    for abs in children(root, "abstractNum") {
        let Some(id) = wattr(abs, "abstractNumId").and_then(|v| v.parse().ok()) else { continue };
        let levels: Vec<ListLevel> = children(abs, "lvl").map(|lvl| read_list_level(lvl, theme)).collect();
        let num_style_link = wval(abs, "numStyleLink").map(str::to_string);
        let style_link = wval(abs, "styleLink").map(str::to_string);
        out.abstracts.insert(id, AbstractList { levels, num_style_link, style_link });
    }
    for num in children(root, "num") {
        let Some(id) = wattr(num, "numId").and_then(|v| v.parse().ok()) else { continue };
        let Some(abstract_id) = wval(num, "abstractNumId").and_then(|v| v.parse().ok()) else { continue };
        let mut start_overrides = std::collections::BTreeMap::new();
        let mut level_overrides = std::collections::BTreeMap::new();
        for o in children(num, "lvlOverride") {
            let Some(l) = wattr(o, "ilvl").and_then(|v| v.parse().ok()) else { continue };
            if let Some(s) = wval(o, "startOverride").and_then(|v| v.parse().ok()) {
                start_overrides.insert(l, s);
            }
            if let Some(lvl) = child(o, "lvl") {
                level_overrides.insert(l, read_list_level(lvl, theme));
            }
        }
        out.nums.insert(id, ListInstance { abstract_id, start_overrides, level_overrides });
    }
    out
}

/// The borders a `w:tblBorders` or `w:tcBorders` says: top, right, bottom, left, inside across and inside down, by their logical names or the older `right` and `left`.
/// `Some(None)` is a side it says has no line.
fn border_set(borders: Node, theme: Option<&Theme>) -> [Option<Option<FlowBorder>>; 6] {
    [("top", "top"), ("end", "right"), ("bottom", "bottom"), ("start", "left"), ("insideH", "insideH"), ("insideV", "insideV")]
        .map(|(logical, physical)| child(borders, logical).or_else(|| child(borders, physical)).map(|e| border(e, theme)))
}

/// A border element (`w:top`, `w:insideH`, …); `None` for no line.
fn border(edge: Node, theme: Option<&Theme>) -> Option<FlowBorder> {
    let kind = wattr(edge, "val")?;
    use BorderStyle::*;
    let style = match kind {
        "nil" | "none" => return None,
        "thick" => Thick,
        "double" => Double,
        "triple" => Triple,
        "dotted" => Dotted,
        "dashed" => Dashed,
        "dotDash" => DotDash,
        "dotDotDash" => DotDotDash,
        "dashSmallGap" => DashSmallGap,
        "dashDotStroked" => DashDotStroked,
        "thinThickSmallGap" => ThinThickSmallGap,
        "thickThinSmallGap" => ThickThinSmallGap,
        "thinThickThinSmallGap" => ThinThickThinSmallGap,
        "thinThickMediumGap" => ThinThickMediumGap,
        "thickThinMediumGap" => ThickThinMediumGap,
        "thinThickThinMediumGap" => ThinThickThinMediumGap,
        "thinThickLargeGap" => ThinThickLargeGap,
        "thickThinLargeGap" => ThickThinLargeGap,
        "thinThickThinLargeGap" => ThinThickThinLargeGap,
        "wave" => Wave,
        "doubleWave" => DoubleWave,
        "threeDEmboss" => ThreeDEmboss,
        "threeDEngrave" => ThreeDEngrave,
        "outset" => Outset,
        "inset" => Inset,
        _ => Single,
    };
    // Eighths of a point.
    let size = wattr(edge, "sz").and_then(|v| v.parse::<i64>().ok()).unwrap_or(4);
    let color = if let Some(t) = wattr(edge, "themeColor")
        && let Some(theme) = theme
        && let Some(rgb) = theme_color(theme, t, wattr(edge, "themeTint"), wattr(edge, "themeShade"))
    {
        rgb
    } else {
        wattr(edge, "color").and_then(hex).unwrap_or(Rgb::BLACK)
    };
    // The colour as the file names it (K0151 T14): automatic, or a theme colour (kept to be written back as it was).
    let auto = wattr(edge, "color").is_none_or(|c| c == "auto") && wattr(edge, "themeColor").is_none();
    let theme_ref = wattr(edge, "themeColor").and_then(|t| ibis_doc_model::ThemeRef::from_word(t, wattr(edge, "themeTint"), wattr(edge, "themeShade"), color));
    Some(FlowBorder {
        width: size * 12_700 / 8,
        color,
        style,
        space: wattr(edge, "space").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) * 12_700,
        // A cell's art border is drawn as a plain line; the room it takes is its `w:sz` in points
        // (see `art_room`).
        art: ArtBorder::from_name(kind),
        auto,
        theme: theme_ref,
    })
}

/// The path of `node` below `ancestor` (see `crate::xml::element_path`).
fn relative_path(node: Node, ancestor: Node) -> Vec<u32> {
    let mut path = Vec::new();
    let mut at = node;
    while at != ancestor {
        let Some(parent) = at.parent() else { break };
        path.push(elements(parent).position(|c| c == at).unwrap_or(0) as u32);
        at = parent;
    }
    path.reverse();
    path
}

/// Where the ids of a text box's blocks start (`Reader::box_id`).
const BOX_ID_BASE: u32 = 0x8000_0000;

struct Reader<'p, 'd, 'i> {
    package: &'p Package<'p>,
    theme: &'p Theme,
    styles: &'p FlowStyles,
    /// The styles' elements (for tables' properties).
    style_nodes: HashMap<String, Node<'d, 'i>>,
    presentation: &'p mut Presentation,
    media: HashMap<String, (MediaId, MediaFormat)>,
    /// The theme's own element (its line, fill and effect styles, which `p:style`/`wps:style` refer to).
    theme_node: Option<Node<'d, 'i>>,
    /// The last id given to a paragraph or table.
    last_id: u32,
    /// The numbers the file gives its drawings (`wp:docPr`, `cNvPr`), once a shape without one needs a number that is none of them ([`Self::new_shape_number`]).
    file_shape_ids: Option<std::collections::HashSet<u64>>,
    /// The ids of the blocks of a text box's content (`text_box_blocks`) count from `BOX_ID_BASE`, apart from the body's, so that reading them takes none
    /// of the ids the body's paragraphs and tables would have had (the ids a document is read with do not change for a text box in it).
    box_id: u32,
    /// The part being read, and where things came from.
    part: String,
    sources: SourceMap,
    /// The complex fields open where reading is.
    fields: FieldState,
    /// The paragraphs that end a section, in order.
    sections: Vec<u32>,
    /// The tracked change being read in (`w:ins`, `w:del`).
    revision: Option<Revision>,
    /// Grouped shapes (`wpg:wgp`, DOCX-FLOAT-016).
    shape_groups: Vec<ibis_doc_model::ShapeGroup>,
    /// `<wp:inline><wpg:wgp>` bounding extents keyed by first leaf `ShapeId` (K0192 Phase H5, H5-1).
    inline_group_extents: std::collections::BTreeMap<ShapeId, EmuSize>,
    /// A floating group's extent by each of its shapes, from the shape's offset (`FlowDocument::floating_group_wrap`).
    floating_group_wrap: std::collections::BTreeMap<ShapeId, EmuRect>,
    /// The colour text typed into a shape with none has (`FlowDocument::empty_shape_text`).
    empty_shape_text: std::collections::BTreeMap<ShapeId, Option<ibis_doc_model::Rgb>>,
    /// The tables of a nest that are read already, innermost first (`blocks` takes the table of its node from here: a nest is read from inside out by a loop, not by each table calling the
    /// reader of the one inside it, which took a stack of its own for every level: GitHub issue #351).
    table_cache: HashMap<roxmltree::NodeId, FlowTable>,
    /// Fixed-width (`w:tblLayout w:type="fixed"` + `w:tblW w:type="dxa"`) scaling applied to each table, keyed by `FlowTable::id` (#400 Wave 3 W3-D).
    table_fixed_scales: HashMap<u32, FixedTableScale>,
    /// Reading a text box's content as blocks (`text_box_blocks`): a text box inside it (Word makes none) is read as its text only, so the content is not
    /// read, laid out and drawn inside itself without end.
    in_text_box: bool,
    /// Cumulative paragraphs read across body, tables, headers/footers, notes, comments and text boxes (K0192 / E2, E3, E5, E6).
    paragraphs: usize,
    /// Cumulative table cells read across the document (K0192 / S7).
    table_cells: usize,
    /// First structural limit error encountered during reading; once set, all read loops short-circuit.
    limit_error: Option<Error>,
    /// The package's core properties (`docProps/core.xml`), read when a content control bound to them is met (`binding`).
    core_properties: Option<ibis_doc_model::DocProperties>,
    /// The bound content controls met, and the custom XML part of each store item they name.
    bound: ibis_doc_model::bound_controls::BoundControls,
    custom_xml_parts: HashMap<String, Option<String>>,
}

/// Column scaling factor applied to a fixed-layout table when `w:tblW` differs from the sum of its column widths (#400 Wave 3 W3-D).
#[derive(Clone, Copy)]
enum FixedTableScale {
    /// Content width inside cell margins was shrunk by `ratio`, keeping horizontal cell margins intact.
    MarginCut(f64),
    /// All column widths were scaled proportionally by `ratio`.
    Proportional(f64),
}

/// A row's cells (`w:tc`), in a content control (`w:sdt`) too.
fn table_cells<'a, 'i>(tr: Node<'a, 'i>) -> Vec<Node<'a, 'i>> {
    elements(tr)
        .filter(|n| n.has_tag_name("tc") || n.has_tag_name("sdt"))
        .flat_map(|n| if n.has_tag_name("sdt") { child(n, "sdtContent").map(|c| children(c, "tc").collect::<Vec<_>>()).unwrap_or_default() } else { vec![n] })
        .collect()
}

/// Whether `node` is a table of the document's own namespace (`w:tbl`).
fn is_table(node: Node) -> bool {
    node.is_element() && node.tag_name().name() == "tbl"
}

/// How many tables `node` is inside.
fn table_depth(node: Node) -> usize {
    node.ancestors().skip(1).filter(|n| is_table(*n)).count()
}

/// The page setup of a section (`w:sectPr`).
/// A `w:style` element as the model has a style (`kind` from its `w:type`; the style's own id is the name when it has none): the one reading of a style, for the document's styles part and for the data of the built-in ones.
pub(crate) fn flow_style_of(style: Node<'_, '_>, id: &str, kind: StyleKind, theme: &Theme) -> FlowStyle {
    FlowStyle {
                    kind,
                    name: wval(style, "name").unwrap_or(id).to_string(),
                    based_on: wval(style, "basedOn").map(str::to_string),
                    para: child(style, "pPr").map(|p| para_format(p, &theme)).unwrap_or_default(),
                    run: child(style, "rPr").map(|r| run_format(r, &theme)).unwrap_or_default(),
                    next: wval(style, "next").map(str::to_string),
                    auto_update: child(style, "autoRedefine").is_some_and(|e| !matches!(wattr(e, "val"), Some("0" | "false" | "off"))),
                    ui_priority: wval(style, "uiPriority").and_then(|v| v.parse().ok()),
                    quick: child(style, "qFormat").is_some_and(|e| !matches!(wattr(e, "val"), Some("0" | "false" | "off"))),
                    conditional: children(style, "tblStylePr")
                        .filter_map(|c| {
                            Some(ibis_doc_model::TableCondition {
                                region: ibis_doc_model::TableRegion::from_name(wattr(c, "type")?)?,
                                para: child(c, "pPr").map(|p| para_format(p, &theme)).unwrap_or_default(),
                                run: child(c, "rPr").map(|r| run_format(r, &theme)).unwrap_or_default(),
                                fill: child(c, "tcPr").and_then(|t| child(t, "shd")).and_then(|s| shading(s, &theme)),
                            })
                        })
                        .collect(),
                    num_id: child(style, "pPr").and_then(|p| child(p, "numPr")).and_then(|n| wval(n, "numId")).and_then(|v| v.parse().ok()),
                }
}

fn page_setup(sect: Node) -> PageSetup {
    let default = PageSetup::ooxml_default();
    let mut page = default;
    if let Some(size) = child(sect, "pgSz") {
        let w = twips(size, "w").unwrap_or(default.size.width);
        let h = twips(size, "h").unwrap_or(default.size.height);
        page.size = EmuSize::new(
            if (ibis_doc_model::MIN_PAGE_SIDE_EMU..=ibis_doc_model::MAX_PAGE_SIDE_EMU).contains(&w) { w } else { default.size.width },
            if (ibis_doc_model::MIN_PAGE_SIDE_EMU..=ibis_doc_model::MAX_PAGE_SIDE_EMU).contains(&h) { h } else { default.size.height },
        );
    }
    if let Some(m) = child(sect, "pgMar") {
        // ECMA-376 §17.6.11: negative top/bottom margins are fixed exact margins (tall header/footer never pushes body; K0192 Phase G, G-D5).
        let raw_top = twips(m, "top").unwrap_or(default.top);
        page.top_exact = raw_top < 0;
        page.top = raw_top.saturating_abs();
        page.right = twips(m, "right").unwrap_or(default.right);
        let raw_bottom = twips(m, "bottom").unwrap_or(default.bottom);
        page.bottom_exact = raw_bottom < 0;
        page.bottom = raw_bottom.saturating_abs();
        page.left = twips(m, "left").unwrap_or(default.left);
        page.header = twips(m, "header").unwrap_or(default.header);
        page.footer = twips(m, "footer").unwrap_or(default.footer);
        page.gutter = twips(m, "gutter").unwrap_or(0).max(0);
    }
    // Keep usable body width and height positive within the normalized page (K0192 / S4, S5):
    // for tiny legal pages (down to 0.1" = 144 twips), cap the required body span to half the page side
    // so 0-margin tiny pages preserve their margins, while impossible margins fall back to safe defaults.
    let min_body_w = ibis_doc_model::MIN_BODY_SPAN_EMU.min(page.size.width / 2);
    let min_body_h = ibis_doc_model::MIN_BODY_SPAN_EMU.min(page.size.height / 2);
    if page.left < 0 || page.right < 0 || page.left.saturating_add(page.right).saturating_add(page.gutter) > page.size.width - min_body_w {
        let safe = default.left.min((page.size.width - min_body_w) / 2);
        page.left = safe;
        page.right = safe;
        page.gutter = 0;
    }
    if page.top.saturating_add(page.bottom) > page.size.height - min_body_h {
        let safe = default.top.min((page.size.height - min_body_h) / 2);
        page.top = safe;
        page.bottom = safe;
        page.top_exact = false;
        page.bottom_exact = false;
    }
    page.header = page.header.clamp(0, page.size.height / 2);
    page.footer = page.footer.clamp(0, page.size.height / 2);
    if let Some(n) = child(sect, "footnotePr") {
        page.footnotes = note_settings(n, page.footnotes);
    }
    if let Some(n) = child(sect, "endnotePr") {
        page.endnotes = note_settings(n, page.endnotes);
    }
    page.v_align = match child(sect, "vAlign").and_then(|v| wattr(v, "val")) {
        Some("center") => ibis_doc_model::PageVAlign::Center,
        Some("bottom") => ibis_doc_model::PageVAlign::Bottom,
        Some("both") => ibis_doc_model::PageVAlign::Both,
        _ => ibis_doc_model::PageVAlign::Top,
    };
    if let Some(grid) = child(sect, "docGrid") {
        let grid_type = match wattr(grid, "type") {
            Some("lines") => ibis_doc_model::DocGridType::Lines,
            Some("linesAndChars") => ibis_doc_model::DocGridType::LinesAndChars,
            Some("snapToChars") => ibis_doc_model::DocGridType::SnapToChars,
            Some("default") => ibis_doc_model::DocGridType::Default,
            // Without a type the grid is the default one (none): Word does not line paragraphs up on its pitch.
            _ => ibis_doc_model::DocGridType::Default,
        };
        page.doc_grid_type = grid_type;
        if grid_type != ibis_doc_model::DocGridType::Default {
            page.line_pitch = twips(grid, "linePitch");
            // In 1/4096 pt.
            page.char_space = wattr(grid, "charSpace").and_then(|v| v.parse::<i64>().ok()).map(|v| v * 12_700 / 4096);
        }
    }
    if let Some(start) = child(sect, "pgNumType").and_then(|n| wattr(n, "start")).and_then(|v| v.parse().ok()) {
        page.first_page = start;
    }
    page.direction = child(sect, "textDirection").and_then(|n| wattr(n, "val")).map_or_default(ibis_doc_model::CellDirection::from_section_name);
    // w:countBy 0 (and a missing one, whose default is 0) is no numbering at all: Word (Microsoft 365) shows no line
    // numbers and reports LineNumbering.Active = 0 for both (GitHub issue #140, tasks/doc/issue140-check-20261110/).
    if let Some(n) = child(sect, "lnNumType").filter(|n| wattr(*n, "countBy").and_then(|v| v.parse::<u32>().ok()).is_some_and(|c| c > 0)) {
        page.line_numbers = Some(ibis_doc_model::LineNumbers {
            count_by: wattr(n, "countBy").and_then(|v| v.parse().ok()).unwrap_or(1).max(1),
            // w:start is one less than the first number.
            start: wattr(n, "start").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) + 1,
            distance: twips(n, "distance").unwrap_or(0),
            restart: match wattr(n, "restart") {
                Some("newSection") => ibis_doc_model::LineNumberRestart::NewSection,
                Some("continuous") => ibis_doc_model::LineNumberRestart::Continuous,
                _ => ibis_doc_model::LineNumberRestart::NewPage,
            },
        });
    }
    if let Some(cols) = child(sect, "cols") {
        let c = &mut page.columns;
        let listed: Vec<(i64, i64)> = children(cols, "col").map(|col| (twips(col, "w").unwrap_or(0), twips(col, "space").unwrap_or(0))).collect();
        c.count = wattr(cols, "num").and_then(|v| v.parse::<u8>().ok()).unwrap_or(1).clamp(1, PageColumns::MAX as u8);
        c.space = twips(cols, "space").unwrap_or(c.space);
        c.separator = wattr(cols, "sep").is_some_and(|v| v == "1" || v == "true" || v == "on");
        // Columns of their own widths (w:equalWidth off, w:col each).
        if wattr(cols, "equalWidth").is_some_and(|v| v == "0" || v == "false" || v == "off") && listed.len() >= c.count as usize && c.count > 1 {
            let mut widths = [(0, 0); PageColumns::MAX];
            for (w, l) in widths.iter_mut().zip(&listed) {
                *w = *l;
            }
            c.widths = Some(widths);
        }
    }
    if let Some(b) = child(sect, "pgBorders") {
        page.borders_from_text = wattr(b, "offsetFrom") == Some("text");
        for (i, name) in ["top", "right", "bottom", "left"].into_iter().enumerate() {
            let edge = child(b, name);
            let val = edge.and_then(|e| wattr(e, "val"));
            let art = val.and_then(ArtBorder::from_name);
            page.borders[i] = if let Some(art_border) = art {
                let e = edge.unwrap();
                // For art borders, w:sz specifies width in points (default is 24 pt).
                let sz_pt = wattr(e, "sz").and_then(|v| v.parse::<i64>().ok()).unwrap_or(24);
                let color = wattr(e, "color").and_then(hex).unwrap_or(Rgb::BLACK);
                let space_pt = wattr(e, "space").and_then(|v| v.parse::<i64>().ok()).unwrap_or(24);
                Some(FlowBorder {
                    width: sz_pt * 12_700,
                    color,
                    style: BorderStyle::Single,
                    space: space_pt * 12_700,
                    art: Some(art_border), auto: false, theme: None
                })
            } else {
                edge.and_then(|e| border(e, None))
            };
        }
    }
    page
}

/// The ids of the separators of the notes the settings name (`w:footnotePr/w:footnote`, `w:endnotePr/w:endnote`): Word uses no other ones (`NoteSeparatorBlocks`).
fn named_separators(settings: &str, element: &str) -> Vec<String> {
    let Ok(xml) = parse("settings", settings) else { return Vec::new() };
    child(xml.root_element(), &format!("{element}Pr"))
        .map(|pr| elements(pr).filter(|e| e.tag_name().name() == element).filter_map(|e| wattr(e, "id")).map(|id| id.trim().to_string()).collect())
        .unwrap_or_default()
}

/// Notes' numbering and place (`w:footnotePr` / `w:endnotePr`), over `base`.
fn note_settings(n: Node, base: ibis_doc_model::NoteSettings) -> ibis_doc_model::NoteSettings {
    use ibis_doc_model::{NoteFormat, NotePosition, NoteRestart};
    let mut out = base;
    if let Some(f) = child(n, "numFmt").and_then(|e| wattr(e, "val")).and_then(NoteFormat::from_ooxml) {
        out.format = f;
    }
    if let Some(v) = child(n, "numStart").and_then(|e| wattr(e, "val")).and_then(|v| v.parse().ok()) {
        out.start = v;
    }
    if let Some(v) = child(n, "numRestart").and_then(|e| wattr(e, "val")) {
        out.restart = match v {
            "eachSect" => NoteRestart::EachSection,
            "eachPage" => NoteRestart::EachPage,
            _ => NoteRestart::Continuous,
        };
    }
    if let Some(v) = child(n, "pos").and_then(|e| wattr(e, "val")) {
        out.position = match v {
            "beneathText" => NotePosition::BeneathText,
            "sectEnd" => NotePosition::SectionEnd,
            "docEnd" => NotePosition::DocumentEnd,
            _ => NotePosition::PageBottom,
        };
    }
    out
}

/// The chapter number in the page numbers (`w:pgNumType`'s `chapStyle` and `chapSep`).
fn page_chapter(numbers: Option<Node>) -> Option<(u32, String)> {
    let numbers = numbers?;
    let level = wattr(numbers, "chapStyle")?.parse::<u32>().ok().filter(|l| (1..=9).contains(l))?;
    Some((level, wattr(numbers, "chapSep").unwrap_or("hyphen").to_string()))
}

/// A section's setup without its headers and footers (read afterwards).
fn section_setup(sect: Node) -> SectionSetup {
    let numbers = child(sect, "pgNumType");
    SectionSetup {
        page: page_setup(sect),
        restart_numbering: numbers.and_then(|n| wattr(n, "start")).is_some(),
        page_number_format: numbers.and_then(|n| wattr(n, "fmt")).map(str::to_string),
        page_chapter: page_chapter(numbers),
        title_page: toggle(sect, "titlePg").unwrap_or(false),
        parts: Default::default(),
        page_revision: page_revision(sect),
    }
}

/// The page setup `before` a tracked change with the settings' part of `page` (見開きページ, 複数ページ, とじしろの位置, the drawing grid:
/// `w:settings`, not the section's, so not changed by it).
fn with_settings(before: &mut PageSetup, page: &PageSetup) {
    before.mirror_margins = page.mirror_margins;
    before.multiple_pages = page.multiple_pages;
    before.book_fold_sheets = page.book_fold_sheets;
    before.gutter_at_top = page.gutter_at_top;
    before.drawing_grid = page.drawing_grid;
}

/// A section's page setup changed as a tracked change (`w:sectPrChange`, #396 S6): the setup before, in the change's own `w:sectPr`.
fn page_revision(sect: Node) -> Option<ibis_doc_model::PageRevision> {
    let change = child(sect, "sectPrChange")?;
    Some(ibis_doc_model::PageRevision {
        before: child(change, "sectPr").map(page_setup).unwrap_or_else(PageSetup::ooxml_default),
        author: wattr(change, "author").unwrap_or_default().to_string(),
        date: wattr(change, "date").unwrap_or_default().to_string(),
    })
}

/// The part a section's header or footer of `kind` is in.
fn part_reference(sect: Node, kind: PartKind, rels: &Rels) -> Option<String> {
    let name = if kind.is_footer() { "footerReference" } else { "headerReference" };
    let wanted = kind.reference_type();
    let node = children(sect, name).find(|n| match wattr(*n, "type") {
        None => wanted == "default",
        Some(t) => t == wanted,
    })?;
    let rid = rattr(node, "id")?;
    rels.get(rid).filter(|r| !r.external).map(|r| r.target.clone())
}

/// Give section paragraph `id` (directly in `blocks`) its part of `kind`.
fn set_section_part(blocks: &mut [Block], id: u32, kind: PartKind, content: Vec<Block>) {
    for b in blocks {
        if let Block::Paragraph(p) = b
            && p.id == id
            && let Some(section) = p.section.as_mut()
        {
            Arc::make_mut(section).parts[kind.index()] = Some(content);
            return;
        }
    }
}

/// What is being read of a paragraph: its element and where each position
/// of its runs came from.
struct ParaRead<'d, 'i> {
    p: Node<'d, 'i>,
    atoms: Vec<AtomSource>,
    /// A table of contents' field starts at the paragraph's start, or ends
    /// in it.
    field_start: Option<String>,
    field_end: bool,
    /// That field's `w:fldChar` is marked `w:dirty`.
    field_dirty: bool,
    /// That field is locked (`w:fldLock`).
    field_locked: bool,
    /// The bookmarks that start in the paragraph's runs (their names) and the characters of text before each.
    bookmark_at: Vec<(String, usize)>,
    /// Number of `<w:r>` elements visited in this paragraph (K0192 / S9).
    run_elements: usize,
    /// Lazy sibling-index cache for parents with > 16 element children, avoiding O(R^2) `relative_path` scans (K0192 / S9).
    sibling_index: HashMap<roxmltree::NodeId, u32>,
    /// Non-standard `<w:p>` elements nested inside `<w:t>` (recovered as following paragraphs; K0192 D2-1).
    nested_paras: Vec<Node<'d, 'i>>,
}

/// The places of a paragraph's bookmarks: none when they all start at its beginning (what a bookmark made by a command, not read from a file, says too).
fn zeros_are_none(at: Vec<usize>) -> Vec<usize> {
    if at.iter().all(|a| *a == 0) { Vec::new() } else { at }
}

impl ParaRead<'_, '_> {
    fn path_of(&mut self, node: Node) -> Vec<u32> {
        let mut path = Vec::new();
        let mut at = node;
        while at != self.p {
            let Some(parent) = at.parent() else { break };
            let idx = if let Some(&cached) = self.sibling_index.get(&at.id()) {
                cached
            } else {
                let mut found = 0u32;
                let mut iter = elements(parent).enumerate();
                let mut small = [(roxmltree::NodeId::new(0), 0u32); 16];
                let mut small_len = 0usize;
                let mut overflowed = false;
                for (i, c) in &mut iter {
                    let i32_idx = i as u32;
                    if c == at {
                        found = i32_idx;
                        if !overflowed {
                            break;
                        }
                    }
                    if small_len < small.len() {
                        small[small_len] = (c.id(), i32_idx);
                        small_len += 1;
                    } else {
                        if !overflowed {
                            overflowed = true;
                            for &(id, idx) in &small[..small_len] {
                                self.sibling_index.insert(id, idx);
                            }
                        }
                        self.sibling_index.insert(c.id(), i32_idx);
                    }
                }
                if overflowed {
                    for (i, c) in iter {
                        self.sibling_index.insert(c.id(), i as u32);
                    }
                }
                found
            };
            path.push(idx);
            at = parent;
        }
        path.reverse();
        path
    }

    fn in_run(&mut self, run: Node, node: Node, count: usize) {
        let run_path = self.path_of(run);
        let node_path = self.path_of(node);
        for _ in 0..count {
            self.atoms.push(AtomSource::InRun { run: run_path.clone(), node: node_path.clone() });
        }
    }
}

/// Where a group puts its children: its place in the anchor's space and its child space (`a:chOff`, `a:chExt`), each left, top, width, height.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GroupSpace {
    pub dest: [i64; 4],
    pub child: [i64; 4],
}

impl GroupSpace {
    /// A child's `a:off` and `a:ext` in the anchor's space.
    pub(crate) fn place(&self, child: [i64; 4]) -> [i64; 4] {
        let on = |i: usize, v: i64| if self.child[i + 2] > 0 && self.dest[i + 2] > 0 { v * self.dest[i + 2] / self.child[i + 2] } else { v };
        [self.dest[0] + on(0, child[0] - self.child[0]), self.dest[1] + on(1, child[1] - self.child[1]), on(0, child[2]), on(1, child[3])]
    }

    /// The `a:off` and `a:ext` that [`Self::place`] puts at `at` (away from zero, as `place` cuts towards it).
    pub(crate) fn unplace(&self, at: [i64; 4]) -> [i64; 4] {
        let back = |i: usize, v: i64| {
            let (child, dest) = (self.child[i + 2] as i128, self.dest[i + 2] as i128);
            if child > 0 && dest > 0 {
                let v = v as i128 * child;
                let cut = if v % dest == 0 { 0 } else { v.signum() };
                (v / dest + cut) as i64
            } else {
                v
            }
        };
        [self.child[0] + back(0, at[0] - self.dest[0]), self.child[1] + back(1, at[1] - self.dest[1]), back(0, at[2]), back(1, at[3])]
    }
}

/// The picture an `a:blip` shows: its SVG version (`asvg:svgBlip`), else its own `r:embed`.
fn blip_embed<'a>(blip: Node<'a, '_>) -> Option<&'a str> {
    let svg = blip.descendants().find(|n| n.is_element() && n.tag_name().name() == "svgBlip").and_then(|n| rattr(n, "embed").or_else(|| attr(n, "embed")));
    svg.or_else(|| rattr(blip, "embed"))
}

impl<'p, 'd, 'i> Reader<'p, 'd, 'i> {
    /// What a content control's `w:dataBinding` names (ECMA-376 Part 1 §17.5.2.6) and what the document says there: a property (`docProps/core.xml`, `docProps/app.xml`) or an element of a
    /// custom XML part. `None`: not bound, or to something that is not read. (`w15:dataBinding`, of a rich text control, holds a whole document: not this.)
    fn binding(&mut self, pr: Node) -> Option<(Option<BoundTo>, Option<String>)> {
        let binding = elements(pr).find(|n| n.tag_name().name() == "dataBinding" && crate::package::is_word_ns(n.tag_name().namespace()))?;
        let (store, xpath) = (wattr(binding, "storeItemID")?, wattr(binding, "xpath")?);
        let package = self.package;
        let properties = self.core_properties.get_or_insert_with(|| crate::package::read_doc_properties(package));
        if let Some((to, text)) = crate::data_binding::property(store, xpath, properties) {
            self.bound.any |= to.is_some();
            return Some((to, text));
        }
        let prefixes = wattr(binding, "prefixMappings").unwrap_or_default();
        let part = self.custom_xml_parts.entry(store.to_ascii_uppercase()).or_insert_with(|| crate::data_binding::part_of_store(package, store)).clone()?;
        let known = self.bound.values.iter().position(|v| v.part == part && v.xpath == xpath && v.prefixes == prefixes);
        let index = match known {
            Some(index) => index,
            None => {
                let doc = ibis_ooxml::XmlDocument::parse(package.read_xml(&part).ok()?.as_bytes()).ok()?;
                let text = crate::data_binding::text(&doc, xpath, prefixes)?;
                self.bound.values.push(ibis_doc_model::bound_controls::CustomXmlValue { part, xpath: xpath.to_string(), prefixes: prefixes.to_string(), text });
                self.bound.values.len() - 1
            }
        };
        self.bound.any = true;
        Some((Some(BoundTo::CustomXml(index)), Some(self.bound.values[index].text.clone())))
    }

    /// The properties (`w:sdtPr`) of the control of text that is around the paragraph `p` alone, or around the table cell that holds `p` alone.
    fn control_around<'e, 'j>(p: Node<'e, 'j>) -> Option<Node<'e, 'j>> {
        let only = |n: Node<'e, 'j>, of: Node<'e, 'j>| elements(of).filter(|c| !matches!(c.tag_name().name(), "tcPr" | "bookmarkStart" | "bookmarkEnd" | "proofErr")).all(|c| c == n);
        let parent = p.parent()?;
        let (inner, content) = if parent.tag_name().name() == "tc" { (parent, parent.parent()?) } else { (p, parent) };
        if content.tag_name().name() != "sdtContent" || !only(inner, content) || inner != p && !only(p, inner) {
            return None;
        }
        let pr = child(content.parent()?, "sdtPr")?;
        // (The value of a date or of a list is not the words it shows.)
        (!["date", "comboBox", "dropDownList", "checkbox", "picture"].iter().any(|kind| child(pr, kind).is_some())).then_some(pr)
    }

    /// The bound control around the paragraph just read: noted, and where its own words are older than what it is bound to, the paragraph says the latter, as in Word (the words of the file are
    /// kept for the save, `SourceMap::older_words`).
    fn bind_paragraph(&mut self, p: Node, paragraph: &mut FlowParagraph) {
        // (The text of a text box is another model's.)
        if self.in_text_box {
            return;
        }
        let Some(pr) = Self::control_around(p) else { return };
        let Some((Some(to), text)) = self.binding(pr) else { return };
        let shown = ibis_doc_model::bound_controls::words(paragraph);
        let prompt = shown.clone().filter(|_| child(pr, "showingPlcHdr").is_some());
        let mut bound = ibis_doc_model::bound_controls::BoundParagraph { id: paragraph.id, to, prompt };
        if let (Some(text), Some(shown)) = (text.filter(|t| !t.trim().is_empty()), shown)
            && text.trim() != shown.trim()
        {
            bound.prompt = None;
            let like = paragraph.runs.first().cloned();
            let run = |kind: FlowRunKind| match &like {
                Some(first) => FlowRun { kind, revision: None, ..first.clone() },
                None => FlowRun::new(kind, Default::default()),
            };
            let mut runs = Vec::new();
            for (i, line) in text.replace("\r\n", "\n").split(['\n', '\r']).enumerate() {
                if i > 0 {
                    runs.push(run(FlowRunKind::LineBreak));
                }
                if !line.is_empty() {
                    runs.push(run(FlowRunKind::Text(line.to_string())));
                }
            }
            self.sources.older_words.insert(paragraph.id, std::mem::replace(&mut paragraph.runs, runs));
        }
        self.bound.paragraphs.push(bound);
    }

    /// The elements of the chain of styles from the root to `id`.
    fn chain_nodes(&self, id: &str) -> Vec<Node<'d, 'i>> {
        let mut out = Vec::new();
        let mut at = Some(id.to_string());
        while let Some(id) = at {
            let Some(node) = self.style_nodes.get(&id) else { break };
            if out.len() > 16 {
                break;
            }
            out.push(*node);
            at = wval(*node, "basedOn").map(str::to_string);
        }
        out.reverse();
        out
    }

    fn new_id(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }

    /// A number for a shape the file gives none, or one that another of its group has. The shapes of a group are found by their numbers, so it is not one the file gives
    /// a drawing in any of its parts: the first shape of a SmartArt graphic had its frame's number where that is a small one, and the graphic was saved twice.
    fn new_shape_number(&mut self) -> u64 {
        let package = self.package;
        let taken = self.file_shape_ids.take().unwrap_or_else(|| {
            let mut ids = std::collections::HashSet::new();
            let stories = package.names().into_iter().filter(|n| n.ends_with(".xml") && !["/diagrams/", "/charts/", "/theme/", "docProps/", "customXml/"].iter().any(|f| n.contains(f)));
            for xml in stories.filter_map(|part| package.read_xml(&part).ok()) {
                for tag in xml.split('<').filter(|tag| tag.split(|c: char| c.is_whitespace()).next().is_some_and(|name| name.ends_with("docPr") || name.ends_with("cNvPr"))) {
                    let id = [" id=\"", " id='"].iter().find_map(|start| tag.split_once(start)).map(|(_, rest)| rest.split(['"', '\'']).next().unwrap_or(""));
                    ids.extend(id.and_then(|id| id.trim().parse::<u64>().ok()));
                }
            }
            ids
        });
        let id = loop {
            let id = self.new_id() as u64;
            if !taken.contains(&id) {
                break id;
            }
        };
        self.file_shape_ids = Some(taken);
        id
    }

    fn set_limit_error(&mut self, msg: String) {
        if self.limit_error.is_none() {
            self.limit_error = Some(Error::new(msg));
        }
    }

    fn blocks(&mut self, parent: Node, parent_path: &[u32], rels: &Rels, table_style: Option<&str>, out: &mut Vec<Block>) {
        for (index, node) in elements(parent).enumerate() {
            if self.limit_error.is_some() {
                return;
            }
            // Where the host bounds the memory (a Quick Look extension) the rest is left unread when what is left is what the later stages need of what is made: the document is cut here.
            if index > 0 && ibis_ooxml::memory_guard::stop_reading() {
                break;
            }
            let mut path = parent_path.to_vec();
            path.push(index as u32);
            match node.tag_name().name() {
                "p" => {
                    let mut queue = std::collections::VecDeque::from([(node, 0usize)]);
                    while let Some((p_node, depth)) = queue.pop_front() {
                        let mut nested = Vec::new();
                        let p = self.paragraph_into(p_node, &path, rels, table_style, &mut nested);
                        if self.limit_error.is_some() {
                            return;
                        }
                        // Non-standard OOXML (`document/body/p/r/t/p`): when the outer `<w:p>` has no content of its own
                        // and only wraps nested `<w:p>` elements, do not emit a phantom empty paragraph before them (#400).
                        if nested.is_empty() || !p.runs.is_empty() || p.list.is_some() || p.page_break_before {
                            out.push(Block::Paragraph(p));
                        }
                        if depth < ibis_doc_model::MAX_PARSE_DEPTH {
                            for child_p in nested.into_iter().rev() {
                                queue.push_front((child_p, depth + 1));
                            }
                        }
                    }
                }
                "tbl" if table_depth(node) >= ibis_doc_model::MAX_TABLE_NESTING => {
                    // Past the limit (`MAX_TABLE_NESTING`): the table's paragraphs, in order (the text stays; the nest is not followed).
                    for p in node.descendants().filter(|n| n.is_element() && n.tag_name().name() == "p" && crate::package::is_word_ns(n.tag_name().namespace())) {
                        if self.limit_error.is_some() {
                            return;
                        }
                        let mut p_path = path.clone();
                        p_path.push(0);
                        let paragraph = self.paragraph(p, &p_path, rels, table_style);
                        if self.limit_error.is_some() {
                            return;
                        }
                        out.push(Block::Paragraph(paragraph));
                    }
                }
                "tbl" => {
                    let table = match self.table_cache.remove(&node.id()) {
                        Some(table) => Some(table),
                        None => {
                            self.read_nested_tables_first(node, &path, rels);
                            if self.limit_error.is_some() {
                                return;
                            }
                            self.table(node, &path, rels)
                        }
                    };
                    if self.limit_error.is_some() {
                        return;
                    }
                    if let Some(table) = table {
                        // Word merges consecutive inline `</w:tbl><w:tbl>` (even across range markers such as bookmarks/comments,
                        // but NOT across any `<w:p>` including deleted paragraphs, nor floating tables) so the second table's rows
                        // inherit the first fixed-layout table's width scaling and unified grid (Word 365 `wd01..wd10`, #400 Wave 3 W3-D).
                        let merged = if let Some(Block::Table(prev)) = out.last_mut() {
                            match self.try_merge_adjacent_table(prev, table) {
                                Ok(()) => None,
                                Err(table) => Some(table),
                            }
                        } else {
                            Some(table)
                        };
                        if let Some(table) = merged {
                            out.push(Block::Table(table));
                        }
                    }
                }
                "sdt" => {
                    if let Some(content) = child(node, "sdtContent") {
                        let i = elements(node).position(|c| c == content).unwrap_or(0);
                        path.push(i as u32);
                        self.blocks(content, &path, rels, table_style, out);
                    }
                }
                "AlternateContent" => {
                    if let Some(branch) = child(node, "Choice").or_else(|| child(node, "Fallback")) {
                        let i = elements(node).position(|c| c == branch).unwrap_or(0);
                        path.push(i as u32);
                        self.blocks(branch, &path, rels, table_style, out);
                    }
                }
                _ => {}
            }
        }
    }

    /// The tables inside the table `tbl` (the whole nest, to `MAX_TABLE_NESTING`), read from the innermost out into `table_cache`, so that reading `tbl` is one level of work, not a call inside a call
    /// of every level below it (those tables are found in the cache when a cell asks for its blocks).
    fn read_nested_tables_first(&mut self, tbl: Node, path: &[u32], rels: &Rels) {
        let outer_depth = table_depth(tbl);
        let inner: Vec<Node> = tbl
            .descendants()
            .filter(|n| *n != tbl && is_table(*n))
            // (Not the tables of a text box: its text is read in another way.)
            .filter(|n| !n.ancestors().take_while(|a| *a != tbl).any(|a| a.tag_name().name() == "txbxContent"))
            .filter(|n| table_depth(*n) < ibis_doc_model::MAX_TABLE_NESTING)
            .collect();
        let _ = outer_depth;
        // (Document order puts a table before the ones inside it: backwards, those inside come first.)
        for table_node in inner.into_iter().rev() {
            if self.limit_error.is_some() {
                return;
            }
            let table_path = relative_path(table_node, tbl).into_iter().fold(path.to_vec(), |mut p, i| {
                p.push(i);
                p
            });
            if let Some(table) = self.table(table_node, &table_path, rels) {
                self.table_cache.insert(table_node.id(), table);
            }
        }
    }

    fn paragraph(&mut self, p: Node, path: &[u32], rels: &Rels, table_style: Option<&str>) -> FlowParagraph {
        let mut ignored = Vec::new();
        self.paragraph_into(p, path, rels, table_style, &mut ignored)
    }

    fn paragraph_into<'e, 'j>(&mut self, p: Node<'e, 'j>, path: &[u32], rels: &Rels, table_style: Option<&str>, nested_paras: &mut Vec<Node<'e, 'j>>) -> FlowParagraph {
        self.paragraphs += 1;
        if self.paragraphs > ibis_doc_model::MAX_FLOW_PARAGRAPHS {
            self.set_limit_error(format!("段落数が多すぎます（{} 段落まで）", ibis_doc_model::MAX_FLOW_PARAGRAPHS));
            return FlowParagraph::default();
        }
        let ppr = paragraph_properties(p);
        let style = ppr.and_then(|p| wval(p, "pStyle")).map(str::to_string);
        let (_, base_run) = self.styles.paragraph_base(style.as_deref(), table_style);
        let mut read = ParaRead { p, atoms: Vec::new(), field_start: None, field_end: false, field_dirty: false, field_locked: false, bookmark_at: Vec::new(), run_elements: 0, sibling_index: HashMap::new(), nested_paras: Vec::new() };
        let mut runs = Vec::new();
        // Fields can span paragraphs (a table of contents): their state is
        // the document's; runs and positions are this paragraph's.
        let mut field = std::mem::take(&mut self.fields);
        for frame in &mut field.frames {
            frame.runs.clear();
            frame.atom = None;
            frame.result_out_idx = None;
        }
        self.inline(p, rels, &base_run, &mut field, &mut read, &mut runs, &None);
        self.fields = field;
        if self.limit_error.is_some() {
            return FlowParagraph::default();
        }
        nested_paras.extend(std::mem::take(&mut read.nested_paras));
        let id = self.new_id();
        let subdoc = child(p, "subDoc").and_then(|sd| {
            let rid = rattr(sd, "id")?;
            let target = rels.get(rid).map(|r| r.target.clone()).unwrap_or_else(|| rid.to_string());
            let title = wattr(sd, "title").map(str::to_string).unwrap_or_else(|| target.clone());
            let locked = wattr(sd, "locked").is_some_and(|v| v == "1" || v == "true");
            let expanded = wattr(sd, "expanded").is_some_and(|v| v == "1" || v == "true");
            let mut content_paragraphs = Vec::new();
            for idx in 0..64 {
                if let Some(line) = wattr(sd, &format!("subPara{idx}")) {
                    content_paragraphs.push(line.to_string());
                } else {
                    break;
                }
            }
            Some(ibis_doc_model::SubdocumentInfo {
                target,
                title,
                expanded,
                locked,
                content_paragraphs,
            })
        });
        let mut paragraph = FlowParagraph {
            id,
            style,
            table_style: table_style.map(str::to_string),
            direct: ppr.map(|p| para_format(p, self.theme)).unwrap_or_default(),
            mark_format: ppr.and_then(|p| child(p, "rPr")).map(|r| run_format(r, self.theme)).unwrap_or_default(),
            mark_char_style: ppr.and_then(|p| child(p, "rPr")).and_then(|r| wval(r, "rStyle")).map(str::to_string),
            // The mark deleted, inserted (Enter with the changes recorded), or moved away or here (#123, #396 S2).
            mark_revision: ppr.and_then(|p| child(p, "rPr")).and_then(|r| {
                [("del", RevisionKind::Delete), ("ins", RevisionKind::Insert), ("moveFrom", RevisionKind::MoveFrom), ("moveTo", RevisionKind::MoveTo)]
                    .into_iter()
                    .find_map(|(name, kind)| child(r, name).map(|e| (kind, e)))
            }).map(|(kind, d)| ibis_doc_model::flow::Revision { kind, author: wattr(d, "author").unwrap_or_default().to_string(), date: wattr(d, "date").unwrap_or_default().to_string(), also: None }),
            // The formatting changed as a tracked change: the style and formatting before, in the change's own `w:pPr` (#396 S3).
            format_revision: ppr.and_then(|p| child(p, "pPrChange")).map(|c| {
                let before = child(c, "pPr");
                ibis_doc_model::flow::ParaRevision {
                    style: before.and_then(|b| wval(b, "pStyle")).map(str::to_string),
                    direct: before.map(|b| para_format(b, self.theme)).unwrap_or_default(),
                    author: wattr(c, "author").unwrap_or_default().to_string(),
                    date: wattr(c, "date").unwrap_or_default().to_string(),
                }
            }),
            runs,
            bookmarks: p.descendants().filter(|n| n.is_element() && n.tag_name().name() == "bookmarkStart").filter_map(|n| wattr(n, "name")).map(str::to_string).collect(),
            bookmark_at: zeros_are_none(p.descendants().filter(|n| n.is_element() && n.tag_name().name() == "bookmarkStart").filter_map(|n| wattr(n, "name")).map(|name| read.bookmark_at.iter().find(|(n, _)| n == name).map_or(0, |(_, at)| *at)).collect::<Vec<usize>>()),
            bookmark_ends: p.descendants().filter(|n| n.is_element() && n.tag_name().name() == "bookmarkEnd").filter_map(|n| wattr(n, "id")).filter_map(|id| {
                p.document().descendants().find(|s| s.is_element() && s.tag_name().name() == "bookmarkStart" && wattr(*s, "id") == Some(id)).and_then(|s| wattr(s, "name")).map(str::to_string)
            }).filter(|name| !p.descendants().any(|n| n.is_element() && n.tag_name().name() == "bookmarkStart" && wattr(n, "name") == Some(name.as_str()))).collect(),
            field_start: read.field_start.take(),
            field_end: read.field_end,
            field_dirty: read.field_dirty,
            field_locked: read.field_locked,
            subdoc,
            section: ppr.and_then(|p| child(p, "sectPr")).map(|s| {
                self.sections.push(id);
                if self.sections.len() >= ibis_doc_model::MAX_SECTIONS {
                    self.set_limit_error(format!("セクション数が多すぎます（{} 個まで）", ibis_doc_model::MAX_SECTIONS));
                }
                Arc::new(section_setup(s))
            }),
            section_break: match ppr.and_then(|p| child(p, "sectPr")) {
                None => SectionBreak::None,
                Some(s) => match wval(s, "type") {
                    Some("continuous") => SectionBreak::Continuous,
                    Some("oddPage") => SectionBreak::OddPage,
                    Some("evenPage") => SectionBreak::EvenPage,
                    Some("nextColumn") => SectionBreak::NextColumn,
                    _ => SectionBreak::NextPage,
                },
            },
            ..FlowParagraph::default()
        };
        // One atom for each position the save tells apart (`save::docx::atoms`): a content control that shows text is one, whatever its text's length
        // (`FlowParagraph::len` counts its characters).
        debug_assert_eq!(read.atoms.len(), crate::save::docx::atom_count(&paragraph));
        self.bind_paragraph(p, &mut paragraph);
        paragraph.resolve(self.styles);
        self.sources.paragraphs.insert(id, ParaSource { part: self.part.clone(), path: path.to_vec(), atoms: read.atoms });
        paragraph
    }

    /// Whether `n` is an element of the text a field or a control shows: in a deletion the deleted text is (`w:delText`).
    fn is_shown_text(&self, n: Node) -> bool {
        n.is_element() && (n.tag_name().name() == "t" || n.tag_name().name() == "delText" && self.revision.as_ref().is_some_and(|r| r.kind.is_delete()))
    }

    /// The runs in `parent` (a paragraph, a hyperlink, a field, …).
    fn inline<'e, 'j>(&mut self, parent: Node<'e, 'j>, rels: &Rels, base: &RunFormat, field: &mut FieldState, read: &mut ParaRead<'e, 'j>, out: &mut Vec<FlowRun>, link: &Option<Link>) {
        // Wrappers in wrappers (tracked changes, smart tags, links ...): each level is a call of this function, whose frame is large (about 8 KiB: a part with 244 of them overflowed a 2 MiB stack,
        // GitHub issue #351). Past `MAX_INLINE_NESTING` the contents are not read (the paragraph up to there is).
        if parent.ancestors().take_while(|a| a.tag_name().name() != "p").count() > ibis_doc_model::MAX_INLINE_NESTING {
            return;
        }
        for node in elements(parent) {
            if self.limit_error.is_some() {
                return;
            }
            match node.tag_name().name() {
                "r" => {
                    read.run_elements += 1;
                    if read.run_elements > ibis_doc_model::MAX_RUNS_PER_PARAGRAPH || out.len() > ibis_doc_model::MAX_RUNS_PER_PARAGRAPH {
                        self.set_limit_error(format!("1 段落のラン数が多すぎます（{} 個まで）", ibis_doc_model::MAX_RUNS_PER_PARAGRAPH));
                        return;
                    }
                    self.run(node, rels, base, field, read, out, link);
                    if out.len() > ibis_doc_model::MAX_RUNS_PER_PARAGRAPH {
                        self.set_limit_error(format!("1 段落のラン数が多すぎます（{} 個まで）", ibis_doc_model::MAX_RUNS_PER_PARAGRAPH));
                        return;
                    }
                }
                "bookmarkStart" => {
                    if let Some(name) = wattr(node, "name") {
                        read.bookmark_at.push((name.to_string(), out.iter().map(FlowRun::len).sum()));
                    }
                }
                "hyperlink" => {
                    // Where it goes: a relationship's target, or a bookmark.
                    let url = rattr(node, "id").and_then(|id| rels.get(id)).map(|r| Link::Url(r.target.clone()));
                    let inner = url.or_else(|| wattr(node, "anchor").map(|a| Link::Anchor(a.to_string())));
                    let first = out.len();
                    self.inline(node, rels, base, field, read, out, &inner);
                    // A `w:hyperlink` that holds a picture or a shape and no text has no link in Word's PDF (Word's ExportAsFixedFormat, #227): the
                    // link of a picture that is one is the `wp:docPr/a:hlinkClick`, which `drawing` reads.
                    let has_text = node.descendants().any(|n| {
                        n.is_element() && n.tag_name().namespace() == node.tag_name().namespace() && match n.tag_name().name() {
                            "t" => n.text().is_some_and(|t| !t.is_empty()),
                            "instrText" | "tab" | "br" => true,
                            _ => false,
                        }
                    });
                    if !has_text {
                        for run in &mut out[first..] {
                            if matches!(run.kind, FlowRunKind::Picture { .. } | FlowRunKind::Shape(_)) && run.link == inner {
                                run.link = None;
                            }
                        }
                    }
                }
                "oMath" | "oMathPara" if crate::package::is_math_ns(node.tag_name().namespace()) => {
                    // A formula: one atom, its element kept as it is when the paragraph is saved.
                    // Its size is its runs' (`w:rPr/w:sz` inside the `m:r`), the paragraph's when they say none.
                    let mut format = RunFormat::default();
                    if let Some(sz) = node.descendants().filter(|d| d.is_element() && d.tag_name().name() == "rPr").find_map(|r| wval(r, "sz")).and_then(|v| v.parse::<u32>().ok()) {
                        format.size = Some(sz.min(MAX_FONT_HALF_POINTS) * 50);
                    }
                    let style = self.styles.run_format(base, None, &format).style();
                    let math = crate::math_xml::read_math(node);
                    read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                    out.push(FlowRun { kind: FlowRunKind::math(math, node.tag_name().name() == "oMathPara"), style, format, char_style: None, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: None });
                }
                // A `w:br` directly in the paragraph, outside any run (GitHub issue #400 G1, `tasks/doc/test-design/issue-400-paragraph-borders.md` B1, B2): Word
                // breaks the line there (a page there with `w:type="page"`), as it does for one in a run; it takes the paragraph's run formatting. One there is
                // one position kept by its element. A `w:tab` there Word ignores (B3), and a `w:cr` there Word will not open (B4): neither is read.
                "br" if node.tag_name().namespace() == parent.tag_name().namespace() => {
                    let kind = break_kind(node);
                    let format = RunFormat::default();
                    let style = self.styles.run_format(base, None, &format).style();
                    read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                    out.push(FlowRun { kind, style, format, char_style: None, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: None });
                }
                // A tracked move is a moveFrom where the text was and a moveTo where it went.
                "ins" | "del" | "moveFrom" | "moveTo" => {
                    let kind = match node.tag_name().name() {
                        "ins" => RevisionKind::Insert,
                        "del" => RevisionKind::Delete,
                        "moveTo" => RevisionKind::MoveTo,
                        "moveFrom" => RevisionKind::MoveFrom,
                        _ => RevisionKind::Insert,
                    };
                    let revision = Revision::new(kind, wattr(node, "author").unwrap_or(""), wattr(node, "date").unwrap_or(""));
                    let outer = self.revision.clone();
                    // Text one inserted and another deleted has both (K0345).
                    self.revision = Some(match &outer {
                        Some(o) if o.kind.is_insert() && revision.kind.is_delete() => Revision::over(outer.clone(), revision),
                        _ => revision,
                    });
                    self.inline(node, rels, base, field, read, out, link);
                    self.revision = outer;
                }
                "smartTag" | "customXml" | "fldSimple" | "bdo" | "dir" => {
                    let is_fld_simple = node.tag_name().name() == "fldSimple";
                    let simple = is_fld_simple.then(|| upcase_field_name(wattr(node, "instr").unwrap_or("").trim()));
                    let simple_locked = is_fld_simple && wattr(node, "fldLock").map_or(false, |v| v == "1" || v == "true");
                    let page = simple.as_deref().is_some_and(|i| i.split_whitespace().next() == Some("PAGE") && !computed_field(i));
                    // Word writes a simple field's result again in the
                    // paragraph's formatting (it has no code's run to take
                    // it from), unless \* MERGEFORMAT keeps the result's.
                    let merge = simple.as_deref().is_some_and(|i| i.to_ascii_uppercase().contains("MERGEFORMAT"));
                    let result_rpr = || node.descendants().find(|n| n.is_element() && n.tag_name().name() == "rPr").filter(|_| merge);
                    if let Some(instruction) = simple.clone().filter(|i| computed_field(i)) {
                        // A field computed when shown (its result kept as
                        // what it showed when saved).
                        let rpr = result_rpr();
                        let direct = rpr.map(|r| run_format(r, self.theme)).unwrap_or_default();
                        let char_style = rpr.and_then(|r| wval(r, "rStyle")).map(str::to_string);
                        let style = self.styles.run_format(base, None, &direct).style();
                        let shown: String = node.descendants().filter(|n| self.is_shown_text(*n)).filter_map(|n| n.text()).collect();
                        let field_link = link.clone().or_else(|| {
                            ibis_doc_model::field_format::parse_hyperlink_field(&instruction).and_then(|info| {
                                if !info.target.is_empty() {
                                    Some(ibis_doc_model::Link::Url(info.target))
                                } else {
                                    info.sub_address.map(ibis_doc_model::Link::Anchor)
                                }
                            })
                        });
                        out.push(FlowRun { kind: FlowRunKind::Field { instruction, shown }, style, format: direct, char_style, link: field_link, revision: self.revision.clone(), show_field_code: false, field_locked: simple_locked, control: None });
                        read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                    } else if page {
                        let rpr = result_rpr();
                        let direct = rpr.map(|r| run_format(r, self.theme)).unwrap_or_default();
                        let char_style = rpr.and_then(|r| wval(r, "rStyle")).map(str::to_string);
                        let style = self.styles.run_format(base, None, &direct).style();
                        out.push(FlowRun { kind: FlowRunKind::PageNumber, style, format: direct, char_style, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: simple_locked, control: None });
                        read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                    } else {
                        self.inline(node, rels, base, field, read, out, link);
                    }
                }
                "commentRangeStart" | "commentRangeEnd" if field.frames.iter().all(|f| f.showing && !f.replaced) => {
                    let Some(id) = wattr(node, "id").and_then(|v| v.parse::<u32>().ok()) else { continue };
                    let kind = if node.tag_name().name() == "commentRangeStart" { FlowRunKind::CommentStart(id) } else { FlowRunKind::CommentEnd(id) };
                    let style = self.styles.run_format(base, None, &RunFormat::default()).style();
                    out.push(FlowRun { kind, style, format: RunFormat::default(), char_style: None, link: link.clone(), revision: None, show_field_code: false, field_locked: false, control: None });
                    read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                }
                "sdt" => {
                    if let Some(pr) = child(node, "sdtPr")
                        && let Some(cb) = child(pr, "checkbox")
                    {
                        let checked = child(cb, "checked")
                            .map_or(false, |c| attr(c, "val").map_or(true, |v| matches!(v, "1" | "true" | "on")));
                        let checked_char = child(cb, "checkedState")
                            .and_then(|s| attr(s, "val"))
                            .and_then(|v| u32::from_str_radix(v, 16).ok())
                            .and_then(char::from_u32)
                            .unwrap_or('\u{2611}');
                        let unchecked_char = child(cb, "uncheckedState")
                            .and_then(|s| attr(s, "val"))
                            .and_then(|v| u32::from_str_radix(v, 16).ok())
                            .and_then(char::from_u32)
                            .unwrap_or('\u{2610}');
                        let content = child(node, "sdtContent");
                        let content_rpr = content.and_then(|c| c.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
                        let mut format = RunFormat::default();
                        if let Some(rpr) = content_rpr {
                            format.overlay(&run_format(rpr, self.theme));
                        }
                        let char_style = content_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
                        let style = self.styles.run_format(base, char_style.as_deref(), &format).style();
                        let kind = FlowRunKind::CheckBox {
                            checked,
                            checked_char,
                            unchecked_char,
                        };
                        read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                        out.push(FlowRun { kind, style, format, char_style, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: control_info(node) });
                    } else if let Some(pr) = child(node, "sdtPr")
                        && let Some(dd) = child(pr, "dropDownList").or_else(|| child(pr, "comboBox"))
                    {
                        let combo = dd.tag_name().name() == "comboBox";
                        let mut items = Vec::new();
                        for item in children(dd, "listItem") {
                            let display = attr(item, "displayText").unwrap_or("").to_string();
                            let value = attr(item, "value").unwrap_or(&display).to_string();
                            items.push((display, value));
                        }
                        let content = child(node, "sdtContent");
                        let content_text: String = content.map(|c| {
                            c.descendants()
                                .filter(|d| self.is_shown_text(*d))
                                .filter_map(|d| d.text())
                                .collect()
                        }).unwrap_or_default();
                        let selected = items.iter().position(|(d, _)| *d == content_text).unwrap_or(0);
                        let content_rpr = content.and_then(|c| c.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
                        let mut format = RunFormat::default();
                        if let Some(rpr) = content_rpr {
                            format.overlay(&run_format(rpr, self.theme));
                        }
                        let char_style = content_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
                        let style = self.styles.run_format(base, char_style.as_deref(), &format).style();
                        let kind = FlowRunKind::DropDownList {
                            items,
                            selected,
                            combo,
                        };
                        read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                        out.push(FlowRun { kind, style, format, char_style, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: control_info(node) });
                    } else if let Some(pr) = child(node, "sdtPr")
                        && let Some(date_el) = child(pr, "date")
                    {
                        let full_date = attr(date_el, "fullDate").unwrap_or("").to_string();
                        let date_format = child(date_el, "dateFormat").and_then(|x| wval(x, "val")).unwrap_or("yyyy/M/d").to_string();
                        let content = child(node, "sdtContent");
                        let content_text: String = content.map(|c| {
                            c.descendants()
                                .filter(|d| self.is_shown_text(*d))
                                .filter_map(|d| d.text())
                                .collect()
                        }).unwrap_or_default();
                        let text = if content_text.is_empty() {
                            if let Some(t) = ibis_doc_model::date_field::parse_iso8601(&full_date) {
                                ibis_doc_model::date_field::format_picture(&t, &date_format)
                            } else {
                                "日付を選択".to_string()
                            }
                        } else {
                            content_text
                        };
                        let content_rpr = content.and_then(|c| c.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
                        let mut format = RunFormat::default();
                        if let Some(rpr) = content_rpr {
                            format.overlay(&run_format(rpr, self.theme));
                        }
                        let char_style = content_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
                        let style = self.styles.run_format(base, char_style.as_deref(), &format).style();
                        let kind = FlowRunKind::DatePicker {
                            full_date,
                            date_format,
                            text,
                        };
                        read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                        out.push(FlowRun { kind, style, format, char_style, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: control_info(node) });
                    } else if let Some(pr) = child(node, "sdtPr")
                        && child(pr, "text").is_some()
                    {
                        let content = child(node, "sdtContent");
                        let content_text: String = content.map(|c| {
                            c.descendants()
                                .filter(|d| self.is_shown_text(*d))
                                .filter_map(|d| d.text())
                                .collect()
                        }).unwrap_or_default();
                        // Bound to a property (`binding`): the document's value, not the cached text (#461 R6).
                        let (to, bound) = self.binding(pr).unwrap_or_default();
                        let bound = bound.filter(|t| !t.is_empty());
                        let showing = bound.is_none() && (child(pr, "showingPlcHdr").is_some() || content_text.is_empty());
                        let text = if let Some(bound) = bound {
                            bound
                        } else if content_text.is_empty() {
                            ibis_doc_model::flow::DEFAULT_CONTROL_PROMPT.to_string()
                        } else {
                            content_text
                        };
                        let content_rpr = content.and_then(|c| c.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
                        let mut format = RunFormat::default();
                        if let Some(rpr) = content_rpr {
                            format.overlay(&run_format(rpr, self.theme));
                        }
                        let char_style = content_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
                        let style = self.styles.run_format(base, char_style.as_deref(), &format).style();
                        let kind = FlowRunKind::PlainText { text, placeholder: showing };
                        read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                        out.push(FlowRun { kind, style, format, char_style, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: bound_control_info(node, to) });
                    } else if let Some(pr) = child(node, "sdtPr")
                        && child(pr, "picture").is_some()
                    {
                        let content = child(node, "sdtContent");
                        let showing = child(pr, "showingPlcHdr").is_some();
                        let mut temp_runs = Vec::new();
                        let mut sub_read = ParaRead { p: read.p, atoms: Vec::new(), field_start: None, field_end: false, field_dirty: false, field_locked: false, bookmark_at: Vec::new(), run_elements: read.run_elements, sibling_index: HashMap::new(), nested_paras: Vec::new() };
                        if let Some(c) = content {
                            self.inline(c, rels, base, field, &mut sub_read, &mut temp_runs, link);
                        }
                        read.run_elements = sub_read.run_elements;
                        read.nested_paras.extend(sub_read.nested_paras);
                        if let Some(mut pic_run) = temp_runs.into_iter().find(|r| matches!(r.kind, FlowRunKind::Picture { .. } | FlowRunKind::Shape(_))) {
                            if let FlowRunKind::Picture { media, size, look } = pic_run.kind {
                                pic_run.kind = FlowRunKind::PictureControl { media, size, look, placeholder: showing };
                                pic_run.control = control_info(node);
                                read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                                out.push(pic_run);
                            } else if let FlowRunKind::Shape(shape) = pic_run.kind {
                                if let ibis_doc_model::ShapeKind::Picture(pic) = shape.kind {
                                    let look = ibis_doc_model::PictureLook {
                                        crop: pic.crop,
                                        stroke: pic.stroke,
                                        luminance: pic.luminance,
                                        duotone: pic.duotone,
                                        alt_text: pic.alt_text,
                                        decorative: pic.decorative,
                                        name: pic.name,
                                        effects: pic.effects,
                                        soft_edge: pic.soft_edge,
                                        geometry: pic.geometry,
                                        ..Default::default()
                                    };
                                    let size = ibis_doc_model::EmuSize::new(shape.frame.width, shape.frame.height);
                                    pic_run.kind = FlowRunKind::PictureControl { media: pic.media, size, look, placeholder: showing };
                                    pic_run.control = control_info(node);
                                    read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                                    out.push(pic_run);
                                }
                            }
                        } else {
                            let data = ibis_doc_model::DEFAULT_PICTURE_CONTROL_PLACEHOLDER_PNG.to_vec();
                            let media = self.presentation.add_media(ibis_doc_model::MediaFormat::Png, data);
                            let size = ibis_doc_model::EmuSize::new(
                                ibis_doc_model::DEFAULT_PICTURE_CONTROL_WIDTH_EMU,
                                ibis_doc_model::DEFAULT_PICTURE_CONTROL_HEIGHT_EMU,
                            );
                            read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                            out.push(FlowRun {
                                kind: FlowRunKind::PictureControl {
                                    media,
                                    size,
                                    look: ibis_doc_model::PictureLook::default(),
                                    placeholder: true,
                                },
                                style: self.styles.run_format(base, None, &RunFormat::default()).style(),
                                format: RunFormat::default(),
                                char_style: None,
                                link: link.clone(),
                                revision: self.revision.clone(),
                                show_field_code: false,
                                field_locked: false,
                                control: control_info(node),
                            });
                        }
                    } else if let Some(pr) = child(node, "sdtPr")
                        && let Some(dp) = child(pr, "docPartList").or_else(|| child(pr, "docPartObj"))
                        && !child(node, "sdtContent").is_some_and(|c| {
                            c.descendants().any(|d| {
                                d.is_element()
                                    && matches!(d.tag_name().name(), "fldChar" | "fldSimple" | "drawing" | "pict" | "object" | "tab" | "br")
                            })
                        })
                    {
                        let gallery = wval(dp, "docPartGallery").unwrap_or(ibis_doc_model::DEFAULT_BUILDING_BLOCK_GALLERY_NAME).to_string();
                        let category = wval(dp, "docPartCategory").unwrap_or(ibis_doc_model::DEFAULT_BUILDING_BLOCK_GALLERY_CATEGORY).to_string();
                        let content = child(node, "sdtContent");
                        let content_text: String = content.map(|c| {
                            c.descendants()
                                .filter(|d| self.is_shown_text(*d))
                                .filter_map(|d| d.text())
                                .collect()
                        }).unwrap_or_default();
                        let showing = child(pr, "showingPlcHdr").is_some() || content_text.is_empty();
                        let text = if content_text.is_empty() {
                            ibis_doc_model::DEFAULT_BUILDING_BLOCK_GALLERY_PROMPT.to_string()
                        } else {
                            content_text
                        };
                        let content_rpr = content.and_then(|c| c.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
                        let mut format = RunFormat::default();
                        if let Some(rpr) = content_rpr {
                            format.overlay(&run_format(rpr, self.theme));
                        }
                        let char_style = content_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
                        let style = self.styles.run_format(base, char_style.as_deref(), &format).style();
                        let kind = FlowRunKind::BuildingBlockGallery {
                            gallery,
                            category,
                            text,
                            placeholder: showing,
                        };
                        read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                        out.push(FlowRun { kind, style, format, char_style, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: control_info(node) });
                    } else if let Some(pr) = child(node, "sdtPr")
                        && let Some(rep) = child(pr, "repeatingSection")
                    {
                        let section_title = child(rep, "sectionTitle")
                            .and_then(|st| wattr(st, "val").or_else(|| attr(st, "val")))
                            .unwrap_or(ibis_doc_model::DEFAULT_REPEATING_SECTION_TITLE)
                            .to_string();
                        let do_not_allow_insert_delete = child(rep, "doNotAllowInsertDelete").is_some();
                        let content = child(node, "sdtContent");
                        let mut items = Vec::new();
                        if let Some(c) = content {
                            for child_sdt in c.children().filter(|ch| ch.is_element() && ch.tag_name().name() == "sdt") {
                                let item_pr = child(child_sdt, "sdtPr");
                                let is_item = item_pr.map_or(false, |p| child(p, "repeatingSectionItem").is_some());
                                if is_item {
                                    let item_content = child(child_sdt, "sdtContent");
                                    let text: String = item_content.map(|ic| {
                                        ic.descendants()
                                            .filter(|d| self.is_shown_text(*d))
                                            .filter_map(|d| d.text())
                                            .collect()
                                    }).unwrap_or_default();
                                    items.push(text);
                                }
                            }
                            if items.is_empty() {
                                let text: String = c.descendants()
                                    .filter(|d| self.is_shown_text(*d))
                                    .filter_map(|d| d.text())
                                    .collect();
                                if !text.is_empty() {
                                    items.push(text);
                                }
                            }
                        }
                        if items.is_empty() {
                            items.push(ibis_doc_model::DEFAULT_REPEATING_SECTION_ITEM_PROMPT.to_string());
                        }
                        let content_rpr = content.and_then(|c| c.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
                        let mut format = RunFormat::default();
                        if let Some(rpr) = content_rpr {
                            format.overlay(&run_format(rpr, self.theme));
                        }
                        let char_style = content_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
                        let style = self.styles.run_format(base, char_style.as_deref(), &format).style();
                        let kind = FlowRunKind::RepeatingSection {
                            section_title,
                            items,
                            selected: 0,
                            do_not_allow_insert_delete,
                        };
                        read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                        out.push(FlowRun { kind, style, format, char_style, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: control_info(node) });
                    } else if let Some(pr) = child(node, "sdtPr")
                        && child(pr, "group").is_some()
                    {
                        let content = child(node, "sdtContent");
                        let content_text: String = content.map(|c| {
                            c.descendants()
                                .filter(|d| self.is_shown_text(*d))
                                .filter_map(|d| d.text())
                                .collect()
                        }).unwrap_or_default();
                        let showing = child(pr, "showingPlcHdr").is_some() || content_text.is_empty();
                        let text = if content_text.is_empty() {
                            ibis_doc_model::DEFAULT_GROUP_PROMPT.to_string()
                        } else {
                            content_text
                        };
                        let content_rpr = content.and_then(|c| c.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
                        let mut format = RunFormat::default();
                        if let Some(rpr) = content_rpr {
                            format.overlay(&run_format(rpr, self.theme));
                        }
                        let char_style = content_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
                        let style = self.styles.run_format(base, char_style.as_deref(), &format).style();
                        let kind = FlowRunKind::Group {
                            text,
                            placeholder: showing,
                        };
                        read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                        out.push(FlowRun { kind, style, format, char_style, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: control_info(node) });
                    } else if let Some(pr) = child(node, "sdtPr")
                        && child(pr, "placeholder").is_some()
                        && child(pr, "docPartObj").is_none()
                        && child(pr, "group").is_none()
                        && child(pr, "citation").is_none()
                        && child(pr, "bibWord").is_none()
                    {
                        let content = child(node, "sdtContent");
                        let content_text: String = content.map(|c| {
                            c.descendants()
                                .filter(|d| self.is_shown_text(*d))
                                .filter_map(|d| d.text())
                                .collect()
                        }).unwrap_or_default();
                        let (to, bound) = self.binding(pr).unwrap_or_default();
                        let bound = bound.filter(|t| !t.is_empty());
                        let showing = bound.is_none() && (child(pr, "showingPlcHdr").is_some() || content_text.is_empty());
                        let text = if let Some(bound) = bound {
                            bound
                        } else if content_text.is_empty() {
                            ibis_doc_model::flow::DEFAULT_CONTROL_PROMPT.to_string()
                        } else {
                            content_text
                        };
                        let content_rpr = content.and_then(|c| c.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
                        let mut format = RunFormat::default();
                        if let Some(rpr) = content_rpr {
                            format.overlay(&run_format(rpr, self.theme));
                        }
                        let char_style = content_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
                        let style = self.styles.run_format(base, char_style.as_deref(), &format).style();
                        let kind = FlowRunKind::RichText { text, placeholder: showing };
                        read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                        out.push(FlowRun { kind, style, format, char_style, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: bound_control_info(node, to) });
                    } else if let Some(pr) = child(node, "sdtPr")
                        && let Some((to, Some(text))) = self.binding(pr).filter(|(_, text)| text.as_ref().is_some_and(|t| !t.is_empty()))
                    {
                        // A plain text control bound to a core property (the author, the title...) shows the document's value, not the text cached in the control:
                        // Word's PDF of `test/fixtures/issue461/w05_author_bound_control.docx` has the author where the control's cache says "Me" (#461 R6).
                        let content = child(node, "sdtContent");
                        let content_rpr = content.and_then(|c| c.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
                        let mut format = RunFormat::default();
                        if let Some(rpr) = content_rpr {
                            format.overlay(&run_format(rpr, self.theme));
                        }
                        let char_style = content_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
                        let style = self.styles.run_format(base, char_style.as_deref(), &format).style();
                        let kind = FlowRunKind::RichText { text, placeholder: false };
                        read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                        out.push(FlowRun { kind, style, format, char_style, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: bound_control_info(node, to) });
                    } else if let Some(content) = child(node, "sdtContent") {
                        self.inline(content, rels, base, field, read, out, link);
                    }
                }
                "AlternateContent" => {
                    if let Some(branch) = child(node, "Choice").or_else(|| child(node, "Fallback")) {
                        self.inline(branch, rels, base, field, read, out, link);
                    }
                }
                "ruby" => {
                    let pr = child(node, "rubyPr");
                    let text_of = |part: Option<Node>| -> String { part.map(|n| n.descendants().filter(|d| d.is_element() && matches!(d.tag_name().name(), "t" | "delText")).filter_map(|d| d.text()).collect()).unwrap_or_default() };
                    let base_node = child(node, "rubyBase");
                    let base_text = text_of(base_node);
                    let base_rpr = base_node.and_then(|b| b.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
                    let mut format = RunFormat::default();
                    if let Some(rpr) = base_rpr {
                        format.overlay(&run_format(rpr, self.theme));
                    }
                    let char_style = base_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
                    let style = self.styles.run_format(base, char_style.as_deref(), &format).style();
                    let (size, raise) = self.ruby_size_and_raise(pr, child(node, "rt"), base, style.size);
                    let kind = FlowRunKind::Ruby {
                        base: base_text,
                        text: text_of(child(node, "rt")),
                        size,
                        raise,
                        align: ibis_doc_model::RubyAlign::from_name(pr.and_then(|p| wval(p, "rubyAlign")).unwrap_or("center")),
                        font: Self::ruby_font(child(node, "rt")),
                    };
                    read.atoms.push(AtomSource::Field { nodes: vec![relative_path(node, read.p)] });
                    out.push(FlowRun { kind, style, format, char_style, link: link.clone(), revision: self.revision.clone(), show_field_code: false, field_locked: false, control: None });
                }
                _ => {}
            }
        }
    }

    /// A ruby's size and its raise (hundredths of a point) from `w:rubyPr` (ECMA-376 §17.3.3.26): `w:hps` is the ruby's size; without it the ruby is the
    /// size its own run has (`w:rt`'s, else the paragraph's) when that is smaller than `w:hpsBaseText` (the base's size, which is the base run's `w:sz` when
    /// it is not written), else half of that, in half points rounded down. `w:hpsRaise` raises it that many half points (kept as they are: Word draws them in whole
    /// points rounded down, `ibis_doc_model::ruby_drawn_raise`, GitHub issue #380 keeps the file's value); without it the raise is half of `w:hpsBaseText` less one
    /// point (Word's XPS, GitHub issue #179: base sizes of 6 to 72 pt, run sizes of 9 to 14 pt).
    fn ruby_size_and_raise(&self, pr: Option<Node>, rt: Option<Node>, base: &RunFormat, base_size: u32) -> (u32, u32) {
        let number = |name: &str| pr.and_then(|p| wval(p, name)).and_then(|v| v.parse::<u32>().ok());
        let base_half = number("hpsBaseText").unwrap_or(base_size / 50);
        let size_half = number("hps").unwrap_or_else(|| {
            let rt_rpr = rt.and_then(|r| r.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
            let mut own = RunFormat::default();
            if let Some(rpr) = rt_rpr {
                own.overlay(&run_format(rpr, self.theme));
            }
            let char_style = rt_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
            let run_half = self.styles.run_format(base, char_style.as_deref(), &own).style().size / 50;
            if run_half < base_half { run_half } else { base_half / 2 }
        });
        let raise = match number("hpsRaise") {
            Some(r) => r * 50,
            None => (base_half / 2).saturating_sub(1) * 100,
        };
        (size_half * 50, raise)
    }

    /// The ruby's own typefaces: the `w:rFonts` of `w:rt`'s run (`w:ascii`, else `w:hAnsi`, as the Latin one; `w:eastAsia`), `None` where it names none (GitHub issue #380).
    fn ruby_font(rt: Option<Node>) -> Option<ibis_doc_model::RubyFonts> {
        let fonts = rt?.descendants().find(|d| d.is_element() && d.tag_name().name() == "rFonts")?;
        let attr = |name: &str| fonts.attributes().find(|a| a.name() == name).map(|a| a.value().to_string()).filter(|f| !f.is_empty());
        let found = ibis_doc_model::RubyFonts { latin: attr("ascii").or_else(|| attr("hAnsi")), east_asian: attr("eastAsia") };
        (found != ibis_doc_model::RubyFonts::default()).then_some(found)
    }

    #[allow(clippy::too_many_arguments)]
    fn run<'e, 'j>(&mut self, r: Node<'e, 'j>, rels: &Rels, base: &RunFormat, field: &mut FieldState, read: &mut ParaRead<'e, 'j>, out: &mut Vec<FlowRun>, link: &Option<Link>) {
        let rpr = child(r, "rPr");
        let direct = rpr.map(|x| run_format(x, self.theme)).unwrap_or_default();
        let char_style = rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string);
        let resolved = self.styles.run_format(base, char_style.as_deref(), &direct);
        if !field.frames.is_empty() {
            let here = read.path_of(r);
            for frame in &mut field.frames {
                frame.runs.push(here.clone());
            }
        }
        let style = resolved.style();
        // Inserted or deleted (around it), or formatted differently.
        let mut revision = rpr.and_then(|x| child(x, "rPrChange")).map(|change| {
            let old = child(change, "rPr").map(|x| run_format(x, self.theme)).unwrap_or_default();
            Revision::new(RevisionKind::Format(old), wattr(change, "author").unwrap_or(""), wattr(change, "date").unwrap_or(""))
        });
        // Both (K0337): the insertion or deletion first.
        let around: Vec<Revision> = self.revision.iter().flat_map(|r| r.all().cloned()).collect();
        for r in around.into_iter().rev() {
            revision = Some(Revision::over(revision, r));
        }
        let make = |kind: FlowRunKind| FlowRun { kind, style: style.clone(), format: direct.clone(), char_style: char_style.clone(), link: link.clone(), revision: revision.clone(), show_field_code: false, field_locked: false, control: None };
        let push_text = |out: &mut Vec<FlowRun>, text: &str| {
            if text.is_empty() {
                return;
            }
            if let Some(FlowRun { kind: FlowRunKind::Text(t), style: s, format: f, char_style: c, link: l, revision: v, .. }) = out.last_mut()
                && *s == style
                && *f == direct
                && *c == char_style
                && l == link
                && *v == revision
            {
                t.push_str(text);
                return;
            }
            out.push(make(FlowRunKind::Text(text.to_string())));
        };
        for node in elements(r) {
            match node.tag_name().name() {
                "fldChar" => match wattr(node, "fldCharType") {
                    Some("begin") => {
                        let locked = wattr(node, "fldLock").map_or(false, |v| v == "1" || v == "true");
                        let form_field = child(node, "ffData").and_then(parse_ff_data);
                        let dirty = wattr(node, "dirty").is_some_and(|v| matches!(v, "1" | "true" | "on"));
                        field.frames.push(Frame { locked, dirty, form_field, runs: vec![relative_path(r, read.p)], ..Frame::default() });
                    }
                    Some("separate") => {
                        let empty = read.atoms.is_empty();
                        // A field in another's code (`= { PAGE } + 10`): its
                        // result is not shown, it goes into the code.
                        let in_code = field.frames.len() > 1 && field.frames[..field.frames.len() - 1].iter().any(|f| !f.showing);
                        let Some(frame) = field.frames.last_mut() else { continue };
                        frame.showing = true;
                        if in_code {
                            continue;
                        }
                        if let Some(ff) = frame.form_field.clone() {
                            match ff.kind {
                                ibis_doc_model::FormFieldKind::CheckBox { .. } | ibis_doc_model::FormFieldKind::DropDown { .. } => {
                                    frame.atom = Some(read.atoms.len());
                                    read.atoms.push(AtomSource::Field { nodes: Vec::new() });
                                    let run = make(FlowRunKind::FormField(ff));
                                    out.push(run);
                                    frame.form_field_emitted = true;
                                    frame.replaced = true;
                                }
                                ibis_doc_model::FormFieldKind::TextInput { .. } => {
                                    frame.replaced = true;
                                    frame.form_field_text = true;
                                    frame.atom = Some(read.atoms.len());
                                    read.atoms.push(AtomSource::Field { nodes: Vec::new() });
                                }
                            }
                            continue;
                        }
                        // Word does not tell the field names' cases apart (`page`, `Page`).
                        frame.instruction = upcase_field_name(&frame.instruction);
                        let mut words = frame.instruction.split_whitespace();
                        let computed = computed_field(&frame.instruction);
                        let locked = frame.locked;
                        match words.next() {
                            _ if computed => {
                                frame.atom = Some(read.atoms.len());
                                read.atoms.push(AtomSource::Field { nodes: Vec::new() });
                                let mut run = make(FlowRunKind::Field { instruction: frame.instruction.trim().to_string(), shown: String::new() });
                                run.format.enclosure_sizes = enclosure_sizes(&frame.instruction, &frame.instr_sizes);
                                run.style.enclosure_sizes = run.format.enclosure_sizes;
                                let parsed_link = ibis_doc_model::field_format::parse_hyperlink_field(&frame.instruction);
                                frame.is_hyperlink = parsed_link.is_some();
                                if run.link.is_none() {
                                    run.link = parsed_link.and_then(|info| {
                                        if !info.target.is_empty() {
                                            Some(ibis_doc_model::Link::Url(info.target))
                                        } else {
                                            info.sub_address.map(ibis_doc_model::Link::Anchor)
                                        }
                                    });
                                }
                                run.field_locked = locked;
                                frame.result_out_idx = Some(out.len());
                                frame.result_styled = false;
                                out.push(run);
                                frame.page_ref = true;
                            }
                            Some("PAGE") => {
                                frame.atom = Some(read.atoms.len());
                                read.atoms.push(AtomSource::Field { nodes: Vec::new() });
                                let mut run = make(FlowRunKind::PageNumber);
                                run.field_locked = locked;
                                frame.result_out_idx = Some(out.len());
                                frame.result_styled = false;
                                out.push(run);
                                frame.replaced = true;
                            }
                            Some("FILENAME") => {
                                frame.atom = Some(read.atoms.len());
                                read.atoms.push(AtomSource::Field { nodes: Vec::new() });
                                let mut run = make(FlowRunKind::FileName(String::new()));
                                run.field_locked = locked;
                                frame.result_out_idx = Some(out.len());
                                frame.result_styled = false;
                                out.push(run);
                                frame.file_name = true;
                            }
                            Some("PAGEREF") => {
                                let bookmark = words.next().unwrap_or("").to_string();
                                frame.atom = Some(read.atoms.len());
                                read.atoms.push(AtomSource::Field { nodes: Vec::new() });
                                let mut run = make(FlowRunKind::PageRef { bookmark, shown: String::new() });
                                run.field_locked = locked;
                                frame.result_out_idx = Some(out.len());
                                frame.result_styled = false;
                                out.push(run);
                                frame.page_ref = true;
                            }
                            Some("TOC" | "INDEX" | "TOA" | "BIBLIOGRAPHY") if empty => {
                                read.field_start = Some(frame.instruction.trim().to_string());
                                read.field_dirty = frame.dirty;
                                read.field_locked = locked;
                                frame.toc = true;
                            }
                            _ => {}
                        }
                    }
                    Some("end") => {
                        if let Some(frame) = field.frames.pop() {
                            // A field in another's code: into its code.
                            if let Some(outer) = field.frames.last_mut()
                                && !outer.showing
                            {
                                outer.instruction.push_str(&format!("{{ {} }}", frame.instruction.trim()));
                            }
                            if let Some(mut ff) = frame.form_field {
                                if !frame.form_field_emitted {
                                    if let ibis_doc_model::FormFieldKind::TextInput { value, empty_result, .. } = &mut ff.kind {
                                        if frame.showing {
                                            if !frame.result_text.is_empty() {
                                                // Preserve explicit result text as-is (including NBSP×5 when present in XML, K0192 Phase H6 H6-4).
                                                *value = frame.result_text.clone();
                                                *empty_result = false;
                                            } else {
                                                // Explicit `separate..end` with empty result text -> 0 width (neither the default text nor NBSP×5, Word 365 `h6_p07`).
                                                value.clear();
                                                *empty_result = true;
                                            }
                                        }
                                    }
                                    if let Some(i) = frame.atom {
                                        let mut runs = frame.runs;
                                        runs.push(relative_path(r, read.p));
                                        runs.dedup();
                                        read.atoms[i] = AtomSource::Field { nodes: runs };
                                    } else {
                                        let mut runs = frame.runs;
                                        runs.push(relative_path(r, read.p));
                                        runs.dedup();
                                        read.atoms.push(AtomSource::Field { nodes: runs });
                                    }
                                    let run = make(FlowRunKind::FormField(ff));
                                    out.push(run);
                                }
                            } else if let Some(i) = frame.atom {
                                let mut runs = frame.runs;
                                runs.push(relative_path(r, read.p));
                                runs.dedup();
                                read.atoms[i] = AtomSource::Field { nodes: runs };
                            } else if !frame.showing
                                && field.frames.iter().all(|f| f.showing)
                                && upcase_field_name(&frame.instruction).split_whitespace().next() == Some("PAGE")
                                && !computed_field(&frame.instruction)
                            {
                                // A PAGE field with no w:fldCharType="separate" still displays the page number.
                                let mut runs = frame.runs;
                                runs.push(relative_path(r, read.p));
                                runs.dedup();
                                read.atoms.push(AtomSource::Field { nodes: runs });
                                let mut run = make(FlowRunKind::PageNumber);
                                run.field_locked = frame.locked;
                                out.push(run);
                            } else if !frame.showing
                                && field.frames.iter().all(|f| f.showing)
                                && (enclosed_field(&frame.instruction).is_some() || ibis_doc_model::field_format::overstrike(&frame.instruction).is_some() || ["XE ", "TC ", "TA "].iter().any(|f| frame.instruction.trim_start().starts_with(f))
                                    // A STYLEREF with no result: Word shows its text when it lays the page out (#400 `d38`'s odd-page header,
                                    // `{ STYLEREF CharAmSchText }` with no `separate`, shows "Guidelines and other documents" in Word's PDF).
                                    || upcase_field_name(&frame.instruction).split_whitespace().next() == Some("STYLEREF"))
                            {
                                // 囲い文字 (EQ \o): a field without a result,
                                // one position.
                                let mut runs = frame.runs;
                                runs.push(relative_path(r, read.p));
                                runs.dedup();
                                read.atoms.push(AtomSource::Field { nodes: runs });
                                let mut run = make(FlowRunKind::Field { instruction: frame.instruction.trim().to_string(), shown: String::new() });
                                // 囲い文字: the sizes the runs of its code give the enclosure and the character.
                                run.format.enclosure_sizes = enclosure_sizes(&frame.instruction, &frame.instr_sizes);
                                run.style.enclosure_sizes = run.format.enclosure_sizes;
                                out.push(run);
                            }
                            if frame.toc {
                                read.field_end = true;
                            }
                        }
                    }
                    _ => {}
                },
                "instrText" | "delInstrText" => {
                    if let Some(frame) = field.frames.last_mut() {
                        frame.instruction.push_str(node.text().unwrap_or(""));
                        frame.instr_sizes.push((node.text().unwrap_or("").to_string(), style.size));
                        if frame.form_field.is_none() {
                            let trimmed = frame.instruction.trim_start();
                            if trimmed.starts_with("FORMCHECKBOX") {
                                frame.form_field = Some(ibis_doc_model::FormFieldData {
                                    name: String::new(),
                                    enabled: true,
                                    calc_on_exit: false,
                                    kind: ibis_doc_model::FormFieldKind::CheckBox {
                                        checked: false,
                                        default: false,
                                        size_auto: true,
                                        size: None,
                                    },
                                });
                            } else if trimmed.starts_with("FORMTEXT") {
                                frame.form_field = Some(ibis_doc_model::FormFieldData {
                                    name: String::new(),
                                    enabled: true,
                                    calc_on_exit: false,
                                    kind: ibis_doc_model::FormFieldKind::TextInput {
                                        value: String::new(),
                                        default: String::new(),
                                        max_length: 0,
                                        empty_result: false,
                                    },
                                });
                            } else if trimmed.starts_with("FORMDROPDOWN") {
                                frame.form_field = Some(ibis_doc_model::FormFieldData {
                                    name: String::new(),
                                    enabled: true,
                                    calc_on_exit: false,
                                    kind: ibis_doc_model::FormFieldKind::DropDown {
                                        items: Vec::new(),
                                        selected: 0,
                                        default: 0,
                                    },
                                });
                            }
                        }
                    }
                }
                // The file name's, page reference's, computed field's, and form field's saved text goes
                // into their fields, preserving result-run formatting and tracked-change metadata (K0192 Phase G, G-D1).
                "t" | "delText" if field.frames.last().is_some_and(|f| f.showing && (f.file_name || f.page_ref || f.form_field_text)) => {
                    let text = node.text().unwrap_or("");
                    if field.frames.last().is_some_and(|f| f.form_field_text) {
                        if let Some(frame) = field.frames.last_mut() {
                            frame.result_text.push_str(text);
                        }
                    } else if let Some(frame) = field.frames.last_mut() {
                        let target_idx = frame.result_out_idx.filter(|&idx| idx < out.len()).or_else(|| {
                            out.iter()
                                .rposition(|r| matches!(r.kind, FlowRunKind::FileName(_) | FlowRunKind::PageRef { .. } | FlowRunKind::Field { .. }))
                        });
                        if let Some(idx) = target_idx {
                            let contiguous = idx + 1 == out.len();
                            if !frame.result_styled && !text.is_empty() && contiguous {
                                let enc = out[idx].format.enclosure_sizes;
                                out[idx].style = style.clone();
                                out[idx].format = direct.clone();
                                out[idx].format.enclosure_sizes = enc;
                                out[idx].style.enclosure_sizes = enc;
                                out[idx].char_style = char_style.clone();
                                if revision.is_some() {
                                    out[idx].revision = revision.clone();
                                }
                                if out[idx].link.is_none() && link.is_some() {
                                    out[idx].link = link.clone();
                                }
                                frame.result_styled = true;
                                match &mut out[idx].kind {
                                    FlowRunKind::FileName(t) => t.push_str(text),
                                    FlowRunKind::PageRef { shown, .. } | FlowRunKind::Field { shown, .. } => shown.push_str(text),
                                    _ => {}
                                }
                            } else if !text.is_empty()
                                && (!contiguous
                                    || (frame.result_styled
                                        && frame.is_hyperlink
                                        && (out[idx].style != style || out[idx].format != direct || out[idx].char_style != char_style || out[idx].revision != revision)))
                            {
                                // Preserve run order across intervening non-text items (`<w:tab/>`, `<w:br/>`, nested fields, pictures; K0192 Phase H H0-a)
                                // and preserve distinct formatting across multiple result runs of a complex HYPERLINK field (G-D1, T04)
                                // while keeping atom_count 1:1 with `read.atoms` (original XML nodes remain owned by the first atom).
                                let kind = match &out[idx].kind {
                                    FlowRunKind::FileName(_) => FlowRunKind::FileName(text.to_string()),
                                    _ => FlowRunKind::Field {
                                        instruction: frame.instruction.trim().to_string(),
                                        shown: text.to_string(),
                                    },
                                };
                                let mut extra = make(kind);
                                if extra.link.is_none() {
                                    extra.link = out[idx].link.clone();
                                }
                                extra.field_locked = out[idx].field_locked;
                                read.atoms.push(AtomSource::Field { nodes: Vec::new() });
                                frame.result_styled = true;
                                frame.result_out_idx = Some(out.len());
                                out.push(extra);
                            } else if !text.is_empty() {
                                match &mut out[idx].kind {
                                    FlowRunKind::FileName(t) => t.push_str(text),
                                    FlowRunKind::PageRef { shown, .. } | FlowRunKind::Field { shown, .. } => shown.push_str(text),
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                // Replaced fields (e.g. `PAGE`): adopt the first result run's `<w:rPr>` / revision when present (G-D1, R01/R03).
                "t" | "delText" if field.frames.last().is_some_and(|f| f.showing && f.replaced && !f.form_field_text) => {
                    if let Some(frame) = field.frames.last_mut()
                        && !frame.result_styled
                        && (rpr.is_some() || revision.is_some())
                        && let Some(idx) = frame.result_out_idx.filter(|&i| i < out.len())
                    {
                        out[idx].style = style.clone();
                        out[idx].format = direct.clone();
                        out[idx].char_style = char_style.clone();
                        if revision.is_some() {
                            out[idx].revision = revision.clone();
                        }
                        frame.result_styled = true;
                    }
                }
                // Text of a field's instructions, or a result replaced by
                // the field itself, is not shown.
                _ if field.frames.iter().any(|f| !f.showing || f.replaced) => {}
                "t" | "delText" => {
                    let font = style.font.as_deref();
                    let preserve = node.attributes().any(|a| a.name() == "space" && a.value() == "preserve");
                    let map_text = |raw: &str| -> String {
                        let raw = if preserve { raw } else { raw.trim_matches(|c: char| matches!(c, '\t' | '\r' | '\n')) };
                        raw.chars()
                            .map(|c| {
                                if (0xf000..=0xf0ff).contains(&(c as u32)) {
                                    symbol_char(c, font).unwrap_or_else(|| {
                                        if (0xf020..=0xf0ff).contains(&(c as u32)) { char::from_u32(c as u32 - 0xf000).unwrap_or(c) } else { c }
                                    })
                                } else {
                                    c
                                }
                            })
                            .collect()
                    };
                    if node.children().any(|c| c.is_element()) {
                        // Non-standard OOXML (`document/body/p/r/t/p`): keep direct text in this run and recover nested `<w:p>` elements as following paragraphs (K0192 D2-1).
                        let mut direct = String::new();
                        for child in node.children() {
                            if child.is_text() {
                                direct.push_str(child.text().unwrap_or(""));
                            } else if child.is_element() && child.tag_name().name() == "p" {
                                read.nested_paras.push(child);
                            }
                        }
                        let mapped = map_text(&direct);
                        read.in_run(r, node, mapped.chars().count());
                        push_text(out, &mapped);
                    } else {
                        let mapped = map_text(node.text().unwrap_or(""));
                        read.in_run(r, node, mapped.chars().count());
                        push_text(out, &mapped);
                    }
                }
                "tab" => {
                    read.in_run(r, node, 1);
                    out.push(make(FlowRunKind::Tab));
                }
                "ptab" => {
                    let align = match wattr(node, "alignment") {
                        Some("right") => TabAlign::Right,
                        Some("center") => TabAlign::Center,
                        _ => TabAlign::Left,
                    };
                    let relative_to_margin = wattr(node, "relativeTo") != Some("indent");
                    let leader = wattr(node, "leader").is_some_and(|v| v != "none");
                    read.in_run(r, node, 1);
                    out.push(make(FlowRunKind::PositionalTab { align, relative_to_margin, leader }));
                }
                "br" => {
                    let kind = break_kind(node);
                    read.in_run(r, node, 1);
                    out.push(make(kind));
                }
                "cr" => {
                    read.in_run(r, node, 1);
                    out.push(make(FlowRunKind::LineBreak));
                }
                "noBreakHyphen" => {
                    read.in_run(r, node, 1);
                    push_text(out, "\u{2011}");
                }
                // An optional hyphen: a place to break a word, shown as a hyphen only where a line ends (GitHub issue #68 D12).
                "softHyphen" => {
                    read.in_run(r, node, 1);
                    // Not U+00AD: a U+00AD written in `w:t` is a character of its own that Word draws as a hyphen (the layout does), so the optional hyphen has its own mark.
                    push_text(out, &ibis_doc_model::OPTIONAL_HYPHEN.to_string());
                }
                "footnoteReference" | "endnoteReference" => {
                    if let Some(id) = wattr(node, "id").and_then(|v| v.parse::<u32>().ok()) {
                        read.in_run(r, node, 1);
                        out.push(make(FlowRunKind::NoteRef { endnote: node.tag_name().name() == "endnoteReference", id }));
                    }
                }
                "commentReference" => {
                    if let Some(id) = wattr(node, "id").and_then(|v| v.parse::<u32>().ok()) {
                        read.in_run(r, node, 1);
                        out.push(make(FlowRunKind::CommentRef(id)));
                    }
                }
                "footnoteRef" | "endnoteRef" => {
                    read.in_run(r, node, 1);
                    out.push(make(FlowRunKind::NoteMark));
                }
                mark @ ("separator" | "continuationSeparator") => {
                    // No position of its own: the save counts none for the line (`save::docx::atoms`), and writes a separator's paragraph by its
                    // kind (`write_note_separator`), never through these positions (#492: one read against none saved failed the check).
                    out.push(make(FlowRunKind::NoteSeparatorLine { full: mark == "continuationSeparator" }));
                }
                "sym" => {
                    if let Some(c) = wattr(node, "char").and_then(|c| u32::from_str_radix(c, 16).ok()).and_then(char::from_u32) {
                        // Symbol fonts map their glyphs into the private use area.
                        let c = symbol_char(c, wattr(node, "font")).unwrap_or_else(|| {
                            if (0xf020..=0xf0ff).contains(&(c as u32)) { char::from_u32(c as u32 - 0xf000).unwrap_or(c) } else { c }
                        });
                        read.in_run(r, node, 1);
                        // The character is in the typeface `w:font` names, not the run's (#400 G: Word for Mac's line of a Wingdings 16 pt `w:sym` in Times New Roman's run is
                        // Wingdings', 17.75 pt, as a run in Wingdings is): a run of its own in that typeface, as the run's text in it is.
                        match wattr(node, "font").map(str::trim).filter(|f| !f.is_empty() && style.font.as_deref() != Some(*f)) {
                            Some(f) => {
                                // Every slot: the character a symbol stands in for (☺ for Wingdings' J) may be one of another slot's. In the run's direct formatting, which the
                                // paragraph's styles are resolved from again (`FlowParagraph::resolve`), and in its style.
                                let mut run = make(FlowRunKind::Text(c.to_string()));
                                let format = &mut run.format;
                                for (slot, theme) in [(&mut format.font, &mut format.font_theme), (&mut format.h_ansi_font, &mut format.h_ansi_font_theme), (&mut format.east_asian_font, &mut format.east_asian_font_theme), (&mut format.cs_font, &mut format.cs_font_theme)] {
                                    (*slot, *theme) = (Some(f.to_string()), None);
                                }
                                for slot in [&mut run.style.font, &mut run.style.h_ansi_font, &mut run.style.east_asian_font, &mut run.style.cs_font] {
                                    *slot = Some(f.to_string());
                                }
                                out.push(run);
                            }
                            None => push_text(out, &c.to_string()),
                        }
                    }
                }
                // ルビ: its base (in the base's runs' formatting) and the
                // text over it, one position.
                "ruby" => {
                    let pr = child(node, "rubyPr");
                    let text_of = |part: Option<Node>| -> String { part.map(|n| n.descendants().filter(|d| d.is_element() && matches!(d.tag_name().name(), "t" | "delText")).filter_map(|d| d.text()).collect()).unwrap_or_default() };
                    let base_node = child(node, "rubyBase");
                    let base_text = text_of(base_node);
                    let base_rpr = base_node.and_then(|b| b.descendants().find(|d| d.is_element() && d.tag_name().name() == "rPr"));
                    let mut format = direct.clone();
                    if let Some(rpr) = base_rpr {
                        format.overlay(&run_format(rpr, self.theme));
                    }
                    let char_style = base_rpr.and_then(|x| wval(x, "rStyle")).map(str::to_string).or_else(|| char_style.clone());
                    let style = self.styles.run_format(base, char_style.as_deref(), &format).style();
                    let (size, raise) = self.ruby_size_and_raise(pr, child(node, "rt"), base, style.size);
                    let kind = FlowRunKind::Ruby {
                        base: base_text,
                        text: text_of(child(node, "rt")),
                        size,
                        raise,
                        align: ibis_doc_model::RubyAlign::from_name(pr.and_then(|p| wval(p, "rubyAlign")).unwrap_or("center")),
                        font: Self::ruby_font(child(node, "rt")),
                    };
                    read.in_run(r, node, 1);
                    // The base's formatting is the run's (styles are
                    // resolved from it again).
                    out.push(FlowRun { kind, style, format, char_style, link: link.clone(), revision: revision.clone(), show_field_code: false, field_locked: false, control: None });
                }
                "drawing" => {
                    let mut drawings = self.drawings(node, rels);
                    if !drawings.is_empty() {
                        for drawing in &mut drawings {
                            // A picture that is the result of an `INCLUDEPICTURE "file"` field remembers the file.
                            if let FlowRunKind::Picture { look, .. } = drawing {
                                look.linked_file = field.frames.iter().rev().filter(|f| f.showing).find_map(|f| {
                                    // The file is the first argument: a quoted one whole (a name with spaces), else the first word.
                                    let rest = f.instruction.trim_start();
                                    let rest = rest.get(..14).filter(|k| k.eq_ignore_ascii_case("INCLUDEPICTURE")).map(|_| rest[14..].trim_start())?;
                                    let file = match rest.strip_prefix('"') {
                                        Some(q) => q.split('"').next().unwrap_or(""),
                                        None => rest.split_whitespace().next().unwrap_or(""),
                                    };
                                    (!file.is_empty()).then(|| file.replace("\\\\", "/"))
                                });
                            }
                        }
                        read.in_run(r, node, drawings.len());
                        // A picture that is a link (`wp:docPr/a:hlinkClick`, the link Word's 挿入 > リンク puts on a picture): the run's link, as a picture in a `w:hyperlink` has.
                        let picture_link = node
                            .descendants()
                            .find(|n| n.is_element() && n.tag_name().name() == "docPr")
                            .and_then(|d| elements(d).find(|c| c.tag_name().name() == "hlinkClick"))
                            .and_then(|h| rattr(h, "id"))
                            .and_then(|id| rels.get(id))
                            .map(|r| Link::Url(r.target.clone()));
                        for drawing in drawings {
                            let is_picture = matches!(drawing, FlowRunKind::Picture { .. } | FlowRunKind::Shape(_));
                            let mut run = make(drawing);
                            if is_picture && run.link.is_none() {
                                run.link = picture_link.clone();
                            }
                            out.push(run);
                        }
                    }
                }
                "pict" => {
                    let items = self.vml_pict_runs(node, rels);
                    if !items.is_empty() {
                        read.in_run(r, node, items.len());
                        for item in items {
                            out.push(make(item));
                        }
                    }
                }
                // An embedded object (OLE: a MathType equation #403, an Excel sheet #402…): MathType equations decode into the
                // shared Math model (falling back to the #402 preview picture if malformed); other OLE objects stay inline pictures.
                "object" => {
                    if let Some(kind) = self.ole_object_run(node, rels) {
                        read.in_run(r, node, 1);
                        out.push(make(kind));
                    }
                }
                "AlternateContent" => {
                    let choice_drawings = child(node, "Choice")
                        .and_then(|c| child(c, "drawing"))
                        .map(|d| self.drawings(d, rels))
                        .unwrap_or_default();
                    let unresolved_region_map = choice_drawings.len() == 1
                        && matches!(&choice_drawings[0], FlowRunKind::Shape(s) if matches!(&s.kind, ShapeKind::Chart(c) if c.is_unresolved_region_map()));
                    let drawings = if unresolved_region_map {
                        let fb = child(node, "Fallback")
                            .and_then(|f| child(f, "drawing"))
                            .map(|d| self.drawings(d, rels))
                            .unwrap_or_default();
                        if !fb.is_empty() { fb } else { choice_drawings }
                    } else {
                        choice_drawings
                    };
                    if !drawings.is_empty() {
                        read.in_run(r, node, drawings.len());
                        for d in drawings {
                            out.push(make(d));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn drawings(&mut self, drawing: Node, rels: &Rels) -> Vec<FlowRunKind> {
        // 原稿用紙設定's drawing in a header is the document's `genko`, drawn by the layout (not a shape of the text).
        if is_genko_drawing(drawing) {
            return Vec::new();
        }
        let smartart = self.smartart(drawing, rels);
        if !smartart.is_empty() {
            return smartart;
        }
        if let Some(holder) = elements(drawing).find(|n| matches!(n.tag_name().name(), "inline" | "anchor"))
            && let Some(root) = holder.descendants().find(|n| n.is_element() && matches!(n.tag_name().name(), "wgp" | "wpc"))
        {
            let grouped = self.group_shapes(holder, root, rels);
            if !grouped.is_empty() {
                return grouped;
            }
        }
        self.drawing(drawing, rels).into_iter().collect()
    }

    fn drawing(&mut self, drawing: Node, rels: &Rels) -> Option<FlowRunKind> {
        if let Some(picture) = self.picture(drawing, rels) {
            return Some(picture);
        }
        if let Some(chart) = self.chart(drawing, rels) {
            return Some(chart);
        }
        self.shape(drawing, rels)
    }

    /// A SmartArt graphic (`a:graphicData` of the diagram URI): its frame (a placeholder of the graphic, which the page's pictures and its text are made from) and the
    /// shapes of the drawing Word keeps of it (`dsp:drawing`, the part its data part names by `dsp:dataModelExt`), read by the reader of a presentation's shapes and
    /// floating where the frame is. The frame and the shapes are a group in `shape_groups` (the frame first). A graphic without a drawing (written by another program)
    /// is not read.
    fn smartart(&mut self, drawing: Node, rels: &Rels) -> Vec<FlowRunKind> {
        let Some(holder) = elements(drawing).find(|n| matches!(n.tag_name().name(), "inline" | "anchor")) else { return Vec::new() };
        let Some(data) = holder.descendants().find(|n| n.is_element() && n.tag_name().name() == "graphicData") else { return Vec::new() };
        if !attr(data, "uri").is_some_and(|u| u.ends_with("/diagram")) {
            return Vec::new();
        }
        let Some(ids) = data.descendants().find(|n| n.is_element() && n.tag_name().name() == "relIds") else { return Vec::new() };
        let Some(rid) = ids.attributes().find(|a| a.name() == "dm" && a.namespace().is_some()).map(|a| a.value()) else { return Vec::new() };
        let Some(data_part) = rels.get(rid).filter(|r| !r.external).map(|r| r.target.clone()) else { return Vec::new() };
        let Ok(data_xml) = self.package.read_xml(&data_part) else { return Vec::new() };
        let Some(drawing_rid) = crate::package::diagram_drawing_id(&data_xml) else { return Vec::new() };
        let drawing_rid = drawing_rid.as_str();
        let Some(drawing_part) = rels.get(drawing_rid).filter(|r| !r.external && r.kind.ends_with("/diagramDrawing")).map(|r| r.target.clone()) else { return Vec::new() };

        let extent = child(holder, "extent");
        let cx = extent.and_then(|e| e.attribute("cx")).and_then(|v| v.parse().ok()).unwrap_or(0i64);
        let cy = extent.and_then(|e| e.attribute("cy")).and_then(|v| v.parse().ok()).unwrap_or(0i64);
        let anchor = Self::parse_floating_anchor(holder);
        let (x, y) = anchor.as_ref().map_or((0, 0), |f| (f.offset_x, f.offset_y));
        let doc_pr = child(holder, "docPr");
        let grouped = |id: &ShapeId| self.shape_groups.iter().any(|g| g.leaf_shape_ids().contains(id));
        let frame_id = doc_pr.and_then(|d| attr(d, "id")).and_then(|v| v.parse::<u64>().ok()).map(ShapeId).filter(|id| !grouped(id)).unwrap_or_else(|| ShapeId(self.new_shape_number()));
        let members = crate::reader::read_diagram_drawing(self.package, &self.theme.for_word_drawing(), self.theme_node, self.presentation, &drawing_part, (x, y));
        if members.is_empty() {
            return Vec::new();
        }
        // The drawing's shapes lie where the frame does: over it, from its corner, as the frame's anchor places it (an inline graphic: from its paragraph's).
        let base = anchor.clone().unwrap_or_else(|| ibis_doc_model::FloatingAnchor {
            relative_h: "column".to_string(),
            relative_v: "paragraph".to_string(),
            wrap: "none".to_string(),
            allow_overlap: true,
            layout_in_cell: true,
            relative_height: ibis_doc_model::FloatingAnchor::DEFAULT_RELATIVE_HEIGHT,
            ..Default::default()
        });
        let mut runs = vec![FlowRunKind::Shape(Box::new(Shape { id: frame_id, frame: EmuRect::new(x, y, cx, cy), rotation: 0, flip_h: false, flip_v: false, kind: ShapeKind::Placeholder(ibis_doc_model::Placeholder::Diagram), floating: anchor.clone() }))];
        let mut children = vec![ibis_doc_model::GroupMember::Shape(frame_id)];
        for mut member in members {
            member.id = ShapeId(self.new_shape_number());
            let mut floating = base.clone();
            // A frame placed by an alignment (`wp:align`): its shapes follow it, from its corner, wherever the alignment puts it (the layout adds the offset to the frame's place).
            floating.offset_x = member.frame.x;
            floating.offset_y = member.frame.y;
            if anchor.as_ref().is_some_and(|a| a.align_h.is_some() || a.align_v.is_some()) {
                floating.frame_size = Some((cx, cy));
                if floating.align_h.is_some() {
                    floating.offset_x -= x;
                }
                if floating.align_v.is_some() {
                    floating.offset_y -= y;
                }
            } else {
                floating.align_h = None;
                floating.align_v = None;
            }
            floating.wrap = "none".to_string();
            floating.allow_overlap = true;
            member.floating = Some(floating);
            children.push(ibis_doc_model::GroupMember::Shape(member.id));
            runs.push(FlowRunKind::Shape(Box::new(member)));
        }
        self.shape_groups.push(ibis_doc_model::ShapeGroup {
            has_unmodelled_children: false,
            soft_edge: None,
            native_id: frame_id.0.to_string(),
            name: doc_pr.and_then(|d| attr(d, "name")).unwrap_or("").to_string(),
            children,
        });
        runs
    }

    /// A WordprocessingGroup (`wpg:wgp`, DOCX-FLOAT-016): its child shapes (`wps:wsp`, `wps:cxnSp`, `pic:pic`)
    /// transformed from the group's child space (`a:chOff`, `a:chExt`) into the anchor's (or inline extent's) space,
    /// and recorded in `self.shape_groups`. A drawing canvas (`wpc:wpc`) is one with no space of its own: what is in it is placed from its corner (K0395).
    /// When `holder` is `<wp:inline>` (`parse_floating_anchor(holder)` is `None`, K0192 Phase H5 H5-1), children
    /// keep `floating: None` with group-local `(x, y)` offsets and the outer `(dest_cx, dest_cy)` is recorded in
    /// `self.inline_group_extents` so layout places the whole group inline in the paragraph flow.
    fn group_shapes(&mut self, holder: Node, wgp: Node, rels: &Rels) -> Vec<FlowRunKind> {
        let extent = child(holder, "extent");
        let cx = extent.and_then(|e| e.attribute("cx")).and_then(|v| v.parse().ok()).unwrap_or(0i64);
        let cy = extent.and_then(|e| e.attribute("cy")).and_then(|v| v.parse().ok()).unwrap_or(0i64);
        let base_floating = Self::parse_floating_anchor(holder);
        let doc_pr = child(holder, "docPr");
        let group_id = doc_pr
            .and_then(|d| attr(d, "id"))
            .map(str::to_string)
            .unwrap_or_else(|| self.new_id().to_string());
        let group_name = doc_pr
            .and_then(|d| attr(d, "name"))
            .unwrap_or("")
            .to_string();

        let grp_xfrm = child(wgp, "grpSpPr").and_then(|p| child(p, "xfrm"));
        let ext_cx = grp_xfrm.and_then(|x| child(x, "ext")).and_then(|e| attr(e, "cx")).and_then(|v| v.parse().ok()).unwrap_or(cx);
        let ext_cy = grp_xfrm.and_then(|x| child(x, "ext")).and_then(|e| attr(e, "cy")).and_then(|v| v.parse().ok()).unwrap_or(cy);
        let dest_cx = if cx > 0 { cx } else { ext_cx };
        let dest_cy = if cy > 0 { cy } else { ext_cy };
        let (dest_x, dest_y) = base_floating.as_ref().map_or((0, 0), |f| (f.offset_x, f.offset_y));

        let ch_x = grp_xfrm.and_then(|x| child(x, "chOff")).and_then(|o| attr(o, "x")).and_then(|v| v.parse().ok()).unwrap_or(0i64);
        let ch_y = grp_xfrm.and_then(|x| child(x, "chOff")).and_then(|o| attr(o, "y")).and_then(|v| v.parse().ok()).unwrap_or(0i64);
        let ch_cx = grp_xfrm.and_then(|x| child(x, "chExt")).and_then(|e| attr(e, "cx")).and_then(|v| v.parse().ok()).unwrap_or(dest_cx);
        let ch_cy = grp_xfrm.and_then(|x| child(x, "chExt")).and_then(|e| attr(e, "cy")).and_then(|v| v.parse().ok()).unwrap_or(dest_cy);

        let mut runs = Vec::new();
        let mut used_ids: std::collections::HashSet<u64> = self
            .shape_groups
            .iter()
            .flat_map(|g| g.leaf_shape_ids())
            .map(|id| id.0)
            .collect();
        let members = self.group_members(
            wgp,
            [dest_x, dest_y, dest_cx, dest_cy],
            [ch_x, ch_y, ch_cx, ch_cy],
            base_floating.as_ref(),
            rels,
            &mut used_ids,
            &mut runs,
            0,
        );
        if !members.is_empty() {
            let group = ibis_doc_model::ShapeGroup {
                has_unmodelled_children: false,
                soft_edge: None,
                native_id: group_id,
                name: group_name,
                children: members,
            };
            if base_floating.is_none()
                && let Some(first_leaf) = group.leaf_shape_ids().first().copied()
            {
                self.inline_group_extents.insert(first_leaf, EmuSize::new(dest_cx.max(0), dest_cy.max(0)));
            }
            if base_floating.is_some() {
                for run in &runs {
                    if let FlowRunKind::Shape(shape) = run
                        && let Some(f) = shape.floating.as_ref()
                    {
                        self.floating_group_wrap.insert(shape.id, EmuRect::new(dest_x - f.offset_x, dest_y - f.offset_y, dest_cx.max(0), dest_cy.max(0)));
                    }
                }
            }
            self.shape_groups.push(group);
        }
        runs
    }

    /// The members of a group (`wpg:wgp`, or a `wpg:grpSp` in one), in order: its shapes, placed from its child space
    /// (`child`: chOff, chExt) into `dest` (left, top, width, height in the anchor's space), and the groups in it
    /// (`wpg:grpSp`), each with its own `a:xfrm` mapped the same way and its own child space mapped into that (ECMA-376
    /// 20.1.7.5: a group's chOff/chExt are the space its children's off/ext are in).
    #[allow(clippy::too_many_arguments)]
    fn group_members(
        &mut self,
        group: Node,
        dest: [i64; 4],
        child_space: [i64; 4],
        base_floating: Option<&ibis_doc_model::FloatingAnchor>,
        rels: &Rels,
        used_ids: &mut std::collections::HashSet<u64>,
        runs: &mut Vec<FlowRunKind>,
        depth: u32,
    ) -> Vec<ibis_doc_model::GroupMember> {
        let [ch_x, ch_y, ch_cx, ch_cy] = child_space;
        let space = GroupSpace { dest, child: child_space };
        let map = |off: [i64; 2], ext: [i64; 2]| space.place([off[0], off[1], ext[0], ext[1]]);
        let num = |n: Option<Node>, name: &str| n.and_then(|n| attr(n, name)).and_then(|v| v.parse::<i64>().ok());
        let mut members = Vec::new();
        for node in elements(group) {
            match node.tag_name().name() {
                "wsp" | "sp" | "cxnSp" => {
                    let xfrm = child(node, "spPr").and_then(|p| child(p, "xfrm"));
                    let off = xfrm.and_then(|x| child(x, "off"));
                    let ext = xfrm.and_then(|x| child(x, "ext"));
                    let [x, y, cx, cy] = map(
                        [num(off, "x").unwrap_or(ch_x), num(off, "y").unwrap_or(ch_y)],
                        [num(ext, "cx").unwrap_or(ch_cx), num(ext, "cy").unwrap_or(ch_cy)],
                    );
                    let raw_id = child(node, "cNvPr")
                        .and_then(|d| attr(d, "id"))
                        .and_then(|v| v.parse::<u64>().ok())
                        .filter(|&id| id > 0 && !used_ids.contains(&id))
                        .unwrap_or_else(|| self.new_shape_number());
                    used_ids.insert(raw_id);
                    let id = ShapeId(raw_id);
                    let child_floating = base_floating.map(|base| {
                        let mut f = base.clone();
                        f.offset_x = x;
                        f.offset_y = y;
                        f
                    });
                    let shape = self.shape_from_wsp(node, id, EmuRect::new(x, y, cx, cy), child_floating, rels);
                    members.push(ibis_doc_model::GroupMember::Shape(id));
                    runs.push(FlowRunKind::Shape(Box::new(shape)));
                }
                // A picture in the group (`pic:pic`): placed by its `pic:spPr/a:xfrm` as a shape is.
                "pic" => {
                    let Some(media) = child(node, "blipFill").and_then(|b| child(b, "blip")).and_then(blip_embed).and_then(|rid| self.media(rels, rid)).map(|(media, _)| media) else { continue };
                    let xfrm = child(node, "spPr").and_then(|p| child(p, "xfrm"));
                    let off = xfrm.and_then(|x| child(x, "off"));
                    let ext = xfrm.and_then(|x| child(x, "ext"));
                    let [x, y, cx, cy] = map(
                        [num(off, "x").unwrap_or(ch_x), num(off, "y").unwrap_or(ch_y)],
                        [num(ext, "cx").unwrap_or(ch_cx), num(ext, "cy").unwrap_or(ch_cy)],
                    );
                    let colors = crate::theme::Colors::new(self.theme, None, &[]).keeping_theme_refs();
                    let mut look = self.picture_look(node, &colors);
                    let nv = child(node, "nvPicPr").and_then(|n| child(n, "cNvPr"));
                    look.name = nv.and_then(|c| attr(c, "name")).unwrap_or("").to_string();
                    look.alt_text = ibis_doc_model::AltText {
                        title: nv.and_then(|c| attr(c, "title")).unwrap_or("").to_string(),
                        description: nv.and_then(|c| attr(c, "descr")).unwrap_or("").to_string(),
                    };
                    let raw_id = nv
                        .and_then(|d| attr(d, "id"))
                        .and_then(|v| v.parse::<u64>().ok())
                        .filter(|&id| id > 0 && !used_ids.contains(&id))
                        .unwrap_or_else(|| self.new_shape_number());
                    used_ids.insert(raw_id);
                    let id = ShapeId(raw_id);
                    let child_floating = base_floating.map(|base| {
                        let mut f = base.clone();
                        f.offset_x = x;
                        f.offset_y = y;
                        f
                    });
                    members.push(ibis_doc_model::GroupMember::Shape(id));
                    runs.push(FlowRunKind::Shape(Box::new(Self::picture_shape(media, &look, id, EmuRect::new(x, y, cx, cy), child_floating))));
                }
                // A group of a canvas is a `wpg:wgp`, one of a group a `wpg:grpSp`.
                "grpSp" | "wgp" if depth < 16 => {
                    let xfrm = child(node, "grpSpPr").and_then(|p| child(p, "xfrm"));
                    let (off, ext) = (xfrm.and_then(|x| child(x, "off")), xfrm.and_then(|x| child(x, "ext")));
                    let (ch_off, ch_ext) = (xfrm.and_then(|x| child(x, "chOff")), xfrm.and_then(|x| child(x, "chExt")));
                    let off = [num(off, "x").unwrap_or(ch_x), num(off, "y").unwrap_or(ch_y)];
                    let ext = [num(ext, "cx").unwrap_or(0), num(ext, "cy").unwrap_or(0)];
                    let inner_dest = map(off, ext);
                    let inner_child = [
                        num(ch_off, "x").unwrap_or(off[0]),
                        num(ch_off, "y").unwrap_or(off[1]),
                        num(ch_ext, "cx").unwrap_or(ext[0]),
                        num(ch_ext, "cy").unwrap_or(ext[1]),
                    ];
                    let inner = self.group_members(node, inner_dest, inner_child, base_floating, rels, used_ids, runs, depth + 1);
                    if !inner.is_empty() {
                        let nv = child(node, "cNvPr");
                        members.push(ibis_doc_model::GroupMember::Group(Box::new(ibis_doc_model::ShapeGroup {
                            has_unmodelled_children: false,
                            soft_edge: None,
                            native_id: nv.and_then(|d| attr(d, "id")).map(str::to_string).unwrap_or_else(|| self.new_id().to_string()),
                            name: nv.and_then(|d| attr(d, "name")).unwrap_or("").to_string(),
                            children: inner,
                        })));
                    }
                }
                _ => {}
            }
        }
        members
    }

    /// A chart (`c:chart` in `a:graphicData`): its part read as
    /// PowerPoint's and Excel's are, drawn in its extent (inline, or
    /// floating where its anchor puts it).
    fn chart(&mut self, drawing: Node, rels: &Rels) -> Option<FlowRunKind> {
        let holder = elements(drawing).find(|n| matches!(n.tag_name().name(), "inline" | "anchor"))?;
        let data = holder.descendants().find(|n| n.is_element() && n.tag_name().name() == "graphicData")?;
        if !attr(data, "uri").is_some_and(|u| u.contains("/chart")) {
            return None;
        }
        let reference = data.descendants().find(|n| n.is_element() && n.tag_name().name() == "chart")?;
        let rid = reference.attributes().find(|a| a.name() == "id").map(|a| a.value())?;
        let part = rels.get(rid).filter(|r| !r.external)?.target.clone();
        let xml = self.package.read_xml(&part).ok()?;
        let xml = crate::chart_ex::strip_geo_cache(&xml);
        let doc = parse(&part, &xml).ok()?;
        let colors = crate::theme::Colors::new(self.theme, None, &[]).keeping_theme_refs();
        // As Excel draws a chart of the old defaults (its thin grey border, its
        // 10 pt text): Word draws them so (DCHT).
        let mut chart = crate::chart::read(doc.root_element(), &colors)?;
        chart.word_layout = true;
        let extent = child(holder, "extent");
        let cx = extent.and_then(|e| e.attribute("cx")).and_then(|v| v.parse().ok()).unwrap_or(0i64);
        let cy = extent.and_then(|e| e.attribute("cy")).and_then(|v| v.parse().ok()).unwrap_or(0i64);
        let floating = Self::parse_floating_anchor(holder);
        let (x, y) = floating.as_ref().map_or((0, 0), |f| (f.offset_x, f.offset_y));
        let id = child(holder, "docPr").and_then(|d| attr(d, "id")).and_then(|v| v.parse::<u64>().ok()).map(ShapeId).unwrap_or_else(|| ShapeId(self.new_shape_number()));
        Some(FlowRunKind::Shape(Box::new(Shape { id, frame: EmuRect::new(x, y, cx, cy), rotation: 0, flip_h: false, flip_v: false, kind: ShapeKind::Chart(Box::new(chart)), floating })))
    }

fn parse_floating_anchor(holder: Node) -> Option<ibis_doc_model::FloatingAnchor> {
    if !holder.has_tag_name("anchor") {
        return None;
    }
    let pos_h = child(holder, "positionH");
    let relative_h = pos_h.and_then(|p| attr(p, "relativeFrom")).unwrap_or("column").to_string();
    let offset_x = pos_h.and_then(|p| child(p, "posOffset")).and_then(|o| o.text()).and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    let align_h = pos_h.and_then(|p| child(p, "align")).and_then(|a| a.text()).map(|t| t.trim().to_string());

    let pos_v = child(holder, "positionV");
    let relative_v = pos_v.and_then(|p| attr(p, "relativeFrom")).unwrap_or("paragraph").to_string();
    let offset_y = pos_v.and_then(|p| child(p, "posOffset")).and_then(|o| o.text()).and_then(|t| t.trim().parse().ok()).unwrap_or(0);
    let align_v = pos_v.and_then(|p| child(p, "align")).and_then(|a| a.text()).map(|t| t.trim().to_string());

    let wrap_elem = child(holder, "wrapSquare")
        .or_else(|| child(holder, "wrapTight"))
        .or_else(|| child(holder, "wrapThrough"))
        .or_else(|| child(holder, "wrapTopAndBottom"));
    let wrap = if child(holder, "wrapSquare").is_some() {
        "square".to_string()
    } else if child(holder, "wrapTight").is_some() {
        "tight".to_string()
    } else if child(holder, "wrapThrough").is_some() {
        "through".to_string()
    } else if child(holder, "wrapTopAndBottom").is_some() {
        "topAndBottom".to_string()
    } else {
        "none".to_string()
    };
    let wrap_text = wrap_elem.and_then(|w| attr(w, "wrapText")).map(str::to_string);
    let behind_doc = attr(holder, "behindDoc").is_some_and(|v| v == "1" || v == "true");
    let dist_t = wrap_elem
        .and_then(|w| attr(w, "distT"))
        .or_else(|| attr(holder, "distT"))
        .and_then(wrap_distance)
        .unwrap_or(0);
    let dist_b = wrap_elem
        .and_then(|w| attr(w, "distB"))
        .or_else(|| attr(holder, "distB"))
        .and_then(wrap_distance)
        .unwrap_or(0);
    let dist_l = wrap_elem
        .and_then(|w| attr(w, "distL"))
        .or_else(|| attr(holder, "distL"))
        .and_then(wrap_distance)
        .unwrap_or(0);
    let dist_r = wrap_elem
        .and_then(|w| attr(w, "distR"))
        .or_else(|| attr(holder, "distR"))
        .and_then(wrap_distance)
        .unwrap_or(0);

    let locked = attr(holder, "locked").is_some_and(|v| v == "1" || v == "true");
    let allow_overlap = attr(holder, "allowOverlap").map_or(true, |v| v != "0" && v != "false");
    let layout_in_cell = attr(holder, "layoutInCell").map_or(true, |v| v != "0" && v != "false");
    let relative_height = attr(holder, "relativeHeight").and_then(|v| v.parse::<u32>().ok()).unwrap_or(ibis_doc_model::FloatingAnchor::DEFAULT_RELATIVE_HEIGHT);
    let wrap_polygon = wrap_elem.and_then(|w| child(w, "wrapPolygon")).and_then(|poly| {
        let edited = attr(poly, "edited").is_some_and(|v| v == "1" || v == "true");
        let pt = |n: Node| {
            let x = attr(n, "x").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            let y = attr(n, "y").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            ibis_doc_model::WrapPoint::new(x, y)
        };
        let start = pt(child(poly, "start")?);
        let line_to: Vec<_> = children(poly, "lineTo").map(pt).collect();
        Some(ibis_doc_model::WrapPolygon::new(start, line_to, edited))
    });

    Some(ibis_doc_model::FloatingAnchor {
        offset_x,
        offset_y,
        align_h,
        align_v,
        relative_h,
        relative_v,
        wrap,
        behind_doc,
        dist_t,
        dist_b,
        dist_l,
        dist_r,
        wrap_text,
        locked,
        allow_overlap,
        layout_in_cell,
        relative_height,
        wrap_polygon,
        glue: Default::default(),
        frame_size: None,
    })
}

    /// An inline picture (`w:drawing/wp:inline`) or anchored floating picture (`wp:anchor`).
    /// Store (once) the media part `rid` points to.
    fn media(&mut self, rels: &Rels, rid: &str) -> Option<(MediaId, MediaFormat)> {
        let rel = rels.get(rid).filter(|r| !r.external)?;
        if let Some(found) = self.media.get(&rel.target) {
            return Some(*found);
        }
        let data = self.package.read(&rel.target).ok()?;
        // A picture is told by its first bytes (a `.tmp` file, or a `.jpg` that holds a PNG: #306), not by its name.
        let format = MediaFormat::of(&rel.target, &data);
        let id = self.presentation.add_media(format, data);
        self.media.insert(rel.target.clone(), (id, format));
        Some((id, format))
    }

    fn picture(&mut self, drawing: Node, rels: &Rels) -> Option<FlowRunKind> {
        let holder = elements(drawing).find(|n| matches!(n.tag_name().name(), "inline" | "anchor"))?;
        let extent = child(holder, "extent")?;
        let cx = extent.attribute("cx").and_then(|v| v.parse().ok()).unwrap_or(0);
        let cy = extent.attribute("cy").and_then(|v| v.parse().ok()).unwrap_or(0);
        let size = EmuSize::new(cx, cy);
        // (Not a picture inside a text box of the drawing: that is the box's content, read with it (#402), and the drawing is the box.)
        let blip = holder
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "blip" && !n.ancestors().take_while(|a| *a != holder).any(|a| a.tag_name().name() == "txbxContent"))?;
        let (media, _) = self.media(rels, blip_embed(blip)?)?;
        let floating = Self::parse_floating_anchor(holder);
        let colors = crate::theme::Colors::new(self.theme, None, &[]).keeping_theme_refs();
        let mut look = self.picture_look(holder, &colors);
        if let Some(e) = child(holder, "effectExtent") {
            let side = |name: &str| e.attribute(name).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0).max(0);
            look.effect_extent = [side("l"), side("t"), side("r"), side("b")];
        }
        let doc_pr = child(holder, "docPr").or_else(|| holder.descendants().find(|n| n.is_element() && n.tag_name().name() == "docPr"));
        let alt_title = doc_pr.and_then(|d| attr(d, "title"))
            .or_else(|| holder.descendants().find(|n| n.is_element() && n.tag_name().name() == "cNvPr").and_then(|c| attr(c, "title")))
            .unwrap_or("")
            .to_string();
        let alt_descr = doc_pr.and_then(|d| attr(d, "descr"))
            .or_else(|| holder.descendants().find(|n| n.is_element() && n.tag_name().name() == "cNvPr").and_then(|c| attr(c, "descr")))
            .unwrap_or("")
            .to_string();
        look.alt_text = ibis_doc_model::AltText {
            title: alt_title,
            description: alt_descr,
        };
        look.decorative = doc_pr.map_or(false, |d| {
            d.descendants().any(|n| n.is_element() && n.tag_name().name() == "decorative" && attr(n, "val").map_or(true, |v| v == "1" || v == "true"))
        });
        look.name = doc_pr.and_then(|d| attr(d, "name"))
            .or_else(|| holder.descendants().find(|n| n.is_element() && n.tag_name().name() == "cNvPr").and_then(|c| attr(c, "name")))
            .unwrap_or("")
            .to_string();
        if floating.is_some() {
            let id = doc_pr
                .and_then(|d| attr(d, "id"))
                .and_then(|v| v.parse::<u64>().ok())
                .map(ShapeId)
                .unwrap_or_else(|| ShapeId(self.new_shape_number()));
            let (pos_x, pos_y) = floating.as_ref().map_or((0, 0), |f| (f.offset_x, f.offset_y));
            let frame = EmuRect::new(pos_x, pos_y, cx, cy);
            Some(FlowRunKind::Shape(Box::new(Self::picture_shape(media, &look, id, frame, floating))))
        } else {
            Some(FlowRunKind::Picture { media, size, look })
        }
    }

    /// A floating picture of `media` drawn as `look` says in `frame`.
    fn picture_shape(media: ibis_doc_model::MediaId, look: &ibis_doc_model::PictureLook, id: ShapeId, frame: EmuRect, floating: Option<ibis_doc_model::FloatingAnchor>) -> Shape {
        let picture = ibis_doc_model::Picture {
            media,
            crop: look.crop,
            stroke: look.stroke.clone(),
            corner: 0,
            duotone: look.duotone,
            clear: look.clear,
            luminance: look.luminance,
            clip: None,
            shadow: look.shadow,
            reflection: look.reflection.clone(),
            soft_edge: look.soft_edge,
            alt_text: look.alt_text.clone(),
            decorative: look.decorative,
            name: look.name.clone(),
            geometry: look.geometry.clone(),
            effects: look.effects,
            tile: None,
            fill_rect: None,
            artistic_effect: None,
        };
        Shape { id, frame, rotation: look.rotation, flip_h: look.flip_h, flip_v: look.flip_v, kind: ShapeKind::Picture(picture), floating }
    }

    /// How the picture is turned, flipped, cut and outlined: `pic:spPr/a:xfrm`'s rot,
    /// flipH and flipV, `pic:blipFill/a:srcRect` and `pic:spPr/a:ln`.
    fn picture_look(&self, holder: Node, colors: &crate::theme::Colors) -> ibis_doc_model::PictureLook {
        let mut look = ibis_doc_model::PictureLook::default();
        let pic = holder.descendants().find(|n| n.is_element() && n.tag_name().name() == "pic");
        if let Some(pic) = pic {
            let sp_pr = child(pic, "spPr");
            if let Some(xfrm) = sp_pr.and_then(|p| child(p, "xfrm")) {
                look.rotation = xfrm.attribute("rot").and_then(|v| v.parse::<i64>().ok()).map_or(0, |v| v.rem_euclid(21_600_000) as i32);
                let on = |n: &str| xfrm.attribute(n).is_some_and(|v| v == "1" || v == "true");
                (look.flip_h, look.flip_v) = (on("flipH"), on("flipV"));
            }
            if let Some(src) = child(pic, "blipFill").and_then(|b| child(b, "srcRect")) {
                let side = |n: &str| drawing_i64(src, n).unwrap_or(0) as i32;
                look.crop = ibis_doc_model::Crop { left: side("l"), top: side("t"), right: side("r"), bottom: side("b") };
            }
            if let Some(ln) = sp_pr.and_then(|p| child(p, "ln")) {
                look.stroke = self.shape_stroke(Some(ln), None, colors);
            }
            let blip = child(pic, "blipFill").and_then(|b| child(b, "blip"));
            look.luminance = blip.and_then(|b| child(b, "lum")).and_then(|l| {
                let value = |n: &str| drawing_i64(l, n).unwrap_or(0).clamp(-100_000, 100_000) as i32;
                let (bright, contrast) = (value("bright"), value("contrast"));
                (bright != 0 || contrast != 0).then_some((bright, contrast))
            });
            look.duotone = blip.and_then(|b| child(b, "duotone")).and_then(|d| {
                let found: Vec<_> = elements(d).filter_map(|c| colors.resolve(c, None)).collect();
                Some((found.first()?.rgb, found.get(1)?.rgb))
            });
            look.effects = blip.map(|b| crate::drawing_props::blip_effects(colors, b)).unwrap_or_default();
            let crate::drawing_props::Effects { shadow, reflection, soft_edge, .. } = crate::drawing_props::effects(colors, sp_pr.and_then(|p| crate::reader::drawing_child(p, "effectLst")), None);
            (look.shadow, look.reflection, look.soft_edge) = (shadow, reflection, soft_edge);
            look.clear = blip.and_then(|b| crate::reader::drawing_child(b, "clrChange")).and_then(|c| crate::drawing_props::clear_color(colors, c));
            look.geometry = sp_pr.and_then(|p| child(p, "prstGeom").or_else(|| child(p, "custGeom"))).map(|g| crate::geometry::geometry(Some(g))).filter(|g| !matches!(g, ibis_doc_model::Geometry::Rect));
        }
        look
    }

    fn shape(&mut self, drawing: Node, rels: &Rels) -> Option<FlowRunKind> {
        let holder = elements(drawing).find(|n| matches!(n.tag_name().name(), "inline" | "anchor"))?;
        let extent = child(holder, "extent");
        let mut cx = extent.and_then(|e| e.attribute("cx")).and_then(|v| v.parse().ok()).unwrap_or(0i64);
        let mut cy = extent.and_then(|e| e.attribute("cy")).and_then(|v| v.parse().ok()).unwrap_or(0i64);

        let wsp = holder.descendants().find(|n| n.is_element() && matches!(n.tag_name().name(), "wsp" | "sp" | "cxnSp"))?;
        let sp_pr = child(wsp, "spPr");
        let xfrm = sp_pr.and_then(|p| child(p, "xfrm"));
        if cx == 0 || cy == 0 {
            if let Some(ext) = xfrm.and_then(|x| child(x, "ext")) {
                if cx == 0 {
                    cx = ext.attribute("cx").and_then(|v| v.parse().ok()).unwrap_or(0);
                }
                if cy == 0 {
                    cy = ext.attribute("cy").and_then(|v| v.parse().ok()).unwrap_or(0);
                }
            }
        }
        let floating = Self::parse_floating_anchor(holder);
        let (pos_x, pos_y) = floating.as_ref().map_or((0, 0), |f| (f.offset_x, f.offset_y));
        let frame = EmuRect::new(pos_x, pos_y, cx, cy);
        let doc_pr = child(holder, "docPr");
        let id = doc_pr
            .and_then(|d| attr(d, "id"))
            .and_then(|v| v.parse::<u64>().ok())
            .map(ShapeId)
            .unwrap_or_else(|| ShapeId(self.new_shape_number()));
        let shape = self.shape_from_wsp(wsp, id, frame, floating, rels);
        Some(FlowRunKind::Shape(Box::new(shape)))
    }

    fn shape_from_wsp(&mut self, wsp: Node, id: ShapeId, frame: EmuRect, mut floating: Option<ibis_doc_model::FloatingAnchor>, rels: &Rels) -> Shape {
        let sp_pr = child(wsp, "spPr");
        let xfrm = sp_pr.and_then(|p| child(p, "xfrm"));
        let rotation = xfrm.and_then(|x| attr(x, "rot")).and_then(|v| v.parse().ok()).unwrap_or(0);
        let flip_h = xfrm.and_then(|x| attr(x, "flipH")).is_some_and(|v| v == "1" || v == "true");
        let flip_v = xfrm.and_then(|x| attr(x, "flipV")).is_some_and(|v| v == "1" || v == "true");

        let style = child(wsp, "style");
        let colors = crate::theme::Colors::new(self.theme, None, &[]).keeping_theme_refs();
        // Made as a text box (挿入 > テキスト ボックス), not a shape with text typed in (GitHub issue #366: a click anywhere in it edits).
        let text_box = child(wsp, "cNvSpPr").and_then(|c| attr(c, "txBox")).is_some_and(|v| v == "1" || v == "true");

        let geometry_node = sp_pr.and_then(|p| child(p, "prstGeom").or_else(|| child(p, "custGeom")));
        let geometry = crate::geometry::geometry(geometry_node);

        let fill = sp_pr.and_then(|p| self.shape_fill(p, style, &colors, rels));
        let stroke = self.shape_stroke(sp_pr.and_then(|p| child(p, "ln")), style, &colors);

        let text = self.shape_text(wsp, rels, &colors, (rotation, flip_v));
        if text.is_none() {
            let own = style.and_then(|s| child(s, "fontRef")).and_then(|r| colors.in_parent(r, None));
            self.empty_shape_text.insert(id, own.map(|c| c.rgb));
        }

        // The effects (the shape's own `a:effectLst` or its style's), as a slide's shape has them.
        let (effects, bevel) = crate::drawing_props::shape_effects(&colors, self.theme_node, &sp_pr.into_iter().collect::<Vec<_>>(), style);
        let crate::drawing_props::Effects { shadow, inner_shadow, glow, soft_edge, reflection } = effects;
        // A connector's glue: the shapes its ends are attached to (`a:stCxn`, `a:endCxn`).
        if let (Some(f), Some(cnv)) = (floating.as_mut(), child(wsp, "cNvCnPr")) {
            let end_of = |name: &str| child(cnv, name).and_then(|c| Some((attr(c, "id")?.parse::<u64>().ok()?, attr(c, "idx")?.parse::<u32>().ok()?)));
            f.glue = ibis_doc_model::Glue { start: end_of("stCxn"), end: end_of("endCxn") };
        }
        let preset = geometry_node.filter(|g| g.has_tag_name("prstGeom")).and_then(|g| attr(g, "prst"));
        let is_line = matches!(preset, Some("line" | "straightConnector1"))
            || (wsp.has_tag_name("cxnSp") && geometry_node.is_none());

        if is_line && let Some(s) = stroke {
            Shape { id, frame, rotation, flip_h, flip_v, kind: ShapeKind::Line(s), floating }
        } else {
            Shape {
                id,
                frame,
                rotation,
                flip_h,
                flip_v,
                kind: ShapeKind::Auto(AutoShape {
                    geometry,
                    fill: fill.unwrap_or(Fill::None),
                    stroke,
                    text,
                    // (The 3-D camera and extrusion (`a:scene3d`, `a:sp3d/@extrusionH`) are not read: the slides' tilt draws one turn about an axis only, as measured on PowerPoint, and
                    // would draw a block under the shape for Word's isometric and perspective cameras, where Word draws the shape turned with its sides: see the report of #309, 5c.)
                    tilt: None,
                    shadow,
                    glow,
                    inner_shadow,
                    soft_edge,
                    reflection,
                    bevel,
                    text_box,
                }),
                floating,
            }
        }
    }

    /// Read all VML pictures, shapes, and `<v:group>` descendants inside a `<w:pict>` element (K0192 Phase H H4-1..H4-4).
    fn vml_pict_runs(&mut self, pict: Node, rels: &Rels) -> Vec<FlowRunKind> {
        let mut out = Vec::new();
        self.vml_collect_elements(pict, pict, rels, None, 0, &mut 0, &mut out);
        out
    }

    // limit-ok: VML group recursion is explicitly bounded by `MAX_VML_GROUP_DEPTH` (16).
    fn vml_collect_elements(
        &mut self,
        container: Node,
        pict: Node,
        rels: &Rels,
        group: Option<&VmlGroupCtx>,
        depth: usize,
        seen: &mut usize,
        out: &mut Vec<FlowRunKind>,
    ) {
        const MAX_VML_GROUP_DEPTH: usize = 16;
        if depth >= MAX_VML_GROUP_DEPTH {
            return;
        }
        for node in elements(container) {
            match node.tag_name().name() {
                "group" => {
                    let style = vml_style(node.attribute("style").unwrap_or(""));
                    let (gw, gh, gx_emu, gy_emu, anchor) = if let Some(parent) = group {
                        let Some(gw) = vml_group_extent(style.get("width").map(String::as_str), parent.scale_x).filter(|&v| v > 0.0) else {
                            continue;
                        };
                        let Some(gh) = vml_group_extent(style.get("height").map(String::as_str), parent.scale_y).filter(|&v| v > 0.0) else {
                            continue;
                        };
                        let gx = vml_group_pos(
                            style.get("left").or_else(|| style.get("margin-left")).map(String::as_str),
                            parent.origin_emu_x,
                            parent.coord_origin_x,
                            parent.scale_x,
                        );
                        let gy = vml_group_pos(
                            style.get("top").or_else(|| style.get("margin-top")).map(String::as_str),
                            parent.origin_emu_y,
                            parent.coord_origin_y,
                            parent.scale_y,
                        );
                        (gw, gh, gx, gy, parent.anchor.clone())
                    } else {
                        let Some(gw) = style.get("width").and_then(|v| vml_length(v)).filter(|&v| v > 0) else {
                            continue;
                        };
                        let Some(gh) = style.get("height").and_then(|v| vml_length(v)).filter(|&v| v > 0) else {
                            continue;
                        };
                        let anchor = vml_floating_anchor(node, &style, (0, 0)).unwrap_or_else(|| ibis_doc_model::FloatingAnchor {
                            relative_h: "column".to_string(),
                            relative_v: "paragraph".to_string(),
                            wrap: "none".to_string(),
                            allow_overlap: true,
                            layout_in_cell: true,
                            relative_height: ibis_doc_model::FloatingAnchor::DEFAULT_RELATIVE_HEIGHT,
                            ..Default::default()
                        });
                        let (gx, gy) = (anchor.offset_x as f64, anchor.offset_y as f64);
                        (gw as f64, gh as f64, gx, gy, anchor)
                    };
                    let (cox, coy) = vml_pair_f64(node.attribute("coordorigin")).unwrap_or((0.0, 0.0));
                    let (csx, csy) = match node.attribute("coordsize") {
                        Some(raw) => match vml_pair_f64(Some(raw)) {
                            Some((x, y)) if x > 0.0 && y > 0.0 => (x, y),
                            _ => continue,
                        },
                        None => (1000.0, 1000.0),
                    };
                    let child_ctx = VmlGroupCtx {
                        anchor,
                        origin_emu_x: gx_emu,
                        origin_emu_y: gy_emu,
                        coord_origin_x: cox,
                        coord_origin_y: coy,
                        scale_x: gw / csx,
                        scale_y: gh / csy,
                    };
                    self.vml_collect_elements(node, pict, rels, Some(&child_ctx), depth + 1, seen, out);
                }
                "rect" | "roundrect" | "oval" | "line" | "polyline" | "shape" => {
                    if let Some(run) = self.vml_element(node, pict, rels, group) {
                        if let FlowRunKind::Shape(shape) = &run {
                            self.sources.vml_elements.insert(shape.id.0, *seen);
                        }
                        out.push(run);
                    }
                    *seen += 1;
                }
                _ => {}
            }
        }
    }

    /// Read an embedded OLE object (`w:object`): if it is a MathType equation (`Equation.DSMT4` / `Equation.3`, #403)
    /// whose `Equation Native` stream decodes cleanly, return `FlowRunKind::Math` carrying its [`MathOle`] provenance
    /// (preview picture + VML size + ProgID + original math + source key); otherwise fall back to the #402 inline preview picture.
    fn ole_object_run(&mut self, object: Node, rels: &Rels) -> Option<FlowRunKind> {
        let preview_kind = self.ole_object_preview(object, rels);
        #[cfg(feature = "mathtype")]
        {
            if let Some(ole_el) = object.descendants().find(|n| n.is_element() && n.tag_name().name() == "OLEObject")
                && let Some(prog_id) = attr(ole_el, "ProgID")
                && crate::mathtype::is_mathtype_prog_id(prog_id)
                && let Some(ole_rid) = rattr(ole_el, "id")
                && let Some(rel) = rels.get(ole_rid).filter(|r| !r.external)
                && let Ok(ole_bytes) = self.package.read(&rel.target)
                && let Some(math) = crate::mathtype::read_mathtype_ole(&ole_bytes)
            {
                let preview = match &preview_kind {
                    Some(FlowRunKind::Picture { media, size, .. }) => Some((*media, *size)),
                    _ => None,
                };
                let shape_id = attr(ole_el, "ShapeID").unwrap_or("");
                let obj_id = attr(ole_el, "ObjectID").unwrap_or("");
                let source_key = format!("{}#{}#{}#{}", self.part, ole_rid, shape_id, obj_id);
                let original_math = Box::new(math.clone());
                return Some(FlowRunKind::Math {
                    math,
                    display: false,
                    ole: Some(Box::new(ibis_doc_model::MathOle {
                        preview,
                        prog_id: prog_id.to_string(),
                        original_math,
                        source_key: Some(source_key),
                    })),
                });
            }
        }
        preview_kind
    }

    /// The preview picture of an embedded OLE object (`w:object`: a MathType equation `Equation.DSMT4`, `Equation.3`, an embedded sheet…), drawn inline
    /// (GitHub issue #402): its `v:imagedata`, at the size of its VML shape's `style` (width, height), else `w:dxaOrig` / `w:dyaOrig` (twips). The `w:object`
    /// and its embedding (`word/embeddings/oleObject*.bin`) are kept as they were on save. After masanork's 7d5de83 of sorane-dev/docs (CLA agreed 2026-11-13).
    fn ole_object_preview(&mut self, object: Node, rels: &Rels) -> Option<FlowRunKind> {
        let data = object.descendants().find(|n| n.is_element() && n.tag_name().name() == "imagedata")?;
        let rid = rattr(data, "id").or_else(|| attr(data, "relid"))?;
        let (media, _) = self.media(rels, rid)?;
        let shape_style = data
            .ancestors()
            .skip(1)
            .find(|n| n.is_element() && matches!(n.tag_name().name(), "shape" | "rect" | "oval" | "roundrect"))
            .and_then(|s| s.attribute("style"))
            .map(vml_style);
        let style_len = |key: &str| shape_style.as_ref().and_then(|s| s.get(key)).and_then(|v| vml_length(v)).filter(|v| *v > 0);
        let orig_emu = |key: &str| {
            wattr(object, key)
                .or_else(|| attr(object, key))
                .and_then(|v| v.trim().parse::<i64>().ok())
                .filter(|v| *v > 0)
                .map(|twips| twips.saturating_mul(EMU_PER_TWIP))
        };
        let width = style_len("width").or_else(|| orig_emu("dxaOrig"))?;
        let height = style_len("height").or_else(|| orig_emu("dyaOrig"))?;
        let look = ibis_doc_model::PictureLook { crop: vml_image_crop(data), ..Default::default() };
        Some(FlowRunKind::Picture { media, size: EmuSize::new(width, height), look })
    }

    /// Unified VML element parser: handles both `<v:imagedata>` pictures (inline or floating/grouped,
    /// including `type="#_x0000_t75"`, `<w10:wrap>`, `mso-position-*`, and `crop*`) and VML vector/textbox shapes.
    fn vml_element(&mut self, vml: Node, pict: Node, rels: &Rels, group: Option<&VmlGroupCtx>) -> Option<FlowRunKind> {
        let name = vml.tag_name().name();
        let type_id = vml.attribute("type").map(|t| t.trim_start_matches('#')).filter(|t| !t.is_empty());
        let shapetype = type_id.and_then(|id| {
            elements(pict)
                .find(|n| n.tag_name().name() == "shapetype" && n.attribute("id") == Some(id))
                .or_else(|| {
                    pict.document()
                        .descendants()
                        .find(|n| n.is_element() && n.tag_name().name() == "shapetype" && n.attribute("id") == Some(id))
                })
        });
        let vml_attr = |key: &str| vml.attribute(key).or_else(|| shapetype.and_then(|st| st.attribute(key)));
        let style = vml_style(vml.attribute("style").unwrap_or(""));
        let length = |key: &str| style.get(key).and_then(|v| vml_length(v));
        let point = |v: Option<&str>| -> Option<(i64, i64)> {
            let (x, y) = v?.split_once(',')?;
            Some((vml_length(x)?, vml_length(y)?))
        };
        let (width, height);
        let (mut flip_h, mut flip_v) = (false, false);
        let mut line_origin = (0i64, 0i64);
        let mut polyline: Option<(Vec<(i64, i64)>, (i64, i64))> = None;
        if name == "line" {
            let line_point = |v: Option<&str>| -> Option<(i64, i64)> {
                let (x, y) = v?.split_once(',')?;
                if let Some(ctx) = group {
                    let px = vml_group_pos(Some(x), 0.0, ctx.coord_origin_x, ctx.scale_x).round() as i64;
                    let py = vml_group_pos(Some(y), 0.0, ctx.coord_origin_y, ctx.scale_y).round() as i64;
                    Some((px, py))
                } else {
                    Some((vml_length(x)?, vml_length(y)?))
                }
            };
            let (from, to) = (line_point(vml.attribute("from"))?, line_point(vml.attribute("to"))?);
            line_origin = (from.0.min(to.0), from.1.min(to.1));
            (width, height) = ((to.0 - from.0).abs(), (to.1 - from.1).abs());
            (flip_h, flip_v) = (to.0 < from.0, to.1 < from.1);
        } else if name == "polyline" {
            // The points are the shape's own: its size is theirs.
            let raw_parts: Vec<&str> = vml.attribute("points")?.split(',').collect();
            let points: Vec<(i64, i64)> = raw_parts
                .chunks_exact(2)
                .filter_map(|c| {
                    if let Some(ctx) = group {
                        let px = vml_group_pos(Some(c[0]), 0.0, ctx.coord_origin_x, ctx.scale_x).round() as i64;
                        let py = vml_group_pos(Some(c[1]), 0.0, ctx.coord_origin_y, ctx.scale_y).round() as i64;
                        Some((px, py))
                    } else {
                        Some((vml_length(c[0])?, vml_length(c[1])?))
                    }
                })
                .collect();
            let (min_x, max_x) = (points.iter().map(|p| p.0).min()?, points.iter().map(|p| p.0).max()?);
            let (min_y, max_y) = (points.iter().map(|p| p.1).min()?, points.iter().map(|p| p.1).max()?);
            (width, height) = ((max_x - min_x).max(1), (max_y - min_y).max(1));
            if group.is_some() && !style.contains_key("left") && !style.contains_key("margin-left") {
                line_origin.0 = min_x;
            }
            if group.is_some() && !style.contains_key("top") && !style.contains_key("margin-top") {
                line_origin.1 = min_y;
            }
            polyline = Some((points, (min_x, min_y)));
        } else if let Some(ctx) = group {
            width = vml_group_extent(style.get("width").map(String::as_str), ctx.scale_x)?.round() as i64;
            height = vml_group_extent(style.get("height").map(String::as_str), ctx.scale_y)?.round() as i64;
        } else {
            width = length("width")?;
            height = length("height")?;
        }
        let rotation = style.get("rotation").and_then(|r| r.trim().parse::<f64>().ok()).map_or(0, |d| (d.rem_euclid(360.0) * 60_000.0) as i32);
        if let Some(f) = style.get("flip") {
            flip_h |= f.contains('x');
            flip_v |= f.contains('y');
        }
        let floating = if let Some(ctx) = group {
            let mut anchor = ctx.anchor.clone();
            let pos_x = vml_group_pos(
                style.get("left").or_else(|| style.get("margin-left")).map(String::as_str),
                ctx.origin_emu_x,
                ctx.coord_origin_x,
                ctx.scale_x,
            )
            .round() as i64;
            let pos_y = vml_group_pos(
                style.get("top").or_else(|| style.get("margin-top")).map(String::as_str),
                ctx.origin_emu_y,
                ctx.coord_origin_y,
                ctx.scale_y,
            )
            .round() as i64;
            anchor.offset_x = pos_x + line_origin.0;
            anchor.offset_y = pos_y + line_origin.1;
            anchor.align_h = None;
            anchor.align_v = None;
            Some(anchor)
        } else {
            vml_floating_anchor(vml, &style, line_origin)
        };
        let off = |v: &str| matches!(v, "f" | "false" | "0" | "no");
        let on = |v: &str| matches!(v, "t" | "true" | "1" | "yes" | "on");
        let color = |key: &str| vml_attr(key).and_then(vml_color);
        let stroke_el = child(vml, "stroke").or_else(|| shapetype.and_then(|st| child(st, "stroke")));
        let stroked = !vml_attr("stroked").is_some_and(off) && !stroke_el.and_then(|s| s.attribute("on")).is_some_and(off);
        let stroke = stroked.then(|| {
            let stroke_color = color("strokecolor").or_else(|| stroke_el.and_then(|s| s.attribute("color")).and_then(vml_color)).unwrap_or(ibis_doc_model::Rgb(0));
            let weight = vml_attr("strokeweight").and_then(vml_length).or_else(|| stroke_el.and_then(|s| s.attribute("weight")).and_then(vml_length)).unwrap_or(9525);
            let dash = stroke_el.and_then(|s| s.attribute("dashstyle")).map_or(LineDash::Solid, |d| match d {
                "dot" => LineDash::SysDot,
                "dash" => LineDash::SysDash,
                "shortdash" => LineDash::SysDash,
                "shortdot" => LineDash::SysDot,
                "dashdot" | "shortdashdot" => LineDash::DashDot,
                "longdash" => LineDash::LgDash,
                "longdashdot" => LineDash::LgDashDot,
                "longdashdotdot" | "shortdashdotdot" => LineDash::LgDashDotDot,
                _ => LineDash::Solid,
            });
            let end = |kind: &str, w: &str, l: &str| {
                let size = |v: Option<&str>| match v {
                    Some("narrow") | Some("short") => Some("sm"),
                    Some("wide") | Some("long") => Some("lg"),
                    _ => Some("med"),
                };
                let ooxml = match stroke_el.and_then(|s| s.attribute(kind)) {
                    Some("block") => "triangle",
                    Some("classic") => "stealth",
                    Some("open") => "arrow",
                    Some("oval") => "oval",
                    Some("diamond") => "diamond",
                    _ => "",
                };
                ibis_doc_model::LineEnd::parse(Some(ooxml), size(stroke_el.and_then(|s| s.attribute(w))), size(stroke_el.and_then(|s| s.attribute(l))))
            };
            let compound = match stroke_el.and_then(|s| s.attribute("linestyle")) {
                Some("thinThin") => ibis_doc_model::LineCompound::Double,
                Some("thinThick") => ibis_doc_model::LineCompound::ThinThick,
                Some("thickThin") => ibis_doc_model::LineCompound::ThickThin,
                Some("thickBetweenThin") => ibis_doc_model::LineCompound::Triple,
                _ => ibis_doc_model::LineCompound::Single,
            };
            let cap = match stroke_el.and_then(|s| s.attribute("endcap")) {
                Some("round") => LineCap::Round,
                Some("square") => LineCap::Square,
                _ => LineCap::Flat,
            };
            let join = match stroke_el.and_then(|s| s.attribute("joinstyle")) {
                Some("round") => ibis_doc_model::LineJoin::Round,
                Some("bevel") => ibis_doc_model::LineJoin::Bevel,
                _ => ibis_doc_model::LineJoin::Miter,
            };
            Stroke {
                color: ibis_doc_model::Color::opaque(stroke_color),
                width: weight,
                dashed: dash != LineDash::Solid,
                head: end("startarrow", "startarrowwidth", "startarrowlength"),
                tail: end("endarrow", "endarrowwidth", "endarrowlength"),
                dash,
                cap,
                join,
                compound,
                alignment: ibis_doc_model::LineAlignment::Center,
                fill: None,
                min_drawn_width: 0,
            }
        });
        // VML picture (`<v:shape>` / `<v:rect>` / `<v:roundrect>` / `<v:oval>` carrying `<v:imagedata>`):
        // inline -> `FlowRunKind::Picture`, floating / grouped -> `FlowRunKind::Shape(Picture)` (D3, H4-1..H4-4).
        if matches!(name, "shape" | "rect" | "roundrect" | "oval")
            && let Some(data) = child(vml, "imagedata")
        {
            if width <= 0 || height <= 0 {
                return None;
            }
            let rid = rattr(data, "id").or_else(|| attr(data, "relid"))?;
            let (media, _) = self.media(rels, rid)?;
            let mut look = ibis_doc_model::PictureLook {
                crop: vml_image_crop(data),
                rotation,
                flip_h,
                flip_v,
                ..Default::default()
            };
            if let Some(alt) = vml.attribute("alt").filter(|s| !s.is_empty()) {
                look.alt_text.description = alt.to_string();
            }
            if let Some(title) = attr(data, "title").filter(|s| !s.is_empty()) {
                look.alt_text.title = title.to_string();
            }
            // Picture frames (`#_x0000_t75` etc.) are unstroked by default; apply stroke only when explicitly requested.
            let explicit_stroke = vml.attribute("stroked").is_some_and(on) || child(vml, "stroke").and_then(|s| s.attribute("on")).is_some_and(on);
            if explicit_stroke {
                look.stroke = stroke;
            }
            if let Some(anchor) = floating {
                let frame = EmuRect::new(anchor.offset_x, anchor.offset_y, width, height);
                let id = ShapeId(self.new_shape_number());
                return Some(FlowRunKind::Shape(Box::new(Self::picture_shape(media, &look, id, frame, Some(anchor)))));
            }
            return Some(FlowRunKind::Picture { media, size: EmuSize::new(width, height), look });
        }
        // The fill (white unless it is said otherwise) and the outline (black, 0.75 pt).
        let fill_el = child(vml, "fill").or_else(|| shapetype.and_then(|st| child(st, "fill")));
        let filled = !vml_attr("filled").is_some_and(off) && !fill_el.and_then(|f| f.attribute("on")).is_some_and(off);
        let fill = if name == "line" || !filled {
            Fill::None
        } else {
            // (Said by the shape, or by its `v:fill`.)
            let first = color("fillcolor").or_else(|| fill_el.and_then(|f| f.attribute("color")).and_then(vml_color)).unwrap_or(ibis_doc_model::Rgb(0xFFFFFF));
            let second = fill_el.and_then(|f| f.attribute("color2")).and_then(vml_color);
            let kind = fill_el.and_then(|f| f.attribute("type")).unwrap_or("");
            let alpha = fill_el.and_then(|f| f.attribute("opacity")).map_or(ibis_doc_model::Alpha::OPAQUE, vml_opacity);
            let with = |rgb: ibis_doc_model::Rgb| ibis_doc_model::Color { rgb, alpha, theme: None };
            let stop = |position: u32, rgb| ibis_doc_model::GradientStop { position, color: with(rgb) };
            match (kind.starts_with("gradient"), second) {
                (true, Some(second)) if kind == "gradientRadial" => Fill::Path { path: ibis_doc_model::GradientPath::Rect, focus: [50_000; 4], stops: vec![stop(0, second), stop(100_000, first)] },
                (true, Some(second)) => {
                    // VML's angle is clockwise from "up", the first colour at the far end: OOXML's is from the left.
                    let degrees = fill_el.and_then(|f| f.attribute("angle")).and_then(|a| a.parse::<f64>().ok()).unwrap_or(0.0);
                    let angle = ((270.0 - degrees).rem_euclid(360.0) * 60_000.0) as i32;
                    // A focus of 50%: the second colour in the middle, the first at both ends.
                    let centred = fill_el.and_then(|f| f.attribute("focus")).is_some_and(|f| f.trim() == "50%");
                    let stops = if centred { vec![stop(0, first), stop(50_000, second), stop(100_000, first)] } else { vec![stop(0, first), stop(100_000, second)] };
                    Fill::Linear { angle, scaled: false, stops }
                }
                _ => Fill::Solid(with(first)),
            }
        };
        let geometry = match name {
            "polyline" => {
                let (points, (min_x, min_y)) = polyline.take().unwrap_or_default();
                let path: Vec<VmlPath> = points.iter().enumerate().map(|(i, p)| if i == 0 { VmlPath::Move(p.0 - min_x, p.1 - min_y) } else { VmlPath::Line(p.0 - min_x, p.1 - min_y) }).collect();
                vml_custom_geometry(width, height, &path, filled)
            }
            "shape" => {
                let spt = attr(vml, "spt")
                    .or_else(|| shapetype.and_then(|st| attr(st, "spt")))
                    .and_then(|v| v.trim().parse::<u32>().ok())
                    .or_else(|| type_id.and_then(|id| id.strip_prefix("_x0000_t")).and_then(|v| v.parse::<u32>().ok()));
                let coordsize = || {
                    vml_attr("coordsize")
                        .and_then(|c| c.split_once(','))
                        .and_then(|(a, b)| Some((a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?)))
                        .unwrap_or((21_600, 21_600))
                };
                if let Some(p) = vml.attribute("path").filter(|p| !p.contains('@')) {
                    let (cw, ch) = coordsize();
                    let path = vml_path(p);
                    vml_custom_geometry(cw, ch, &path, filled)
                } else if let Some(preset_name) = spt.and_then(vml_spt_preset)
                    && let Some(geom) = crate::geometry::preset(preset_name)
                {
                    geom
                } else if let Some(p) = shapetype.and_then(|st| st.attribute("path")).filter(|p| !p.contains('@')) {
                    let (cw, ch) = coordsize();
                    let path = vml_path(p);
                    vml_custom_geometry(cw, ch, &path, filled)
                } else if child(vml, "textbox").is_some() {
                    ibis_doc_model::Geometry::Rect
                } else {
                    return None;
                }
            }
            "roundrect" => {
                let arc = vml.attribute("arcsize").map(|a| a.trim().trim_end_matches('f').parse::<f64>().map(|v| if a.trim().ends_with('f') { v / 65536.0 } else { v }).unwrap_or(0.2)).unwrap_or(0.2);
                ibis_doc_model::Geometry::RoundRect { radius: (arc.clamp(0.0, 0.5) * 100_000.0).round() as u32 }
            }
            "oval" => ibis_doc_model::Geometry::Ellipse,
            _ => ibis_doc_model::Geometry::Rect,
        };
        // 影: an offset copy in the shadow's colour.
        let shadow = child(vml, "shadow").filter(|sh| sh.attribute("on").is_some_and(|v| matches!(v, "t" | "true" | "1" | "on"))).and_then(|sh| {
            let (ox, oy) = point(Some(sh.attribute("offset").unwrap_or("2pt,2pt")))?;
            let rgb = sh.attribute("color").and_then(vml_color).unwrap_or(ibis_doc_model::Rgb(0x808080));
            let alpha = sh.attribute("opacity").map_or(ibis_doc_model::Alpha::OPAQUE, vml_opacity);
            let distance = ((ox as f64).hypot(oy as f64)).round() as i64;
            let direction = ((oy as f64).atan2(ox as f64).to_degrees().rem_euclid(360.0) * 60_000.0) as i32;
            Some(ibis_doc_model::Shadow::simple(ibis_doc_model::Color { rgb, alpha, theme: None }, 0, distance, direction))
        });
        // A text box: its paragraphs, its margins and where the text sits.
        let colors = crate::theme::Colors::new(self.theme, None, &[]).keeping_theme_refs();
        let mut text = self.shape_text(vml, rels, &colors, (rotation, flip_v));
        if let (Some(body), Some(tb)) = (text.as_mut(), child(vml, "textbox")) {
            if let Some(inset) = tb.attribute("inset") {
                let parts: Vec<Option<i64>> = inset.split(',').map(|p| if p.trim().is_empty() { None } else { vml_length(p) }).collect();
                let get = |i: usize, default: i64| parts.get(i).copied().flatten().unwrap_or(default);
                body.insets = Insets { left: get(0, 91440), top: get(1, 45720), right: get(2, 91440), bottom: get(3, 45720) };
            }
            // 文字列の方向 (`layout-flow`): turned a quarter turn, or the Japanese upright.
            let flow = tb.attribute("style").map(vml_style).unwrap_or_default();
            match flow.get("layout-flow").map(String::as_str) {
                Some("vertical") => body.sideways = if flow.get("mso-layout-flow-alt").is_some_and(|a| a == "bottom-to-top") { 16_200_000 } else { 5_400_000 },
                Some("vertical-ideographic") => {
                    body.vertical = true;
                    body.vertical_kind = ibis_doc_model::VerticalKind::EastAsian;
                }
                _ => {}
            }
            // 図形を文字に合わせる and 図形内でテキストを折り返す (off), as `a:spAutoFit` and `wrap="none"` of a `wps:bodyPr` (K0192 Phase H7).
            if flow.get("mso-fit-shape-to-text").is_some_and(|v| matches!(v.as_str(), "t" | "true" | "1" | "on")) {
                body.autofit = ibis_doc_model::TextAutofit::ResizeShape;
            }
            if style.get("mso-wrap-style").is_some_and(|v| v == "none") {
                body.wrap = false;
            }
            body.anchor = match style.get("v-text-anchor").map(String::as_str) {
                Some("middle") => VerticalAnchor::Middle,
                Some("bottom") => VerticalAnchor::Bottom,
                _ => VerticalAnchor::Top,
            };
        }
        // VML's text box: the shape type 202 (`#_x0000_t202`, `o:spt="202"`): a click anywhere in it edits (GitHub issue #366).
        let text_box = type_id.is_some_and(|t| t.ends_with("_x0000_t202")) || vml_attr("spt") == Some("202");
        let frame = EmuRect::new(floating.as_ref().map_or(0, |f| f.offset_x), floating.as_ref().map_or(0, |f| f.offset_y), width, height);
        let id = ShapeId(self.new_shape_number());
        if text.is_none() {
            self.empty_shape_text.insert(id, None);
        }
        let shape = match (name, &stroke) {
            ("line", Some(s)) => Shape { id, frame, rotation, flip_h, flip_v, kind: ShapeKind::Line(s.clone()), floating },
            ("line", None) => return None,
            _ => Shape {
                id,
                frame,
                rotation,
                flip_h,
                flip_v,
                kind: ShapeKind::Auto(AutoShape { geometry, fill, stroke, text, tilt: None, shadow, glow: None, inner_shadow: None, soft_edge: None, reflection: None, bevel: None, text_box }),
                floating,
            },
        };
        Some(FlowRunKind::Shape(Box::new(shape)))
    }

    /// A shape's fill: its own (`a:solidFill`, `a:gradFill`, …, read as a slide's shape's is), else its style's
    /// (`wps:style/a:fillRef`, the theme's fill style).
    fn shape_fill(&mut self, sp_pr: Node, style: Option<Node>, colors: &crate::theme::Colors, rels: &Rels) -> Option<Fill> {
        if let Some(f) = crate::reader::fill_element(sp_pr) {
            if let Some(fill) = crate::drawing_props::fill(colors, f, None, None, &mut |rid| self.media(rels, rid)) {
                return Some(fill);
            }
        }
        let fill = crate::drawing_props::style_fill(colors, self.theme_node, style, &mut |rid| self.media(rels, rid));
        (!matches!(fill, Fill::None)).then_some(fill)
    }

    /// A shape's outline: its `a:ln` over the style's line (`wps:style/a:lnRef`, the theme's line style, which alone
    /// draws a shape that has no `a:ln`).
    fn shape_stroke(&self, ln: Option<Node>, style: Option<Node>, colors: &crate::theme::Colors) -> Option<Stroke> {
        // Word draws no shape outline thinner than 0.14 pt either (`w="0"` too; measured in Word's XPS, issue 189): the floor is taken when the line is drawn.
        crate::drawing_props::stroke(colors, self.theme_node, ln, style, ibis_doc_model::LineJoin::Miter).map(|s| Stroke { min_drawn_width: Stroke::POWERPOINT_MIN_WIDTH, ..s })
    }

    /// The paragraphs of a text box's content (`w:txbxContent`): each
    /// paragraph as Word resolves it, its runs (also inside hyperlinks,
    /// fields and content controls), a line break starting a paragraph that
    /// continues the line before, an empty paragraph kept at its mark's size,
    /// and a table as one line of text for each row.
    // limit-ok: the part's element nesting past MAX_ELEMENT_NESTING is refused when the package is read (package.rs)
    fn txbx_paragraphs(&self, container: Node, rels: Option<&Rels>, out: &mut Vec<Paragraph>) {
        for block in elements(container) {
            match block.tag_name().name() {
                "p" => self.txbx_paragraph(block, rels, out),
                "tbl" => {
                    for row in elements(block).filter(|n| n.tag_name().name() == "tr") {
                        let mut cells: Vec<Vec<Paragraph>> = Vec::new();
                        for cell in elements(row).filter(|n| n.tag_name().name() == "tc") {
                            let mut inside = Vec::new();
                            self.txbx_paragraphs(cell, rels, &mut inside);
                            cells.push(inside);
                        }
                        // The row on one line: its cells' text side by side.
                        let mut line = Paragraph { table_row: true, ..Default::default() };
                        for (i, cell) in cells.into_iter().enumerate() {
                            if i > 0 {
                                let mut gap = line.runs.last().map(|r| r.style.clone()).unwrap_or_default();
                                gap.underline = false;
                                line.runs.push(Run { text: "  ".to_string(), style: gap });
                            }
                            for (j, para) in cell.into_iter().enumerate() {
                                if i == 0 && j == 0 {
                                    line.align = para.align;
                                    line.right_to_left = para.right_to_left;
                                    (line.margin_left, line.indent) = (para.margin_left, para.indent);
                                    line.bullet = para.bullet.clone();
                                    line.end_style = para.end_style.clone();
                                    line.space_before = para.space_before;
                                    line.space_after = para.space_after;
                                    line.line_spacing = para.line_spacing;
                                    line.no_snap_to_grid = para.no_snap_to_grid;
                                }
                                line.runs.extend(para.runs);
                            }
                        }
                        out.push(line);
                    }
                }
                "sdt" => {
                    if let Some(content) = child(block, "sdtContent") {
                        self.txbx_paragraphs(content, rels, out);
                    }
                }
                _ => {}
            }
        }
    }

    fn txbx_paragraph(&self, p: Node, rels: Option<&Rels>, out: &mut Vec<Paragraph>) {
        let ppr = paragraph_properties(p);
        // The paragraph as Word resolves it: the document's defaults, its style, then its own
        // properties (the spacing between paragraphs, the line spacing, the typeface).
        let (mut para, base_run) = self.styles.paragraph_base(ppr.and_then(|pr| wval(pr, "pStyle")), None);
        let direct = ppr.map(|pr| para_format(pr, self.theme)).unwrap_or_default();
        let from_style = para.clone();
        para.overlay(&direct);
        let right_to_left = para.bidi == Some(true);
        let align = Some(
            match para.align {
                Some(FlowAlign::Center) => TextAlign::Center,
                Some(FlowAlign::Right) => TextAlign::Right,
                Some(FlowAlign::Justify) => TextAlign::Justify,
                Some(FlowAlign::Distribute) => TextAlign::Distributed,
                _ => TextAlign::Left,
            }
            .of_paragraph(right_to_left),
        );
        let hundredths = |emu: Option<i64>| emu.map_or(0, |e| (e.max(0) / 127) as u32);
        let line_spacing = match para.line {
            Some(ibis_doc_model::LineHeight::Auto(n)) if n != 240 => Some(ibis_doc_model::LineSpacing::Percent(n * 100_000 / 240)),
            Some(ibis_doc_model::LineHeight::Exact(e)) => Some(ibis_doc_model::LineSpacing::Points(hundredths(Some(e)))),
            _ => None,
        };
        let style_of = |rpr: Option<Node>, cjk: bool| -> RunStyle {
            // The run's character style (a link's Hyperlink: blue and underlined) over the paragraph's, then the run's own properties.
            let direct = rpr.map(|r| run_format(r, self.theme)).unwrap_or_default();
            let f = self.styles.run_format(&base_run, rpr.and_then(|r| wval(r, "rStyle")), &direct);
            // Match the body run font selection (ECMA-376 §17.3.2.26): East Asian text or w:hint="eastAsia"
            // uses eastAsia font (with no Latin fallback_font that would override East Asian font substitution).
            let (font, fallback_font) = if cjk || f.east_asia_hint == Some(true) {
                (f.east_asian_font.clone().or_else(|| f.font.clone()), None)
            } else {
                (f.font.clone().or_else(|| f.east_asian_font.clone()), None)
            };
            let underline = f.underline.unwrap_or(false);
            let underline_kind = f.underline_style.unwrap_or_default().to_drawing_underline();
            RunStyle {
                font_size: Some(f.size.unwrap_or(1050)),
                bold: Some(f.bold.unwrap_or(false)),
                italic: Some(f.italic.unwrap_or(false)),
                underline,
                underline_kind,
                // A text fill of Word's text effects (`w14:textFill`): a solid one is the colour, a gradient one the fill (`color` keeps its first stop).
                // Word's automatic colour is no colour of the run's own (the box's text colour, as text without `w:color`): it turns light on a dark page
                // where an explicit black does not (GitHub #473, `page_view::dark_text_of_shape`).
                color: f.effects.as_ref().and_then(|e| e.as_ref()).and_then(|e| e.solid_fill.map(|(c, _)| c).or_else(|| e.gradient.as_ref().and_then(|(stops, _)| stops.first().map(|s| s.1)))).or(f.color.filter(|_| !f.color_auto)),
                // The run's own `w:color` of a theme colour (`w:themeColor`): it follows the theme (GitHub issue #389). A text fill of the effects has none.
                color_theme: f.effects.as_ref().and_then(|e| e.as_ref()).is_none_or(|e| e.solid_fill.is_none() && e.gradient.is_none()).then_some(()).and_then(|_| f.color.zip(f.theme_color.as_ref().and_then(|t| t.theme_ref()))).map(|(rgb, t)| t.resolved_to(rgb, ibis_doc_model::Alpha::OPAQUE)),
                fill: f.effects.as_ref().and_then(|e| e.as_ref()).and_then(|e| e.gradient.as_ref()).map(|(stops, angle)| ibis_doc_model::Fill::Linear {
                    angle: *angle,
                    scaled: false,
                    stops: stops.iter().map(|(position, rgb)| ibis_doc_model::GradientStop { position: *position, color: ibis_doc_model::Color::opaque(*rgb) }).collect(),
                }),
                font,
                fallback_font,
                border: f.border.flatten(),
                // `w:kern` is in half points and kerns text of that size and larger; the renderer's `kern` is in hundredths of a point and
                // kerns text above it (PowerPoint's rule), so one hundredth less makes a run of exactly that size kerned as Word does.
                kern: ibis_doc_model::KernMin(f.kern.filter(|k| *k > 0).map(|k| k * 50 - 1)),
                // Word sets no digits upright of itself: a run is 縦中横 only when it says so (`w:eastAsianLayout w:vert`).
                tate_chu_yoko: Some(match (f.tate_chu_yoko, f.tate_chu_yoko_fit) {
                    (Some(true), Some(true)) => ibis_doc_model::TateChuYoko::Fit,
                    (Some(true), _) => ibis_doc_model::TateChuYoko::Grow,
                    _ => ibis_doc_model::TateChuYoko::Off,
                }),
                char_scale: f.scale.filter(|s| *s != 100),
                spacing: (f.spacing.unwrap_or(0) / 127).clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                // Word's line-start and line-end rules (禁則) apply to East Asian text whatever language it is marked as; the shape text engine follows the run's
                // language for them (PowerPoint's rule), so a run with no East Asian language is Japanese here (the vertical text box of `ibisOffice-087-tatechuyoko.docx`
                // started a line with 。).
                lang: Some(
                    f.lang_east_asia.clone().filter(|l| matches!(l.get(..2), Some("ja" | "zh" | "ko"))).or_else(|| f.lang.clone().filter(|l| matches!(l.get(..2), Some("ja" | "zh" | "ko")))).unwrap_or_else(|| "ja-JP".to_string()),
                ),
                // Word 2010's text effects (`w14:textOutline`, `w14:shadow`, `w14:glow`).
                outline: f.effects.as_ref().and_then(|e| e.as_ref()).and_then(|e| e.outline).map(|(w, c)| (ibis_doc_model::Color::opaque(c), w)),
                shadow: f.effects.as_ref().and_then(|e| e.as_ref()).and_then(|e| e.shadow).map(|s| ibis_doc_model::Shadow::simple(ibis_doc_model::Color { rgb: s.color, alpha: ibis_doc_model::Alpha::from_u8(s.alpha), theme: None }, s.blur, s.distance, s.direction)),
                glow: f.effects.as_ref().and_then(|e| e.as_ref()).and_then(|e| e.glow).map(|(r, c, a)| (ibis_doc_model::Color { rgb: c, alpha: ibis_doc_model::Alpha::from_u8(a), theme: None }, r)),
                reflection: f.effects.as_ref().and_then(|e| e.as_ref()).and_then(|e| e.reflection),
                ..Default::default()
            }
        };
        // The paragraph mark's own size, for an empty paragraph's line.
        let end_style = style_of(ppr.and_then(|pr| child(pr, "rPr")), true);
        // A list item (`w:numPr`): its bullet, the typeface of a symbol one (Wingdings, Symbol) kept so that it is drawn as a slide's is (GitHub issue #385), or its number (K0473), counted when the
        // whole document is read (`docx_box::number_the_boxes`); and the level's indents where the paragraph sets none of its own.
        let level = self.styles.numbering.level_of(&direct, &from_style).filter(|(_, l)| l.pic_bullet.is_none());
        let bullet = level.and_then(|(at, l)| crate::docx_box::mark(&self.styles.numbering, at, l));
        let (level_left, level_first) = level.map_or((None, None), |(_, l)| (l.para.left, l.para.first_line));
        let new_paragraph = |line_break: bool| Paragraph {
            align,
            right_to_left,
            bullet: bullet.clone().filter(|_| !line_break),
            margin_left: para.text_left().or(level_left).unwrap_or(0),
            indent: para.first_line.or(level_first).unwrap_or(0),
            space_before: hundredths(if para.auto_before == Some(true) { Some(ibis_doc_model::HTML_AUTO_SPACING_EMU) } else { para.before }),
            space_before_exact: true,
            space_after: hundredths(if para.auto_after == Some(true) { Some(ibis_doc_model::HTML_AUTO_SPACING_EMU) } else { para.after }),
            line_spacing,
            end_style: end_style.clone(),
            line_break,
            no_snap_to_grid: para.snap == Some(false),
            word_wrap: para.word_wrap,
            ..Default::default()
        };
        let mut current = new_paragraph(false);
        let mut done: Vec<Paragraph> = Vec::new();
        // Runs in the order they come, inside hyperlinks, fields and content controls too.
        // (the run, the address of the `w:hyperlink` it is in)
        // limit-ok: the part's element nesting past MAX_ELEMENT_NESTING is refused when the package is read (package.rs)
        fn runs_of<'a>(node: Node<'a, 'a>, rels: Option<&Rels>, link: &Option<String>, out: &mut Vec<(Node<'a, 'a>, Option<String>)>) {
            for c in elements(node) {
                match c.tag_name().name() {
                    "r" => out.push((c, link.clone())),
                    "hyperlink" => {
                        let url = rattr(c, "id").and_then(|id| rels.and_then(|r| r.get(id))).map(|r| r.target.clone()).filter(|t| !t.is_empty());
                        runs_of(c, rels, &url.or_else(|| link.clone()), out);
                    }
                    "fldSimple" | "sdt" | "sdtContent" | "ins" | "smartTag" | "customXml" | "moveTo" => runs_of(c, rels, link, out),
                    _ => {}
                }
            }
        }
        let mut runs = Vec::new();
        runs_of(p, rels, &None, &mut runs);
        for (r, link) in runs {
            let rpr = child(r, "rPr");
            let mut text = String::new();
            let flush = |text: &mut String, current: &mut Paragraph| {
                if !text.is_empty() {
                    let cjk = text.chars().any(|c| c as u32 >= 0x2e80);
                    let mut style = style_of(rpr, cjk);
                    style.link = link.clone().map(ibis_doc_model::SlideLink::Url);
                    current.runs.push(Run { text: std::mem::take(text), style });
                }
            };
            for c in elements(r) {
                match c.tag_name().name() {
                    // All of it: a comment in the element cuts its text in two, and the save has both (K0370).
                    "t" => text.extend(c.children().filter(|n| n.is_text()).filter_map(|n| n.text())),
                    "sym" => {
                        if let Some(ch) = wattr(c, "char").and_then(|v| u32::from_str_radix(v, 16).ok()).and_then(char::from_u32) {
                            let ch = symbol_char(ch, wattr(c, "font")).unwrap_or_else(|| {
                                if (0xf020..=0xf0ff).contains(&(ch as u32)) { char::from_u32(ch as u32 - 0xf000).unwrap_or(ch) } else { ch }
                            });
                            text.push(ch);
                        }
                    }
                    "noBreakHyphen" => text.push('-'),
                    "tab" => text.push('\t'),
                    "br" if attr(c, "type").is_none_or(|t| t == "textWrapping") => {
                        flush(&mut text, &mut current);
                        done.push(std::mem::replace(&mut current, new_paragraph(true)));
                    }
                    _ => {}
                }
            }
            flush(&mut text, &mut current);
        }
        done.push(current);
        out.extend(done);
    }

    /// `turn`: the shape's turn and whether it is upside down; a box that is turned has its text set by the shape (`TextBody::flows_as_body`), not as the body's blocks.
    fn shape_text(&mut self, wsp: Node, rels: &Rels, colors: &crate::theme::Colors, turn: (i32, bool)) -> Option<TextBody> {
        let txbx = child(wsp, "txbx").or_else(|| child(wsp, "textbox"));
        let tx_body = child(wsp, "txBody");
        let body_pr = child(wsp, "bodyPr");

        let mut paragraphs = Vec::new();
        let mut flow_blocks = None;

        if let Some(tb) = txbx {
            let container = child(tb, "txbxContent").unwrap_or(tb);
            self.txbx_paragraphs(container, Some(rels), &mut paragraphs);
            // A turned or upside-down box is not set as the body's blocks: the shape turns its own text (`TextBody::flows_as_body`).
            if !self.in_text_box && ibis_doc_model::TextBody::flows_as_body(turn.0, turn.1) {
                flow_blocks = Some(self.text_box_blocks(container, rels));
            }
        } else if let Some(tb) = tx_body {
            for p in elements(tb).filter(|n| n.tag_name().name() == "p") {
                let ppr = paragraph_properties(p);
                let align = ppr.and_then(|pr| attr(pr, "algn")).map(|v| match v {
                    "ctr" | "center" => TextAlign::Center,
                    "r" | "right" => TextAlign::Right,
                    _ => TextAlign::Left,
                });
                let mut runs = Vec::new();
                for r in elements(p).filter(|n| n.tag_name().name() == "r") {
                    let rpr = child(r, "rPr");
                    let bold = rpr.and_then(|p| attr_bool(p, "b")).unwrap_or(false);
                    let italic = rpr.and_then(|p| attr_bool(p, "i")).unwrap_or(false);
                    let font_size = rpr
                        .and_then(|p| attr_i64(p, "sz"))
                        .map(|sz| sz as u32)
                        .unwrap_or(2100);
                    let color = rpr.and_then(|p| colors.in_parent(p, None)).map(|c| c.rgb);
                    let font = rpr
                        .and_then(|p| child(p, "ea").or_else(|| child(p, "latin")))
                        .and_then(|f| attr(f, "typeface"))
                        .map(str::to_string);
                    let mut text = String::new();
                    for t in elements(r).filter(|n| n.tag_name().name() == "t") {
                        text.push_str(t.text().unwrap_or(""));
                    }
                    if !text.is_empty() {
                        runs.push(Run {
                            text,
                            style: RunStyle {
                                font_size: Some(font_size),
                                bold: Some(bold),
                                italic: Some(italic),
                                color,
                                font,
                                ..Default::default()
                            },
                        });
                    }
                }
                if !runs.is_empty() {
                    paragraphs.push(Paragraph {
                        runs,
                        align,
                        ..Default::default()
                    });
                }
            }
        }

        if paragraphs.is_empty() {
            if txbx.is_some() || tx_body.is_some() {
                paragraphs.push(Paragraph::default());
            } else {
                return None;
            }
        }

        let anchor = match body_pr.and_then(|b| attr(b, "anchor")) {
            Some("ctr") | Some("center") => VerticalAnchor::Middle,
            Some("b") | Some("bottom") => VerticalAnchor::Bottom,
            _ => VerticalAnchor::Top,
        };
        let insets = Insets {
            left: body_pr.and_then(|b| crate::xml::attr_i64(b, "lIns")).unwrap_or(91440),
            top: body_pr.and_then(|b| crate::xml::attr_i64(b, "tIns")).unwrap_or(45720),
            right: body_pr.and_then(|b| crate::xml::attr_i64(b, "rIns")).unwrap_or(91440),
            bottom: body_pr.and_then(|b| crate::xml::attr_i64(b, "bIns")).unwrap_or(45720),
        };
        let wrap = body_pr.and_then(|b| attr(b, "wrap")).is_none_or(|w| w != "none");
        let flow = flow_blocks.map(|blocks| std::sync::Arc::new(ibis_doc_model::FlowText { blocks, read_as: paragraphs.clone() }));
        let mut body = TextBody {
            flow,
            paragraphs,
            style: TextStyle::default(),
            insets,
            anchor,
            wrap,
            clip: true,
            word_lines: true,
            ..Default::default()
        };
        // The direction of the text (`vert`), its turn, upright and columns, as a presentation's body has them.
        if let Some(pr) = body_pr {
            if let Some(vert) = attr(pr, "vert") {
                let kind = ibis_doc_model::VerticalKind::parse(vert);
                body.vertical = kind.is_some();
                body.vertical_kind = kind.unwrap_or_default();
                body.sideways = match vert {
                    "vert" => 5_400_000,
                    "vert270" => 16_200_000,
                    _ => 0,
                };
            }
            if let Some(rot) = crate::xml::attr_i64(pr, "rot") {
                body.rotation = (rot as i32).rem_euclid(21_600_000);
            }
            if let Some(upright) = attr(pr, "upright") {
                body.upright = upright == "1" || upright == "true";
            }
            if child(pr, "spAutoFit").is_some() {
                body.autofit = ibis_doc_model::TextAutofit::ResizeShape;
            }
            // The text's warp (`a:prstTxWarp`, the 変形 of WordArt), as a presentation's body has it.
            if let Some(warp) = child(pr, "prstTxWarp") {
                if let Some(prst) = attr(warp, "prst").filter(|p| *p != "textNoShape") {
                    body.warp = Some(prst.to_string());
                    body.warp_adjust = child(warp, "avLst")
                        .into_iter()
                        .flat_map(|l| children(l, "gd"))
                        .filter_map(|g| Some((attr(g, "name")?.to_string(), attr(g, "fmla")?.strip_prefix("val ")?.trim().parse::<i64>().ok()?)))
                        .collect();
                }
            }
            if let Some(cols) = crate::xml::attr_i64(pr, "numCol") {
                body.columns = (cols as u32).clamp(1, 16);
            }
            if let Some(spc) = crate::xml::attr_i64(pr, "spcCol") {
                body.column_spacing = spc.max(0);
            }
        }
        Some(body)
    }

    /// A text box's content (`w:txbxContent`) read as the body's blocks are (#402: its pictures, objects and tables as the body has them), for the layout to set
    /// as it sets the body. The file is saved from the box's paragraphs (`txbx_paragraphs`) still: nothing of these blocks is looked for in the file to save.
    fn text_box_blocks(&mut self, container: Node, rels: &Rels) -> Vec<Block> {
        let mut blocks = Vec::new();
        self.in_text_box = true;
        // The change that put in or took away the shape is the shape's, not its text's: Word shows the text as it was (K0411).
        let of_the_shape = self.revision.take();
        std::mem::swap(&mut self.last_id, &mut self.box_id);
        self.blocks(container, &[], rels, None, &mut blocks);
        self.revision = of_the_shape;
        std::mem::swap(&mut self.last_id, &mut self.box_id);
        self.in_text_box = false;
        self.sources.tables.retain(|id, _| *id < BOX_ID_BASE);
        self.sources.paragraphs.retain(|id, _| *id < BOX_ID_BASE);
        blocks
    }

    fn table(&mut self, tbl: Node, path: &[u32], rels: &Rels) -> Option<FlowTable> {
        let id = self.new_id();
        self.sources.tables.insert(id, TableSource { part: self.part.clone(), path: path.to_vec() });
        let tbl_pr = child(tbl, "tblPr");
        // No style of its own: Word uses its built-in margins (108 twips), not
        // the default table style's (measured on the coverage tests, whose
        // default style sets them to 0).
        let style_id = tbl_pr.and_then(|p| wval(p, "tblStyle")).map(str::to_string);
        // Table properties: the style's, then the table's own.
        let mut chain: Vec<Node> = style_id.as_deref().map(|id| self.chain_nodes(id)).unwrap_or_default().into_iter().filter_map(|s| child(s, "tblPr")).collect();
        chain.extend(tbl_pr);
        // The cell margins at the sides (Word 365's PDFs of 17 shapes of styles.xml, `tasks/doc/requests/2026-11-16-227-table-margin-result.md`): the table style that is
        // in effect is the one the table names, or else the default one (`w:default="1"`); the 108 twips are the built-in 標準の表 (Normal Table) that every style based
        // on it has (the margins its own `tblCellMar` says, 0 included, are not read: the file with 0 in it measured 5.4 pt); a style that is not based on it has none
        // unless it says so (a named style with no `tblCellMar` and no Normal Table below it: 0, though the file has a default table style with 108); a file with no
        // default table style (it has styles, but no table style or only ones that are not the default) has none either, nor has a file with no styles at all. The table's own `tblCellMar` and a cell's `tcMar` come
        // after (0 is a margin).
        // (A style the file does not define, as the TableGrid of a table inserted into a file that lacks it, is no style: the default one is in effect.)
        let effective_style = style_id.clone().filter(|id| !self.chain_nodes(id).is_empty()).or_else(|| self.styles.default_table.clone());
        let in_effect: Vec<Node> = effective_style.as_deref().map(|id| self.chain_nodes(id)).unwrap_or_default();
        let mut borders: [Option<Option<FlowBorder>>; 6] = Default::default(); // top right bottom left insideH insideV
        let default_id = self.styles.default_table.as_deref();
        let is_normal = |s: &Node| wval(*s, "name") == Some("Normal Table") || (default_id.is_some() && wattr(*s, "styleId") == default_id);
        let normal_table: Vec<Node> = in_effect.iter().copied().filter(|s| is_normal(s)).filter_map(|s| child(s, "tblPr")).collect();
        // (A file with no styles.xml, or none that is a default table style: not 108 (0.48 pt, below). Windows Word's XPS of one-factor tests (`tasks/doc/requests/2026-11-18-227-margin-s1-result.md`):
        // styles.xml absent or empty, settings, docGrid, tblPr, the cell's content, pgMar and cols change nothing: the margin is 108 only where a `w:default="1"` table style is in the
        // file. The earlier 108 for a file without styles followed a misreading of the probe's PDF.)
        // Without the Normal Table the sides are not 0 but 0.48 pt each (Windows Word's PDFs, K0145: a cell's text starts 0.48 pt from the middle of its left
        // border and ends 0.48 pt from the right edge, with borders of none, 0.5, 1.5, 3 and 6 pt (a thicker border's half is more and wins, see the layout), text of
        // 8, 14 and 28 pt in 游明朝, ＭＳ 明朝 and Arial, left and right aligned, compatibility modes none, 12, 14 and 15, in the body and in a header; a `tblCellMar` or `tcMar` of 0 takes it away). A default of Word's; where the value
        // comes from (4 pixels of 600 dpi, 10 twips rounded?) is not found. The XPS that gave 0 earlier did not part 0.48 pt from 0.
        let mut margins = if in_effect.iter().any(|s| is_normal(s)) { [0i64, 108 * EMU_PER_TWIP, 0, 108 * EMU_PER_TWIP] } else { [0, NO_TABLE_STYLE_SIDE_MARGIN, 0, NO_TABLE_STYLE_SIDE_MARGIN] };
        let mut indent = 0;
        // Whether a `tblInd` is said (the table's, its style's or the default table style's): where none is, Word puts the table's edge at the margin
        // in every mode, not its first cell's text (Word's PDFs, K0145: no styles, compatibility modes none, 12, 14 and 15: the text 0.48 pt in from the
        // margin; with `tblInd` 0 it is at the margin before mode 15, 0.48 pt in at 15). A table under the Normal Table is at its first cell's text before mode 15 whether
        // one is said or not (K0192 Phase H7 H7-8; Windows Word's PDFs of 60 tables, 2026-12-15, with the `tblInd` of the Normal Table and without it, modes none, 12, 14 and 15).
        let mut indent_said = in_effect.iter().any(is_normal) || in_effect.iter().filter_map(|s| child(*s, "tblPr")).any(|pr| child(pr, "tblInd").is_some());
        let mut align = FlowAlign::Left;
        let mut cell_spacing = None;
        let mut bidi_visual = false;
        for pr in &chain {
            if let Some(b) = toggle(*pr, "bidiVisual") {
                bidi_visual = b;
            }
            if let Some(b) = child(*pr, "tblBorders") {
                for (of_table, said) in borders.iter_mut().zip(border_set(b, Some(self.theme))) {
                    *of_table = said.or(*of_table);
                }
            }
            if let Some(m) = child(*pr, "tblCellMar")
                && !normal_table.contains(pr)
            {
                cell_margins(m, &mut margins);
            }
            if let Some(sp) = child(*pr, "tblCellSpacing") {
                if wattr(sp, "type") == Some("nil") {
                    cell_spacing = None;
                } else if let Some(w) = twips(sp, "w") {
                    cell_spacing = Some(w);
                }
            }
            if let Some(ind) = child(*pr, "tblInd").and_then(|i| twips(i, "w")) {
                indent = ind;
                indent_said = true;
            }
            if let Some(jc) = wval(*pr, "jc") {
                align = match jc {
                    "center" => FlowAlign::Center,
                    "right" | "end" => FlowAlign::Right,
                    _ => FlowAlign::Left,
                };
            }
        }
        let row_nodes: Vec<Node> = children(tbl, "tr").collect();
        if row_nodes.len() > ibis_doc_model::MAX_TABLE_ROWS {
            self.set_limit_error(format!("表の行数が多すぎます（{} 行まで）", ibis_doc_model::MAX_TABLE_ROWS));
            return None;
        }
        // Word enforces `<w:tblPrChange><w:tblPr><w:tblLayout w:type="fixed"/>` when paired with at least one
        // `<w:trPrChange>` or `<w:tcPrChange>` in the table's direct rows/cells (Word 365 `wd11..wd14`, #400 Wave 3 W3-D).
        let has_row_or_cell_prop_change = row_nodes.iter().any(|tr| {
            child(*tr, "trPr").is_some_and(|p| child(p, "trPrChange").is_some())
                || table_cells(*tr).into_iter().any(|tc| child(tc, "tcPr").is_some_and(|p| child(p, "tcPrChange").is_some()))
        });
        // A fixed table in percent of the text's width (`fixed_percent` below): its cells' widths in percent are shares of it, laid out in proportion.
        let fixed_in_percent = chain.iter().rev().find_map(|pr| child(*pr, "tblLayout")).is_some_and(|l| wattr(l, "type") == Some("fixed"))
            && matches!(chain.iter().rev().find_map(|pr| child(*pr, "tblW")).map(preferred_width), Some(PreferredWidth::Percent(p)) if p > 0);
        let (mut columns, grid_given) = grid_columns(tbl, tbl_pr, &row_nodes, fixed_in_percent);
        // The style's conditional formatting (w:tblStylePr): which parts
        // of the table each cell is in, by the table's options (w:tblLook;
        // Word's new tables' 04A0 without it) and the bands' sizes.
        let style_nodes: Vec<Node> = style_id.as_deref().map(|id| self.chain_nodes(id)).unwrap_or_default();
        let look = table_look(tbl_pr.and_then(|p| child(p, "tblLook")));
        let band = |name: &str| chain.iter().rev().find_map(|pr| wval(*pr, name)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1);
        let (row_band, col_band) = (band("tblStyleRowBandSize"), band("tblStyleColBandSize"));
        let defines = |region: ibis_doc_model::TableRegion| style_nodes.iter().any(|st| children(*st, "tblStylePr").any(|c| wattr(c, "type").and_then(ibis_doc_model::TableRegion::from_name) == Some(region)));
        let bands = ibis_doc_model::TableLook {
            first_row: look.first_row && defines(ibis_doc_model::TableRegion::FirstRow),
            last_row: look.last_row && defines(ibis_doc_model::TableRegion::LastRow),
            first_column: look.first_column && defines(ibis_doc_model::TableRegion::FirstCol),
            last_column: look.last_column && defines(ibis_doc_model::TableRegion::LastCol),
            ..look
        };
        let row_count = row_nodes.len();
        let column_count = columns.len();
        // The cell properties of the style's parts. (Not of a `wholeTable` part: Word takes neither borders nor margins nor the alignment from it, 2026-12-15.)
        let conditional_tc = |regions: &[ibis_doc_model::TableRegion]| -> Vec<Node> {
            let mut out = Vec::new();
            for region in regions.iter().filter(|r| **r != ibis_doc_model::TableRegion::WholeTable) {
                for style in &style_nodes {
                    for c in children(*style, "tblStylePr") {
                        if wattr(c, "type").and_then(ibis_doc_model::TableRegion::from_name) == Some(*region)
                            && let Some(tc) = child(c, "tcPr")
                        {
                            out.push(tc);
                        }
                    }
                }
            }
            out
        };
        let mut rows = Vec::new();
        let mut preferred: Vec<Vec<PreferredWidth>> = Vec::new();
        let mut row_grid_before: Vec<usize> = Vec::new();
        // Each cell's columns, the parts of the table it is in and its own properties.
        let mut cell_parts: Vec<Vec<(std::ops::Range<usize>, Vec<ibis_doc_model::TableRegion>, Option<Node>)>> = Vec::new();
        let mut shifted = false;
        // Cache `tbl` direct element-child indices so `tc_path` below is O(1) instead of O(rows^2) (K0192 / S7).
        let tbl_child_index: HashMap<roxmltree::NodeId, u32> = elements(tbl).enumerate().map(|(i, c)| (c.id(), i as u32)).collect();
        for (row_index, tr) in row_nodes.into_iter().enumerate() {
            if self.limit_error.is_some() {
                return None;
            }
            // (As in `blocks`: the rows after this are left unread when the room is what the later stages need.)
            if row_index > 0 && ibis_ooxml::memory_guard::stop_reading() {
                break;
            }
            let row_id = self.new_id();
            let tr_pr = child(tr, "trPr");
            let grid_before = column_number(tr_pr, "gridBefore").unwrap_or(0);
            let grid_after = column_number(tr_pr, "gridAfter").unwrap_or(0);
            let mut grid_at = grid_before as usize;
            row_grid_before.push(grid_at);
            preferred.push(Vec::new());
            cell_parts.push(Vec::new());
            shifted |= tr_pr.is_some_and(|p| child(p, "gridBefore").is_some() || child(p, "gridAfter").is_some());
            let height = tr_pr.and_then(|p| child(p, "trHeight")).map_or(RowHeight::Auto, |h| {
                let v = twips(h, "val").unwrap_or(0);
                match wattr(h, "hRule") {
                    Some("exact") => RowHeight::Exact(v),
                    Some("auto") => RowHeight::Auto,
                    _ => RowHeight::AtLeast(v),
                }
            });
            let header = tr_pr.and_then(|p| toggle(p, "tblHeader")).unwrap_or(false);
            let cant_split = tr_pr.and_then(|p| toggle(p, "cantSplit")).unwrap_or(false);
            let cell_nodes = table_cells(tr);
            let mut cells = Vec::new();
            for tc in cell_nodes {
                if self.limit_error.is_some() {
                    return None;
                }
                self.table_cells += 1;
                if self.table_cells > ibis_doc_model::MAX_TABLE_CELLS {
                    self.set_limit_error(format!("表のセル総数が多すぎます（{} セルまで）", ibis_doc_model::MAX_TABLE_CELLS));
                    return None;
                }
                let tc_pr = child(tc, "tcPr");
                let span = column_number(tc_pr, "gridSpan").unwrap_or(1).max(1);
                // Only a style with conditional formatting puts its cells
                // in parts.
                let regions = if !style_nodes.iter().any(|st| children(*st, "tblStylePr").next().is_some()) {
                    Vec::new()
                } else {
                    // A cell spanning to the last column is in it.
                    let last = (grid_at + span as usize).min(column_count).max(1) - 1;
                    let mut r = ibis_doc_model::TableRegion::of_cell(row_index, grid_at, row_count, column_count, look, bands, row_band, col_band);
                    if last != grid_at && look.last_column && last + 1 == column_count && !r.contains(&ibis_doc_model::TableRegion::LastCol) {
                        r = ibis_doc_model::TableRegion::of_cell(row_index, last, row_count, column_count, look, bands, row_band, col_band);
                    }
                    r
                };
                if let Some(parts) = cell_parts.last_mut() {
                    parts.push((grid_at..grid_at + span as usize, regions, tc_pr));
                }
                grid_at += span as usize;
                let merge = match tc_pr.and_then(|p| child(p, "vMerge")) {
                    Some(m) if wattr(m, "val") == Some("restart") => VerticalMerge::Start,
                    Some(_) => VerticalMerge::Continue,
                    None => VerticalMerge::None,
                };
                // The cell's own borders (the style's parts' go under them, and the table's at its edges are resolved with them, below).
                let mut own_borders: [Option<Option<FlowBorder>>; 4] = [None; 4];
                if let Some(b) = tc_pr.and_then(|p| child(p, "tcBorders")) {
                    for (own, said) in own_borders.iter_mut().zip(border_set(b, Some(self.theme))) {
                        *own = said;
                    }
                }
                if let Some(row) = preferred.last_mut() {
                    row.push(tc_pr.and_then(|p| child(p, "tcW")).map_or(PreferredWidth::Auto, preferred_width));
                }
                let cell_id = self.new_id();
                let shd_node = tc_pr.and_then(|p| child(p, "shd"));
                let shading = shd_node.and_then(|s| shading(s, self.theme));
                let (shading_fill, shading_pattern, shading_color) = shd_node.and_then(|s| {
                    let (f, p, c) = shading_detail(s, self.theme);
                    p.map(|pat| (f, Some(pat), c))
                }).unwrap_or((None, None, None));
                let diagonal = |name: &str| tc_pr.and_then(|p| child(p, "tcBorders")).and_then(|b| child(b, name)).and_then(|e| border(e, Some(self.theme)));
                let diagonals = [diagonal("tl2br"), diagonal("tr2bl")];
                let mut blocks = Vec::new();
                let mut tc_path = path.to_vec();
                if let Some(&tr_idx) = tbl_child_index.get(&tr.id()) {
                    tc_path.push(tr_idx);
                    tc_path.extend(relative_path(tc, tr));
                } else {
                    tc_path.extend(relative_path(tc, tbl));
                }
                self.blocks(tc, &tc_path, rels, style_id.as_deref(), &mut blocks);
                if self.limit_error.is_some() {
                    return None;
                }
                cells.push(FlowCell { id: cell_id, own_borders, span, merge, blocks, borders: [None; 4], shading, shading_fill, shading_pattern, shading_color, anchor: CellAnchor::Top, margins, diagonals, style_fill: None, direction: tc_pr.and_then(|p| wval(p, "textDirection")).map_or_default(ibis_doc_model::CellDirection::from_name), no_wrap: tc_pr.and_then(|p| toggle(p, "noWrap")).unwrap_or(false), hide_mark: tc_pr.and_then(|p| toggle(p, "hideMark")).unwrap_or(false), revision: tc_pr.and_then(|p| tracked_revision(p, "cellDel", "cellIns")) });
            }
            // A row inserted or deleted as a tracked change (`w:trPr/w:ins`, `w:trPr/w:del`, #393).
            let revision = tr_pr.and_then(|p| tracked_revision(p, "del", "ins"));
            rows.push(FlowRow { id: row_id, height, header, cant_split, grid_before, grid_after, cells, revision, ..FlowRow::default() });
        }
        // The cells' margins and vertical alignment: the cell's own, over the style's parts', over the style's own `w:tcPr`, over the table's (K0192 Phase H7 H7-6). The margins of a part
        // that has any cell of the row are the whole row's, also those of a column's part, and below compatibility mode 15 its alignment too (Windows Word's PDFs of 72 tables,
        // 2026-12-16: a `left` of the last column's part, or of the even columns', moves the text of every cell). Word takes no `w:textDirection` from a style.
        let by_rows = !self.sources.table_indent_to_edge;
        let of_style: Vec<Node> = style_nodes.iter().filter_map(|s| child(*s, "tcPr")).collect();
        for (row, parts) in rows.iter_mut().zip(&cell_parts) {
            // Cell by cell, a later one's over an earlier one's: the first column's part gives way to the last column's, and a first cell's to the cells after it, the larger or not.
            let of_row: Vec<Node> = parts.iter().enumerate().filter(|(c, (_, regions, _))| *c == 0 || parts[c - 1].1 != *regions).flat_map(|(_, (_, regions, _))| conditional_tc(regions)).collect();
            for (cell, (_, regions, own)) in row.cells.iter_mut().zip(parts) {
                for m in of_style.iter().chain(&of_row).chain(own).filter_map(|tc| child(*tc, "tcMar")) {
                    cell_margins(m, &mut cell.margins);
                }
                let of_cell = if by_rows { Vec::new() } else { conditional_tc(regions) };
                let said = of_style.iter().chain(if by_rows { &of_row } else { &of_cell }).chain(own).filter_map(|tc| wval(*tc, "vAlign")).last();
                cell.anchor = match said {
                    Some("center") => CellAnchor::Center,
                    Some("bottom") => CellAnchor::Bottom,
                    _ => CellAnchor::Top,
                };
            }
        }
        // The borders of the style's parts, under the cells' own: a part's `top`, `bottom` and sides are round it, its `insideH` and `insideV` between its cells
        // (`TableRegion::outer_sides`), and `nil` there takes the table's line away (K0192 Phase H7 H7-5). Word does not draw the `insideV` of a band of columns.
        let mut part_borders: HashMap<ibis_doc_model::TableRegion, [Option<Option<FlowBorder>>; 6]> = HashMap::new();
        for (r, (row, parts)) in rows.iter_mut().zip(&cell_parts).enumerate() {
            for (cell, (cols, regions, _)) in row.cells.iter_mut().zip(parts) {
                let mut of_parts: [Option<Option<FlowBorder>>; 4] = [None; 4];
                for &region in regions {
                    let [top, end, bottom, start, inside_h, inside_v] = *part_borders.entry(region).or_insert_with(|| {
                        let mut set = [None; 6];
                        for b in conditional_tc(&[region]).into_iter().filter_map(|tc| child(tc, "tcBorders")) {
                            for (of_part, said) in set.iter_mut().zip(border_set(b, Some(self.theme))) {
                                *of_part = said.or(*of_part);
                            }
                        }
                        set
                    });
                    let inside_v = inside_v.filter(|_| !matches!(region, ibis_doc_model::TableRegion::Band1Vert | ibis_doc_model::TableRegion::Band2Vert));
                    let outer = region.outer_sides(r, cols.clone(), row_count, column_count, bands, row_band, col_band);
                    for (i, (round, inside)) in [(top, inside_h), (end, inside_v), (bottom, inside_h), (start, inside_v)].into_iter().enumerate() {
                        of_parts[i] = if outer[i] { round } else { inside }.or(of_parts[i]);
                    }
                }
                for (own, of_part) in cell.own_borders.iter_mut().zip(of_parts) {
                    *own = own.or(of_part);
                }
            }
        }
        // The model's indent is to the table's left edge, as Word 2013 and
        // later read `w:tblInd`; before, it is to the first cell's text.
        // (A table in a cell stays at the cell's text in every mode: Word's XPS of nested tables, GitHub issue #178.)
        let nested = tbl.parent().is_some_and(|p| p.tag_name().name() == "tc");
        // (The text is no nearer to the edge than the half of the cell's border: a table of no margin has its edge that much out of the text's, Windows Word's PDFs, 2026-12-15.)
        let text_inset = |c: &FlowCell| ibis_doc_model::table_text_inset(c.margins[3], c.own_borders[3].or(borders[3]).flatten(), cell_spacing);
        let indent = if self.sources.table_indent_to_edge || nested || !indent_said { indent } else { indent - rows.first().and_then(|r: &FlowRow| r.cells.first()).map_or(0, text_inset) };
        // 自動調整 (unless fixed): from the content and preferred widths
        // when the grid does not say the widths.
        let fixed_direct = chain.iter().rev().find_map(|pr| child(*pr, "tblLayout")).is_some_and(|l| wattr(l, "type") == Some("fixed"));
        let fixed_from_change = has_row_or_cell_prop_change
            && tbl_pr
                .and_then(|pr| child(pr, "tblPrChange"))
                .and_then(|chg| child(chg, "tblPr"))
                .and_then(|old| child(old, "tblLayout"))
                .is_some_and(|l| wattr(l, "type") == Some("fixed"));
        let fixed = fixed_direct || fixed_from_change;
        let width = chain.iter().rev().find_map(|pr| child(*pr, "tblW")).map_or(PreferredWidth::Auto, preferred_width);
        // Always fitted, but a grid that agrees with the cells' widths is kept while the content fits it (`AutoFit::grid_trusted`): Word writes the widths it laid out into the grid.
        // In a tracked-changes redline table (`w:tblGridChange`), `<w:tblGrid>` holds the union of
        // old and new columns while `<w:tblW>` retains the single-version width (`w < sum(grid)`):
        // Word keeps the combined `<w:tblGrid>` column widths rather than crushing them down to
        // `<w:tblW>` (`aeb0ace263`, `2319b00645`, `25897f5751`, `1edf67e1e5`, `ee7b597379`).
        let has_tbl_grid_change = child(tbl, "tblGrid").and_then(|g| child(g, "tblGridChange")).is_some();
        let grid_sum: i64 = columns.iter().sum();
        // Only treat `<w:tblGrid>` as a redline-expanded union grid when at least one row's explicit
        // `w:tcW` cells actually exceed `<w:tblW>` (`25897f5751`, `ee7b597379`, `aeb0ace263`): when
        // every row's `w:tcW` fits within `<w:tblW>` (e.g. W6C-4b `wd06`/`wd09`/`wd10` where a
        // `gridSpan` cell's `tcW` is narrower than its stale `gridCol`s), Word lays out by `tcW`.
        let has_row_tcw_exceeding = |w: i64| {
            preferred.iter().any(|row| {
                row.iter().filter_map(|cw| match cw { PreferredWidth::Fixed(v) => Some(*v), _ => None }).sum::<i64>()
                    > w + 20 * EMU_PER_TWIP
            })
        };
        let redline_expanded_grid = has_tbl_grid_change
            && !fixed
            && match width {
                PreferredWidth::Fixed(w) => w > 0 && grid_sum > w + 20 * EMU_PER_TWIP && has_row_tcw_exceeding(w),
                PreferredWidth::Auto => grid_sum > 0 && has_row_tcw_exceeding(grid_sum),
                PreferredWidth::Percent(_) | PreferredWidth::Nil => false,
            };
        let grid_trusted = redline_expanded_grid || !fits_content(&columns, width, &rows, &preferred);
        // 固定 (`w:tblLayout` fixed, GitHub issue #178, Word's PDFs): a cell's width (`w:tcW` in twips) that disagrees with the grid is the column's, and the
        // table's width (`w:tblW`) stretches or shrinks the columns in proportion; in percent it is of the text's width, which the layout knows.
        let mut fixed_percent = None;
        let mut fixed_scale: Option<FixedTableScale> = None;
        if fixed {
            let orig_grid = columns.clone();
            // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
            let mut from_cells: Vec<Option<i64>> = vec![None; columns.len()];
            // The cells of one column first, then a cell spanning columns no cell of one column gave (its width shared by the grid's).
            // Incomplete rows (`sum(gridSpan) != columns.len()`, e.g. a heading row spanning fewer grid columns than the table) still contribute
            // their explicit `w:tcW` starting at `w:gridBefore`, with spans clamped to `columns.len()` (K0192 Phase B, Word 365 `ctp02`, & G-D2).
            for spanning in [false, true] {
                for ((row, widths), &before) in rows.iter().zip(&preferred).zip(&row_grid_before) {
                    let mut at = before;
                    for (cell, w) in row.cells.iter().zip(widths) {
                        if at >= columns.len() {
                            break;
                        }
                        let span = (cell.span.max(1) as usize).min(columns.len() - at);
                        if let PreferredWidth::Fixed(w) = *w
                            && w > 0
                        {
                            if !spanning && span == 1 && from_cells[at].is_none() {
                                from_cells[at] = Some(w);
                            } else if spanning && span > 1 && from_cells[at..at + span].iter().all(Option::is_none) {
                                let grid: i64 = columns[at..at + span].iter().sum();
                                for c in at..at + span {
                                    from_cells[c] = Some(if grid > 0 { (w as f64 * columns[c] as f64 / grid as f64).round() as i64 } else { w / span as i64 });
                                }
                            }
                        }
                        at += span;
                    }
                }
            }
            for (c, w) in columns.iter_mut().zip(from_cells) {
                if let Some(w) = w {
                    *c = w;
                }
            }
            // Word's 22-inch table right-edge cap (31,680 twips = 20,116,800 EMU; K0192 Phase H2-4, D6, Word 365 `h2_11a`/`h2_11b`):
            // when `tblLayout="fixed"` and `tblW` is auto/nil, cell `tcW` widths cannot push `tblInd.max(0) + sum(columns)` past 22 in.
            // Overflowing trailing columns clamp to remaining budget (or the original `tblGrid` width when `tblGrid` already fits within 22 in),
            // preserving a minimum of 26 twips per column. Tables <= 31,680 twips (`h2_11b`) are untouched.
            const MAX_TABLE_WIDTH_EMU: i64 = 31_680 * 635;
            const MIN_COL_EMU: i64 = 26 * 635;
            if matches!(width, PreferredWidth::Auto | PreferredWidth::Nil) && !columns.is_empty() {
                let eff_indent = indent.max(0);
                let total_emu: i64 = columns.iter().fold(0i64, |acc, &w| acc.saturating_add(w.max(0)));
                if eff_indent.saturating_add(total_emu) > MAX_TABLE_WIDTH_EMU {
                    let n = columns.len();
                    let grid_fits = grid_given
                        && orig_grid.len() == n
                        && eff_indent.saturating_add(orig_grid.iter().fold(0i64, |acc, &w| acc.saturating_add(w.max(0)))) <= MAX_TABLE_WIDTH_EMU;
                    let min_total = (n as i64).saturating_mul(MIN_COL_EMU);
                    let mut remaining = MAX_TABLE_WIDTH_EMU.saturating_sub(eff_indent).max(min_total);
                    for i in 0..n {
                        let reserve = ((n - 1 - i) as i64).saturating_mul(MIN_COL_EMU);
                        let avail = remaining.saturating_sub(reserve).max(MIN_COL_EMU);
                        let cur = columns[i].max(MIN_COL_EMU);
                        let taken = if cur <= avail {
                            cur
                        } else if grid_fits {
                            orig_grid[i].clamp(MIN_COL_EMU, avail)
                        } else {
                            avail
                        };
                        columns[i] = taken;
                        remaining = remaining.saturating_sub(taken);
                    }
                }
            }
            match width {
                PreferredWidth::Fixed(goal) => {
                    let sum: i64 = columns.iter().sum();
                    if sum > 0 && sum < goal {
                        // Widened: the columns in proportion to their widths (Word's XPS: tcW 2000 and 1000 in a tblW of 6000 are 4000 and 2000).
                        let ratio = goal as f64 / sum as f64;
                        for c in &mut columns {
                            *c = (*c as f64 * ratio).round() as i64;
                        }
                        fixed_scale = Some(FixedTableScale::Proportional(ratio));
                    } else if sum > goal {
                        // Cut: the cell margins stay, and what is inside them is cut in proportion (tblW 2000 over tcW 2000 and 1000 with margins
                        // of 108 each side: contents 1784 and 784 share 2000 less all the margins, 1305 and 695 twips; Word's 1303 and 696).
                        // limit-ok: sized by what is already in memory (a length of something read, not a number the file declares)
                        let mut margin = vec![0i64; columns.len()];
                        if row_grid_before.first() == Some(&0)
                            && let Some(row) = rows.first().filter(|r| r.cells.iter().map(|c| c.span.max(1) as usize).sum::<usize>() == columns.len())
                        {
                            let mut at = 0usize;
                            for cell in &row.cells {
                                let span = cell.span.max(1) as usize;
                                margin[at] = margin[at].max(cell.margins[3]);
                                margin[at + span - 1] += cell.margins[1];
                                at += span;
                            }
                        }
                        let margins: i64 = margin.iter().sum();
                        let contents: i64 = columns.iter().zip(&margin).map(|(c, m)| (c - m).max(0)).sum();
                        if goal > margins && contents > 0 {
                            let k = (goal - margins) as f64 / contents as f64;
                            for (c, m) in columns.iter_mut().zip(&margin) {
                                *c = m + ((*c - m).max(0) as f64 * k).round() as i64;
                            }
                            fixed_scale = Some(FixedTableScale::MarginCut(k));
                        } else if sum > 0 {
                            let ratio = goal as f64 / sum as f64;
                            for c in &mut columns {
                                *c = (*c as f64 * ratio).round() as i64;
                            }
                            fixed_scale = Some(FixedTableScale::Proportional(ratio));
                        }
                    }
                }
                PreferredWidth::Percent(p) => fixed_percent = Some(p),
                _ => {}
            }
        }
        if let Some(scale) = fixed_scale {
            self.table_fixed_scales.insert(id, scale);
        }
        let autofit = (!fixed && !shifted).then(|| AutoFit { width, cells: preferred, grid_trusted, grid_given });
        // The style's parts (its cells' fills, their paragraphs'
        // formatting) are found from the options (FlowTable::apply_style).
        let style = style_id.map(|id| ibis_doc_model::TableStyleRef { id, row_band: row_band as u32, col_band: col_band as u32 });
        // 浮動の表 (w:tblpPr). Word 365 (issue #400 G4 P01): omitted horzAnchor defaults to text, omitted vertAnchor defaults to margin.
        let overlap = match tbl_pr.and_then(|p| child(p, "tblOverlap")).and_then(|o| wattr(o, "val")) {
            Some("never") => ibis_doc_model::TableOverlap::Never,
            _ => ibis_doc_model::TableOverlap::Overlap,
        };
        let floating = tbl_pr.and_then(|p| child(p, "tblpPr")).map(|f| {
            let anchor = |name: &str, default: ibis_doc_model::TableAnchor| match wattr(f, name) {
                Some("margin") => ibis_doc_model::TableAnchor::Margin,
                Some("page") => ibis_doc_model::TableAnchor::Page,
                Some("text") => ibis_doc_model::TableAnchor::Text,
                _ => default,
            };
            let spec = |name: &str| match wattr(f, name) {
                Some("left") | Some("top") => Some(ibis_doc_model::TableAlign::Start),
                Some("center") => Some(ibis_doc_model::TableAlign::Center),
                Some("right") | Some("bottom") => Some(ibis_doc_model::TableAlign::End),
                Some("inside") => Some(ibis_doc_model::TableAlign::Inside),
                Some("outside") => Some(ibis_doc_model::TableAlign::Outside),
                Some("inline") => Some(ibis_doc_model::TableAlign::Inline),
                _ => None,
            };
            let tw = |name: &str| twips(f, name).unwrap_or(0);
            ibis_doc_model::TableFloat {
                horz_anchor: anchor("horzAnchor", ibis_doc_model::TableAnchor::Text),
                vert_anchor: anchor("vertAnchor", ibis_doc_model::TableAnchor::Margin),
                x: tw("tblpX"),
                x_align: spec("tblpXSpec"),
                y: tw("tblpY"),
                y_align: spec("tblpYSpec"),
                distance: [tw("leftFromText"), tw("rightFromText"), tw("topFromText"), tw("bottomFromText")],
                overlap,
            }
        });
        let fit_to_page = !fixed && matches!(width, PreferredWidth::Auto | PreferredWidth::Nil);
        let mut table = FlowTable { id, borders, columns, indent, align, rows, autofit, style, look, floating, cell_spacing, bidi_visual, fit_to_page, fixed_percent, format_revision: None, html_origin: None };
        table.apply_style(self.styles);
        table.resolve_borders();
        table.format_revision = self.table_format_revision(tbl, &table, path, rels);
        Some(table)
    }

    /// Merges an immediately following inline `</w:tbl><w:tbl>` into a fixed-layout predecessor table,
    /// propagating the predecessor's `tblW` scale and unifying their column grids (Word 365 `wd01..wd10`, #400 Wave 3 W3-D).
    fn try_merge_adjacent_table(&self, prev: &mut FlowTable, mut next: FlowTable) -> std::result::Result<(), FlowTable> {
        if prev.floating.is_some()
            || next.floating.is_some()
            || prev.autofit.is_some()
            || (!self.table_fixed_scales.contains_key(&prev.id) && next.autofit.is_none())
            || prev.fixed_percent.is_some()
            || next.fixed_percent.is_some()
            || prev.indent != next.indent
            || prev.align != next.align
            || prev.bidi_visual != next.bidi_visual
            || prev.cell_spacing != next.cell_spacing
            || prev.columns.is_empty()
            || next.columns.is_empty()
            || prev.rows.len().saturating_add(next.rows.len()) > ibis_doc_model::MAX_TABLE_ROWS
        {
            return Err(next);
        }
        // Apply `prev`'s fixed-table scale to `next`'s columns when `next` did not apply a `tblW` scale of its own.
        let mut next_cols = next.columns.clone();
        if !self.table_fixed_scales.contains_key(&next.id)
            && let Some(&scale) = self.table_fixed_scales.get(&prev.id)
        {
            match scale {
                FixedTableScale::Proportional(ratio) => {
                    for c in &mut next_cols {
                        *c = (*c as f64 * ratio).round() as i64;
                    }
                }
                FixedTableScale::MarginCut(k) => {
                    // limit-ok: sized by `next_cols.len()`, already bounded by `MAX_TABLE_COLUMNS`
                    let mut margin = vec![0i64; next_cols.len()];
                    if let Some(row) = next.rows.first().filter(|r| r.grid_before == 0 && r.cells.iter().map(|c| c.span.max(1) as usize).sum::<usize>() == next_cols.len()) {
                        let mut at = 0usize;
                        for cell in &row.cells {
                            let span = cell.span.max(1) as usize;
                            margin[at] = margin[at].max(cell.margins[3]);
                            margin[at + span - 1] += cell.margins[1];
                            at += span;
                        }
                    }
                    for (c, m) in next_cols.iter_mut().zip(&margin) {
                        *c = m + ((*c - m).max(0) as f64 * k).round() as i64;
                    }
                }
            }
        }
        let cumulative_edges = |cols: &[i64]| -> Vec<i64> {
            // limit-ok: sized by `cols.len() + 1`, bounded by `MAX_TABLE_COLUMNS`
            let mut edges = Vec::with_capacity(cols.len() + 1);
            let mut acc = 0i64;
            edges.push(0);
            for &w in cols {
                acc = acc.saturating_add(w.max(0));
                edges.push(acc);
            }
            edges
        };
        let e1 = cumulative_edges(&prev.columns);
        let e2 = cumulative_edges(&next_cols);
        let edge_index = |unified: &[i64], x: i64| -> usize {
            let pos = unified.partition_point(|&u| u < x);
            if pos == 0 {
                0
            } else if pos >= unified.len() {
                unified.len() - 1
            } else if (x - unified[pos - 1]).abs() <= (unified[pos] - x).abs() {
                pos - 1
            } else {
                pos
            }
        };
        let build_plan = |snap_emu: i64| -> Option<(Vec<i64>, Vec<(u32, Vec<u32>, u32)>, Vec<(u32, Vec<u32>, u32)>)> {
            let mut all_edges = Vec::with_capacity(e1.len() + e2.len());
            all_edges.extend_from_slice(&e1);
            all_edges.extend_from_slice(&e2);
            all_edges.sort_unstable();
            let mut unified: Vec<i64> = Vec::with_capacity(all_edges.len());
            for x in all_edges {
                if unified.last().is_none_or(|&last| x - last > snap_emu) {
                    unified.push(x);
                }
            }
            if unified.len() < 2 || unified.len() - 1 > ibis_doc_model::MAX_TABLE_COLUMNS as usize {
                return None;
            }
            let new_col_count = unified.len() - 1;
            let plan_rows = |rows: &[FlowRow], orig_edges: &[i64]| -> Option<Vec<(u32, Vec<u32>, u32)>> {
                let orig_cols = orig_edges.len() - 1;
                let mut out_plan = Vec::with_capacity(rows.len());
                for row in rows {
                    let orig_before = (row.grid_before as usize).min(orig_cols);
                    let mut cur_orig = orig_before;
                    let new_before = edge_index(&unified, orig_edges[orig_before]);
                    let mut cur_new = new_before;
                    let mut spans = Vec::with_capacity(row.cells.len());
                    for cell in &row.cells {
                        let orig_span = (cell.span.max(1) as usize).min(orig_cols.saturating_sub(cur_orig));
                        let next_orig = cur_orig + orig_span;
                        let target_new = edge_index(&unified, orig_edges[next_orig]);
                        if target_new <= cur_new || target_new > new_col_count {
                            return None;
                        }
                        spans.push((target_new - cur_new) as u32);
                        cur_orig = next_orig;
                        cur_new = target_new;
                    }
                    let new_after = if row.grid_after > 0 { new_col_count.saturating_sub(cur_new) as u32 } else { 0 };
                    out_plan.push((new_before as u32, spans, new_after));
                }
                Some(out_plan)
            };
            let p1 = plan_rows(&prev.rows, &e1)?;
            let p2 = plan_rows(&next.rows, &e2)?;
            let new_cols: Vec<i64> = unified.windows(2).map(|w| w[1] - w[0]).collect();
            Some((new_cols, p1, p2))
        };
        const SNAP_EMU: i64 = 10 * 635; // 10 twips = 0.5 pt
        let Some((new_cols, p1, p2)) = build_plan(SNAP_EMU).or_else(|| build_plan(0)) else {
            return Err(next);
        };
        for (row, (before, spans, after)) in prev.rows.iter_mut().zip(p1) {
            row.grid_before = before;
            row.grid_after = after;
            for (cell, span) in row.cells.iter_mut().zip(spans) {
                cell.span = span;
            }
        }
        for (row, (before, spans, after)) in next.rows.iter_mut().zip(p2) {
            row.grid_before = before;
            row.grid_after = after;
            for (cell, span) in row.cells.iter_mut().zip(spans) {
                cell.span = span;
            }
        }
        // Row 0 of `next` had no predecessor row in its original table, so break any stray `vMerge="continue"`.
        if let Some(first_next) = next.rows.first_mut() {
            for cell in &mut first_next.cells {
                if cell.merge == VerticalMerge::Continue {
                    cell.merge = VerticalMerge::None;
                }
            }
        }
        prev.columns = new_cols;
        if prev.format_revision.is_none() {
            prev.format_revision = next.format_revision.take();
        }
        prev.rows.extend(next.rows);
        Ok(())
    }

    /// A table's formatting changed as a tracked change (`w:tblPrChange`, `w:tblGridChange`, `w:tblPrExChange`, `w:trPrChange`,
    /// `w:tcPrChange`, #396 S4): the table as it was before, read as a table of the changes' own properties (the properties with no change
    /// where there is none; the cells' contents left out), its rows and cells named as `now`'s so that rejecting puts their formatting back.
    fn table_format_revision(&mut self, tbl: Node, now: &FlowTable, path: &[u32], rels: &Rels) -> Option<ibis_doc_model::TableRevision> {
        /// The change of properties `p` holds.
        fn change_in<'a, 'i>(p: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
            const CHANGES: [&str; 5] = ["tblPrChange", "tblGridChange", "tblPrExChange", "trPrChange", "tcPrChange"];
            elements(p).find(|c| CHANGES.contains(&c.tag_name().name()))
        }
        let rows: Vec<Node> = children(tbl, "tr").collect();
        let mut props: Vec<Node> = child(tbl, "tblPr").into_iter().chain(child(tbl, "tblGrid")).collect();
        for tr in &rows {
            props.extend(child(*tr, "tblPrEx").into_iter().chain(child(*tr, "trPr")));
            props.extend(table_cells(*tr).into_iter().filter_map(|tc| child(tc, "tcPr")));
        }
        let changes: Vec<Node> = props.iter().filter_map(|p| change_in(*p)).collect();
        let first = changes.iter().find(|c| wattr(**c, "author").is_some()).or(changes.first())?;
        let (author, date) = (wattr(*first, "author").unwrap_or_default().to_string(), wattr(*first, "date").unwrap_or_default().to_string());
        let input = tbl.document().input_text();
        // The properties as they were: the change's own copy where there is one, else the properties as they are.
        let before = |p: Option<Node>| -> &str {
            p.map_or("", |p| match change_in(p) {
                Some(c) => elements(c).next().map_or("", |inner| &input[inner.range()]),
                None => &input[p.range()],
            })
        };
        let prefix = tbl.tag_name().namespace().and_then(|uri| tbl.lookup_prefix(uri)).filter(|p| !p.is_empty()).map_or(String::new(), |p| format!("{p}:"));
        let mut xml = format!("<{prefix}body");
        for ns in tbl.namespaces() {
            match ns.name() {
                Some(name) => xml.push_str(&format!(" xmlns:{name}=\"{}\"", ns.uri())),
                None => xml.push_str(&format!(" xmlns=\"{}\"", ns.uri())),
            }
        }
        xml.push_str(&format!("><{prefix}tbl>{}{}", before(child(tbl, "tblPr")), before(child(tbl, "tblGrid"))));
        for tr in &rows {
            xml.push_str(&format!("<{prefix}tr>{}{}", before(child(*tr, "tblPrEx")), before(child(*tr, "trPr"))));
            for tc in table_cells(*tr) {
                xml.push_str(&format!("<{prefix}tc>{}<{prefix}p/></{prefix}tc>", before(child(tc, "tcPr"))));
            }
            xml.push_str(&format!("</{prefix}tr>"));
        }
        xml.push_str(&format!("</{prefix}tbl></{prefix}body>"));
        let doc = parse("tblPrChange", &xml).ok()?;
        let node = doc.root_element().children().find(|n| is_table(*n))?;
        let last = self.last_id;
        let mut was = self.table(node, path, rels);
        // (Read for its formatting only: nothing of it is found in the file to save.)
        self.sources.tables.retain(|id, _| *id <= last);
        self.sources.paragraphs.retain(|id, _| *id <= last);
        let was = was.as_mut()?;
        was.id = now.id;
        for (row, now) in was.rows.iter_mut().zip(&now.rows) {
            row.id = now.id;
            for (cell, now) in row.cells.iter_mut().zip(&now.cells) {
                cell.id = now.id;
            }
        }
        Some(ibis_doc_model::TableRevision { before: Box::new(was.format_snapshot()), author, date })
    }
}

/// A table's style options (`w:tblLook`): its attributes, or the bits of
/// its `w:val` (Word 2007's); Word's new tables' (04A0: the heading row,
/// the first column and the rows' bands) without it.
fn table_look(look: Option<Node>) -> ibis_doc_model::TableLook {
    let bits = look.and_then(|l| wattr(l, "val")).and_then(|v| u32::from_str_radix(v, 16).ok()).unwrap_or(if look.is_some() { 0 } else { 0x04A0 });
    let flag = |name: &str, bit: u32| match look.and_then(|l| wattr(l, name)) {
        Some(v) => matches!(v, "1" | "true" | "on"),
        None => bits & bit != 0,
    };
    ibis_doc_model::TableLook {
        first_row: flag("firstRow", 0x20),
        last_row: flag("lastRow", 0x40),
        first_column: flag("firstColumn", 0x80),
        last_column: flag("lastColumn", 0x100),
        no_hband: flag("noHBand", 0x200),
        no_vband: flag("noVBand", 0x400),
    }
}

/// A preferred width: `w:tblW` or `w:tcW` (`w` in twips, or in fiftieths
/// of a percent, or as `50%`).
fn preferred_width(w: Node) -> PreferredWidth {
    match wattr(w, "type") {
        Some("pct") => {
            let v = wattr(w, "w").unwrap_or("0");
            let fiftieths = match v.strip_suffix('%') {
                Some(p) => p.parse::<f64>().map_or(0, |p| (p * 50.0) as u32),
                None => v.parse::<u32>().unwrap_or(0),
            };
            if fiftieths > 0 { PreferredWidth::Percent(fiftieths) } else { PreferredWidth::Auto }
        }
        Some("nil") => PreferredWidth::Nil,
        Some("auto") => PreferredWidth::Auto,
        _ => twips(w, "w").filter(|&v| v > 0).map_or(PreferredWidth::Auto, PreferredWidth::Fixed),
    }
}

/// Whether an automatically fitted table is laid out from its content
/// rather than its grid: a cell without a width (or in percent), a table
/// width in percent, or widths that disagree with the grid (by more than
/// a point). Word writes the widths it laid out into the grid and the
/// cells alike, so its own files keep their grid.
fn fits_content(columns: &[i64], width: PreferredWidth, rows: &[FlowRow], preferred: &[Vec<PreferredWidth>]) -> bool {
    const POINT: i64 = 20 * EMU_PER_TWIP;
    let grid: i64 = columns.iter().sum();
    let table_fixed = matches!(width, PreferredWidth::Fixed(_));
    match width {
        PreferredWidth::Percent(_) => return true,
        PreferredWidth::Fixed(w) if (w - grid).abs() > POINT => return true,
        _ => {}
    }
    for (row, widths) in rows.iter().zip(preferred) {
        let mut at = 0usize;
        for (cell, w) in row.cells.iter().zip(widths) {
            let span = cell.span as usize;
            let spanned: i64 = columns.iter().skip(at).take(span).sum();
            match *w {
                // When `<w:tblW>` is explicit `dxa` (`620ac96382`), a cell wider than `<w:tblGrid>` still trusts
                // the grid (`w >= spanned - POINT`). When `<w:tblW>` is omitted, `nil`, or `auto` (#400 Wave 2
                // W2-A, Windows Word 365 `wa01`..`wa14`), `<w:tcW>` disagreeing with `<w:tblGrid>` in either
                // direction hands sizing to `AutoFit` so cell widths are respected instead of collapsing to the grid.
                PreferredWidth::Fixed(w) if if table_fixed { w >= spanned - POINT } else { (w - spanned).abs() <= POINT } => {}
                // `nil`: the grid's width.
                PreferredWidth::Nil => {}
                // A cell merged down keeps the width of its start.
                _ if cell.merge == VerticalMerge::Continue => {}
                _ => return true,
            }
            at += span;
        }
    }
    false
}

/// A table's column widths (EMU): its `w:tblGrid`, with the columns it
/// lacks or leaves without a width taken from the cells' widths
/// (`w:tcW`, in twentieths of a point or fiftieths of a percent of the
/// table's `w:tblW`), as Word lays out a table written without a grid (or
/// with a short one) by other programs. A column still without a width
/// gets an equal share of what `w:tblW` leaves, or an inch.
/// `fixed_in_percent`: the table is fixed (`w:tblLayout`) and its width is in percent of the text's, which only the layout knows; the layout stretches the
/// columns to it in proportion (`FlowTable::fixed_percent`), so the cells' widths in percent are taken as shares of the whole, and a column without one
/// gets an equal share of what they leave. The bench's 16e531d5a8 (#400: a grid of two `w:gridCol` without widths, the first column's cells `w:tcW` 1250 pct
/// in a `w:tblW` of 5000 pct): Word for Mac's PDF has the first column a quarter of the 512 pt of text (the second column's text at 183 pt, its left edge
/// at 177.6 = 49.6 + 128), where an equal share made it a half.
fn grid_columns(tbl: Node, tbl_pr: Option<Node>, rows: &[Node], fixed_in_percent: bool) -> (Vec<i64>, bool) {
    let mut columns: Vec<i64> = child(tbl, "tblGrid").into_iter().flat_map(|g| children(g, "gridCol")).map(|c| twips(c, "w").unwrap_or(0)).collect();
    // (In percent, the whole is taken as 5000 twips, a twip a fiftieth of a percent: only the proportions count. Not where a cell gives its width in twips, which has no
    // share of a whole the file does not give: those keep the columns as before.)
    // (Any `w:tcW` under the rows, those of a table inside a cell too: one too many keeps the columns as before.)
    let twips_cell = || rows.iter().flat_map(|tr| tr.descendants()).filter(|n| n.is_element() && n.tag_name().name() == "tcW").any(|w| matches!(wattr(w, "type"), None | Some("dxa")));
    let table_width = if fixed_in_percent && !twips_cell() {
        Some(5000 * EMU_PER_TWIP)
    } else {
        tbl_pr.and_then(|p| child(p, "tblW")).filter(|w| matches!(wattr(*w, "type"), None | Some("dxa"))).and_then(|w| twips(w, "w")).filter(|&w| w > 0)
    };
    let cells = |tr: Node| -> Vec<(u32, Option<i64>)> {
        elements(tr)
            .filter(|n| n.has_tag_name("tc") || n.has_tag_name("sdt"))
            .flat_map(|n| if n.has_tag_name("sdt") { child(n, "sdtContent").map(|c| children(c, "tc").collect::<Vec<_>>()).unwrap_or_default() } else { vec![n] })
            .map(|tc| {
                let pr = child(tc, "tcPr");
                let span = column_number(pr, "gridSpan").unwrap_or(1).max(1);
                let width = pr.and_then(|p| child(p, "tcW")).and_then(|w| match wattr(w, "type") {
                    None | Some("dxa") => twips(w, "w"),
                    Some("pct") => {
                        let v = wattr(w, "w")?;
                        let fraction = match v.strip_suffix('%') {
                            Some(p) => p.parse::<f64>().ok()? / 100.0,
                            None => v.parse::<f64>().ok()? / 5000.0,
                        };
                        table_width.map(|t| (t as f64 * fraction) as i64)
                    }
                    _ => None,
                });
                (span, width.filter(|&w| w > 0))
            })
            .collect()
    };
    let before = |tr: Node| column_number(child(tr, "trPr"), "gridBefore").unwrap_or(0) as usize;
    let (count, most_cells) = rows.iter().map(|&tr| cells(tr)).zip(rows).fold((0, 0), |(count, most), (cells, &tr)| (count.max(before(tr) + cells.iter().map(|c| c.0 as usize).sum::<usize>()), most.max(cells.len())));
    let count = count.min(most_cells.max(ibis_doc_model::MAX_TABLE_COLUMNS as usize));
    if count <= columns.len() && columns.iter().all(|&w| w > 0) {
        return (columns, true);
    }
    columns.resize(columns.len().max(count), 0);
    for &tr in rows {
        let mut at = before(tr);
        for (span, width) in cells(tr) {
            let range = at..(at + span as usize).min(columns.len());
            if let Some(w) = width
                && columns[range.clone()].iter().all(|&c| c == 0)
            {
                let n = range.len().max(1) as i64;
                for c in &mut columns[range.clone()] {
                    *c = w / n;
                }
            }
            at += span as usize;
        }
    }
    let unknown = columns.iter().filter(|&&w| w == 0).count() as i64;
    if unknown > 0 {
        let known: i64 = columns.iter().sum();
        let share = table_width.map(|t| (t - known) / unknown).filter(|&w| w > 0).unwrap_or(ibis_doc_model::EMU_PER_INCH);
        for c in columns.iter_mut().filter(|w| **w == 0) {
            *c = share;
        }
    }
    (columns, false)
}

/// The `w:compatibilityMode` of a settings part (Word 2007's 12 when unset;
/// 15 is Word 2013 and later).
fn compatibility_mode(settings: &str) -> u32 {
    named_compatibility_mode(settings).unwrap_or(12)
}

/// The mode a settings part names (`w:compatSetting` named `compatibilityMode`, ECMA-376 Part 1 17.15.3.4), whatever the order of its attributes: Google Docs writes
/// `w:val` before `w:name`, where reading forward from the name took the next element's value or none, and laid out a mode 15 file as one that names no mode (#400's
/// `d15` and `d17`, K0192).
fn named_compatibility_mode(settings: &str) -> Option<u32> {
    let xml = roxmltree::Document::parse(settings).ok()?;
    xml.descendants()
        .filter(|n| n.tag_name().name() == "compatSetting" && crate::package::is_word_ns(n.tag_name().namespace()))
        .find(|n| wattr(*n, "name") == Some("compatibilityMode"))
        .and_then(|n| wattr(n, "val")?.trim().parse().ok())
}

fn cell_margins(m: Node, out: &mut [i64; 4]) {
    for (i, (logical, physical)) in [("top", "top"), ("end", "right"), ("bottom", "bottom"), ("start", "left")].into_iter().enumerate() {
        if let Some(v) = child(m, logical).or_else(|| child(m, physical)).and_then(margin_width) {
            out[i] = v;
        }
    }
}

/// A cell margin (`w:top`... of `w:tcMar` or `w:tblCellMar`) by its `w:type` (GitHub issue #178, Word's PDF): `dxa` (or none) is twips, `pct`
/// is read as 0 (Word does not take a cell margin as a share of anything; ECMA-376 17.4.43 gives the type but no base), and `nil` and `auto`
/// say nothing, so the margin stays the one the table (or Word's default) gives.
fn margin_width(e: Node) -> Option<i64> {
    match wattr(e, "type") {
        Some("pct") => Some(0),
        Some("nil") | Some("auto") => None,
        _ => twips(e, "w"),
    }
}

/// A complex field (`w:fldChar`) being read.
/// 囲い文字's parts in an `EQ \o` field's code (`eq \o\ac(○,字)`): the
/// enclosure and the character (any `\s\up n( )` around them taken off).
pub fn enclosed_field(instruction: &str) -> Option<(String, String)> {
    ibis_doc_model::field_format::enclosed(instruction)
}

/// 囲い文字 (`EQ \o\ac`): the sizes (hundredths of a point) the runs of the field's code give
/// the enclosure and the character in it, from the code's runs' text and sizes.
fn enclosure_sizes(instruction: &str, runs: &[(String, u32)]) -> Option<(u32, u32)> {
    // An `EQ \o(…,…)` with no switch (a stack of two lines): the sizes of its first and its second argument.
    let (enclosure, inner) = match enclosed_field(instruction) {
        Some(parts) => parts,
        None => match ibis_doc_model::field_format::overstrike(instruction) {
            Some((ibis_doc_model::field_format::OverstrikeAlign::Center, args)) if args.len() >= 2 => (args[0].0.clone(), args[1].0.clone()),
            _ => return None,
        },
    };
    let size_of = |text: &str| text.chars().find(|c| !c.is_whitespace()).and_then(|c| runs.iter().find(|(t, _)| t.contains(c)).map(|(_, s)| *s));
    Some((size_of(&enclosure)?, size_of(&inner)?))
}

/// Whether a field is one the layout computes (keeping the result saved
/// as what it shows until then): the page counts, the section, captions'
/// numbers and references, dates, formulas, and `PAGE` with a format
/// switch (plain `PAGE` is a page number of its own).
/// A field's code with its name (the first word) in capitals.
fn upcase_field_name(instruction: &str) -> String {
    let t = instruction.trim_start();
    let end = t.find(char::is_whitespace).unwrap_or(t.len());
    if !t[..end].chars().all(|c| c.is_ascii_alphabetic()) {
        return instruction.to_string();
    }
    format!("{}{}", t[..end].to_ascii_uppercase(), &t[end..])
}

/// A `wp:anchor`'s or a wrap's `distT`, `distB`, `distL` or `distR` (EMUs, `ST_WrapDistance`, an unsigned int): Word reads it as a signed 32-bit number and a negative one
/// as none. Windows Word 16.0.20625's PDFs of 2026-12-20 (`test/fixtures/k0192-0814/dist-*.docx`, #400 008e54e6e2: a line of no height, wrapped square and top and bottom,
/// with both distances 0, 457200, 2147483647, 2147483648 and 4294967294): 4294967294 (Word's own value for a line, its VML `-6e-5mm`, -2 EMUs) and 2147483648 lay the text out
/// as 0 does, 2147483647 keeps the text off the whole page.
fn wrap_distance(value: &str) -> Option<i64> {
    let v: i64 = value.trim().parse().ok()?;
    let signed = if (0..=u32::MAX as i64).contains(&v) { v as u32 as i32 as i64 } else { v };
    Some(signed.max(0))
}

fn computed_field(instruction: &str) -> bool {
    let trimmed = instruction.trim_start();
    if trimmed.starts_with('=') || enclosed_field(trimmed).is_some() {
        return true;
    }
    match trimmed.split_whitespace().next() {
        Some("PAGE") => ibis_doc_model::field_format::format_field_number(1, trimmed).is_some(),
        Some(
            "SEQ" | "LISTNUM" | "AUTONUM" | "AUTONUMLGL" | "AUTONUMOUT" | "FILESIZE" | "DOCVARIABLE" | "USERNAME" | "USERINITIALS" | "USERADDRESS" | "REF" | "NOTEREF" | "STYLEREF" | "NUMPAGES" | "SECTIONPAGES" | "SECTION" | "DATE" | "TIME" | "CREATEDATE" | "SAVEDATE"
            | "PRINTDATE" | "AUTHOR" | "TITLE" | "SUBJECT" | "COMMENTS" | "DOCPROPERTY" | "QUOTE" | "SYMBOL" | "SET" | "IF" | "COMPARE"
            | "HYPERLINK" | "TEMPLATE" | "ADVANCE" | "INFO" | "ASK" | "FILLIN" | "FILL-IN" | "MERGEFIELD" | "MERGEREC" | "MERGESEQ" | "NEXT" | "NEXTIF" | "SKIPIF" | "ADDRESSBLOCK" | "GREETINGLINE" | "XE" | "TC" | "TA" | "EQ" | "INCLUDETEXT"
            | "AUTOTEXT" | "AUTOTEXTLIST" | "CITATION",
        ) => true,
        _ => false,
    }
}

#[derive(Default)]
struct Frame {
    instruction: String,
    /// The text of each run of the field's code and the size of the run (hundredths of a point).
    instr_sizes: Vec<(String, u32)>,
    /// Between `separate` and `end`: the field's result.
    showing: bool,
    /// The result is replaced by what the field computes (a page number).
    replaced: bool,
    /// In a `FILENAME` field's result, or a `PAGEREF` field's.
    file_name: bool,
    page_ref: bool,
    /// A table of contents (spanning paragraphs).
    toc: bool,
    /// The `begin` is marked `w:dirty`.
    dirty: bool,
    /// Whether the field is locked (w:fldLock="1" / "true").
    locked: bool,
    /// The runs it takes in the paragraph being read, and its position.
    runs: Vec<Vec<u32>>,
    atom: Option<usize>,
    /// Index into the current paragraph's `out` vec for the emitted field run (K0192 Phase G, G-D1).
    result_out_idx: Option<usize>,
    /// Whether the first result run's `<w:rPr>` / tracked-change revision has been applied to the field run.
    result_styled: bool,
    /// Whether the field instruction is a `HYPERLINK` field (allows multi-format result runs).
    is_hyperlink: bool,
    form_field: Option<ibis_doc_model::FormFieldData>,
    form_field_text: bool,
    form_field_emitted: bool,
    result_text: String,
}

fn parse_ff_data(ff_data: Node) -> Option<ibis_doc_model::FormFieldData> {
    let name = child(ff_data, "name").and_then(|n| wattr(n, "val")).unwrap_or("").to_string();
    let enabled = child(ff_data, "enabled").map_or(true, |n| wattr(n, "val").map_or(true, |v| v != "0" && v != "false"));
    let calc_on_exit = child(ff_data, "calcOnExit").map_or(false, |n| wattr(n, "val").map_or(true, |v| v == "1" || v == "true"));
    if let Some(text_input) = child(ff_data, "textInput") {
        let default = child(text_input, "default").and_then(|n| wattr(n, "val")).unwrap_or("").to_string();
        let max_length = child(text_input, "maxLength").and_then(|n| wattr(n, "val")).and_then(|v| v.parse().ok()).unwrap_or(0);
        return Some(ibis_doc_model::FormFieldData {
            name,
            enabled,
            calc_on_exit,
            kind: ibis_doc_model::FormFieldKind::TextInput {
                value: default.clone(),
                default,
                max_length,
                empty_result: false,
            },
        });
    }
    if let Some(check_box) = child(ff_data, "checkBox") {
        let default = child(check_box, "default").map_or(false, |n| wattr(n, "val").map_or(true, |v| v == "1" || v == "true"));
        // ECMA-376 Part 1 §17.16.8 (K0192 Phase H6 H6-4, Word 365 `h6_p15`): when `<w:checked>` is omitted,
        // fall back to `<w:default>`; an explicit `<w:checked w:val="0"/>` overrides `default="1"` to `false`.
        let checked = child(check_box, "checked").map_or(default, |n| wattr(n, "val").map_or(true, |v| v == "1" || v == "true"));
        let size_auto = child(check_box, "sizeAuto").is_some();
        let size = if size_auto {
            None
        } else {
            child(check_box, "size")
                .and_then(|n| wattr(n, "val"))
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|&v| v > 0)
                .map(|v| v.min(MAX_FONT_HALF_POINTS))
        };
        return Some(ibis_doc_model::FormFieldData {
            name,
            enabled,
            calc_on_exit,
            kind: ibis_doc_model::FormFieldKind::CheckBox {
                checked,
                default,
                size_auto,
                size,
            },
        });
    }
    if let Some(dd_list) = child(ff_data, "ddList") {
        let result = child(dd_list, "result").and_then(|n| wattr(n, "val")).and_then(|v| v.parse().ok()).unwrap_or(0);
        let default = child(dd_list, "default").and_then(|n| wattr(n, "val")).and_then(|v| v.parse().ok()).unwrap_or(0);
        let items: Vec<String> = children(dd_list, "listEntry").filter_map(|n| wattr(n, "val").map(|s| s.to_string())).collect();
        return Some(ibis_doc_model::FormFieldData {
            name,
            enabled,
            calc_on_exit,
            kind: ibis_doc_model::FormFieldKind::DropDown {
                items,
                selected: result,
                default,
            },
        });
    }
    None
}

/// A paragraph's properties: its `w:pPr`, which Word reads only as the paragraph's first element (the schema's place, CT_P). One after the runs
/// is not read: GitHub issue #402's `thesis-euler.docx`, a heading's `w:pPr` (Heading1, centred, a line before and after) after its first run, is
/// read by Word as 標準, left, no space before (its `Paragraph.Style`, `Alignment`, `SpaceBefore`, `scripts/issue402/ppr_word.ps1`).
fn paragraph_properties<'a, 'i>(p: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
    p.children().find(|n| n.is_element()).filter(|n| n.tag_name().name() == "pPr")
}

/// The complex fields open (nested), across paragraphs.
#[derive(Default)]
struct FieldState {
    frames: Vec<Frame>,
}

/// Whether the package's main part is a Word document.
pub(crate) fn is_document(package: &Package) -> Result<bool, Error> {
    Ok(package.related("", REL_OFFICE_DOCUMENT)?.is_some_and(|main| main.ends_with("document.xml")))
}

fn parse<'i>(name: &str, text: &'i str) -> Result<Document<'i>, Error> {
    ibis_ooxml::nesting::check_bytes_with_limits(
        name,
        text.as_bytes(),
        ibis_ooxml::nesting::MAX_ELEMENT_NESTING,
        ibis_ooxml::nesting::MAX_ATTRIBUTES_PER_ELEMENT,
        ibis_ooxml::nesting::MAX_DOCX_XML_ELEMENTS,
    )
    .map_err(Error::new)?;
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    Document::parse_with_options(text, options).map_err(|e| Error::xml(name, e))
}

/// The XML of a part with paragraphs, tables or styles, each setting in it once (`docx_repeats`: #451). Every such part is read through here.
fn story_xml(package: &Package, part: &str) -> Result<String, Error> {
    Ok(crate::docx_repeats::story_xml(package.read_xml(part)?))
}

/// Read a `.docx` document: one slide holding its first page; the viewer
/// lays out the rest (`Presentation::flow`).
pub(crate) fn read(data: &[u8]) -> Result<Presentation, Error> {
    read_with_sources(data).map(|(p, _)| p)
}

/// Read a `.docx` document, and where each paragraph and table (and each
/// position of a paragraph's runs) came from, for saving.
pub(crate) fn read_with_sources(data: &[u8]) -> Result<(Presentation, SourceMap), Error> {
    read_with_package(&Package::new(data)?)
}

/// `read_with_sources` for a package that is already open (#323 (d)).
pub(crate) fn read_with_package(package: &Package) -> Result<(Presentation, SourceMap), Error> {
    let main = package.related("", REL_OFFICE_DOCUMENT)?.ok_or_else(|| Error::new("文書の本体が見つかりません"))?;
    let rels = package.relationships(&main)?;
    let xml = story_xml(package, &main)?;
    let doc = parse(&main, &xml)?;
    let root = doc.root_element();
    // The notes whose reference has a mark of its own (`w:customMarkFollows`).
    let custom_notes: std::collections::HashSet<(bool, u32)> = doc
        .descendants()
        .filter(|n| n.is_element() && matches!(n.tag_name().name(), "footnoteReference" | "endnoteReference") && wattr(*n, "customMarkFollows").is_some_and(|v| matches!(v, "1" | "true" | "on")))
        .filter_map(|n| Some((n.tag_name().name() == "endnoteReference", wattr(n, "id")?.parse::<u32>().ok()?)))
        .collect();
    let body = child(root, "body").ok_or_else(|| Error::new("文書に本文がありません"))?;
    let body_path = crate::xml::element_path(body);

    let part_of = |suffix: &str| rels.values().find(|r| !r.external && r.kind.ends_with(suffix)).map(|r| r.target.clone());
    let theme_xml = part_of("/theme").and_then(|p| package.read_xml(&p).ok().map(|t| (p, t)));
    let theme_doc = theme_xml.as_ref().map(|(p, t)| parse(p, t)).transpose()?;
    let mut theme = theme_doc.as_ref().map(|d| Theme::read(d.root_element())).unwrap_or_else(Theme::word_default);
    // 文書の既定テーマフォント言語 (w:themeFontLang, DOCX-JA-019, ECMA-376 Part 1 §17.15.1.88, K0192 Phase H5 H5-6).
    // Read before `styles.xml`/`numbering.xml` so `majorBidi`/`minorBidi` resolve via `<a:font script="..."/>`.
    let settings_xml = part_of("/settings").and_then(|p| package.read_xml(&p).ok());
    let settings_doc = settings_xml.as_deref().and_then(|xml| roxmltree::Document::parse(xml).ok());
    let theme_font_lang = settings_doc.as_ref().and_then(|doc| {
        let node = doc.descendants().find(|n| n.is_element() && n.tag_name().name() == "themeFontLang")?;
        Some(ibis_doc_model::ThemeFontLang {
            val: wattr(node, "val").map(str::to_string),
            east_asia: wattr(node, "eastAsia").map(str::to_string),
            bidi: wattr(node, "bidi").map(str::to_string),
        })
    });
    theme.set_bidi_lang(theme_font_lang.as_ref().and_then(|l| l.bidi.as_deref()));
    theme.set_east_asian_lang(theme_font_lang.as_ref().and_then(|l| l.east_asia.as_deref()));
    let styles_part = part_of("/styles");
    let styles_xml = styles_part.as_ref().and_then(|p| story_xml(package, p).ok().map(|t| (p.clone(), t)));
    let styles_doc = styles_xml.as_ref().map(|(p, t)| parse(p, t)).transpose()?;
    // `w:linkStyles` (K0192 #400, d-400-linkstyles): Word updates the document's defaults and its Normal style from the template when it opens the document;
    // ibisOffice takes its own default template (`normal_template`), never the PC's Normal.dotm. The other styles stay the document's (Word's PDFs of
    // tasks' probes ls1-ls4: Heading 1, Title and a style of the user's keep their fonts and sizes), and the fonts' theme is the document's, the template's
    // where the document has none (ls2: 游明朝).
    // Word updates them from the document's attached template: Normal where the document names none (or names Normal); a template of another name
    // (`w:attachedTemplate`, a path on the PC that wrote the document) is not on the PC that opens it, and nothing is updated. Word for Mac's PDFs of the
    // bench (en-US, #400): c997f74452 and 12d245d664 (no attached template) are drawn in the template's 12 pt, 8 pt after and lines of 278/240, not in their
    // Normal's 11 pt; 54c9eda9fb, a5eb266a1f, 6867e05e76 and 762b93bdb0 (attached `…NESO Word Template….dotx`, `…JSE Main.dot`) keep their own styles
    // (Poppins 10 pt, Arial 11 pt, Verdana 8 pt).
    // `w:attachedTemplate`: the target of its relationship (`None` where the document names none, or its relationship is not there).
    let attached_template_node = settings_doc.as_ref().and_then(|d| child(d.root_element(), "attachedTemplate"));
    let attached_template: Option<String> = attached_template_node.and_then(|tmpl| {
        let rid = rattr(tmpl, "id").or_else(|| tmpl.attribute("r:id"))?;
        package.relationships(&part_of("/settings")?).ok()?.get(rid).map(|rel| rel.target.clone())
    });
    // A template named but not found (no relationship) is not Normal either.
    let attached_template_is_normal = attached_template_node.is_none()
        || attached_template.as_deref().is_some_and(|t| {
            let name = t.rsplit(['/', '\\']).next().unwrap_or(t).to_ascii_lowercase();
            matches!(name.as_str(), "normal.dotm" | "normal.dot" | "normal.dotx")
        });
    let link_styles = settings_doc
        .as_ref()
        .and_then(|d| child(d.root_element(), "linkStyles"))
        .is_some_and(|n| wattr(n, "val").map_or(true, |v| v != "0" && v != "false" && v != "off"));
    // The styles are updated where the document links them and its template is Normal (the setting itself, `link_styles`, is kept as written).
    let update_styles = link_styles && attached_template_is_normal;
    let normal_id = styles_doc.as_ref().and_then(|s| children(s.root_element(), "style").find(|n| wattr(*n, "type").is_none_or(|t| t == "paragraph") && wattr(*n, "default").is_some_and(|v| matches!(v, "1" | "true"))).and_then(|n| wattr(n, "styleId")).map(str::to_string));
    // A `styles.xml` with no `w:docDefaults` has the defaults of the Word that opens it, Word's own for its language, whatever the document's Normal (none, its id,
    // `w:default`): the bench's PDFs of Word for Mac en-US of the documents of AIHW's METEOR (#400: their paragraphs of no spacing of their own have 8 pt after
    // and lines of 278/240, 16.9 pt of Segoe UI 11 pt for the single 14.63, and a character of the `hAnsi` slot, which they leave to the defaults, is in Aptos),
    // and Windows Word 365 ja's of four documents (2026-12-21: no Normal, Normal `a` with and without `w:default` and empty, and Normal `a` in Segoe UI 11 pt:
    // 游明朝 10.5 pt, single, no space after, win-ja's). The Word is the one ibisOffice stands for (`word_is_japanese`), and the fonts' theme is the data's where
    // the document has none. Only the defaults: the document's styles, its Normal too, stay its own.
    // With `w:linkStyles` too, where no default paragraph style is there for the template to take the place of (Windows Word 16.0.20625 ja, 2026-12-24: no styles part, and one of a single
    // style of the user's with no defaults: the same PDFs with and without `w:linkStyles`, the theme's Arial at 10.5 pt; L16).
    let no_doc_defaults = !(update_styles && normal_id.is_some()) && styles_doc.as_ref().is_none_or(|s| child(s.root_element(), "docDefaults").is_none());
    // A `w:docDefaults` with no `w:pPrDefault` at all (not an empty one) leaves the paragraphs' defaults, and only them, to the Word that opens it in the same way:
    // the bench's 37d8f80c24 (FullPicture.app's reports: `w:rPrDefault` Calibri 12 pt only) has lines of 16.97 pt in Word for Mac's PDF (en-US), Calibri's
    // 14.65 x 278/240, and 8 pt after its paragraphs; its runs' defaults are its own. An empty `<w:pPrDefault/>` (233 of the bench's documents) keeps the
    // specification's defaults.
    let no_paragraph_defaults = !update_styles
        && styles_doc.as_ref().and_then(|s| child(s.root_element(), "docDefaults")).is_some_and(|d| child(d, "pPrDefault").is_none());
    // With `w:linkStyles`, only where `styles.xml` defines a default paragraph style whose id tells the document's language; a document with no styles part
    // (or no default paragraph style) stays as without `w:linkStyles` (L16).
    let template_doc = if no_doc_defaults || no_paragraph_defaults {
        Some(crate::normal_template::defaults_without_doc_defaults(crate::normal_template::word_is_japanese()))
    } else {
        update_styles.then_some(normal_id.as_deref()).flatten().and_then(|id| crate::normal_template::template(id == "a"))
    }
    .and_then(|xml| roxmltree::Document::parse(xml).ok());
    let template_root = template_doc.as_ref().map(|d| d.root_element());
    // A document with no theme part has the theme of the Word that opens it: a reference to the theme's typefaces (`w:asciiTheme`) is of that one (Windows Word
    // 16.0.20625 ja, 2026-12-24: a docDefaults of `minorHAnsi` and `minorEastAsia` alone, no theme part, is drawn in YuMincho-Regular, as when the typeface is named).
    if theme_doc.is_none()
        && let Ok(word) = roxmltree::Document::parse(crate::normal_template::defaults_without_doc_defaults(crate::normal_template::word_is_japanese()))
        && let Some(fonts) = child(word.root_element(), "themeElements")
    {
        theme = theme.with_override(fonts);
    }
    let template_normal = template_root.filter(|_| update_styles).and_then(|r| children(r, "style").next());

    let mut styles = FlowStyles::default();
    let mut pic_bullets = Vec::new();
    let mut pic_bullet_rels = HashMap::new();
    if let Some(part) = part_of("/numbering")
        && let Ok(xml) = story_xml(package, &part)
    {
        let doc = parse(&part, &xml)?;
        styles.numbering = numbering(doc.root_element(), &theme);
        pic_bullets = pic_bullet_sources(doc.root_element());
        pic_bullet_rels = package.relationships(&part).unwrap_or_default();
    } else {
        // #400 (`41f0a98a46`): when `word/numbering.xml` is absent, Word synthesizes a default
        // decimal list (`1.`, `2.`, … with tab to the default 0.5 in tab stop) for any `numId > 0`
        // referenced by `<w:numPr>`.
        for num_id in body
            .descendants()
            .filter(|n| n.is_element() && n.tag_name().name() == "numId")
            .filter_map(|n| wattr(n, "val").and_then(|v| v.parse::<u32>().ok()))
            .filter(|&id| id > 0)
        {
            if styles.numbering.nums.contains_key(&num_id) {
                continue;
            }
            let levels = (0..9u32)
                .map(|l| ListLevel {
                    start: 1,
                    format: "decimal".into(),
                    text: format!("%{}.", l + 1),
                    suffix: ListSuffix::Tab,
                    align: FlowAlign::Left,
                    para: ParaFormat { left: Some(720 * 635 * (l as i64 + 1)), first_line: Some(-720 * 635), ..ParaFormat::default() },
                    run: RunFormat::default(),
                    pic_bullet: None,
                    symbol: None,
                    lvl_restart: None,
                    is_lgl: false,
                })
                .collect();
            styles.numbering.abstracts.insert(num_id, AbstractList { levels, num_style_link: None, style_link: None });
            styles.numbering.nums.insert(num_id, ListInstance { abstract_id: num_id, start_overrides: Default::default(), level_overrides: Default::default() });
        }
    }
    let mut style_nodes = HashMap::new();
    // A document with no styles part has Word's own defaults, and Word kerns at every size in them: its PDFs of a line of brackets and stops
    // (ＭＳ 明朝 6, 8, 10.5 and 14 pt; test/corpus-report/docx/bracket-pairs-nostyles.docx) squeeze each closing bracket or stop before another
    // one by half an em, as with `w:kern` 2 in the defaults; with a styles part that has none, or `w:kern` 0, they keep the full em
    // (bracket-pairs-styles-nokern.docx; the squeeze of pairs in flow_layout.rs asks for the run's kerning to be on).
    if styles_doc.is_none() {
        let template_defaults = template_root.and_then(|r| child(r, "docDefaults"));
        if let Some(rpr) = template_defaults.and_then(|d| child(d, "rPrDefault")).and_then(|d| child(d, "rPr")) {
            styles.defaults_run = run_format(rpr, &theme);
        }
        if let Some(ppr) = template_defaults.and_then(|d| child(d, "pPrDefault")).and_then(|d| child(d, "pPr")) {
            styles.defaults_para = para_format(ppr, &theme);
        }
        // Their typefaces are those of Word's own theme. A document without a theme has none for the names to be of: only the typefaces are kept, which is what the styles part made for it says.
        if theme_doc.is_none() {
            let run = &mut styles.defaults_run;
            (run.font_theme, run.h_ansi_font_theme, run.east_asian_font_theme, run.cs_font_theme) = (None, None, None, None);
        }
        if styles.defaults_run.kern.is_none() {
            styles.defaults_run.kern = Some(2);
        }
        // Word's own Normal, which such a document's paragraphs are in: the default paragraph style, with nothing of its own (Word's defaults are the
        // document's defaults above). A style added to the document (a heading, based on Normal) is based on it, as in Word, and a styles part written
        // for the document has it as its default, so that widow control stays on as Word has it here (a styles part without a default paragraph
        // style turns it off: `widow_control_default_off`; GitHub #473 follow-up, `a_built_in_style_the_document_lacks_is_saved_and_read_back`).
        styles.styles.insert(
            "Normal".to_string(),
            ibis_doc_model::flow::FlowStyle { kind: StyleKind::Paragraph, name: "Normal".to_string(), quick: true, ..Default::default() },
        );
        styles.default_paragraph = Some("Normal".to_string());
    }
    if let Some(s) = &styles_doc {
        let root = s.root_element();
        let template_defaults = template_root.and_then(|r| child(r, "docDefaults"));
        let doc_defaults = child(root, "docDefaults");
        if let Some(rpr) = if no_paragraph_defaults { doc_defaults } else { template_defaults.or(doc_defaults) }.and_then(|d| child(d, "rPrDefault")).and_then(|d| child(d, "rPr")) {
            styles.defaults_run = run_format(rpr, &theme);
        }
        if let Some(ppr) = template_defaults.or(doc_defaults).and_then(|d| child(d, "pPrDefault")).and_then(|d| child(d, "pPr")) {
            styles.defaults_para = para_format(ppr, &theme);
        }
        let mut normal_paragraph: Option<String> = None;
        for style in children(root, "style") {
            let Some(id) = wattr(style, "styleId") else { continue };
            let default = wattr(style, "default").is_some_and(|v| matches!(v, "1" | "true"));
            let kind = match wattr(style, "type") {
                Some("character") => StyleKind::Character,
                Some("table") => StyleKind::Table,
                Some("numbering") => StyleKind::Numbering,
                _ => StyleKind::Paragraph,
            };
            match kind {
                StyleKind::Paragraph if default => styles.default_paragraph = Some(id.to_string()),
                StyleKind::Paragraph if normal_paragraph.is_none() && child(style, "name").and_then(|n| wattr(n, "val")).is_some_and(|v| v.eq_ignore_ascii_case("normal")) => {
                    normal_paragraph = Some(id.to_string());
                }
                StyleKind::Table if default => styles.default_table = Some(id.to_string()),
                _ => {}
            }
            // The document's Normal, with `w:linkStyles`: the template's definition under the document's id.
            let style = template_normal.filter(|_| kind == StyleKind::Paragraph && default).unwrap_or(style);
            styles.styles.insert(id.to_string(), flow_style_of(style, id, kind, &theme));
            style_nodes.insert(id.to_string(), style);
        }
        // A paragraph style named Normal is the default one when no style says it is (`w:default`): Word takes its built-in style by the name (case-insensitive,
        // also of a style with `w:default="0"`; AIHW METEOR `issue400_normal_by_name.rs` and Word 365 `wb01..wb06`, #400 Wave 3 W3-B).
        if styles.default_paragraph.is_none() {
            styles.default_paragraph = normal_paragraph;
        }
        // Without a default paragraph style (Normal) of its own, a document has the Normal style of the Word that opens it, whatever `w:docDefaults` says: widow and
        // orphan control off in the Japanese Word, on in the English one (`normal_template::widow_control_without_normal`; Windows Word 16.0.20625's PDFs of
        // `test/fixtures/k0192-0814/widow-*.docx`, 2026-12-19, and Word for Mac en-US's of the bench's fca2e2d2fb, #400). A style or paragraph that sets it still does.
        if styles.default_paragraph.is_none() {
            let mac = cfg!(any(target_os = "macos", target_os = "ios"));
            styles.widow_control_default_off = !crate::normal_template::widow_control_without_normal(mac, crate::normal_template::word_is_japanese());
        }
    }
    // Wire numbering styles (`w:style[@w:type="numbering"]`) to their `numId` so `Numbering` can resolve `w:numStyleLink` (K0192 D3-3).
    for (style_id, st) in &styles.styles {
        if st.kind == StyleKind::Numbering
            && let Some(num_id) = st.num_id
        {
            styles.numbering.style_nums.insert(style_id.clone(), num_id);
        }
    }
    // K0192 Phase E (E-D2 / D2, Word 365 `pe06`): when a DOCX specifies no Latin `<w:rFonts>` in `docDefaults`
    // or the default paragraph style chain (or has no `styles.xml`), ECMA-376 / Word defaults the Latin slot
    // to Times New Roman rather than falling back to the OS UI font, without touching `east_asian_font`.
    let default_para_has_latin = {
        let mut cur = styles.default_paragraph.as_deref().or_else(|| styles.styles.contains_key("Normal").then_some("Normal"));
        let mut found = false;
        let mut hops = 0usize;
        while let Some(id) = cur
            && hops < 32
        {
            hops += 1;
            let Some(st) = styles.styles.get(id) else { break };
            if st.run.font.is_some() || st.run.h_ansi_font.is_some() {
                found = true;
                break;
            }
            cur = st.based_on.as_deref();
        }
        found
    };
    if styles.defaults_run.font.is_none() && styles.defaults_run.h_ansi_font.is_none() && !default_para_has_latin {
        styles.defaults_run.font = Some("Times New Roman".to_string());
    }

    // The page setup of the body's section (the last one).
    let sect = child(body, "sectPr");
    let page = sect.map(page_setup).unwrap_or_else(PageSetup::ooxml_default);

    let mut presentation = Presentation::empty(page.size);
    let table_indent_to_edge = part_of("/settings").and_then(|p| package.read_xml(&p).ok()).is_some_and(|xml| compatibility_mode(&xml) >= 15);
    let sources = SourceMap { body_part: main.clone(), body_path: body_path.clone(), table_indent_to_edge, ..SourceMap::default() };
    // The picture bullets' images, into the media.
    for (id, rid, size) in pic_bullets {
        let Some(rel) = pic_bullet_rels.get(&rid).filter(|r| !r.external) else { continue };
        let Ok(data) = package.read(&rel.target) else { continue };
        let media = presentation.add_media(MediaFormat::of(&rel.target, &data), data);
        styles.numbering.pic_bullets.insert(id, (media, size));
    }
    let mut reader = Reader {
        package: &package,
        theme: &theme,
        styles: &styles,
        style_nodes,
        presentation: &mut presentation,
        media: HashMap::new(),
        theme_node: theme_doc.as_ref().map(|d| d.root_element()),
        last_id: 0,
        file_shape_ids: None,
        box_id: BOX_ID_BASE,
        part: main.clone(),
        sources,
        fields: FieldState::default(),
        sections: Vec::new(),
        revision: None,
        shape_groups: Vec::new(),
        inline_group_extents: std::collections::BTreeMap::new(),
        floating_group_wrap: std::collections::BTreeMap::new(),
        empty_shape_text: std::collections::BTreeMap::new(),
        table_cache: HashMap::new(),
        table_fixed_scales: HashMap::new(),
        in_text_box: false,
        paragraphs: 0,
        table_cells: 0,
        limit_error: None,
        core_properties: None,
        bound: Default::default(),
        custom_xml_parts: HashMap::new(),
    };
    let mut blocks = Vec::new();
    reader.blocks(body, &body_path, &rels, None, &mut blocks);
    if let Some(err) = reader.limit_error.take() {
        return Err(err);
    }
    // The break after each section is how the next one starts (its
    // w:type; the last one's in the body's w:sectPr).
    {
        let kind = |sect: Option<Node>| match sect.and_then(|s| wval(s, "type")) {
            Some("continuous") => SectionBreak::Continuous,
            Some("oddPage") => SectionBreak::OddPage,
            Some("evenPage") => SectionBreak::EvenPage,
            Some("nextColumn") => SectionBreak::NextColumn,
            _ => SectionBreak::NextPage,
        };
        let starts: Vec<SectionBreak> = body.descendants().filter(|n| n.is_element() && n.tag_name().name() == "sectPr" && n.parent().is_some_and(|p| p.tag_name().name() == "pPr")).map(|s| kind(Some(s))).skip(1).chain([kind(child(body, "sectPr"))]).collect();
        let mut at = 0;
        for b in &mut blocks {
            if let Block::Paragraph(p) = b
                && p.section.is_some()
            {
                if let Some(k) = starts.get(at) {
                    p.section_break = *k;
                }
                at += 1;
            }
        }
    }
    // The sections' headers and footers, in order: a section has its own
    // when it refers to a part the section before does not (else it is
    // the previous one's: 前と同じ).
    // The paragraphs' `w:sectPr`, in the order they were read.
    let section_nodes: Vec<Node> = body.descendants().filter(|n| n.is_element() && n.tag_name().name() == "sectPr" && n.parent().is_some_and(|p| p.tag_name().name() == "pPr" && p.parent().and_then(paragraph_properties) == Some(p))).collect();
    let mut chain: Vec<(u32, Option<Node>)> = std::mem::take(&mut reader.sections).into_iter().zip(section_nodes).map(|(id, n)| (id, Some(n))).collect();
    chain.push((0, sect));
    let mut previous: [Option<String>; 6] = Default::default();
    let mut last_parts: [Option<Vec<Block>>; 6] = Default::default();
    for (id, node) in chain {
        for kind in PartKind::ALL {
            let Some(part) = node.and_then(|n| part_reference(n, kind, &rels)) else { continue };
            if previous[kind.index()].as_ref() == Some(&part) {
                continue;
            }
            let Ok(xml) = story_xml(package, &part) else { continue };
            let doc = parse(&part, &xml)?;
            let part_rels = package.relationships(&part)?;
            reader.part = part.clone();
            let mut content = Vec::new();
            reader.blocks(doc.root_element(), &[], &part_rels, None, &mut content);
            if let Some(err) = reader.limit_error.take() {
                return Err(err);
            }
            reader.sources.section_parts.insert((id, kind.index()), part.clone());
            previous[kind.index()] = Some(part);
            if id == 0 {
                last_parts[kind.index()] = Some(content);
            } else {
                set_section_part(&mut blocks, id, kind, content);
            }
        }
    }
    // The footnotes and endnotes (not their separators).
    let mut notes: [Vec<Note>; 2] = Default::default();
    let mut note_separators = [ibis_doc_model::NoteSeparator::Standard; 2];
    let mut note_separator_blocks: [ibis_doc_model::NoteSeparatorBlocks; 2] = Default::default();
    let settings_xml = part_of("/settings").and_then(|p| package.read_xml(&p).ok());
    for (i, (suffix, element)) in [("/footnotes", "footnote"), ("/endnotes", "endnote")].into_iter().enumerate() {
        let Some(part) = rels.values().find(|r| !r.external && r.kind.ends_with(suffix)).map(|r| r.target.clone()) else { continue };
        let Ok(xml) = story_xml(package, &part) else { continue };
        let doc = parse(&part, &xml)?;
        let part_rels = package.relationships(&part)?;
        reader.part = part.clone();
        let named = settings_xml.as_deref().map(|xml| named_separators(xml, element)).unwrap_or_default();
        for (index, node) in elements(doc.root_element()).enumerate() {
            let separator = if node.tag_name().name() == element { wattr(node, "type").filter(|t| matches!(*t, "separator" | "continuationSeparator")) } else { None };
            if let Some(kind) = separator
                && wattr(node, "id").is_some_and(|id| named.iter().any(|n| n == id.trim()))
            {
                let mut content = Vec::new();
                reader.blocks(node, &[index as u32], &part_rels, None, &mut content);
                if let Some(err) = reader.limit_error.take() {
                    return Err(err);
                }
                let blocks = &mut note_separator_blocks[i];
                *(if kind == "separator" { &mut blocks.first } else { &mut blocks.continuation }) = Some(content);
            }
            if separator == Some("separator") && note_separator_blocks[i].first.is_some() {
                // The line above the notes: the short one, one across the text, or none (no mark in it).
                let has = |name: &str| node.descendants().any(|d| d.is_element() && d.tag_name().name() == name);
                let text = node.descendants().any(|d| d.is_element() && d.tag_name().name() == "t" && d.text().is_some_and(|t| !t.is_empty()));
                note_separators[i] = if has("continuationSeparator") {
                    ibis_doc_model::NoteSeparator::Full
                } else if has("separator") || text {
                    ibis_doc_model::NoteSeparator::Standard
                } else {
                    ibis_doc_model::NoteSeparator::Hidden
                };
            }
            if node.tag_name().name() != element || wattr(node, "type").is_some_and(|t| t != "normal") {
                continue;
            }
            let Some(id) = wattr(node, "id").and_then(|v| v.parse::<u32>().ok()) else { continue };
            let mut content = Vec::new();
            reader.blocks(node, &[index as u32], &part_rels, None, &mut content);
            if let Some(err) = reader.limit_error.take() {
                return Err(err);
            }
            notes[i].push(Note { id, blocks: content, custom_mark: custom_notes.contains(&(i == 1, id)) });
        }
        reader.sources.note_parts[i] = Some(part);
    }
    let [footnotes, endnotes] = notes;
    // The comments, and from commentsExtended.xml which answers which and
    // which are resolved (by their last paragraph's w14:paraId).
    let mut comments: Vec<Comment> = Vec::new();
    if let Some(part) = rels.values().find(|r| !r.external && r.kind.ends_with("/comments")).map(|r| r.target.clone())
        && let Ok(xml) = story_xml(package, &part)
    {
        let doc = parse(&part, &xml)?;
        let part_rels = package.relationships(&part)?;
        reader.part = part.clone();
        for (index, node) in elements(doc.root_element()).enumerate() {
            if node.tag_name().name() != "comment" {
                continue;
            }
            let Some(id) = wattr(node, "id").and_then(|v| v.parse::<u32>().ok()) else { continue };
            let mut content = Vec::new();
            reader.blocks(node, &[index as u32], &part_rels, None, &mut content);
            if let Some(err) = reader.limit_error.take() {
                return Err(err);
            }
            let para_id = elements(node).filter(|n| n.tag_name().name() == "p").last().and_then(|p| p.attributes().find(|a| a.name() == "paraId").map(|a| a.value().to_string()));
            comments.push(Comment {
                id,
                author: wattr(node, "author").unwrap_or("").to_string(),
                initials: wattr(node, "initials").unwrap_or("").to_string(),
                date: wattr(node, "date").unwrap_or("").to_string(),
                blocks: content,
                parent: None,
                done: false,
                para_id,
            });
        }
        reader.sources.comments_part = Some(part);
    }
    if let Some(part) = rels.values().find(|r| !r.external && r.kind.ends_with("/commentsExtended")).map(|r| r.target.clone())
        && let Ok(xml) = story_xml(package, &part)
    {
        let doc = parse(&part, &xml)?;
        let by_para: HashMap<String, u32> = comments.iter().filter_map(|c| c.para_id.clone().map(|p| (p, c.id))).collect();
        for e in doc.root_element().descendants().filter(|n| n.is_element() && n.tag_name().name() == "commentEx") {
            let attr = |name: &str| e.attributes().find(|a| a.name() == name).map(|a| a.value().to_string());
            let Some(id) = attr("paraId").and_then(|p| by_para.get(&p).copied()) else { continue };
            let parent = attr("paraIdParent").and_then(|p| by_para.get(&p).copied());
            let done = attr("done").is_some_and(|d| d == "1" || d == "true");
            if let Some(c) = comments.iter_mut().find(|c| c.id == id) {
                c.parent = parent;
                c.done = done;
            }
        }
        reader.sources.comments_extended_part = Some(part);
    }
    // The watermarks: each section's default header's (else the previous
    // section's); the document's the first one found.
    let mut section_watermarks: Vec<(u32, Option<ibis_doc_model::Watermark>)> = Vec::new();
    {
        let mut ids: Vec<u32> = blocks.iter().filter_map(|b| if let Block::Paragraph(p) = b && p.section.is_some() { Some(p.id) } else { None }).collect();
        ids.push(0);
        let mut current: Option<ibis_doc_model::Watermark> = None;
        let mut read: HashMap<String, Option<ibis_doc_model::Watermark>> = HashMap::new();
        for id in ids {
            if let Some(part) = reader.sources.section_parts.get(&(id, PartKind::Header.index())) {
                current = read
                    .entry(part.clone())
                    .or_insert_with(|| story_xml(package, part).ok().and_then(|xml| parse(part, &xml).ok().and_then(|d| watermark_in(d.root_element()))))
                    .clone();
            }
            section_watermarks.push((id, current.clone()));
        }
    }
    let mut watermark = section_watermarks.iter().find_map(|(_, w)| w.clone());
    if watermark.is_none() {
        // Only in a first page's or even pages' header.
        let mut parts: Vec<&String> = reader.sources.section_parts.iter().filter(|((_, k), _)| !PartKind::ALL[*k].is_footer()).map(|(_, p)| p).collect();
        parts.sort();
        watermark = parts.into_iter().find_map(|part| story_xml(package, part).ok().and_then(|xml| parse(part, &xml).ok().and_then(|d| watermark_in(d.root_element()))));
    }
    if section_watermarks.iter().all(|(_, w)| *w == watermark) {
        section_watermarks.clear();
    }
    let genko = {
        let mut parts: Vec<&String> = reader.sources.section_parts.iter().filter(|((_, k), _)| !PartKind::ALL[*k].is_footer()).map(|(_, p)| p).collect();
        parts.sort();
        parts.dedup();
        parts.into_iter().find_map(|part| story_xml(package, part).ok().and_then(|xml| parse(part, &xml).ok().and_then(|d| genko_in(d.root_element()))))
    };
    let linked: [bool; 6] = std::array::from_fn(|k| last_parts[k].is_none());
    reader.sources.header_part = reader.sources.section_parts.get(&(0, PartKind::Header.index())).cloned();
    reader.sources.footer_part = reader.sources.section_parts.get(&(0, PartKind::Footer.index())).cloned();
    let [header, footer, header_first, footer_first, header_even, footer_even] = last_parts.map(Option::unwrap_or_default);
    let id_floor = reader.last_id;
    let mut bound = std::mem::take(&mut reader.bound);
    if bound.any {
        bound.last_id = id_floor;
    }
    let sources = std::mem::take(&mut reader.sources);
    let shape_groups = std::mem::take(&mut reader.shape_groups);
    let inline_group_extents = std::mem::take(&mut reader.inline_group_extents);
    let floating_group_wrap = std::mem::take(&mut reader.floating_group_wrap);
    let empty_shape_text = std::mem::take(&mut reader.empty_shape_text);
    let title_page = sect.and_then(|s| toggle(s, "titlePg")).unwrap_or(false);
    // The settings part, parsed once: its settings are looked up by element and attribute, whatever quotes, spacing and prefixes the XML is written with (GitHub issue #499).
    let settings_text = part_of("/settings").and_then(|p| package.read_xml(&p).ok());
    let settings_doc = settings_text.as_deref().and_then(|xml| roxmltree::Document::parse(xml).ok());
    let setting = |name: &str| settings_doc.as_ref().and_then(|d| d.descendants().find(|n| n.is_element() && n.tag_name().name() == name));
    let setting_val = |name: &str| setting(name).and_then(any_val);
    let settings_on = |name: &str| setting(name).is_some_and(|n| any_val(n).is_none_or(|v| !matches!(v.trim(), "0" | "false" | "off")));
    let even_and_odd = settings_on("evenAndOddHeaders");
    let default_tab_stop = setting_val("defaultTabStop").and_then(|value| value.parse::<i64>().ok()).filter(|v| *v > 0).map(|twips| twips * EMU_PER_TWIP);
    let page_number_format = sect.and_then(|s| child(s, "pgNumType")).and_then(|n| wattr(n, "fmt")).map(str::to_string);
    let page_chapter = page_chapter(sect.and_then(|s| child(s, "pgNumType")));
    let lock_tracking = setting("documentProtection").is_some_and(|n| {
        let attr = |local: &str| n.attributes().find(|a| a.name() == local).map(|a| a.value());
        attr("edit") == Some("trackedChanges") && !matches!(attr("enforcement"), Some("0" | "false" | "off"))
    });
    let track_changes = settings_on("trackRevisions") || lock_tracking;
    let restart_numbering = sect.and_then(|s| child(s, "pgNumType")).and_then(|n| wattr(n, "start")).is_some();
    // 見開きページ and とじしろの位置 (the settings: the document's), kept
    // with each section's page setup.
    let (mirror_margins, gutter_at_top) = (settings_on("mirrorMargins"), settings_on("gutterAtTop"));
    let book_fold = settings_on("bookFoldPrinting");
    let reverse_book_fold = settings_on("bookFoldRevPrinting");
    let two_on_one = settings_on("printTwoOnOne");
    let book_fold_sheets = setting_val("bookFoldPrintingSheets").and_then(|v| v.parse::<u32>().ok());
    let multiple_pages = if reverse_book_fold {
        ibis_doc_model::MultiplePages::ReverseBookFold
    } else if book_fold {
        ibis_doc_model::MultiplePages::BookFold
    } else if two_on_one {
        ibis_doc_model::MultiplePages::TwoOnOne
    } else if mirror_margins {
        ibis_doc_model::MultiplePages::MirrorMargins
    } else {
        ibis_doc_model::MultiplePages::Normal
    };
    // 描画グリッド (`w:drawingGrid*` of the settings: the document's), which 表示 > グリッド線 draws (#287).
    let drawing_grid = {
        let mut grid = ibis_doc_model::DrawingGrid::default();
        if let Some(xml) = part_of("/settings").and_then(|p| package.read_xml(&p).ok())
            && let Ok(doc) = roxmltree::Document::parse(&xml)
        {
            let val = |name: &str| doc.root_element().children().find(|n| n.is_element() && n.tag_name().name() == name).map(|n| wattr(n, "val").map(str::to_string));
            let twips = |name: &str| val(name).flatten().and_then(|v| parse_universal_measure_emu(&v)).map(|e| e.max(0));
            let count = |name: &str| val(name).flatten().and_then(|v| v.trim().parse::<u32>().ok());
            grid.horizontal_spacing = twips("drawingGridHorizontalSpacing").unwrap_or(grid.horizontal_spacing);
            grid.vertical_spacing = twips("drawingGridVerticalSpacing").unwrap_or(grid.vertical_spacing);
            grid.horizontal_every = count("displayHorizontalDrawingGridEvery").unwrap_or(grid.horizontal_every);
            grid.vertical_every = count("displayVerticalDrawingGridEvery").unwrap_or(grid.vertical_every);
            grid.horizontal_origin = twips("drawingGridHorizontalOrigin").unwrap_or(grid.horizontal_origin);
            grid.vertical_origin = twips("drawingGridVerticalOrigin").unwrap_or(grid.vertical_origin);
            // An element with no `w:val` is on; `w:val="0"` and `false` are off.
            grid.origin_from_margins = match val("doNotUseMarginsForDrawingGridOrigin") {
                None => true,
                Some(None) => false,
                Some(Some(v)) => matches!(v.as_str(), "0" | "false" | "off"),
            };
        }
        grid
    };
    // Word writes "Always open read-only" as `<w:writeProtection w:recommended="1"/>` (measured, Word 365: the file opens ReadOnly with "Read-Only" in its title), not `w:readOnlyRecommended`.
    let write_protection_recommended = part_of("/settings").and_then(|p| package.read_xml(&p).ok()).is_some_and(|xml| {
        roxmltree::Document::parse(&xml).ok().is_some_and(|doc| {
            doc.root_element().children().filter(|n| n.is_element() && n.tag_name().name() == "writeProtection").any(|n| n.attributes().any(|a| a.name() == "recommended" && matches!(a.value(), "1" | "true" | "on")))
        })
    });
    let read_only_recommended = settings_on("readOnlyRecommended") || write_protection_recommended;
    // 書き込みパスワード (`w:writeProtection`): the hash by its number or name, the rounds, the salt and the hash.
    let modify_verifier = part_of("/settings").and_then(|p| package.read_xml(&p).ok()).and_then(|xml| {
        let doc = roxmltree::Document::parse(&xml).ok()?;
        let node = doc.root_element().children().find(|n| n.is_element() && n.tag_name().name() == "writeProtection")?;
        let get = |names: &[&str]| names.iter().find_map(|name| node.attributes().find(|a| a.name() == *name).map(|a| a.value()));
        crate::reader::modify_verifier(get(&["cryptAlgorithmSid"]), get(&["algorithmName"]), get(&["cryptSpinCount", "spinCount"]), get(&["salt", "saltValue"]), get(&["hash", "hashValue"]), None)
    });
    let update_fields = settings_on("updateFields");
    // 差し込み印刷の文書の種類 (`w:mailMerge/w:mainDocumentType`).
    let mail_merge_type = setting_val("mainDocumentType").map(str::to_string);
    // 差し込み印刷のフィールドと列の対応 (`w:mailMerge/w:odso/w:fieldMapData`, DOCX-MERGE-009).
    let settings_xml_for_merge = part_of("/settings").and_then(|p| package.read_xml(&p).ok());
    let mail_merge_field_map = settings_xml_for_merge
        .as_deref()
        .and_then(|xml| roxmltree::Document::parse(xml).ok())
        .map(|doc| {
            let mut out = Vec::new();
            for fmd in doc.descendants().filter(|n| n.is_element() && n.tag_name().name() == "fieldMapData") {
                let name = child(fmd, "name").and_then(|n| wattr(n, "val")).unwrap_or_default().to_string();
                let mapped_name = child(fmd, "mappedName").and_then(|n| wattr(n, "val")).unwrap_or_default().to_string();
                let column = child(fmd, "column").and_then(|n| wattr(n, "val")).and_then(|v| v.parse().ok()).unwrap_or(0);
                if !name.is_empty() || !mapped_name.is_empty() {
                    out.push(ibis_doc_model::merge::FieldMapData { name, mapped_name, column });
                }
            }
            out
        })
        .unwrap_or_default();
    // 禁則文字の設定: the lists for Japanese (`w:lang` ja…).
    let kinsoku_list = |name: &str| -> Option<String> {
        let xml = part_of("/settings").and_then(|p| package.read_xml(&p).ok())?;
        let doc = roxmltree::Document::parse(&xml).ok()?;
        doc.descendants().find(|n| n.is_element() && n.tag_name().name() == name && wattr(*n, "lang").is_some_and(|l| l.starts_with("ja"))).and_then(|n| wattr(n, "val")).map(str::to_string)
    };
    let (no_line_start, no_line_end) = (kinsoku_list("noLineBreaksBefore"), kinsoku_list("noLineBreaksAfter"));
    // 禁則処理の方式 (Word options / w:strictFirstAndLastChars, DOCX-JA-010, ECMA-376 Part 1 §17.15.1.84).
    let strict_first_and_last_chars = settings_on("strictFirstAndLastChars");
    let balance_single_double_byte_width = settings_on("balanceSingleByteDoubleByteWidth");
    let wp_justification = settings_on("wpJustification");
    let ul_trail_space = settings_on("ulTrailSpace");
    let adjust_line_height_in_table = settings_on("adjustLineHeightInTable");
    let do_not_use_html_paragraph_auto_spacing = settings_on("doNotUseHTMLParagraphAutoSpacing");
    let split_pg_break_and_para_mark = settings_on("splitPgBreakAndParaMark");
    let no_tab_hang_ind = settings_on("noTabHangInd");
    let decimal_symbol = part_of("/settings").and_then(|p| package.read_xml(&p).ok()).and_then(|xml| {
        let doc = roxmltree::Document::parse(&xml).ok()?;
        let val = doc
            .descendants()
            .find(|n| n.is_element() && n.tag_name().name() == "decimalSymbol")
            .and_then(|n| wattr(n, "val"))?;
        val.chars().next()
    });
    // A file that names no mode (no `compatibilityMode`, no `w:compat`, no settings part) is laid out as Word lays it out, as mode 12 (Windows Word's PDFs of ten justified
    // paragraphs in Times New Roman: a file that names none breaks every line where modes 12 and 14 do, and mode 15 takes a word more into some; K0192 Phase H8 H8-4). Only
    // the layout reads this: `compatibility_mode` keeps what the file says, for the save and the 互換モード of the title.
    let compat_mode = part_of("/settings")
        .and_then(|p| package.read_xml(&p).ok())
        .and_then(|xml| named_compatibility_mode(&xml))
        .or(Some(ibis_doc_model::UNNAMED_COMPAT_MODE));
    // The font table's typefaces (`w:font`): alternate names, character set, family, pitch, panose and the embedded font files.
    let font_table_part = part_of("/fontTable");
    let (font_table, embedded_fonts) = font_table_part.as_deref().map(|p| read_font_table(&package, p)).unwrap_or_default();
    // A document with no settings is read as Word does: as `characterSpacingControl`'s default, doNotCompress (ECMA-376
    // Part 1 17.15.1.18): Word's PDF of test/github-issue/54/issue54-symbols.docx (no settings part) keeps every bracket of
    // （）〔〕［］ a full em, which compressPunctuation would squeeze.
    let spacing_control = setting("characterSpacingControl").and_then(|n| wattr(n, "val"));
    let compress_punctuation = spacing_control.is_some_and(|v| v.starts_with("compressPunctuation"));
    let compress_kana = spacing_control == Some("compressPunctuationAndJapaneseKana");
    // 画像の品質と圧縮設定 (Word options / w14:defaultImageDpi, w14:discardImageEditingData, doNotAutoCompressPictures, DOCX-OPTIONS-011).
    let do_not_compress_images = settings_on("doNotAutoCompressPictures");
    let default_image_dpi = setting_val("defaultImageDpi").and_then(|v| v.parse::<u32>().ok());
    let discard_image_editing_data = settings_on("discardImageEditingData");
    // 自動回復用データの保存間隔 (Word options / w:saveFrequency, DOCX-OPTIONS-012, ECMA-376 Part 1 §17.15.1.72).
    let save_frequency = setting_val("saveFrequency").and_then(|v| v.parse::<u32>().ok());
    // フォントの埋め込み設定 (Word options / w:embedTrueTypeFonts, w:embedSystemFonts, w:saveSubsetFonts, DOCX-OPTIONS-013, ECMA-376 Part 1 §17.15.1.34, 35, 75).
    let embed_true_type_fonts = settings_on("embedTrueTypeFonts");
    let embed_system_fonts = settings_on("embedSystemFonts");
    let save_subset_fonts = settings_on("saveSubsetFonts");
    // 互換性オプション (Word options / w:compat, w:compatSetting, w:useFELayout, w:doNotExpandShiftReturn, DOCX-OPTIONS-013).
    let compatibility_mode = settings_text.as_deref().and_then(named_compatibility_mode);
    let (use_fe_layout, do_not_expand_shift_return) = (settings_on("useFELayout"), settings_on("doNotExpandShiftReturn"));
    // ページの色: Word shows it only with displayBackgroundShape.
    let page_background_hidden = child(root, "background").is_some() && !settings_on("displayBackgroundShape");
    let page_color = child(root, "background")
        .filter(|_| settings_on("displayBackgroundShape"))
        .and_then(|b| match wattr(b, "themeColor") {
            Some(t) => theme_color(&theme, t, wattr(b, "themeTint"), wattr(b, "themeShade")).or_else(|| wattr(b, "color").and_then(hex)),
            None => wattr(b, "color").and_then(hex),
        });
    let mut page = page;
    // The settings' note settings (the document's), where the last
    // section names none of its own.
    let mut doc_variables = std::collections::BTreeMap::new();
    let mut view_mode = ibis_doc_model::DocumentViewMode::Print;
    let mut view_mode_explicit = false;
    let mut protection = ibis_doc_model::DocumentProtection::None;
    let mut formatting_protection = false;
    if let Some(settings) = &settings_doc {
        if let Some(prot) = child(settings.root_element(), "documentProtection") {
            let enforced = wattr(prot, "enforcement").map_or(true, |v| v != "0" && v != "false");
            if enforced {
                if let Some(edit) = wattr(prot, "edit") {
                    protection = ibis_doc_model::DocumentProtection::from_wedit(edit);
                }
                formatting_protection = wattr(prot, "formatting").is_some_and(|v| v != "0" && v != "false" && v != "off");
            }
        }
        if let Some(v) = child(settings.root_element(), "view").and_then(|v| wattr(v, "val")) {
            view_mode = ibis_doc_model::DocumentViewMode::from_wval(v);
            view_mode_explicit = true;
        }
        let own = |name: &str| sect.is_some_and(|s| child(s, name).is_some());
        // The notes' number format and place (`w:numFmt`, `w:pos`) of settings.xml's `w:footnotePr` and `w:endnotePr` are not Word's: its PDFs of a document with them there
        // only (`v-p-kanji-set`, `v-p-beneath-set`, #188) show Arabic numbers at the page's side, as with none; it reads them from the section's properties.
        if let Some(n) = child(settings.root_element(), "footnotePr").filter(|_| !own("footnotePr")) {
            let base = page.footnotes;
            page.footnotes = ibis_doc_model::NoteSettings { format: base.format, position: base.position, ..note_settings(n, base) };
        }
        if let Some(n) = child(settings.root_element(), "endnotePr").filter(|_| !own("endnotePr")) {
            let base = page.endnotes;
            page.endnotes = ibis_doc_model::NoteSettings { format: base.format, position: base.position, ..note_settings(n, base) };
        }
        if let Some(vars) = child(settings.root_element(), "docVars") {
            for v in children(vars, "docVar") {
                if let (Some(name), Some(val)) = (wattr(v, "name"), wattr(v, "val")) {
                    doc_variables.insert(name.to_string(), val.to_string());
                }
            }
        }
    }
    page.mirror_margins = mirror_margins || multiple_pages.is_mirrored();
    page.multiple_pages = multiple_pages;
    page.book_fold_sheets = book_fold_sheets;
    page.gutter_at_top = gutter_at_top;
    page.drawing_grid = drawing_grid;
    for block in blocks.iter_mut() {
        if let Block::Paragraph(p) = block
            && let Some(section) = p.section.as_mut()
        {
            let section = Arc::make_mut(section);
            section.page.mirror_margins = page.mirror_margins;
            section.page.multiple_pages = multiple_pages;
            section.page.book_fold_sheets = book_fold_sheets;
            section.page.gutter_at_top = gutter_at_top;
            section.page.drawing_grid = drawing_grid;
            if let Some(r) = section.page_revision.as_mut() {
                with_settings(&mut r.before, &section.page);
            }
        }
    }

    let properties = crate::package::read_doc_properties(&package);
    let mark_as_final = properties.custom.iter().any(|p| p.name == "_MarkAsFinal" && matches!(p.value, ibis_doc_model::CustomPropertyValue::Bool(true)));

    let mut document = FlowDocument {
        file_name: None,
        file_size: Some(package.file_len() as u64),
        page,
        // Its page setup changed as a tracked change (#396 S6).
        page_revision: sect.and_then(page_revision).map(|mut r| {
            with_settings(&mut r.before, &page);
            r
        }),
        header,
        footer,
        body: blocks,
        header_first,
        footer_first,
        header_even,
        footer_even,
        title_page,
        even_and_odd,
        default_tab_stop,
        page_number_format,
        page_chapter,
        restart_numbering,
        linked,
        footnotes,
        endnotes,
        comments,
        track_changes,
        styles: Arc::new(styles),
        id_floor,
        watermark,
        genko,
        section_watermarks,
        page_color,
        page_background_hidden,
        paragraph_spacing_preset: None,
        style_set_preset: None,
        show_field_codes: false,
        form_design_mode: false,
        properties,
        bound,
        mark_as_final,
        read_only_recommended,
        no_line_start,
        no_line_end,
        strict_first_and_last_chars,
        compress_punctuation,
        compress_kana,
        exact_line_baseline_em: None,
        exact_line_grow_mode: ibis_doc_model::ExactLineGrowMode::Continuous,
        font_table,
        balance_single_double_byte_width,
        wp_justification,
        ul_trail_space,
        adjust_line_height_in_table,
        do_not_use_html_paragraph_auto_spacing,
        split_pg_break_and_para_mark,
        no_tab_hang_ind,
        decimal_symbol,
        compat_mode,
        do_not_shade_form_data: settings_on("doNotShadeFormData"),
        do_not_display_page_boundaries: settings_on("doNotDisplayPageBoundaries"),
        theme_font_lang,
        theme_fonts: theme_doc.as_ref().map(|_| theme.font_names()),
        update_fields,
        note_separators,
        note_separator_blocks,
        // A .docx's notes: an empty last paragraph is the note's own (`ibis_odf` marks the ones it read from an .odt).
        odt_reader_note_paragraphs: Default::default(),
        mail_merge_type,
        mail_merge_field_map,
        lock_tracking,
        doc_variables,
        attached_template,
        link_styles,
        view_mode,
        view_mode_explicit,
        protection,
        formatting_protection,
        interaction_mode: if view_mode == ibis_doc_model::DocumentViewMode::Reading || protection == ibis_doc_model::DocumentProtection::ReadOnly {
            ibis_doc_model::DocumentInteractionMode::Viewing
        } else if track_changes {
            ibis_doc_model::DocumentInteractionMode::Reviewing
        } else {
            ibis_doc_model::DocumentInteractionMode::Editing
        },
        do_not_compress_images,
        default_image_dpi,
        discard_image_editing_data,
        save_frequency,
        embed_true_type_fonts,
        embed_system_fonts,
        save_subset_fonts,
        compatibility_mode,
        use_fe_layout,
        do_not_expand_shift_return,
        shape_groups,
        inline_group_extents,
        floating_group_wrap,
        empty_shape_text,
    };
    crate::docx_box::number_the_boxes(&mut document);
    let document = Arc::new(document);
    let id = presentation.new_slide_id();
    let mut slide = Slide::new(id);
    let shape = presentation.new_shape_id();
    slide.shapes.push(Shape {
        id: shape,
        frame: ibis_doc_model::EmuRect::new(0, 0, page.size.width, page.size.height),
        rotation: 0,
        flip_h: false,
        flip_v: false,
        kind: ShapeKind::Page { document: document.clone(), index: 0 },
        floating: None,
    });
    presentation.slides.push(slide);
    presentation.theme_colors = theme.colors();
    presentation.theme_fonts = Some(theme.fonts());
    presentation.theme_effects = theme.fmt_scheme_name.clone();
    presentation.fonts = embedded_fonts;
    presentation.cmyk = part_of("/settings").and_then(|p| package.read_xml(&p).ok()).map(|xml| crate::save::pptx_cmyk::read_cmyk_in_text(&xml)).unwrap_or_default();
    // The zoom the file was saved at (`w:zoom/@w:percent`, GitHub issue #237).
    // `w:val` of `bestFit`, `fullPage` or `textFit` is the file asking to be fitted to the window (Word fits whatever `w:percent` says).
    let zoom = setting("zoom");
    presentation.view_fit = zoom.and_then(|n| wattr(n, "val")).is_some_and(|v| matches!(v.trim(), "bestFit" | "fullPage" | "textFit"));
    presentation.view_zoom = if presentation.view_fit { None } else { zoom.and_then(|n| wattr(n, "percent")).and_then(|p| p.trim().parse::<u16>().ok()).filter(|&p| p > 0) };
    presentation.flow = Some(document);
    presentation.modify_verifier = modify_verifier;
    Ok((presentation, sources))
}

/// The typefaces of `word/fontTable.xml` and the font files it embeds (`w:embedRegular`, `w:embedBold`, `w:embedItalic`,
/// `w:embedBoldItalic`: obfuscated `.odttf` parts, ECMA-376 Part 1 §17.8.1).
fn read_font_table(package: &Package, part: &str) -> (std::collections::BTreeMap<String, ibis_doc_model::FontTableEntry>, Vec<ibis_doc_model::EmbeddedFont>) {
    let mut table = std::collections::BTreeMap::new();
    let mut fonts = Vec::new();
    let Ok(xml) = package.read_xml(part) else { return (table, fonts) };
    let Ok(doc) = roxmltree::Document::parse(&xml) else { return (table, fonts) };
    let rels = package.relationships(part).unwrap_or_default();
    let val = |f: Node, name: &str| f.children().find(|c| c.is_element() && c.tag_name().name() == name).and_then(|c| c.attributes().find(|a| a.name() == "val").map(|a| a.value().to_string()));
    for f in doc.descendants().filter(|n| n.is_element() && n.tag_name().name() == "font") {
        let Some(name) = f.attributes().find(|a| a.name() == "name").map(|a| a.value().to_string()) else { continue };
        let entry = ibis_doc_model::FontTableEntry {
            // One name, the whole value: Word does not take a list apart at its commas (Windows Word 16.0.20625, modes 14 and 15: `Zzz Not Here,Arial`, `Arial,Zzz Not Here`,
            // `Arial, Times New Roman` and `Verdana,Arial` are all drawn as a typeface not installed is, in Calibri with its line; `Arial` alone in Arial;
            // `tasks/scratch/k0192-alt`, `test/fixtures/k0192-0814/alt-list-*`).
            alt_names: val(f, "altName").map(|v| v.trim().to_string()).filter(|n| !n.is_empty()).into_iter().collect(),
            charset: val(f, "charset").and_then(|v| u8::from_str_radix(v.trim(), 16).ok()),
            family: val(f, "family").unwrap_or_default(),
            pitch: val(f, "pitch").unwrap_or_default(),
            panose: val(f, "panose1").unwrap_or_default(),
            csb0: f.children().find(|c| c.is_element() && c.tag_name().name() == "sig").and_then(|c| c.attributes().find(|a| a.name() == "csb0")).and_then(|a| u32::from_str_radix(a.value().trim(), 16).ok()),
        };
        for (tag, bold, italic) in [("embedRegular", false, false), ("embedBold", true, false), ("embedItalic", false, true), ("embedBoldItalic", true, true)] {
            let Some(embed) = f.children().find(|c| c.is_element() && c.tag_name().name() == tag) else { continue };
            let attr = |n: &str| embed.attributes().find(|a| a.name() == n).map(|a| a.value());
            let (Some(id), Some(key)) = (attr("id"), attr("fontKey")) else { continue };
            let Some(rel) = rels.get(id) else { continue };
            let Ok(mut data) = package.read(&rel.target) else { continue };
            if !deobfuscate_font(&mut data, key) {
                continue;
            }
            fonts.push(ibis_doc_model::EmbeddedFont { typeface: name.clone(), bold, italic, data: data.into() });
        }
        table.insert(name, entry);
    }
    (table, fonts)
}

/// Restores an obfuscated embedded font (`.odttf`, ECMA-376 Part 1 §17.8.1): the GUID of `w:fontKey`, its 16 bytes taken from the
/// last hex digit pair to the first, is XORed over each of the first 32 bytes of the file. False when the key is not a GUID.
pub(crate) fn deobfuscate_font(data: &mut [u8], font_key: &str) -> bool {
    let hex: Vec<u8> = font_key.bytes().filter(|b| b.is_ascii_hexdigit()).collect();
    if hex.len() != 32 {
        return false;
    }
    let mut key = [0u8; 16];
    for (i, pair) in hex.chunks(2).enumerate() {
        let digit = |c: u8| (c as char).to_digit(16).unwrap_or(0) as u8;
        key[15 - i] = digit(pair[0]) << 4 | digit(pair[1]);
    }
    for (i, byte) in data.iter_mut().take(32).enumerate() {
        *byte ^= key[i % 16];
    }
    true
}

#[cfg(test)]
mod namespace_tests {

    // The mode is read whatever the order of the attributes (Google Docs writes `w:val` first: #400's d15 and d17, K0192), and not from another setting's `w:val`.
    #[test]
    fn the_compatibility_mode_is_read_whatever_the_order_of_its_attributes() {
        let w = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;
        let named = |compat: &str| super::named_compatibility_mode(&format!("<w:settings {w}><w:compat>{compat}</w:compat><w:defaultTabStop w:val=\"720\"/></w:settings>"));
        assert_eq!(named(r#"<w:compatSetting w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word" w:val="15"/>"#), Some(15));
        assert_eq!(named(r#"<w:compatSetting w:val="15" w:name="compatibilityMode" w:uri="http://schemas.microsoft.com/office/word"/>"#), Some(15));
        assert_eq!(named(r#"<w:compatSetting w:name="overrideTableStyleFontSizeAndJustification" w:val="1"/><w:compatSetting w:val="14" w:name="compatibilityMode"/>"#), Some(14));
        assert_eq!(named(r#"<w:compatSetting w:name="compatibilityMode"/>"#), None);
        assert_eq!(named(""), None);
        let strict = r#"<w:settings xmlns:w="http://purl.oclc.org/ooxml/wordprocessingml/main"><w:compat><w:compatSetting w:val="15" w:name="compatibilityMode"/></w:compat></w:settings>"#;
        assert_eq!(super::named_compatibility_mode(strict), Some(15));
        assert_eq!(super::compatibility_mode(&format!("<w:settings {w}/>")), 12);
    }

    // A document with no theme part is drawn with Word 365's own default theme (Windows Word's PDF of the probes of GitHub issue #309: `accent1` is #156082, not Office 2013's #4472C4).
    #[test]
    fn a_document_with_no_theme_part_has_word_365_default_theme_colours() {
        let theme = crate::theme::Theme::word_default();
        assert_eq!(theme.color("accent1"), Some(Rgb(0x156082)));
        assert_eq!(theme.color("accent4"), Some(Rgb(0x0F9ED5)));
        let xml = r#"<w14:shadow xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w14:schemeClr w14:val="accent1"/></w14:shadow>"#;
        let doc = roxmltree::Document::parse(xml).unwrap();
        assert_eq!(super::w14color(doc.root_element(), &theme).map(|c| c.0), Some(Rgb(0x156082)));
    }

    // GitHub issue #290 reopen T34: a document whose package has no theme part shows Word's own default colours (Microsoft 365's "Office"), in the model the colour
    // pickers take their tables from, not 2013's.
    #[test]
    fn issue290r_t34_no_theme_part() {
        let mut package = ibis_ooxml::Package::open(crate::blank::blank_file(crate::Kind::Document).unwrap()).unwrap();
        for rel in package.relationships("word/document.xml").unwrap() {
            if rel.kind.ends_with("/theme") {
                package.remove_relationship("word/document.xml", &rel.id).unwrap();
            }
        }
        package.remove_override("word/theme/theme1.xml").unwrap();
        package.remove("word/theme/theme1.xml");
        let opened = crate::read_docx(&package.save(ibis_ooxml::SaveOptions::default()).unwrap()).unwrap();
        let colour = |name: &str| opened.theme_colors.iter().find(|(n, _)| n == name).map(|(_, c)| c.0);
        assert_eq!(colour("dk2"), Some(0x0E2841));
        assert_eq!(colour("accent1"), Some(0x156082));
        assert_eq!(colour("accent6"), Some(0x4EA72E));
    }

    // The colours of Word's text effects name theme colours with modifiers (GitHub issue #309: accent4 with lumMod 60 % and lumOff 40 % was left out, so the effect was not drawn).
    #[test]
    fn a_text_effect_colour_may_be_a_theme_colour_with_modifiers() {
        let xml = r#"<w14:shadow xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"><w14:schemeClr w14:val="accent4"><w14:lumMod w14:val="60000"/><w14:lumOff w14:val="40000"/><w14:alpha w14:val="50000"/></w14:schemeClr></w14:shadow>"#;
        let doc = roxmltree::Document::parse(xml).unwrap();
        let (rgb, alpha) = super::w14color(doc.root_element(), &crate::theme::Theme::default()).expect("a colour");
        // Office's accent 4 (FFC000) lightened to 70 % luminance: FFD966; half opaque.
        let (r, g, b) = (rgb.r() as i32, rgb.g() as i32, rgb.b() as i32);
        assert!((r - 0xff).abs() <= 2 && (g - 0xd9).abs() <= 3 && (b - 0x66).abs() <= 3, "{:06x}", rgb.0);
        assert_eq!(alpha, 128);
    }
    use super::*;

    #[test]
    fn a_document_without_settings_does_not_compress_punctuation() {
        if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
        // characterSpacingControl's default is doNotCompress (ECMA-376 Part 1 17.15.1.18): Word's PDF of a document with no
        // settings part (test/github-issue/54/issue54-symbols.docx) keeps every bracket of （）〔〕 a full em.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = std::fs::read(root.join("test/editing/docx-report.docx")).unwrap();
        let mut package = ibis_ooxml::Package::open(source).unwrap();
        package.set_bytes("word/settings.xml", br#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:characterSpacingControl w:val="compressPunctuation"/></w:settings>"#.to_vec());
        let with = package.save(ibis_ooxml::SaveOptions::default()).unwrap();
        assert!(crate::read_docx(&with).unwrap().flow.unwrap().compress_punctuation);
        package.remove("word/settings.xml");
        let without = package.save(ibis_ooxml::SaveOptions::default()).unwrap();
        assert!(!crate::read_docx(&without).unwrap().flow.unwrap().compress_punctuation);
    }

    /// A shape of a document is drawn no thinner than 0.14 pt (Word's XPS of `w="0"`, 1, 1270 and 1778: 0.14; 1905: 0.15; no `w`: 0.75; issue #189), and the
    /// model keeps the file's `w`.
    #[test]
    fn a_shape_outline_is_drawn_no_thinner_than_014_pt() {
        if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = std::fs::read(root.join("test/editing/docx-report.docx")).unwrap();
        let mut package = ibis_ooxml::Package::open(source).unwrap();
        let shape = |id: u32, ln: &str| {
            format!(r#"<w:p><w:r><w:drawing><wp:anchor distT="0" distB="0" distL="0" distR="0" simplePos="0" relativeHeight="{id}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionH><wp:positionV relativeFrom="page"><wp:posOffset>0</wp:posOffset></wp:positionV><wp:extent cx="900000" cy="900000"/><wp:effectExtent l="0" t="0" r="0" b="0"/><wp:wrapNone/><wp:docPr id="{id}" name="s{id}"/><wp:cNvGraphicFramePr/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingShape"><wps:wsp><wps:cNvSpPr/><wps:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="900000" cy="900000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/>{ln}</wps:spPr><wps:bodyPr/></wps:wsp></a:graphicData></a:graphic></wp:anchor></w:drawing></w:r></w:p>"#)
        };
        let line = |w: &str| format!(r#"<a:ln{w}><a:solidFill><a:srgbClr val="000000"/></a:solidFill></a:ln>"#);
        let paragraphs = [(1, line(r#" w="0""#)), (2, line(r#" w="1270""#)), (3, line(r#" w="1905""#)), (4, line(""))].iter().map(|(i, ln)| shape(*i, ln)).collect::<String>();
        let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
        let at = xml.rfind("<w:sectPr").unwrap();
        let xml = format!("{}{}{}", &xml[..at], paragraphs, &xml[at..]);
        package.set_bytes("word/document.xml", xml.into_bytes());
        let data = package.save(ibis_ooxml::SaveOptions::default()).unwrap();
        let doc = crate::read_docx(&data).unwrap().flow.unwrap();
        let mut strokes = Vec::new();
        for block in &doc.body {
            if let ibis_doc_model::Block::Paragraph(p) = block {
                for run in &p.runs {
                    if let FlowRunKind::Shape(shape) = &run.kind
                        && let ShapeKind::Auto(a) = &shape.kind
                        && let Some(s) = &a.stroke
                    {
                        strokes.push((s.width, s.drawn_width()));
                    }
                }
            }
        }
        assert_eq!(strokes, vec![(0, 1_778), (1_270, 1_778), (1_905, 1_905), (9_525, 9_525)]);
    }

    /// The side margins of a table's cells with no `tblStyle`, `tblCellMar` or `tcMar` (Windows Word's XPS, one factor at a time,
    /// `tasks/doc/requests/2026-11-18-227-margin-s1-result.md`): 108 twips only where a `w:default="1"` table style is in the file; no styles.xml, an empty one, and one with
    /// only a paragraph style, give 0.48 pt (Word's PDFs, K0145; the XPS did not part it from 0).
    #[test]
    fn a_tables_side_margins_are_108_with_a_default_table_style_else_0_48_pt() {
        if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = std::fs::read(root.join("test/editing/docx-report.docx")).unwrap();
        let w = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let normal_table = r#"<w:style w:type="table" w:default="1" w:styleId="TableNormal"><w:name w:val="Normal Table"/><w:tblPr><w:tblInd w:w="0" w:type="dxa"/><w:tblCellMar><w:top w:w="0" w:type="dxa"/><w:left w:w="108" w:type="dxa"/><w:bottom w:w="0" w:type="dxa"/><w:right w:w="108" w:type="dxa"/></w:tblCellMar></w:tblPr></w:style>"#;
        let paragraph = r#"<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>"#;
        let styles = |body: &str| Some(format!(r#"<w:styles xmlns:w="{w}">{body}</w:styles>"#));
        let cases: [(&str, Option<String>, i64); 4] = [
            ("no styles.xml", None, NO_TABLE_STYLE_SIDE_MARGIN),
            ("an empty styles.xml", styles(""), NO_TABLE_STYLE_SIDE_MARGIN),
            ("a paragraph style only", styles(paragraph), NO_TABLE_STYLE_SIDE_MARGIN),
            ("a default table style", styles(&format!("{paragraph}{normal_table}")), 108 * EMU_PER_TWIP),
        ];
        for (what, styles, margin) in cases {
            let mut package = ibis_ooxml::Package::open(source.clone()).unwrap();
            match styles {
                Some(xml) => package.set_bytes("word/styles.xml", xml.into_bytes()),
                None => package.remove("word/styles.xml"),
            }
            let table = r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="5000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#;
            let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
            let at = xml.rfind("<w:sectPr").unwrap();
            package.set_bytes("word/document.xml", format!("{}{}{}", &xml[..at], table, &xml[at..]).into_bytes());
            let data = package.save(ibis_ooxml::SaveOptions::default()).unwrap();
            let doc = crate::read_docx(&data).unwrap().flow.unwrap();
            let cell = doc.body.iter().rev().find_map(|b| match b { ibis_doc_model::Block::Table(t) => t.rows.first().and_then(|r| r.cells.first()).cloned(), _ => None }).expect("the table");
            assert_eq!((cell.margins[1], cell.margins[3]), (margin, margin), "{what}");
        }
    }

    /// Where a table's left edge is before Word 2013's mode with no default table style and a `tblCellMar` of 10 pt (Word's PDF, K0145): with no `tblInd` the
    /// edge is at the margin (the model's indent 0); a `tblInd` of 0 puts the first cell's text there (the edge 10 pt out).
    #[test]
    fn a_table_without_tbl_ind_has_its_edge_at_the_margin() {
        if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = std::fs::read(root.join("test/editing/docx-report.docx")).unwrap();
        for (ind, indent) in [("", 0), (r#"<w:tblInd w:w="0" w:type="dxa"/>"#, -200 * EMU_PER_TWIP)] {
            let mut package = ibis_ooxml::Package::open(source.clone()).unwrap();
            package.remove("word/styles.xml");
            package.remove("word/settings.xml");
            let table = format!(r#"<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="dxa"/>{ind}<w:tblCellMar><w:left w:w="200" w:type="dxa"/><w:right w:w="200" w:type="dxa"/></w:tblCellMar></w:tblPr><w:tblGrid><w:gridCol w:w="5000"/></w:tblGrid><w:tr><w:tc><w:tcPr><w:tcW w:w="5000" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>a</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#);
            let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
            let at = xml.rfind("<w:sectPr").unwrap();
            package.set_bytes("word/document.xml", format!("{}{}{}", &xml[..at], table, &xml[at..]).into_bytes());
            let data = package.save(ibis_ooxml::SaveOptions::default()).unwrap();
            let doc = crate::read_docx(&data).unwrap().flow.unwrap();
            let t = doc.body.iter().rev().find_map(|b| match b { ibis_doc_model::Block::Table(t) => Some(t.clone()), _ => None }).expect("the table");
            assert_eq!(t.indent, indent, "tblInd {ind:?}");
        }
    }

    #[test]
    fn story_references_require_relationship_namespace() {
        if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let source = std::fs::read(root.join("test/editing/docx-report.docx")).unwrap();
        let reference = crate::read_docx(&source).unwrap();
        for variant in 0..3 {
            let data = crate::test_files::docx_with_story_relationship_namespace(&source, variant);
            let input = root.join(format!(
                "target/scenario-input/docx-story-namespace-{variant}.docx"
            ));
            std::fs::create_dir_all(input.parent().unwrap()).unwrap();
            std::fs::write(input, &data).unwrap();
            let actual = crate::read_docx(&data).unwrap();
            let mut expected = reference.flow.clone();
            if let Some(doc) = expected.as_mut() {
                let doc = Arc::make_mut(doc);
                doc.file_size = actual.flow.as_ref().and_then(|f| f.file_size);
            }
            assert!(
                actual.flow == expected,
                "correct header/footer relationship URI, variant {variant}"
            );
        }
    }

    #[test]
    fn inline_picture_extent_is_unqualified() {
        if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../test/editing/docx-paste-source.docx");
        let data = std::fs::read(path).unwrap();
        let xml = crate::test_files::part_text(&data, "word/document.xml").unwrap();
        let source = Document::parse(&xml).unwrap();
        let expected: Vec<EmuSize> = source.descendants().filter(|n| n.is_element() && n.tag_name().namespace() == Some("http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing") && n.tag_name().name() == "extent")
            .map(|n| EmuSize::new(n.attribute("cx").unwrap().parse().unwrap(), n.attribute("cy").unwrap().parse().unwrap())).collect();
        assert!(!expected.is_empty());
        let presentation = crate::read_docx(&data).unwrap();
        let flow = presentation.flow.unwrap();
        let actual: Vec<EmuSize> = flow
            .body
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph(p) => Some(p),
                _ => None,
            })
            .flat_map(|p| &p.runs)
            .filter_map(|r| match r.kind {
                FlowRunKind::Picture { size, .. } => Some(size),
                _ => None,
            })
            .collect();
        assert_eq!(
            actual, expected,
            "wp:extent cx/cy have no attribute namespace"
        );
    }

    /// A Word picture's shadow and reflection (`pic:spPr/a:effectLst`) are read as a slide's picture's are (one reader of DrawingML effects).
    #[test]
    fn a_pictures_shadow_and_reflection_are_read_like_a_slides() {
        if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/docx-paste-source.docx");
        let data = crate::test_files::docx_with_picture_effects(&std::fs::read(path).unwrap());
        let flow = crate::read_docx(&data).unwrap().flow.unwrap();
        let look = flow
            .body
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph(p) => Some(p),
                _ => None,
            })
            .flat_map(|p| &p.runs)
            .find_map(|r| match &r.kind {
                FlowRunKind::Picture { look, .. } => Some(look.clone()),
                _ => None,
            })
            .expect("a picture");
        let shadow = look.shadow.expect("the shadow");
        assert_eq!((shadow.blur, shadow.distance, shadow.direction), (50_800, 38_100, 2_700_000));
        let reflection = look.reflection.expect("the reflection");
        assert_eq!((reflection.start_alpha, reflection.end_alpha, reflection.end_pos, reflection.sy), (50_000, 300, 35_000, -100_000));
    }

    #[test]
    fn relationship_attributes_require_namespace() {
        let ns = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
        let cases = [
            (
                "standard-first",
                r#"r:id="Good" f:id="Wrong""#,
                Some("Good"),
                ns,
            ),
            (
                "foreign-first",
                r#"f:id="Wrong" r:id="Good""#,
                Some("Good"),
                ns,
            ),
            ("foreign-only", r#"f:id="Wrong""#, None, ns),
            ("unqualified", r#"id="Wrong""#, None, ns),
            (
                "alternate-prefix",
                r#"q:id="Good" f:id="Wrong""#,
                Some("Good"),
                ns,
            ),
            ("forged-prefix", r#"r:id="Wrong""#, None, "urn:foreign"),
        ];
        for (name, attrs, expected, r_namespace) in cases {
            for attribute in ["id", "embed"] {
                let attrs = attrs.replace("id=", &format!("{attribute}="));
                let xml = format!(
                    r#"<root xmlns:r="{r_namespace}" xmlns:q="{ns}" xmlns:f="urn:foreign" {attrs}/>"#
                );
                let doc = Document::parse(&xml).unwrap();
                assert_eq!(
                    rattr(doc.root_element(), attribute),
                    expected,
                    "{name}/{attribute}"
                );
            }
        }
    }

    // XML accessor negatives are not adopted as valid Office fixtures.
    #[test]
    fn word_attributes_require_namespace() {
        let ns = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
        let standard = r#"w:author="Word" w:date="2026-10-01T00:00:00Z" w:id="941""#;
        let foreign = r#"f:author="Wrong" f:date="Wrong" f:id="1""#;
        let cases = [
            (
                "standard-first",
                "w",
                format!("{standard} {foreign}"),
                true,
                ns,
            ),
            (
                "foreign-first",
                "w",
                format!("{foreign} {standard}"),
                true,
                ns,
            ),
            ("foreign-only", "w", foreign.to_string(), false, ns),
            (
                "unqualified",
                "w",
                r#"author="Wrong" date="Wrong" id="1""#.to_string(),
                false,
                ns,
            ),
            (
                "alternate-prefix",
                "w",
                standard.replace("w:", "x:"),
                true,
                ns,
            ),
            (
                "forged-word-prefix",
                "x",
                standard.to_string(),
                false,
                "urn:ibis:test:foreign",
            ),
        ];
        let mut failures = Vec::new();
        for (name, prefix, attrs, has_standard, word_binding) in cases {
            let xml = format!(
                r#"<{prefix}:ins xmlns:w="{word_binding}" xmlns:x="{ns}" xmlns:f="urn:ibis:test:foreign" {attrs}/>"#
            );
            let doc = Document::parse(&xml).unwrap();
            let node = doc.root_element();
            let expected = if has_standard {
                (Some("Word"), Some("2026-10-01T00:00:00Z"), Some("941"))
            } else {
                (None, None, None)
            };
            let actual = (
                wattr(node, "author"),
                wattr(node, "date"),
                wattr(node, "id"),
            );
            if actual != expected {
                failures.push(name);
            }
        }
        assert!(
            failures.is_empty(),
            "namespace attribute counterexamples: {failures:?}"
        );
    }

    #[test]
    fn word_theme_color_hybrid_modulation() {
        let theme_xml = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme">
            <a:themeElements>
                <a:clrScheme name="Office">
                    <a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>
                    <a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>
                    <a:dk2><a:srgbClr val="44546A"/></a:dk2>
                    <a:lt2><a:srgbClr val="E7E6E6"/></a:lt2>
                    <a:accent1><a:srgbClr val="4472C4"/></a:accent1>
                    <a:accent2><a:srgbClr val="ED7D31"/></a:accent2>
                    <a:accent3><a:srgbClr val="A5A5A5"/></a:accent3>
                    <a:accent4><a:srgbClr val="FFC000"/></a:accent4>
                    <a:accent5><a:srgbClr val="5B9BD5"/></a:accent5>
                    <a:accent6><a:srgbClr val="70AD47"/></a:accent6>
                    <a:hlink><a:srgbClr val="0563C1"/></a:hlink>
                    <a:folHlink><a:srgbClr val="954F72"/></a:folHlink>
                </a:clrScheme>
            </a:themeElements>
        </a:theme>"#;
        let doc = Document::parse(theme_xml).unwrap();
        let theme = Theme::read(doc.root_element());

        // 1. DCLR-00004: dark1 (000000) with themeFillTint="99" (0.6)
        // Word uses sRGB gamma direct interpolation:
        // c = 0 + (255 - 0) * (1 - 0.6) = 102 (0x66)
        let tint_dark1 = theme_color(&theme, "dark1", Some("99"), None).expect("tint dark1");
        assert_eq!(tint_dark1, Rgb(0x666666), "Word themeTint dark1 99 must match sRGB gamma direct interpolation (102, 102, 102)");

        // 2. A shade scales the colour's lightness (HSL), as Word does (`FlowThemeColor::resolve`): Word's colour table of the Office 2013 - 2022
        // scheme has Blue, Accent 1, Darker 25% 2F5496 (the channels scaled gave 335593).
        assert_eq!(theme_color(&theme, "accent1", None, Some("BF")), Some(Rgb(0x2f5496)));
        assert_eq!(theme_color(&theme, "accent4", None, Some("BF")), Some(Rgb(0xbf8f00)));
        assert_eq!(theme_color(&theme, "accent6", None, Some("BF")), Some(Rgb(0x538135)));
        assert_eq!(theme_color(&theme, "light1", None, Some("BF")), Some(Rgb(0xbfbfbf)));
    }

    #[test]
    fn word_shading_two_color_patterns() {
        let theme_xml = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:clrScheme name="Office"/></a:themeElements></a:theme>"#;
        let tdoc = Document::parse(theme_xml).unwrap();
        let theme = Theme::read(tdoc.root_element());

        // Two-color stripe: horzStripe with red pattern and yellow fill
        let xml = r#"<w:p xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:pPr><w:shd w:val="horzStripe" w:color="FF0000" w:fill="FFFF00"/></w:pPr></w:p>"#;
        let doc = Document::parse(xml).unwrap();
        let ppr = child(doc.root_element(), "pPr").unwrap();
        let f = para_format(ppr, &theme);
        assert_eq!(f.shading_pattern, Some(Some(ShadingPattern::HorzStripe)));
        assert_eq!(f.shading_color, Some(Some(Rgb(0xff0000))));
        assert_eq!(f.shading_fill, Some(Some(Rgb(0xffff00))));
        // Overall mixed shading color is 50% between red (FF0000) and yellow (FFFF00)
        assert_eq!(f.shading, Some(Some(Rgb(0xff8000))));

        // Standard clear shading should NOT set shading_pattern, shading_color, or shading_fill
        let xml_clear = r#"<w:p xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:pPr><w:shd w:val="clear" w:color="auto" w:fill="00FF00"/></w:pPr></w:p>"#;
        let doc_clear = Document::parse(xml_clear).unwrap();
        let ppr_clear = child(doc_clear.root_element(), "pPr").unwrap();
        let f_clear = para_format(ppr_clear, &theme);
        assert_eq!(f_clear.shading_pattern, None);
        assert_eq!(f_clear.shading_color, None);
        assert_eq!(f_clear.shading_fill, None);
        assert_eq!(f_clear.shading, Some(Some(Rgb(0x00ff00))));
    }

    #[test]
    fn word_underline_theme_color() {
        let theme_xml = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:clrScheme name="Office">
            <a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1>
            <a:lt1><a:sysClr val="window" lastClr="FFFFFF"/></a:lt1>
            <a:dk2><a:srgbClr val="44546A"/></a:dk2>
            <a:lt2><a:srgbClr val="E7E6E6"/></a:lt2>
            <a:accent1><a:srgbClr val="4472C4"/></a:accent1>
            <a:accent2><a:srgbClr val="ED7D31"/></a:accent2>
            <a:accent3><a:srgbClr val="A5A5A5"/></a:accent3>
            <a:accent4><a:srgbClr val="FFC000"/></a:accent4>
            <a:accent5><a:srgbClr val="5B9BD5"/></a:accent5>
            <a:accent6><a:srgbClr val="70AD47"/></a:accent6>
        </a:clrScheme></a:themeElements></a:theme>"#;
        let tdoc = Document::parse(theme_xml).unwrap();
        let theme = Theme::read(tdoc.root_element());

        // Underline with themeColor dark1
        let xml_dark1 = r#"<w:r xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:rPr><w:u w:val="dash" w:themeColor="dark1"/></w:rPr></w:r>"#;
        let doc_dark1 = Document::parse(xml_dark1).unwrap();
        let rpr_dark1 = child(doc_dark1.root_element(), "rPr").unwrap();
        let f_dark1 = run_format(rpr_dark1, &theme);
        assert_eq!(f_dark1.underline, Some(true));
        assert_eq!(f_dark1.underline_style, Some(UnderlineStyle::Dash));
        assert_eq!(f_dark1.underline_color, Some(Some(Rgb(0x000000))));

        // Underline with themeColor accent1 and themeShade BF
        let xml_accent1 = r#"<w:r xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:rPr><w:u w:val="single" w:themeColor="accent1" w:themeShade="BF"/></w:rPr></w:r>"#;
        let doc_accent1 = Document::parse(xml_accent1).unwrap();
        let rpr_accent1 = child(doc_accent1.root_element(), "rPr").unwrap();
        let f_accent1 = run_format(rpr_accent1, &theme);
        assert_eq!(f_accent1.underline, Some(true));
        assert_eq!(f_accent1.underline_color, Some(Some(Rgb(0x2f5496))));

        // Underline with explicit color
        let xml_color = r#"<w:r xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:rPr><w:u w:val="single" w:color="FF0000"/></w:rPr></w:r>"#;
        let doc_color = Document::parse(xml_color).unwrap();
        let rpr_color = child(doc_color.root_element(), "rPr").unwrap();
        let f_color = run_format(rpr_color, &theme);
        assert_eq!(f_color.underline_color, Some(Some(Rgb(0xff0000))));
    }

    #[test]
    fn word_run_border() {
        let theme_xml = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:clrScheme name="Office">
            <a:accent1><a:srgbClr val="4472C4"/></a:accent1>
        </a:clrScheme></a:themeElements></a:theme>"#;
        let tdoc = Document::parse(theme_xml).unwrap();
        let theme = Theme::read(tdoc.root_element());

        // Single border with explicit color
        let xml_single = r#"<w:r xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:rPr><w:bdr w:val="single" w:sz="4" w:space="0" w:color="C00000"/></w:rPr></w:r>"#;
        let doc_single = Document::parse(xml_single).unwrap();
        let rpr_single = child(doc_single.root_element(), "rPr").unwrap();
        let f_single = run_format(rpr_single, &theme);
        let b = f_single.border.expect("has border").expect("some border");
        assert_eq!(b.style, BorderStyle::Single);
        assert_eq!(b.width, 4 * 12_700 / 8);
        assert_eq!(b.color, Rgb(0xc00000));
        assert_eq!(b.space, 0);

        // Nil border
        let xml_nil = r#"<w:r xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:rPr><w:bdr w:val="nil"/></w:rPr></w:r>"#;
        let doc_nil = Document::parse(xml_nil).unwrap();
        let rpr_nil = child(doc_nil.root_element(), "rPr").unwrap();
        let f_nil = run_format(rpr_nil, &theme);
        assert_eq!(f_nil.border, Some(None));

        // Themed double border
        let xml_theme = r#"<w:r xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:rPr><w:bdr w:val="double" w:sz="12" w:space="2" w:themeColor="accent1"/></w:rPr></w:r>"#;
        let doc_theme = Document::parse(xml_theme).unwrap();
        let rpr_theme = child(doc_theme.root_element(), "rPr").unwrap();
        let f_theme = run_format(rpr_theme, &theme);
        let bt = f_theme.border.expect("has border").expect("some border");
        assert_eq!(bt.style, BorderStyle::Double);
        assert_eq!(bt.width, 12 * 12_700 / 8);
        assert_eq!(bt.space, 2 * 12_700);
        assert_eq!(bt.color, Rgb(0x4472c4));
    }

    #[test]
    fn word_jc_alignments() {
        let theme_xml = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:clrScheme name="Office"/></a:themeElements></a:theme>"#;
        let tdoc = Document::parse(theme_xml).unwrap();
        let theme = Theme::read(tdoc.root_element());

        let check = |val: &str| {
            let xml = format!(r#"<w:p xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:pPr><w:jc w:val="{val}"/></w:pPr></w:p>"#);
            let doc = Document::parse(&xml).unwrap();
            let ppr = child(doc.root_element(), "pPr").unwrap();
            para_format(ppr, &theme).align
        };

        assert_eq!(check("both"), Some(FlowAlign::Justify));
        assert_eq!(check("mediumKashida"), Some(FlowAlign::Justify));
        assert_eq!(check("highKashida"), Some(FlowAlign::Justify));
        assert_eq!(check("lowKashida"), Some(FlowAlign::Justify));
        assert_eq!(check("distribute"), Some(FlowAlign::Distribute));
        assert_eq!(check("thaiDistribute"), Some(FlowAlign::Distribute));
        assert_eq!(check("numTab"), Some(FlowAlign::Left));
        assert_eq!(check("left"), Some(FlowAlign::Left));
        assert_eq!(check("start"), Some(FlowAlign::Left));
        assert_eq!(check("center"), Some(FlowAlign::Center));
        assert_eq!(check("right"), Some(FlowAlign::Right));
        assert_eq!(check("end"), Some(FlowAlign::Right));
    }

    #[test]
    fn word_text_alignment() {
        let theme_xml = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:clrScheme name="Office"/></a:themeElements></a:theme>"#;
        let tdoc = Document::parse(theme_xml).unwrap();
        let theme = Theme::read(tdoc.root_element());

        let check = |val: &str| {
            let xml = format!(r#"<w:p xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:pPr><w:textAlignment w:val="{val}"/></w:pPr></w:p>"#);
            let doc = Document::parse(&xml).unwrap();
            let ppr = child(doc.root_element(), "pPr").unwrap();
            para_format(ppr, &theme).text_alignment
        };

        assert_eq!(check("top"), Some(FontAlign::Top));
        assert_eq!(check("center"), Some(FontAlign::Center));
        assert_eq!(check("bottom"), Some(FontAlign::Bottom));
        assert_eq!(check("baseline"), Some(FontAlign::Baseline));
        assert_eq!(check("auto"), Some(FontAlign::Auto));
    }

    #[test]
    fn word_highlight_palette() {
        assert_eq!(highlight("darkGreen"), Some(Rgb(0x006400)));
        assert_eq!(highlight("darkBlue"), Some(Rgb(0x00008b)));
        assert_eq!(highlight("darkCyan"), Some(Rgb(0x008b8b)));
        assert_eq!(highlight("darkRed"), Some(Rgb(0x8b0000)));
        assert_eq!(highlight("darkMagenta"), Some(Rgb(0x8b008b)));
        assert_eq!(highlight("darkGray"), Some(Rgb(0xa9a9a9)));
        assert_eq!(highlight("lightGray"), Some(Rgb(0xd3d3d3)));
        assert_eq!(highlight("yellow"), Some(Rgb(0xffff00)));
        assert_eq!(highlight("none"), None);
    }

    #[test]
    fn word_paragraph_properties_and_char_indents() {
        let theme_xml = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office Theme"><a:themeElements><a:clrScheme name="Office"/></a:themeElements></a:theme>"#;
        let tdoc = Document::parse(theme_xml).unwrap();
        let theme = Theme::read(tdoc.root_element());

        let xml = r#"<w:p xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
            <w:pPr>
                <w:rPr><w:sz w:val="20"/></w:rPr>
                <w:ind w:firstLineChars="200" w:leftChars="150" w:rightChars="100"/>
                <w:kinsoku w:val="0"/>
                <w:wordWrap w:val="0"/>
                <w:overflowPunct w:val="0"/>
                <w:bidi/>
            </w:pPr>
        </w:p>"#;
        let doc = Document::parse(xml).unwrap();
        let ppr = child(doc.root_element(), "pPr").unwrap();
        let fmt = para_format(ppr, &theme);

        assert_eq!(fmt.kinsoku, Some(false));
        assert_eq!(fmt.word_wrap, Some(false));
        assert_eq!(fmt.overflow_punct, Some(false));
        assert_eq!(fmt.bidi, Some(true));
        // sz=20 (10 pt = 200 twips). 200 chars = 2 chars = 400 twips * EMU_PER_TWIP = 400 * 635 = 254,000 EMUs
        assert_eq!(fmt.first_line, Some(400 * 635));
        assert_eq!(fmt.left, Some(300 * 635));
        assert_eq!(fmt.right, Some(200 * 635));
    }

    #[test]
    fn word_floating_anchor_parsing() {
        let xml = r#"<wp:anchor xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing"
            distT="0" distB="0" distL="114300" distR="114300" behindDoc="1">
            <wp:positionH relativeFrom="column">
                <wp:align>center</wp:align>
            </wp:positionH>
            <wp:positionV relativeFrom="paragraph">
                <wp:posOffset>127000</wp:posOffset>
            </wp:positionV>
            <wp:extent cx="1371600" cy="914400"/>
            <wp:wrapSquare wrapText="bothSides"/>
        </wp:anchor>"#;
        let doc = Document::parse(xml).unwrap();
        let anchor = Reader::parse_floating_anchor(doc.root_element()).expect("floating anchor");
        assert_eq!(anchor.behind_doc, true);
        assert_eq!(anchor.relative_h, "column");
        assert_eq!(anchor.align_h.as_deref(), Some("center"));
        assert_eq!(anchor.relative_v, "paragraph");
        assert_eq!(anchor.offset_y, 127000);
        assert_eq!(anchor.wrap, "square");
    }
}





/// The preset shape name (`ST_ShapeType`) of a VML shape type number (`o:spt`, MS-ODRAW).
fn vml_spt_preset(spt: u32) -> Option<&'static str> {
    Some(match spt {
        1 | 75 | 202 => "rect",
        2 => "roundRect",
        3 => "ellipse",
        4 => "diamond",
        5 => "triangle",
        6 => "rtTriangle",
        7 => "parallelogram",
        8 => "trapezoid",
        9 => "hexagon",
        10 => "octagon",
        11 => "plus",
        12 => "star5",
        13 => "rightArrow",
        15 => "homePlate",
        16 => "cube",
        19 => "arc",
        20 | 32 => "line",
        21 => "plaque",
        22 => "can",
        23 => "donut",
        33 => "bentConnector2",
        34 => "bentConnector3",
        35 => "bentConnector4",
        36 => "bentConnector5",
        37 => "curvedConnector2",
        38 => "curvedConnector3",
        39 => "curvedConnector4",
        40 => "curvedConnector5",
        55 => "chevron",
        56 => "pentagon",
        57 => "noSmoking",
        58 => "star8",
        59 => "star16",
        60 => "star32",
        61 => "wedgeRectCallout",
        62 => "wedgeRoundRectCallout",
        63 => "wedgeEllipseCallout",
        64 => "wave",
        65 => "foldedCorner",
        66 => "leftArrow",
        67 => "downArrow",
        68 => "upArrow",
        69 => "leftRightArrow",
        70 => "upDownArrow",
        73 => "lightningBolt",
        74 => "heart",
        76 => "quadArrow",
        84 => "bevel",
        85 => "leftBracket",
        86 => "rightBracket",
        87 => "leftBrace",
        88 => "rightBrace",
        95 => "blockArc",
        96 => "smileyFace",
        97 => "verticalScroll",
        98 => "horizontalScroll",
        99 => "circularArrow",
        109 => "flowChartProcess",
        110 => "flowChartDecision",
        111 => "flowChartInputOutput",
        112 => "flowChartPredefinedProcess",
        113 => "flowChartInternalStorage",
        114 => "flowChartDocument",
        115 => "flowChartMultidocument",
        116 => "flowChartTerminator",
        117 => "flowChartPreparation",
        118 => "flowChartManualInput",
        119 => "flowChartManualOperation",
        120 => "flowChartConnector",
        176 => "flowChartAlternateProcess",
        183 => "sun",
        184 => "moon",
        185 => "bracketPair",
        186 => "bracePair",
        187 => "star4",
        188 => "doubleWave",
        _ => return None,
    })
}

/// Coordinate transform context propagated from an enclosing `<v:group>` to its children (K0192 Phase H H4-4).
#[derive(Clone)]
struct VmlGroupCtx {
    anchor: ibis_doc_model::FloatingAnchor,
    origin_emu_x: f64,
    origin_emu_y: f64,
    coord_origin_x: f64,
    coord_origin_y: f64,
    scale_x: f64,
    scale_y: f64,
}

/// Default VML horizontal wrap margin in Word (9 pt = 114,300 EMU) when wrapping is active and
/// `mso-wrap-distance-left` / `mso-wrap-distance-right` are omitted (K0192 Phase H R04).
const VML_DEFAULT_WRAP_DIST_H_EMU: i64 = 114_300;

fn vml_relative_h(value: Option<&str>) -> String {
    let Some(raw) = value.map(str::trim).filter(|s| !s.is_empty()) else {
        return "margin".to_string();
    };
    match raw.to_ascii_lowercase().as_str() {
        "page" => "page".to_string(),
        "margin" => "margin".to_string(),
        "text" | "column" => "column".to_string(),
        "char" | "character" => "character".to_string(),
        "left-margin-area" | "leftmargin" => "leftMargin".to_string(),
        "right-margin-area" | "rightmargin" => "rightMargin".to_string(),
        "inner-margin-area" | "insidemargin" => "insideMargin".to_string(),
        "outer-margin-area" | "outsidemargin" => "outsideMargin".to_string(),
        _ => raw.to_string(),
    }
}

fn vml_relative_v(value: Option<&str>) -> String {
    let Some(raw) = value.map(str::trim).filter(|s| !s.is_empty()) else {
        return "paragraph".to_string();
    };
    match raw.to_ascii_lowercase().as_str() {
        "page" => "page".to_string(),
        "margin" => "margin".to_string(),
        "text" | "paragraph" => "paragraph".to_string(),
        "line" => "line".to_string(),
        "top-margin-area" | "topmargin" => "topMargin".to_string(),
        "bottom-margin-area" | "bottommargin" => "bottomMargin".to_string(),
        "inner-margin-area" | "insidemargin" => "insideMargin".to_string(),
        "outer-margin-area" | "outsidemargin" => "outsideMargin".to_string(),
        _ => raw.to_string(),
    }
}

fn vml_align_h(value: Option<&str>) -> Option<String> {
    match value.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("left") => Some("left".to_string()),
        Some("center") => Some("center".to_string()),
        Some("right") => Some("right".to_string()),
        Some("inside") => Some("inside".to_string()),
        Some("outside") => Some("outside".to_string()),
        _ => None,
    }
}

fn vml_align_v(value: Option<&str>) -> Option<String> {
    match value.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("top") => Some("top".to_string()),
        Some("center") => Some("center".to_string()),
        Some("bottom") => Some("bottom".to_string()),
        Some("inside") => Some("inside".to_string()),
        Some("outside") => Some("outside".to_string()),
        _ => None,
    }
}

/// Build a [`FloatingAnchor`] from a VML element's CSS `style` and optional `<w10:wrap>` child (K0192 Phase H H4-2).
fn vml_floating_anchor(vml: Node, style: &HashMap<String, String>, line_origin: (i64, i64)) -> Option<ibis_doc_model::FloatingAnchor> {
    if !style.get("position").is_some_and(|p| p.eq_ignore_ascii_case("absolute")) {
        return None;
    }
    let length = |key: &str| style.get(key).and_then(|v| vml_length(v));
    let wrap_el = child(vml, "wrap");
    let wrap = match wrap_el.and_then(|w| w.attribute("type")).map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("square") => "square",
        Some("tight") => "tight",
        Some("through") => "through",
        Some("topandbottom") => "topAndBottom",
        _ => "none",
    }
    .to_string();
    let wrap_text = wrap_el.and_then(|w| w.attribute("side")).map(|s| s.trim().to_ascii_lowercase()).and_then(|s| match s.as_str() {
        "left" => Some("left".to_string()),
        "right" => Some("right".to_string()),
        "largest" => Some("largest".to_string()),
        "both" => Some("bothSides".to_string()),
        _ => None,
    });
    let default_h_dist = if wrap == "none" { 0 } else { VML_DEFAULT_WRAP_DIST_H_EMU };
    let dist = |key: &str, default: i64| length(key).map(|v| v.max(0)).unwrap_or(default);
    let relative_h = vml_relative_h(
        style
            .get("mso-position-horizontal-relative")
            .map(String::as_str)
            .or_else(|| wrap_el.and_then(|w| w.attribute("anchorx"))),
    );
    let relative_v = vml_relative_v(
        style
            .get("mso-position-vertical-relative")
            .map(String::as_str)
            .or_else(|| wrap_el.and_then(|w| w.attribute("anchory"))),
    );
    let offset_x = length("margin-left").or_else(|| length("left")).unwrap_or(0) + line_origin.0;
    let offset_y = length("margin-top").or_else(|| length("top")).unwrap_or(0) + line_origin.1;
    let align_h = vml_align_h(style.get("mso-position-horizontal").map(String::as_str));
    let align_v = vml_align_v(style.get("mso-position-vertical").map(String::as_str));
    let behind_doc = style.get("z-index").and_then(|z| z.trim().parse::<i64>().ok()).is_some_and(|z| z < 0);
    Some(ibis_doc_model::FloatingAnchor {
        offset_x,
        offset_y,
        align_h,
        align_v,
        relative_h,
        relative_v,
        wrap,
        behind_doc,
        dist_t: dist("mso-wrap-distance-top", 0),
        dist_b: dist("mso-wrap-distance-bottom", 0),
        dist_l: dist("mso-wrap-distance-left", default_h_dist),
        dist_r: dist("mso-wrap-distance-right", default_h_dist),
        wrap_text,
        ..Default::default()
    })
}

/// Parse a VML `<v:imagedata>` crop value (`16384f` = 16384/65536, `25%`, or `0.25`) into
/// DrawingML `1/100_000` units (`Crop` field value; K0192 Phase H H4-3).
fn vml_crop_value(value: &str) -> Option<i32> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    let fraction = if let Some(f) = v.strip_suffix('f').or_else(|| v.strip_suffix('F')) {
        f.trim().parse::<f64>().ok()? / 65_536.0
    } else if let Some(p) = v.strip_suffix('%') {
        p.trim().parse::<f64>().ok()? / 100.0
    } else {
        v.parse::<f64>().ok()?
    };
    if !fraction.is_finite() {
        return None;
    }
    Some((fraction * 100_000.0).round().clamp(-100_000.0, 100_000.0) as i32)
}

fn vml_image_crop(data: Node) -> ibis_doc_model::Crop {
    let side = |name: &str| data.attribute(name).and_then(vml_crop_value).unwrap_or(0);
    ibis_doc_model::Crop {
        left: side("cropleft"),
        top: side("croptop"),
        right: side("cropright"),
        bottom: side("cropbottom"),
    }
}

/// Parse a VML numeric pair `"x,y"` (e.g. `coordorigin="-100,-50"`, `coordsize="2000,1000"`).
pub(crate) fn vml_pair_f64(value: Option<&str>) -> Option<(f64, f64)> {
    let (a, b) = value?.split_once(',')?;
    let x: f64 = a.trim().parse().ok()?;
    let y: f64 = b.trim().parse().ok()?;
    (x.is_finite() && y.is_finite()).then_some((x, y))
}

/// Convert a CSS length inside a `<v:group>` to an extent in EMU: explicit CSS units convert via
/// `vml_length`; bare numbers live in the enclosing group's `coordsize` space.
pub(crate) fn vml_group_extent(value: Option<&str>, scale: f64) -> Option<f64> {
    let v = value?.trim();
    if v.is_empty() {
        return None;
    }
    let end = v.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(v.len());
    if v[end..].trim().is_empty() {
        let n: f64 = v[..end].parse().ok()?;
        n.is_finite().then_some(n * scale)
    } else {
        vml_length(v).map(|emu| emu as f64)
    }
}

/// Convert a CSS position (`left`/`top`) inside a `<v:group>` to parent/anchor EMU space.
fn vml_group_pos(value: Option<&str>, origin_emu: f64, coord_origin: f64, scale: f64) -> f64 {
    let Some(v) = value.map(str::trim).filter(|s| !s.is_empty()) else {
        return origin_emu;
    };
    let end = v.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(v.len());
    if v[end..].trim().is_empty() {
        match v[..end].parse::<f64>() {
            Ok(n) if n.is_finite() => origin_emu + (n - coord_origin) * scale,
            _ => origin_emu,
        }
    } else {
        vml_length(v).map_or(origin_emu, |emu| origin_emu + emu as f64)
    }
}

/// A VML `style` attribute's properties (`width:54pt;height:30pt`), keys normalised to lowercase.
pub(crate) fn vml_style(value: &str) -> std::collections::HashMap<String, String> {
    value.split(';').filter_map(|kv| kv.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect()
}

/// A VML length (`54pt`, `1.5in`, `2cm`, `10mm`, `20px`, `114300emu`; no unit is pixels) in EMU.
pub(crate) fn vml_length(value: &str) -> Option<i64> {
    let v = value.trim();
    let end = v.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(v.len());
    let n: f64 = v[..end].parse().ok()?;
    let k = match v[end..].trim().to_ascii_lowercase().as_str() {
        "pt" => 12_700.0,
        "in" => 914_400.0,
        "cm" => 360_000.0,
        "mm" => 36_000.0,
        "pc" => 152_400.0,
        "emu" => 1.0,
        "px" | "" => 9_525.0,
        _ => return None,
    };
    Some((n * k).round() as i64)
}

/// A VML opacity (`.5` or `32768f`, the fraction of 65536) as an alpha, 0 to 255.
pub(crate) fn vml_opacity(value: &str) -> ibis_doc_model::Alpha {
    let v = value.trim();
    let fraction = match v.strip_suffix('f') {
        Some(n) => n.parse::<f64>().map(|x| x / 65536.0),
        None => v.parse::<f64>(),
    };
    ibis_doc_model::Alpha::from_fraction(fraction.unwrap_or(1.0))
}

/// A step of a VML path.
pub(crate) enum VmlPath {
    Move(i64, i64),
    Line(i64, i64),
    Curve([i64; 6]),
    Close,
}

/// The steps of a VML `path` (`m0,0l21600,0,21600,21600xe`): `m` `l` `c` and `x`; `e` ends it.
pub(crate) fn vml_path(value: &str) -> Vec<VmlPath> {
    let mut out = Vec::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_ascii_alphabetic() {
            continue;
        }
        let mut numbers = String::new();
        while let Some(&n) = chars.peek() {
            if n.is_ascii_alphabetic() {
                break;
            }
            numbers.push(n);
            chars.next();
        }
        // A number left out between commas is 0 (VML's `path`, ISO/IEC 29500-4: `m,l,21600r21600,l21600,xe` is a text box's rectangle).
        let n: Vec<i64> = if numbers.trim().is_empty() {
            Vec::new()
        } else {
            numbers.split(',').flat_map(|part| if part.trim().is_empty() { vec![0] } else { part.split_whitespace().filter_map(|t| t.parse().ok()).collect() }).collect()
        };
        match c {
            'm' => {
                for (i, pair) in n.chunks_exact(2).enumerate() {
                    out.push(if i == 0 { VmlPath::Move(pair[0], pair[1]) } else { VmlPath::Line(pair[0], pair[1]) });
                }
            }
            'l' => out.extend(n.chunks_exact(2).map(|pair| VmlPath::Line(pair[0], pair[1]))),
            // A line to a place counted from the one before.
            'r' => {
                for pair in n.chunks_exact(2) {
                    let (x, y) = match out.last() {
                        Some(VmlPath::Move(x, y) | VmlPath::Line(x, y)) => (*x, *y),
                        Some(VmlPath::Curve(c)) => (c[4], c[5]),
                        _ => (0, 0),
                    };
                    out.push(VmlPath::Line(x + pair[0], y + pair[1]));
                }
            }
            'c' => out.extend(n.chunks_exact(6).map(|six| VmlPath::Curve([six[0], six[1], six[2], six[3], six[4], six[5]]))),
            'x' => out.push(VmlPath::Close),
            'e' => break,
            _ => {}
        }
    }
    out
}

/// A geometry of one path of `steps` in a box `width` × `height` of its own units; not filled when `filled` is off.
pub(crate) fn vml_custom_geometry(width: i64, height: i64, steps: &[VmlPath], filled: bool) -> ibis_doc_model::Geometry {
    let pt = |x: i64, y: i64| format!("<a:pt x=\"{x}\" y=\"{y}\"/>");
    let mut path = String::new();
    for step in steps {
        match step {
            VmlPath::Move(x, y) => path.push_str(&format!("<a:moveTo>{}</a:moveTo>", pt(*x, *y))),
            VmlPath::Line(x, y) => path.push_str(&format!("<a:lnTo>{}</a:lnTo>", pt(*x, *y))),
            VmlPath::Curve(c) => path.push_str(&format!("<a:cubicBezTo>{}{}{}</a:cubicBezTo>", pt(c[0], c[1]), pt(c[2], c[3]), pt(c[4], c[5]))),
            VmlPath::Close => path.push_str("<a:close/>"),
        }
    }
    let fill = if filled { "" } else { " fill=\"none\"" };
    let xml = format!("<a:custGeom xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/><a:pathLst><a:path w=\"{}\" h=\"{}\"{fill}>{path}</a:path></a:pathLst></a:custGeom>", width.max(1), height.max(1));
    match roxmltree::Document::parse(&xml) {
        Ok(doc) => crate::geometry::geometry(Some(doc.root_element())),
        Err(_) => ibis_doc_model::Geometry::Rect,
    }
}

/// The colour a VML colour (`#rrggbb`, `#rgb` or a name) is.
pub(crate) fn vml_color(value: &str) -> Option<ibis_doc_model::Rgb> {
    let v = value.trim().split_whitespace().next()?;
    if let Some(hex) = v.strip_prefix('#') {
        let hex: String = if hex.len() == 3 { hex.chars().flat_map(|c| [c, c]).collect() } else { hex.to_string() };
        let n = u32::from_str_radix(hex.get(..6)?, 16).ok()?;
        return Some(ibis_doc_model::Rgb(n));
    }
    let n = match v.to_ascii_lowercase().as_str() {
        "black" => 0x000000, "silver" => 0xC0C0C0, "gray" | "grey" => 0x808080, "white" => 0xFFFFFF,
        "maroon" => 0x800000, "red" => 0xFF0000, "purple" => 0x800080, "fuchsia" => 0xFF00FF,
        "green" => 0x008000, "lime" => 0x00FF00, "olive" => 0x808000, "yellow" => 0xFFFF00,
        "navy" => 0x000080, "blue" => 0x0000FF, "teal" => 0x008080, "aqua" => 0x00FFFF,
        _ => return None,
    };
    Some(ibis_doc_model::Rgb(n))
}

/// Whether a `w:drawing` is Word's 原稿用紙設定 (a `wp:docPr` named `Genko:…`).
fn is_genko_drawing(drawing: Node) -> bool {
    drawing.descendants().any(|n| n.is_element() && n.tag_name().name() == "docPr" && n.attribute("name").is_some_and(|name| name.starts_with("Genko:")))
}

/// Word's 原稿用紙設定 in a header: the drawing named `Genko:<paper>:<chars>:<lines>:<L|P>:<style>::` and its line colour.
pub(crate) fn genko_in(root: Node) -> Option<ibis_doc_model::GenkoPaper> {
    let drawing = root.descendants().find(|n| n.is_element() && n.tag_name().name() == "drawing" && is_genko_drawing(*n))?;
    let name = drawing.descendants().find(|n| n.is_element() && n.tag_name().name() == "docPr")?.attribute("name")?;
    let color = drawing
        .descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "ln")
        .find_map(|ln| ln.descendants().find(|c| c.is_element() && c.tag_name().name() == "srgbClr").and_then(|c| c.attribute("val")))
        .and_then(|v| u32::from_str_radix(v, 16).ok())
        .map_or(ibis_doc_model::GenkoPaper::DEFAULT_COLOR, ibis_doc_model::Rgb);
    ibis_doc_model::GenkoPaper::from_name(name, color)
}

/// Word's text watermark in a header (`v:shape` `PowerPlusWaterMarkObject…`
/// with a `v:textpath`).
pub(crate) fn watermark_in(root: Node) -> Option<ibis_doc_model::Watermark> {
    let shape = root.descendants().find(|n| n.is_element() && n.tag_name().name() == "shape" && n.attribute("id").is_some_and(|id| id.starts_with("PowerPlusWaterMarkObject")))?;
    let path = shape.children().find(|n| n.is_element() && n.tag_name().name() == "textpath")?;
    let text = path.attribute("string")?.to_string();
    let style = |s: &str, key: &str| -> Option<String> {
        s.split(';').find_map(|kv| {
            let (k, v) = kv.split_once(':')?;
            (k.trim() == key).then(|| v.trim().trim_matches('"').trim_matches('\'').to_string())
        })
    };
    let font = path.attribute("style").and_then(|s| style(s, "font-family")).unwrap_or_default();
    let color = shape.attribute("fillcolor").and_then(vml_color).unwrap_or(ibis_doc_model::Rgb(0xC0C0C0));
    let opacity = shape.children().find(|n| n.is_element() && n.tag_name().name() == "fill").and_then(|f| f.attribute("opacity"));
    let semitransparent = opacity.is_some_and(|o| {
        let o = o.trim();
        let v = if let Some(f) = o.strip_suffix('f') { f.parse::<f32>().map(|x| x / 65536.0).unwrap_or(1.0) } else { o.parse::<f32>().unwrap_or(1.0) };
        v < 0.99
    });
    let rotation = shape.attribute("style").and_then(|s| style(s, "rotation")).and_then(|r| r.parse::<f32>().ok()).unwrap_or(0.0);
    let rotation = rotation.round() as i32;
    let shape_style = shape.attribute("style").unwrap_or("");
    let length = |key: &str| -> Option<u32> {
        let v = style(shape_style, key)?;
        let (n, k) = if let Some(n) = v.strip_suffix("pt") { (n, 100.0) } else if let Some(n) = v.strip_suffix("in") { (n, 7200.0) } else if let Some(n) = v.strip_suffix("cm") { (n, 7200.0 / 2.54) } else if let Some(n) = v.strip_suffix("mm") { (n, 720.0 / 2.54) } else { (v.as_str(), 100.0 * 0.75) };
        n.trim().parse::<f32>().ok().filter(|x| *x > 0.0).map(|x| (x * k).round() as u32)
    };
    let size = length("width").zip(length("height"));
    Some(ibis_doc_model::Watermark { text, font, color, semitransparent, rotation, size })
}

#[cfg(test)]
mod vml_tests {
    use super::*;

    #[test]
    fn lengths_opacities_and_paths() {
        assert_eq!(vml_length("54pt"), Some(54 * 12_700));
        assert_eq!(vml_length("1in"), Some(914_400));
        assert_eq!(vml_length("2cm"), Some(720_000));
        assert_eq!(vml_length("10px"), Some(95_250));
        assert_eq!(vml_length("0"), Some(0));
        assert_eq!(vml_length("12em"), None);
        assert_eq!(vml_opacity(".5"), ibis_doc_model::Alpha::from_ooxml(50_000));
        assert_eq!(vml_opacity("32768f"), ibis_doc_model::Alpha::from_ooxml(50_000));
        assert_eq!(vml_opacity("1"), ibis_doc_model::Alpha::OPAQUE);
        let path = vml_path("m0,21600l10800,0,21600,21600xe");
        assert_eq!(path.len(), 4);
        assert!(matches!(path[0], VmlPath::Move(0, 21600)) && matches!(path[2], VmlPath::Line(21600, 21600)) && matches!(path[3], VmlPath::Close));
        let curve = vml_path("m0,10800c5400,0,16200,21600,21600,10800e");
        assert!(matches!(curve[1], VmlPath::Curve([5400, 0, 16200, 21600, 21600, 10800])));
        assert!(matches!(vml_custom_geometry(21600, 21600, &path, true), ibis_doc_model::Geometry::Formula(_)));
    }

    #[test]
    fn a_vml_style_is_read_by_property() {
        let style = vml_style("width:54pt;height:30pt;rotation:30");
        assert_eq!(style.get("rotation").map(String::as_str), Some("30"));
        assert_eq!(style.get("width").and_then(|w| vml_length(w)), Some(54 * 12_700));
    }

    #[test]
    fn inline_doc_part_obj_with_page_field_preserves_dynamic_page_number() {
        let mut pkg = ibis_ooxml::Package::open(crate::blank::blank_file(crate::Kind::Document).expect("blank docx")).expect("package opens");
        pkg.set_bytes(
            "word/document.xml",
            br#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val="Page Numbers (Bottom of Page)"/><w:docPartUnique/></w:docPartObj></w:sdtPr><w:sdtContent><w:r><w:t xml:space="preserve">Page | </w:t></w:r><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> PAGE \* MERGEFORMAT </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:sdtContent></w:sdt></w:p><w:p><w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val="Quick Parts"/></w:docPartObj></w:sdtPr><w:sdtContent><w:r><w:t>Static block</w:t></w:r></w:sdtContent></w:sdt></w:p></w:body></w:document>"#.to_vec(),
        );
        let bytes = pkg.save(ibis_ooxml::SaveOptions::default()).expect("package saves");
        let doc = crate::read_docx(&bytes).expect("docx reads").flow.expect("flow");
        let paras: Vec<_> = doc.body.iter().filter_map(|b| match b { ibis_doc_model::Block::Paragraph(p) => Some(p), _ => None }).collect();
        assert_eq!(paras.len(), 2);
        assert!(paras[0].runs.iter().any(|r| matches!(r.kind, FlowRunKind::PageNumber)), "inline docPartObj with PAGE field must keep FlowRunKind::PageNumber, got {:?}", paras[0].runs);
        assert!(paras[1].runs.iter().any(|r| matches!(&r.kind, FlowRunKind::BuildingBlockGallery { text, .. } if text == "Static block")), "plain-text docPartObj keeps BuildingBlockGallery, got {:?}", paras[1].runs);
    }

    #[test]
    fn nested_p_inside_wt_omits_empty_wrapper_and_trims_unpreserved_tabs() {
        let mut pkg = ibis_ooxml::Package::open(crate::blank::blank_file(crate::Kind::Document).expect("blank docx")).expect("package opens");
        pkg.set_bytes(
            "word/document.xml",
            br#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t><w:p><w:r><w:t>	First nested</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">	Preserved tab</w:t></w:r></w:p></w:t></w:r></w:p></w:body></w:document>"#.to_vec(),
        );
        let bytes = pkg.save(ibis_ooxml::SaveOptions::default()).expect("package saves");
        let doc = crate::read_docx(&bytes).expect("docx reads").flow.expect("flow");
        let paras: Vec<String> = doc
            .body
            .iter()
            .filter_map(|b| match b {
                ibis_doc_model::Block::Paragraph(p) => Some(
                    p.runs
                        .iter()
                        .filter_map(|r| match &r.kind {
                            FlowRunKind::Text(t) => Some(t.as_str()),
                            _ => None,
                        })
                        .collect::<String>(),
                ),
                _ => None,
            })
            .collect();
        assert_eq!(paras, vec!["First nested", "\tPreserved tab"]);
    }

    #[test]
    fn redline_tbl_grid_change_trusts_grid_only_when_row_tcw_exceeds_target() {
        let make_doc = |tbl_w: &str, gcols: &[u32], row_tcw: &[u32]| {
            let mut pkg = ibis_ooxml::Package::open(crate::blank::blank_file(crate::Kind::Document).expect("blank docx")).expect("package opens");
            let grid_xml: String = gcols.iter().map(|w| format!(r#"<w:gridCol w:w="{w}"/>"#)).collect();
            let cells_xml: String = row_tcw
                .iter()
                .map(|w| format!(r#"<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>x</w:t></w:r></w:p></w:tc>"#))
                .collect();
            let doc_xml = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:tbl><w:tblPr>{tbl_w}</w:tblPr><w:tblGrid>{grid_xml}<w:tblGridChange w:id="1"><w:tblGrid>{grid_xml}</w:tblGrid></w:tblGridChange></w:tblGrid><w:tr>{cells_xml}</w:tr></w:tbl></w:body></w:document>"#
            );
            pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
            let bytes = pkg.save(ibis_ooxml::SaveOptions::default()).expect("package saves");
            let doc = crate::read_docx(&bytes).expect("docx reads").flow.expect("flow");
            doc.body
                .iter()
                .find_map(|b| match b {
                    ibis_doc_model::Block::Table(t) => Some(t.autofit.as_ref().is_some_and(|f| f.grid_trusted)),
                    _ => None,
                })
                .expect("table")
        };
        // Wave O: tblW="auto" with row tcW exceeding grid sum (531cf3d312) trusts tblGrid.
        assert!(make_doc(r#"<w:tblW w:w="0" w:type="auto"/>"#, &[2292, 2722, 2722, 2112], &[2802, 11340, 11340, 11340]));
        // Wave I: tblW="dxa" < grid sum AND row tcW > tblW (25897f5751) trusts tblGrid.
        assert!(make_doc(r#"<w:tblW w:w="6800" w:type="dxa"/>"#, &[3000, 3000, 3360], &[5000, 5000, 6160]));
        // W6C-4b guard (wd06/wd09/wd10): tblW="dxa" < grid sum, but row tcW <= tblW -> do NOT trust stale grid.
        assert!(!make_doc(r#"<w:tblW w:w="9000" w:type="dxa"/>"#, &[3600, 2400, 2000, 4000], &[3600, 1800, 1800, 1800]));
    }
}
