// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Pure-Rust technical diagram parsers and unified dispatcher for GitHub #404 stage 3a (2-E):
//! - `arch` (system architecture: groups, services/nodes, labels, directions, directed edges)
//! - `bench` (benchmark comparisons -> editable native Office `MermaidChartSpec` bar/column chart)
//! - `dot` / `graphviz` (Graphviz DOT subset: `digraph`/`graph`, `rankdir`, shapes, colours, `subgraph cluster_*`)
//! - `d2` (D2 subset: nodes, shapes, styles, `->`/`--`/`<->`, nested containers `{ ... }`, `direction`)
//! - Unified dispatch with existing `mermaid` and `plantuml` renderers.
//!
//! Zero external crates and zero external binaries (`wasm32-unknown-unknown` compatible).
//! Shares [`super::layout`] (`layout_with_groups`, `route_layered_edge`, `push_routed_edge`) and
//! [`super::text`] (`escape_xml`, `label_lines`, `estimate_text_width`, `push_centered_label`).

use std::collections::HashMap;

use super::*;

/// Maximum source input size accepted by the diagram renderer (128 KiB, D4).
pub const MAX_DIAGRAM_SOURCE_BYTES: usize = 128 * 1024;

/// Maximum node count per diagram (D4).
pub const MAX_DIAGRAM_NODES: usize = 200;

/// Maximum edge count per diagram (D4).
pub const MAX_DIAGRAM_EDGES: usize = 600;

/// Maximum container / subgraph nesting depth (D4).
pub const MAX_DIAGRAM_DEPTH: usize = 8;

/// Maximum layout / parsing passes (D4).
pub const MAX_LAYOUT_PASSES: usize = 64;

/// Theme / brand colour overrides passed from Marp (`theme:` / `brand:`) into diagram rendering (E4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagramTheme {
    pub background: String,
    pub surface: String,
    pub primary: String,
    pub text: String,
    pub group_bg: String,
    pub group_border: String,
    pub palette: Vec<String>,
}

impl Default for DiagramTheme {
    fn default() -> Self {
        Self {
            background: "#ffffff".to_string(),
            surface: "#eef4ff".to_string(),
            primary: "#2563eb".to_string(),
            text: "#1e293b".to_string(),
            group_bg: "#f8fafc".to_string(),
            group_border: "#94a3b8".to_string(),
            palette: vec![
                "#2563eb".to_string(),
                "#0d9488".to_string(),
                "#f59e0b".to_string(),
                "#e11d48".to_string(),
                "#7c3aed".to_string(),
                "#475569".to_string(),
            ],
        }
    }
}

/// Returns `true` when `language` is handled by the unified Marp / Markdown technical diagram dispatcher.
pub fn is_diagram_language(language: &str) -> bool {
    matches!(
        language.trim().to_ascii_lowercase().as_str(),
        "arch" | "bench" | "dot" | "graphviz" | "d2" | "mermaid" | "plantuml" | "puml" | "svg"
    )
}

/// Unified pure-Rust technical diagram dispatcher (#404 stage 3a).
/// Returns `None` on syntax errors, empty diagrams, or limit violations so callers safely fall back
/// to a regular monospace code block without panicking (E5 / E6).
pub fn render_diagram(language: &str, source: &str, theme: Option<&DiagramTheme>) -> Option<MermaidOutput> {
    if source.trim().is_empty() || source.len() > MAX_DIAGRAM_SOURCE_BYTES {
        return None;
    }
    let effective_theme = theme.cloned().unwrap_or_default();
    match language.trim().to_ascii_lowercase().as_str() {
        "arch" => parse_arch(source).and_then(|g| render_graph_svg(&g, &effective_theme)),
        "bench" => parse_bench(source, &effective_theme).map(MermaidOutput::Chart),
        "dot" | "graphviz" => parse_dot(source).and_then(|g| render_graph_svg(&g, &effective_theme)),
        "d2" => parse_d2(source).and_then(|g| render_graph_svg(&g, &effective_theme)),
        "mermaid" => render_mermaid(source),
        "plantuml" | "puml" => render_plantuml(source).output,
        // The SVG written in the block (#394), cleaned of scripts and outside links.
        "svg" => super::svg_block::render_svg_block(source),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Shared graph intermediate representation (used by `arch`, `dot`, and `d2`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GraphDir {
    LeftRight,
    RightLeft,
    TopBottom,
    BottomTop,
}

impl GraphDir {
    fn is_horizontal(self) -> bool {
        matches!(self, Self::LeftRight | Self::RightLeft)
    }

    fn is_reversed(self) -> bool {
        matches!(self, Self::RightLeft | Self::BottomTop)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NodeShape {
    Rect,
    Rounded,
    Ellipse,
    Circle,
    Diamond,
    Cylinder,
    Cloud,
}

impl NodeShape {
    fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "rounded" | "round" | "stadium" => Self::Rounded,
            "ellipse" | "oval" => Self::Ellipse,
            "circle" | "doublecircle" => Self::Circle,
            "diamond" | "rhombus" | "decision" => Self::Diamond,
            "cylinder" | "database" | "db" | "storage" | "disk" => Self::Cylinder,
            "cloud" | "internet" => Self::Cloud,
            _ => Self::Rect,
        }
    }
}

#[derive(Clone, Debug)]
struct GraphNode {
    id: String,
    label: String,
    shape: NodeShape,
    group: Option<usize>,
    fill: Option<String>,
    stroke: Option<String>,
    text_color: Option<String>,
}

#[derive(Clone, Debug)]
struct GraphEdge {
    from: usize,
    to: usize,
    label: Option<String>,
    arrow_start: bool,
    arrow_end: bool,
    dashed: bool,
}

#[derive(Clone, Debug)]
struct GraphGroup {
    title: String,
    parent: Option<usize>,
    fill: Option<String>,
}

#[derive(Clone, Debug)]
struct GraphSpec {
    title: Option<String>,
    dir: GraphDir,
    nodes: Vec<GraphNode>,
    edges: Vec<GraphEdge>,
    groups: Vec<GraphGroup>,
    index: HashMap<String, usize>,
    group_index: HashMap<String, usize>,
}

impl GraphSpec {
    fn new(dir: GraphDir) -> Self {
        Self {
            title: None,
            dir,
            nodes: Vec::new(),
            edges: Vec::new(),
            groups: Vec::new(),
            index: HashMap::new(),
            group_index: HashMap::new(),
        }
    }

    fn ensure_node(&mut self, raw_id: &str, group: Option<usize>) -> Option<usize> {
        let id = raw_id.trim();
        if id.is_empty() {
            return None;
        }
        if let Some(&idx) = self.index.get(id) {
            if self.nodes[idx].group.is_none() && group.is_some() {
                self.nodes[idx].group = group;
            }
            return Some(idx);
        }
        if self.nodes.len() >= MAX_DIAGRAM_NODES {
            return None;
        }
        let idx = self.nodes.len();
        self.nodes.push(GraphNode {
            id: id.to_string(),
            label: id.to_string(),
            shape: NodeShape::Rounded,
            group,
            fill: None,
            stroke: None,
            text_color: None,
        });
        self.index.insert(id.to_string(), idx);
        Some(idx)
    }

    fn ensure_group(&mut self, id: &str, title: &str, parent: Option<usize>) -> Option<usize> {
        let clean = id.trim();
        if clean.is_empty() {
            return None;
        }
        if let Some(&idx) = self.group_index.get(clean) {
            if !title.trim().is_empty() {
                self.groups[idx].title = title.trim().to_string();
            }
            return Some(idx);
        }
        if self.groups.len() >= MAX_DIAGRAM_NODES {
            return None;
        }
        let idx = self.groups.len();
        self.groups.push(GraphGroup {
            title: if title.trim().is_empty() {
                clean.to_string()
            } else {
                title.trim().to_string()
            },
            parent,
            fill: None,
        });
        self.group_index.insert(clean.to_string(), idx);
        Some(idx)
    }

    fn push_edge(&mut self, edge: GraphEdge) -> bool {
        if self.edges.len() >= MAX_DIAGRAM_EDGES {
            return false;
        }
        self.edges.push(edge);
        true
    }
}

// ---------------------------------------------------------------------------
// Colour sanitisation & SVG rendering (shared by `arch`, `dot`, `d2`)
// ---------------------------------------------------------------------------

/// Accept only safe hex colours or known CSS colour keywords (blocks XML/attribute injection).
fn sanitize_svg_color(raw: &str) -> Option<String> {
    let t = raw.trim().trim_matches('"').trim_matches('\'');
    if let Some(hex) = t.strip_prefix('#') {
        if matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(format!("#{hex}"));
        }
        return None;
    }
    let lower = t.to_ascii_lowercase();
    let named = match lower.as_str() {
        "white" => "#ffffff",
        "black" => "#000000",
        "red" => "#ef4444",
        "blue" => "#2563eb",
        "green" => "#16a34a",
        "yellow" => "#eab308",
        "orange" => "#f97316",
        "purple" => "#7c3aed",
        "teal" => "#0d9488",
        "cyan" => "#06b6d4",
        "gray" | "grey" => "#64748b",
        "lightgray" | "lightgrey" => "#e2e8f0",
        "lightblue" => "#dbeafe",
        "lightgreen" => "#dcfce7",
        "lightyellow" => "#fef9c3",
        "pink" => "#fce7f3",
        "navy" => "#1e3a8a",
        "gold" => "#f59e0b",
        "none" | "transparent" => "none",
        _ => return None,
    };
    Some(named.to_string())
}

fn clean_svg_text(raw: &str) -> String {
    raw.chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect()
}

fn measure_node_size(node: &GraphNode) -> (f32, f32) {
    let label = clean_svg_text(&node.label);
    let font_size = 13.0f32;
    let max_text_w = 180.0f32;
    let lines = label_lines(&label, max_text_w, font_size);
    let text_w = lines
        .iter()
        .map(|l| estimate_text_width(l, font_size))
        .fold(40.0f32, f32::max);
    let text_h = (lines.len().max(1) as f32) * (font_size * 1.3);
    let (mut w, mut h) = match node.shape {
        NodeShape::Diamond => ((text_w * 1.45 + 36.0).max(96.0), (text_h * 1.5 + 34.0).max(64.0)),
        NodeShape::Circle => {
            let d = (text_w.max(text_h) + 30.0).clamp(64.0, 140.0);
            (d, d)
        }
        NodeShape::Cylinder => ((text_w + 34.0).max(96.0), (text_h + 36.0).max(60.0)),
        NodeShape::Cloud => ((text_w + 42.0).max(108.0), (text_h + 34.0).max(58.0)),
        _ => ((text_w + 30.0).max(88.0), (text_h + 24.0).max(46.0)),
    };
    w = w.clamp(64.0, 260.0);
    h = h.clamp(42.0, 160.0);
    (w, h)
}

fn render_graph_svg(spec: &GraphSpec, theme: &DiagramTheme) -> Option<MermaidOutput> {
    if spec.nodes.is_empty() || spec.nodes.len() > MAX_DIAGRAM_NODES || spec.edges.len() > MAX_DIAGRAM_EDGES {
        return None;
    }

    let bg = sanitize_svg_color(&theme.background).unwrap_or_else(|| "#ffffff".to_string());
    let default_fill = sanitize_svg_color(&theme.surface).unwrap_or_else(|| "#eef4ff".to_string());
    let default_stroke = sanitize_svg_color(&theme.primary).unwrap_or_else(|| "#2563eb".to_string());
    let default_text = sanitize_svg_color(&theme.text).unwrap_or_else(|| "#1e293b".to_string());
    let group_bg = sanitize_svg_color(&theme.group_bg).unwrap_or_else(|| "#f8fafc".to_string());
    let group_border = sanitize_svg_color(&theme.group_border).unwrap_or_else(|| "#94a3b8".to_string());

    let sizes: Vec<(f32, f32)> = spec.nodes.iter().map(measure_node_size).collect();
    let edge_pairs: Vec<(usize, usize)> = spec.edges.iter().map(|e| (e.from, e.to)).collect();
    let member_of: Vec<Option<usize>> = spec.nodes.iter().map(|n| n.group).collect();
    let layout_groups: Vec<NodeGroup> = spec
        .groups
        .iter()
        .map(|g| NodeGroup {
            title: clean_svg_text(&g.title),
            parent: g.parent,
        })
        .collect();

    let horizontal = spec.dir.is_horizontal();
    let reversed = spec.dir.is_reversed();
    let margin = 28.0f32;
    let layer_gap = 64.0f32;
    let sibling_gap = 34.0f32;

    let (centers_raw, raw_w, raw_h, frames_raw) = layout_with_groups(
        &sizes,
        &edge_pairs,
        &member_of,
        &layout_groups,
        horizontal,
        reversed,
        margin,
        layer_gap,
        sibling_gap,
    );

    if centers_raw.len() != spec.nodes.len() {
        return None;
    }

    // Reserve top space for optional diagram title and right/bottom clearance for self-loops.
    let title_offset = if spec.title.as_deref().is_some_and(|t| !t.trim().is_empty()) {
        34.0f32
    } else {
        0.0f32
    };
    let has_self_loop = spec.edges.iter().any(|e| e.from == e.to);
    let extra_pad = if has_self_loop { 32.0f32 } else { 0.0f32 };

    let centers: Vec<(f32, f32)> = centers_raw
        .into_iter()
        .map(|(x, y)| {
            let fx = if x.is_finite() { x } else { margin + 60.0 };
            let fy = if y.is_finite() { y + title_offset } else { margin + title_offset + 30.0 };
            (fx, fy)
        })
        .collect();
    let frames: Vec<Option<(f32, f32, f32, f32)>> = frames_raw
        .into_iter()
        .map(|opt| opt.map(|(x, y, w, h)| (x, y + title_offset, w, h)))
        .collect();

    let canvas_w = ((raw_w as f32) + extra_pad).ceil().max(160.0) as u32;
    let canvas_h = ((raw_h as f32) + title_offset + extra_pad).ceil().max(100.0) as u32;
    let canvas = (canvas_w as f32, canvas_h as f32);

    let mut svg = String::new();
    svg.push_str(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {canvas_w} {canvas_h}" width="{canvas_w}" height="{canvas_h}" font-family="sans-serif">"##
    ));
    svg.push_str(&format!(
        r##"<defs><marker id="diag-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M 0 1 L 10 5 L 0 9 z" fill="{default_stroke}"/></marker></defs>"##
    ));
    svg.push_str(&format!(
        r##"<rect x="0" y="0" width="{canvas_w}" height="{canvas_h}" fill="{bg}" rx="6"/>"##
    ));

    if let Some(title) = spec.title.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        let clean = clean_svg_text(title);
        svg.push_str(&format!(
            r##"<text x="{:.1}" y="24.0" text-anchor="middle" font-size="16" font-weight="bold" fill="{default_text}">{}</text>"##,
            canvas.0 / 2.0,
            escape_xml(&clean)
        ));
    }

    // 1. Group frames (outermost first).
    let mut group_order: Vec<usize> = (0..spec.groups.len()).collect();
    group_order.sort_by_key(|&g| group_depth(&spec.groups, g));
    for g_idx in group_order {
        let Some((x, y, w, h)) = frames.get(g_idx).copied().flatten() else {
            continue;
        };
        let group = &spec.groups[g_idx];
        let gfill = group
            .fill
            .as_deref()
            .and_then(sanitize_svg_color)
            .unwrap_or_else(|| group_bg.clone());
        svg.push_str(&format!(
            r##"<g data-role="group"><rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="10" fill="{gfill}" stroke="{group_border}" stroke-width="1.5" stroke-dasharray="5,3"/><text x="{:.1}" y="{:.1}" font-size="12" font-weight="bold" fill="{default_text}">{}</text></g>"##,
            x + 12.0,
            y + 20.0,
            escape_xml(&clean_svg_text(&group.title))
        ));
    }

    // 2. Edges (routed via shared `mermaid/layout.rs::route_layered_edge`).
    for edge in &spec.edges {
        if edge.from >= centers.len() || edge.to >= centers.len() {
            continue;
        }
        let mut extra = String::new();
        if edge.dashed {
            extra.push_str(r#" stroke-dasharray="6,4""#);
        }
        if edge.arrow_end {
            extra.push_str(r#" marker-end="url(#diag-arrow)""#);
        }
        if edge.arrow_start {
            extra.push_str(r#" marker-start="url(#diag-arrow)""#);
        }

        if edge.from == edge.to {
            // Self-loop: compact cubic arc on the node's top-right corner.
            let (cx, cy) = centers[edge.from];
            let (nw, nh) = sizes[edge.from];
            let x1 = cx + nw * 0.25;
            let y1 = cy - nh * 0.5;
            let x2 = cx + nw * 0.5;
            let y2 = cy - nh * 0.1;
            let c1x = x1 + 12.0;
            let c1y = y1 - 30.0;
            let c2x = x2 + 34.0;
            let c2y = y2 - 22.0;
            svg.push_str(&format!(
                r##"<path d="M {x1:.1} {y1:.1} C {c1x:.1} {c1y:.1}, {c2x:.1} {c2y:.1}, {x2:.1} {y2:.1}" fill="none" stroke="{default_stroke}" stroke-width="1.6"{extra}/>"##
            ));
            if let Some(lbl) = edge.label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                push_edge_label(&mut svg, (c1x + c2x) * 0.5, (c1y + c2y) * 0.5, lbl, &bg, &default_text);
            }
            continue;
        }

        let route = route_layered_edge(
            edge.from,
            edge.to,
            &centers,
            &sizes,
            horizontal,
            false,
            canvas,
        );
        push_routed_edge(&mut svg, &route, &default_stroke, "1.6", &extra);
        if let Some(lbl) = edge.label.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            push_edge_label(&mut svg, route.label_at.0, route.label_at.1, lbl, &bg, &default_text);
        }
    }

    // 3. Nodes (with explicit fill/stroke/text overrides taking precedence over theme, E4).
    for (i, node) in spec.nodes.iter().enumerate() {
        let (cx, cy) = centers[i];
        let (w, h) = sizes[i];
        let fill = node
            .fill
            .as_deref()
            .and_then(sanitize_svg_color)
            .unwrap_or_else(|| default_fill.clone());
        let stroke = node
            .stroke
            .as_deref()
            .and_then(sanitize_svg_color)
            .unwrap_or_else(|| default_stroke.clone());
        let text_fill = node
            .text_color
            .as_deref()
            .and_then(sanitize_svg_color)
            .unwrap_or_else(|| default_text.clone());

        let x = cx - w / 2.0;
        let y = cy - h / 2.0;
        svg.push_str(&format!(
            r##"<g data-role="node" data-id="{}" data-x="{x:.1}" data-y="{y:.1}" data-w="{w:.1}" data-h="{h:.1}">"##,
            escape_xml(&clean_svg_text(&node.id))
        ));
        match node.shape {
            NodeShape::Rect => {
                svg.push_str(&format!(
                    r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="2" fill="{fill}" stroke="{stroke}" stroke-width="1.8"/>"##
                ));
            }
            NodeShape::Rounded => {
                svg.push_str(&format!(
                    r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="10" fill="{fill}" stroke="{stroke}" stroke-width="1.8"/>"##
                ));
            }
            NodeShape::Ellipse => {
                svg.push_str(&format!(
                    r##"<ellipse cx="{cx:.1}" cy="{cy:.1}" rx="{:.1}" ry="{:.1}" fill="{fill}" stroke="{stroke}" stroke-width="1.8"/>"##,
                    w / 2.0,
                    h / 2.0
                ));
            }
            NodeShape::Circle => {
                let r = w.min(h) / 2.0;
                svg.push_str(&format!(
                    r##"<circle cx="{cx:.1}" cy="{cy:.1}" r="{r:.1}" fill="{fill}" stroke="{stroke}" stroke-width="1.8"/>"##
                ));
            }
            NodeShape::Diamond => {
                svg.push_str(&format!(
                    r##"<polygon points="{cx:.1},{y:.1} {:.1},{cy:.1} {cx:.1},{:.1} {x:.1},{cy:.1}" fill="{fill}" stroke="{stroke}" stroke-width="1.8"/>"##,
                    x + w,
                    y + h
                ));
            }
            NodeShape::Cylinder => {
                let ry = (h * 0.16).clamp(6.0, 12.0);
                let top_y = y + ry;
                let bot_y = y + h - ry;
                let rx = w / 2.0;
                svg.push_str(&format!(
                    r##"<path d="M {x:.1} {top_y:.1} L {x:.1} {bot_y:.1} A {rx:.1} {ry:.1} 0 0 0 {:.1} {bot_y:.1} L {:.1} {top_y:.1}" fill="{fill}" stroke="{stroke}" stroke-width="1.8"/><ellipse cx="{cx:.1}" cy="{top_y:.1}" rx="{rx:.1}" ry="{ry:.1}" fill="{fill}" stroke="{stroke}" stroke-width="1.8"/>"##,
                    x + w,
                    x + w
                ));
            }
            NodeShape::Cloud => {
                svg.push_str(&format!(
                    r##"<rect x="{x:.1}" y="{y:.1}" width="{w:.1}" height="{h:.1}" rx="20" fill="{fill}" stroke="{stroke}" stroke-width="1.8" stroke-dasharray="4,2"/>"##
                ));
            }
        }
        let clean_label = clean_svg_text(&node.label);
        let label_cy = if matches!(node.shape, NodeShape::Cylinder) {
            cy + 4.0
        } else {
            cy
        };
        push_centered_label(&mut svg, cx, label_cy, &clean_label, 13.0, (w - 16.0).max(24.0), &text_fill, "normal");
        svg.push_str("</g>");
    }

    svg.push_str("</svg>");
    Some(MermaidOutput::Svg {
        bytes: svg.into_bytes(),
        width_px: canvas_w,
        height_px: canvas_h,
    })
}

fn push_edge_label(svg: &mut String, lx: f32, ly: f32, raw_label: &str, bg: &str, text_fill: &str) {
    let clean = clean_svg_text(raw_label);
    let w = estimate_text_width(&clean, 11.0) + 10.0;
    let h = 18.0f32;
    svg.push_str(&format!(
        r##"<rect x="{:.1}" y="{:.1}" width="{w:.1}" height="{h:.1}" rx="4" fill="{bg}" opacity="0.92"/><text x="{lx:.1}" y="{:.1}" text-anchor="middle" font-size="11" fill="{text_fill}">{}</text>"##,
        lx - w / 2.0,
        ly - h / 2.0,
        ly + 4.0,
        escape_xml(&clean)
    ));
}

fn group_depth(groups: &[GraphGroup], idx: usize) -> usize {
    let mut depth = 0usize;
    let mut cur = groups.get(idx).and_then(|g| g.parent);
    while let Some(p) = cur {
        depth += 1;
        if depth > MAX_DIAGRAM_DEPTH + 1 {
            break;
        }
        cur = groups.get(p).and_then(|g| g.parent);
    }
    depth
}

fn parse_direction_word(word: &str) -> Option<GraphDir> {
    match word.trim().to_ascii_lowercase().as_str() {
        "lr" | "right" | "horizontal" => Some(GraphDir::LeftRight),
        "rl" | "left" => Some(GraphDir::RightLeft),
        "tb" | "td" | "down" | "vertical" => Some(GraphDir::TopBottom),
        "bt" | "up" => Some(GraphDir::BottomTop),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// 1. `arch` parser
// ---------------------------------------------------------------------------

fn strip_line_comment<'a>(line: &'a str, markers: &[&str]) -> &'a str {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if !b.is_ascii() {
            i += 1;
            continue;
        }
        if b == b'\\' && (in_single || in_double) {
            i += 1;
            if i < bytes.len() && bytes[i].is_ascii() {
                i += 1;
            }
            continue;
        }
        if b == b'"' && !in_single {
            in_double = !in_double;
        } else if b == b'\'' && !in_double {
            in_single = !in_single;
        } else if !in_single && !in_double {
            for &m in markers {
                if bytes[i..].starts_with(m.as_bytes()) {
                    // Preserve `#rgb` colour literals inside attribute values.
                    if m == "#" && i > 0 && matches!(bytes[i - 1], b'=' | b':' | b'(' | b',') {
                        continue;
                    }
                    return &line[..i];
                }
            }
        }
        i += 1;
    }
    line
}

fn parse_arch(source: &str) -> Option<GraphSpec> {
    let mut spec = GraphSpec::new(GraphDir::LeftRight);
    let mut group_stack: Vec<usize> = Vec::new();
    let mut had_statement = false;

    for raw_line in source.lines() {
        let line = strip_line_comment(raw_line, &["//", "%%", "#"]).trim();
        if line.is_empty() {
            continue;
        }
        if line == "}" {
            group_stack.pop()?;
            continue;
        }
        had_statement = true;

        // `direction: LR` / `direction LR`
        if let Some(rest) = line
            .strip_prefix("direction:")
            .or_else(|| line.strip_prefix("direction "))
        {
            spec.dir = parse_direction_word(rest)?;
            continue;
        }
        // `title: ...`
        if let Some(rest) = line.strip_prefix("title:").or_else(|| line.strip_prefix("title ")) {
            spec.title = Some(unquote(rest));
            continue;
        }

        // `group <id> ["Label"] [fill=#...] {` or `group <id>(icon)[Label] [in parent]`
        if let Some(rest) = line.strip_prefix("group ") {
            let opens_block = rest.trim_end().ends_with('{');
            let head = rest.trim_end().trim_end_matches('{').trim();
            if opens_block && group_stack.len() >= MAX_DIAGRAM_DEPTH {
                return None;
            }
            let (id, label, fill, explicit_parent) = parse_arch_group_header(head)?;
            let parent = match explicit_parent {
                Some(p) => spec.group_index.get(&p).copied(),
                None => group_stack.last().copied(),
            };
            let g_idx = spec.ensure_group(&id, &label, parent)?;
            if let Some(c) = fill {
                spec.groups[g_idx].fill = Some(c);
            }
            if opens_block {
                group_stack.push(g_idx);
            }
            continue;
        }

        // Edge lines: `a -> b [: label]`, `a --> b`, `a <-> b`, `a -- b`
        if let Some((from_id, to_id, arrow_start, arrow_end, dashed, label)) = parse_arch_edge_line(line) {
            let cur_group = group_stack.last().copied();
            let from = spec.ensure_node(&from_id, cur_group)?;
            let to = spec.ensure_node(&to_id, cur_group)?;
            if !spec.push_edge(GraphEdge {
                from,
                to,
                label,
                arrow_start,
                arrow_end,
                dashed,
            }) {
                return None;
            }
            continue;
        }

        // Node declaration: `node id ...`, `service id(icon)[Label] in group`, or `id: "Label" [shape=...]`
        let cur_group = group_stack.last().copied();
        if !parse_arch_node_line(line, cur_group, &mut spec) {
            return None;
        }
    }

    if !group_stack.is_empty() || !had_statement || spec.nodes.is_empty() {
        return None;
    }
    Some(spec)
}

fn parse_arch_group_header(head: &str) -> Option<(String, String, Option<String>, Option<String>)> {
    let mut owned = head.trim().to_string();
    if owned.is_empty() {
        return None;
    }
    let mut explicit_parent = None;
    if let Some(at) = owned.rfind(" in ") {
        let p = owned[at + 4..].trim();
        if !p.is_empty() && !p.contains(' ') {
            explicit_parent = Some(p.to_string());
            owned = owned[..at].trim().to_string();
        }
    }
    let mut fill = None;
    if let Some(at) = owned.find("fill=") {
        let after = &owned[at + 5..];
        let end = after.find(char::is_whitespace).unwrap_or(after.len());
        fill = sanitize_svg_color(&after[..end]);
        owned = format!("{} {}", owned[..at].trim(), after[end..].trim()).trim().to_string();
    }
    let s = owned.as_str();
    // Extract id + optional `(icon)` + optional `[Label]` or `"Label"`.
    let id_end = s.find(|c: char| c.is_whitespace() || matches!(c, '(' | '[' | ':')).unwrap_or(s.len());
    let id = s[..id_end].trim().to_string();
    if id.is_empty() || !is_ident(&id) {
        return None;
    }
    let mut rest = s[id_end..].trim();
    if let Some(after) = rest.strip_prefix('(')
        && let Some(close) = after.find(')')
    {
        rest = after[close + 1..].trim();
    }
    if let Some(after) = rest.strip_prefix(':') {
        rest = after.trim();
    }
    let label = if let Some(after) = rest.strip_prefix('[')
        && let Some(close) = after.rfind(']')
    {
        unquote(&after[..close])
    } else if !rest.is_empty() {
        unquote(rest)
    } else {
        id.clone()
    };
    Some((id, label, fill, explicit_parent))
}

fn parse_arch_edge_line(line: &str) -> Option<(String, String, bool, bool, bool, Option<String>)> {
    let ops: &[(&str, bool, bool, bool)] = &[
        ("<-->", true, true, true),
        ("<->", true, true, false),
        ("-->", false, true, true),
        ("->", false, true, false),
        ("<--", true, false, true),
        ("<-", true, false, false),
        ("--", false, false, false),
    ];
    let (op_pos, op, arrow_start, arrow_end, dashed) = find_edge_op(line, ops)?;
    let lhs = line[..op_pos].trim();
    let rhs_all = line[op_pos + op.len()..].trim();
    let (rhs, label) = split_edge_rhs_label(rhs_all);
    // Strip optional Mermaid architecture side qualifiers (`a:R` -> `a`, `L:b` -> `b`).
    let from_id = strip_arch_side(lhs, false);
    let to_id = strip_arch_side(rhs, true);
    if !is_ident(&from_id) || !is_ident(&to_id) {
        return None;
    }
    Some((from_id, to_id, arrow_start, arrow_end, dashed, label))
}

fn strip_arch_side(token: &str, side_first: bool) -> String {
    let t = token.trim().trim_end_matches("{group}").trim();
    if let Some((a, b)) = t.split_once(':') {
        let side = if side_first { a.trim() } else { b.trim() };
        let id = if side_first { b.trim() } else { a.trim() };
        if side.len() == 1 && matches!(side.as_bytes()[0].to_ascii_uppercase(), b'L' | b'R' | b'T' | b'B') {
            return id.to_string();
        }
    }
    t.to_string()
}

fn parse_arch_node_line(line: &str, cur_group: Option<usize>, spec: &mut GraphSpec) -> bool {
    let mut s = line
        .strip_prefix("service ")
        .or_else(|| line.strip_prefix("node "))
        .unwrap_or(line)
        .trim();
    if s.is_empty() {
        return false;
    }
    let mut explicit_group = cur_group;
    if let Some(at) = s.rfind(" in ") {
        let gname = s[at + 4..].trim();
        if !gname.is_empty() && is_ident(gname) {
            if let Some(&g_idx) = spec.group_index.get(gname) {
                explicit_group = Some(g_idx);
            } else if let Some(g_idx) = spec.ensure_group(gname, gname, None) {
                explicit_group = Some(g_idx);
            } else {
                return false;
            }
            s = s[..at].trim();
        }
    }

    // Parse optional trailing `[key=val, ...]` or `key=val` attributes.
    let mut shape = NodeShape::Rounded;
    let mut fill = None;
    let mut stroke = None;
    let mut text_color = None;
    let mut explicit_label: Option<String> = None;

    // Extract id.
    let id_end = s
        .find(|c: char| c.is_whitespace() || matches!(c, '(' | '[' | ':'))
        .unwrap_or(s.len());
    let id = s[..id_end].trim();
    if !is_ident(id) {
        return false;
    }
    let mut rest = s[id_end..].trim();

    // Optional `(icon)` hint (maps database/cloud/etc. to shape).
    if let Some(after) = rest.strip_prefix('(')
        && let Some(close) = after.find(')')
    {
        let icon = after[..close].trim();
        shape = NodeShape::parse(icon);
        rest = after[close + 1..].trim();
    }

    // Optional `[Label]` or `[k=v, ...]`.
    if let Some(after) = rest.strip_prefix('[')
        && let Some(close) = after.rfind(']')
    {
        let inner = after[..close].trim();
        if inner.contains('=') {
            for (k, v) in parse_attr_list(inner) {
                match k.as_str() {
                    "label" => explicit_label = Some(v),
                    "shape" => shape = NodeShape::parse(&v),
                    "fill" | "fillcolor" => fill = sanitize_svg_color(&v),
                    "color" | "stroke" => stroke = sanitize_svg_color(&v),
                    "fontcolor" => text_color = sanitize_svg_color(&v),
                    _ => {}
                }
            }
        } else if !inner.is_empty() {
            explicit_label = Some(unquote(inner));
        }
        rest = after[close + 1..].trim();
    }

    // Optional `: Label [shape=...] [fill=...]`
    if let Some(after) = rest.strip_prefix(':') {
        rest = after.trim();
    }

    // Remaining tokens: quoted label and/or `key=value` pairs.
    let mut label_parts: Vec<String> = Vec::new();
    for tok in split_shell_tokens(rest) {
        if let Some((k, v)) = tok.split_once('=') {
            match k.trim().to_ascii_lowercase().as_str() {
                "shape" => shape = NodeShape::parse(&unquote(v)),
                "fill" | "fillcolor" => fill = sanitize_svg_color(&unquote(v)),
                "color" | "stroke" => stroke = sanitize_svg_color(&unquote(v)),
                "fontcolor" => text_color = sanitize_svg_color(&unquote(v)),
                "label" => explicit_label = Some(unquote(v)),
                _ => {}
            }
        } else {
            label_parts.push(unquote(&tok));
        }
    }
    if explicit_label.is_none() && !label_parts.is_empty() {
        explicit_label = Some(label_parts.join(" "));
    }

    let Some(idx) = spec.ensure_node(id, explicit_group) else {
        return false;
    };
    if let Some(lbl) = explicit_label {
        spec.nodes[idx].label = lbl;
    }
    spec.nodes[idx].shape = shape;
    if fill.is_some() {
        spec.nodes[idx].fill = fill;
    }
    if stroke.is_some() {
        spec.nodes[idx].stroke = stroke;
    }
    if text_color.is_some() {
        spec.nodes[idx].text_color = text_color;
    }
    true
}

// ---------------------------------------------------------------------------
// 2. `bench` parser -> native Office `MermaidChartSpec` (E2)
// ---------------------------------------------------------------------------

fn parse_bench(source: &str, theme: &DiagramTheme) -> Option<MermaidChartSpec> {
    let mut title: Option<String> = None;
    let mut unit: Option<String> = None;
    let mut horizontal = true;
    let mut highlight: Option<String> = None;
    let mut series_names: Vec<String> = Vec::new();
    let mut categories: Vec<String> = Vec::new();
    let mut rows: Vec<Vec<Option<Number>>> = Vec::new();

    for raw_line in source.lines() {
        let line = strip_line_comment(raw_line, &["#", "//"]).trim();
        if line.is_empty() {
            continue;
        }
        // Markdown pipe table separator row: `| --- | ---: |`
        if line.starts_with('|') && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t')) {
            continue;
        }
        // Markdown pipe table row: `| Label | 120 | 45 |`
        if line.starts_with('|') && line.ends_with('|') && line.len() >= 3 {
            let cells: Vec<String> = line[1..line.len() - 1]
                .split('|')
                .map(|c| unquote(c.trim()))
                .collect();
            if cells.len() < 2 {
                return None;
            }
            let first_is_num = parse_bench_number(&cells[1]).is_some();
            if !first_is_num && series_names.is_empty() && rows.is_empty() {
                series_names = cells[1..].to_vec();
                continue;
            }
            let mut vals = Vec::new();
            for c in &cells[1..] {
                vals.push(Some(Number(parse_bench_number(c)?)));
            }
            if categories.len() >= MAX_DIAGRAM_NODES {
                return None;
            }
            categories.push(cells[0].clone());
            rows.push(vals);
            continue;
        }

        let item = line.strip_prefix("- ").unwrap_or(line).trim();
        let (key, val) = item.split_once(':')?;
        let key_clean = unquote(key.trim());
        let val_trim = val.trim();
        let key_lower = key_clean.to_ascii_lowercase();
        match key_lower.as_str() {
            "title" => {
                title = Some(unquote(val_trim));
                continue;
            }
            "unit" => {
                unit = Some(unquote(val_trim));
                continue;
            }
            "orientation" | "direction" | "layout" => {
                match val_trim.to_ascii_lowercase().as_str() {
                    "vertical" | "column" | "columns" => horizontal = false,
                    "horizontal" | "bar" | "bars" => horizontal = true,
                    _ => return None,
                }
                continue;
            }
            "highlight" => {
                highlight = Some(unquote(val_trim));
                continue;
            }
            "series" => {
                let names: Vec<String> = val_trim
                    .trim_matches(['[', ']'])
                    .split(',')
                    .map(|s| unquote(s.trim()))
                    .filter(|s| !s.is_empty())
                    .collect();
                if names.is_empty() {
                    return None;
                }
                series_names = names;
                continue;
            }
            _ => {}
        }

        // Data row: `Label: 420, 130` or `Label: 420` (optionally with trailing unit like `420 ms`).
        let parts: Vec<&str> = val_trim
            .trim_matches(['[', ']'])
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            return None;
        }
        let mut vals = Vec::new();
        for p in parts {
            vals.push(Some(Number(parse_bench_number(p)?)));
        }
        if categories.len() >= MAX_DIAGRAM_NODES {
            return None;
        }
        categories.push(key_clean);
        rows.push(vals);
    }

    if categories.is_empty() || rows.is_empty() {
        return None;
    }

    let col_count = rows.iter().map(Vec::len).max().unwrap_or(0);
    if col_count == 0 || col_count > 16 {
        return None;
    }
    if series_names.is_empty() {
        if col_count == 1 {
            series_names.push(unit.clone().unwrap_or_else(|| "Value".to_string()));
        } else {
            for i in 0..col_count {
                series_names.push(format!("Series {}", i + 1));
            }
        }
    }
    while series_names.len() < col_count {
        series_names.push(format!("Series {}", series_names.len() + 1));
    }

    let mut series: Vec<(String, Vec<Option<Number>>)> = Vec::new();
    for col in 0..col_count {
        let mut vals = Vec::new();
        for row in &rows {
            vals.push(row.get(col).copied().flatten());
        }
        series.push((series_names[col].clone(), vals));
    }

    let effective_title = match (title, &unit) {
        (Some(t), Some(u)) if !t.contains(u) => Some(format!("{t} ({u})")),
        (Some(t), _) => Some(t),
        (None, Some(u)) => Some(format!("Benchmark ({u})")),
        (None, None) => None,
    };

    let mut palette = theme.palette.clone();
    if palette.is_empty() {
        palette.push(theme.primary.clone());
    }

    Some(MermaidChartSpec {
        kind: if horizontal {
            NewChartKind::ClusteredBar
        } else {
            NewChartKind::ClusteredColumn
        },
        horizontal,
        title: effective_title,
        categories,
        series,
        series_kinds: Vec::new(),
        show_data: true,
        x_axis_title: None,
        x_range: None,
        y_axis_title: unit,
        y_range: None,
        point_labels: Vec::new(),
        style: MermaidChartStyle {
            palette,
            data_labels: true,
            data_labels_outside: true,
            highlight,
            ..MermaidChartStyle::default()
        },
    })
}

fn parse_bench_number(raw: &str) -> Option<f64> {
    let t = raw.trim().trim_matches('"').trim_matches('\'');
    if t.is_empty() {
        return None;
    }
    // Strip trailing unit token (e.g. `120 ms`, `45%`, `1.5s`) only after a valid numeric prefix.
    let num_token = t.split_whitespace().next()?;
    let trimmed = num_token.trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '%');
    let v: f64 = trimmed.parse().ok()?;
    v.is_finite().then_some(v)
}

// ---------------------------------------------------------------------------
// 3. `dot` / `graphviz` parser (D3 subset)
// ---------------------------------------------------------------------------

fn strip_c_comments(source: &str) -> Option<String> {
    let mut out = String::new();
    let bytes = source.as_bytes();
    let mut i = 0;
    let mut in_quote = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_quote {
            if b == b'\\' && i + 1 < bytes.len() {
                out.push('\\');
                let next_ch = source[i + 1..].chars().next()?;
                out.push(next_ch);
                i += 1 + next_ch.len_utf8();
                continue;
            }
            if b == b'"' {
                in_quote = false;
            }
            let ch = source[i..].chars().next()?;
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'"' {
            in_quote = true;
            out.push('"');
            i += 1;
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            let mut closed = false;
            while i + 1 < bytes.len() {
                if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                return None;
            }
            continue;
        }
        let ch = source[i..].chars().next()?;
        out.push(ch);
        i += ch.len_utf8();
    }
    if in_quote {
        return None;
    }
    Some(out)
}

fn parse_dot(source: &str) -> Option<GraphSpec> {
    let cleaned = strip_c_comments(source)?;
    let trimmed = cleaned.trim();
    let (directed, after_kw) = if let Some(rest) = trimmed.strip_prefix("strict ") {
        let r = rest.trim_start();
        if let Some(a) = r.strip_prefix("digraph") {
            (true, a)
        } else if let Some(a) = r.strip_prefix("graph") {
            (false, a)
        } else {
            return None;
        }
    } else if let Some(a) = trimmed.strip_prefix("digraph") {
        (true, a)
    } else if let Some(a) = trimmed.strip_prefix("graph") {
        (false, a)
    } else {
        return None;
    };

    // Must be followed by whitespace, `{`, or graph name then `{`.
    let open = after_kw.find('{')?;
    let close = after_kw.rfind('}')?;
    if close <= open {
        return None;
    }
    if !after_kw[close + 1..].trim().is_empty() {
        return None;
    }
    let body = &after_kw[open + 1..close];
    let mut spec = GraphSpec::new(GraphDir::TopBottom);
    parse_dot_block(body, directed, None, 0, &mut spec)?;
    if spec.nodes.is_empty() {
        return None;
    }
    Some(spec)
}

fn parse_dot_block(
    body: &str,
    directed: bool,
    cur_group: Option<usize>,
    depth: usize,
    spec: &mut GraphSpec,
) -> Option<()> {
    if depth > MAX_DIAGRAM_DEPTH {
        return None;
    }
    let stmts = split_brace_statements(body)?;
    for stmt in stmts {
        let s = stmt.trim();
        if s.is_empty() {
            continue;
        }
        // `subgraph [cluster_x] { ... }`
        if let Some(rest) = s.strip_prefix("subgraph") {
            let open = rest.find('{')?;
            let close = rest.rfind('}')?;
            let raw_name = unquote(rest[..open].trim());
            let inner = &rest[open + 1..close];
            let sub_group = if raw_name.starts_with("cluster") || !raw_name.is_empty() {
                let title = raw_name.strip_prefix("cluster_").unwrap_or(&raw_name);
                Some(spec.ensure_group(&raw_name, title, cur_group)?)
            } else {
                cur_group
            };
            parse_dot_block(inner, directed, sub_group, depth + 1, spec)?;
            continue;
        }

        // Default attribute statements (`node [...]`, `edge [...]`, `graph [...]`).
        if let Some(rest) = s.strip_prefix("graph").filter(|r| r.trim_start().starts_with('[')) {
            let attrs = extract_dot_attrs(rest.trim())?;
            for (k, v) in attrs {
                apply_dot_graph_attr(&k, &v, cur_group, spec)?;
            }
            continue;
        }
        if (s.starts_with("node") || s.starts_with("edge"))
            && s[4..].trim_start().starts_with('[')
        {
            continue;
        }

        // Split trailing `[attr=val, ...]`.
        let (head, attrs) = split_dot_head_and_attrs(s)?;

        // Edge chain: `a -> b -> c` or `a -- b`.
        let edge_op = if directed { "->" } else { "--" };
        if contains_outside_quotes(head, edge_op) || contains_outside_quotes(head, "--") || contains_outside_quotes(head, "->") {
            let op = if contains_outside_quotes(head, "->") { "->" } else { "--" };
            let chain = split_outside_quotes(head, op);
            if chain.len() < 2 {
                return None;
            }
            let mut label = None;
            let mut dashed = false;
            let mut arrow_start = false;
            let mut arrow_end = op == "->";
            for (k, v) in &attrs {
                match k.as_str() {
                    "label" => label = Some(v.clone()),
                    "style" if v.contains("dashed") || v.contains("dotted") => dashed = true,
                    "dir" => match v.to_ascii_lowercase().as_str() {
                        "both" => {
                            arrow_start = true;
                            arrow_end = true;
                        }
                        "none" => {
                            arrow_start = false;
                            arrow_end = false;
                        }
                        "back" => {
                            arrow_start = true;
                            arrow_end = false;
                        }
                        "forward" => {
                            arrow_start = false;
                            arrow_end = true;
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
            for pair in chain.windows(2) {
                let a = strip_dot_port(pair[0]);
                let b = strip_dot_port(pair[1]);
                let from = spec.ensure_node(&a, cur_group)?;
                let to = spec.ensure_node(&b, cur_group)?;
                if !spec.push_edge(GraphEdge {
                    from,
                    to,
                    label: label.clone(),
                    arrow_start,
                    arrow_end,
                    dashed,
                }) {
                    return None;
                }
            }
            continue;
        }

        // Graph/cluster assignment: `rankdir=LR`, `label="Cluster"`, `fillcolor="#eef"`.
        if attrs.is_empty() && contains_outside_quotes(head, "=") {
            let (k, v) = head.split_once('=')?;
            apply_dot_graph_attr(&k.trim().to_ascii_lowercase(), &unquote(v.trim()), cur_group, spec)?;
            continue;
        }

        // Node declaration: `id [label="...", shape=box, fillcolor="..."]`.
        let node_id = unquote(head.trim());
        if node_id.is_empty() || node_id.contains('{') || node_id.contains('}') {
            return None;
        }
        let idx = spec.ensure_node(&node_id, cur_group)?;
        for (k, v) in attrs {
            match k.as_str() {
                "label" => spec.nodes[idx].label = v,
                "shape" => spec.nodes[idx].shape = NodeShape::parse(&v),
                "fillcolor" => spec.nodes[idx].fill = sanitize_svg_color(&v),
                "color" => spec.nodes[idx].stroke = sanitize_svg_color(&v),
                "fontcolor" => spec.nodes[idx].text_color = sanitize_svg_color(&v),
                _ => {}
            }
        }
    }
    Some(())
}

fn apply_dot_graph_attr(key: &str, value: &str, cur_group: Option<usize>, spec: &mut GraphSpec) -> Option<()> {
    match key {
        "rankdir" => {
            spec.dir = parse_direction_word(value)?;
        }
        "label" => {
            if let Some(g) = cur_group {
                spec.groups[g].title = value.to_string();
            } else {
                spec.title = Some(value.to_string());
            }
        }
        "fillcolor" | "bgcolor" => {
            if let Some(g) = cur_group {
                spec.groups[g].fill = sanitize_svg_color(value);
            }
        }
        _ => {}
    }
    Some(())
}

fn strip_dot_port(raw: &str) -> String {
    let t = raw.trim();
    if t.starts_with('"') && t.ends_with('"') {
        return unquote(t);
    }
    let base = t.split(':').next().unwrap_or(t).trim();
    unquote(base)
}

fn split_dot_head_and_attrs(stmt: &str) -> Option<(&str, Vec<(String, String)>)> {
    let mut in_quote = false;
    let mut bracket_start = None;
    let bytes = stmt.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if !b.is_ascii() {
            i += 1;
            continue;
        }
        if b == b'\\' && in_quote {
            i += 1;
            if i < bytes.len() && bytes[i].is_ascii() {
                i += 1;
            }
            continue;
        }
        if b == b'"' {
            in_quote = !in_quote;
        } else if !in_quote && b == b'[' {
            bracket_start = Some(i);
            break;
        }
        i += 1;
    }
    let Some(start) = bracket_start else {
        return Some((stmt.trim(), Vec::new()));
    };
    let head = stmt[..start].trim();
    let attrs = extract_dot_attrs(stmt[start..].trim())?;
    Some((head, attrs))
}

fn extract_dot_attrs(bracketed: &str) -> Option<Vec<(String, String)>> {
    let mut all = Vec::new();
    let mut rest = bracketed.trim();
    let mut passes = 0usize;
    while !rest.is_empty() {
        passes += 1;
        if passes > MAX_LAYOUT_PASSES {
            return None;
        }
        let after = rest.strip_prefix('[')?;
        let close = find_matching_bracket(after)?;
        all.extend(parse_attr_list(&after[..close]));
        rest = after[close + 1..].trim();
    }
    Some(all)
}

fn find_matching_bracket(s: &str) -> Option<usize> {
    let mut in_quote = false;
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if !b.is_ascii() {
            i += 1;
            continue;
        }
        if b == b'\\' && in_quote {
            i += 1;
            if i < bytes.len() && bytes[i].is_ascii() {
                i += 1;
            }
            continue;
        }
        if b == b'"' {
            in_quote = !in_quote;
        } else if !in_quote && b == b']' {
            return Some(i);
        }
        i += 1;
    }
    None
}

// ---------------------------------------------------------------------------
// 4. `d2` parser (D3 subset)
// ---------------------------------------------------------------------------

fn parse_d2(source: &str) -> Option<GraphSpec> {
    let mut spec = GraphSpec::new(GraphDir::LeftRight);
    parse_d2_block(source, None, None, 0, &mut spec)?;
    if spec.nodes.is_empty() {
        return None;
    }
    Some(spec)
}

fn parse_d2_block(
    body: &str,
    cur_group: Option<usize>,
    scope_prefix: Option<&str>,
    depth: usize,
    spec: &mut GraphSpec,
) -> Option<()> {
    if depth > MAX_DIAGRAM_DEPTH {
        return None;
    }
    let stmts = split_brace_statements(body)?;
    for stmt in stmts {
        let s = strip_line_comment(stmt.trim(), &["#"]).trim();
        if s.is_empty() {
            continue;
        }

        // `direction: right|down|left|up`
        if let Some(rest) = s.strip_prefix("direction:") {
            spec.dir = parse_direction_word(rest)?;
            continue;
        }

        // Nested container or node property block: `id [: Label] { ... }`
        if let Some(open) = find_char_outside_quotes(s, '{') {
            let close = s.rfind('}')?;
            if close <= open || !s[close + 1..].trim().is_empty() {
                return None;
            }
            let header = s[..open].trim();
            let inner = &s[open + 1..close];
            let (raw_id, raw_label) = match header.split_once(':') {
                Some((a, b)) => (unquote(a.trim()), unquote(b.trim())),
                None => (unquote(header), String::new()),
            };
            if raw_id.is_empty() {
                return None;
            }
            let qual_id = qualify_d2_id(scope_prefix, &raw_id);
            if is_d2_node_attr_block(inner) {
                let idx = spec.ensure_node(&qual_id, cur_group)?;
                if !raw_label.is_empty() {
                    spec.nodes[idx].label = raw_label;
                }
                apply_d2_node_attr_block(inner, idx, spec)?;
            } else {
                let title = if raw_label.is_empty() { raw_id.clone() } else { raw_label };
                let g_idx = spec.ensure_group(&qual_id, &title, cur_group)?;
                parse_d2_block(inner, Some(g_idx), Some(&qual_id), depth + 1, spec)?;
            }
            continue;
        }

        // Edge statement: `a -> b [: label]`, `a <-> b`, `a -- b`, `a <- b`
        let ops: &[(&str, bool, bool, bool)] = &[
            ("<->", true, true, false),
            ("->", false, true, false),
            ("<-", true, false, false),
            ("--", false, false, false),
        ];
        if let Some((op_pos, op, arrow_start, arrow_end, dashed)) = find_edge_op(s, ops) {
            let (chain_part, edge_label) = split_d2_edge_and_label(s, op_pos);
            let nodes_raw = split_outside_quotes(chain_part, op);
            if nodes_raw.len() < 2 {
                return None;
            }
            for pair in nodes_raw.windows(2) {
                let a = qualify_d2_id(scope_prefix, &unquote(pair[0].trim()));
                let b = qualify_d2_id(scope_prefix, &unquote(pair[1].trim()));
                let from = spec.ensure_node(&a, cur_group)?;
                let to = spec.ensure_node(&b, cur_group)?;
                if !spec.push_edge(GraphEdge {
                    from,
                    to,
                    label: edge_label.clone(),
                    arrow_start,
                    arrow_end,
                    dashed,
                }) {
                    return None;
                }
            }
            continue;
        }

        // Property or node declaration: `a.shape: cylinder`, `a.style.fill: "#eef"`, `a: Label`, or bare `a`.
        if let Some((lhs, rhs)) = split_once_outside_quotes(s, ':') {
            let lhs = lhs.trim();
            let rhs_val = unquote(rhs.trim());
            if let Some((target, prop)) = split_d2_property(lhs) {
                let qual_target = qualify_d2_id(scope_prefix, target);
                if target.is_empty() {
                    // Container-level attribute (`style.fill: ...`).
                    if let Some(g) = cur_group && prop == "style.fill" {
                        spec.groups[g].fill = sanitize_svg_color(&rhs_val);
                    }
                    continue;
                }
                let idx = spec.ensure_node(&qual_target, cur_group)?;
                apply_d2_prop(prop, &rhs_val, idx, spec);
            } else {
                let qual_id = qualify_d2_id(scope_prefix, &unquote(lhs));
                let idx = spec.ensure_node(&qual_id, cur_group)?;
                if !rhs_val.is_empty() {
                    spec.nodes[idx].label = rhs_val;
                }
            }
        } else {
            let id = unquote(s);
            if !is_d2_ident(&id) {
                return None;
            }
            let qual_id = qualify_d2_id(scope_prefix, &id);
            spec.ensure_node(&qual_id, cur_group)?;
        }
    }
    Some(())
}

fn qualify_d2_id(scope: Option<&str>, id: &str) -> String {
    match scope {
        Some(prefix) if !id.contains('.') => format!("{prefix}.{id}"),
        _ => id.to_string(),
    }
}

fn is_d2_node_attr_block(inner: &str) -> bool {
    let mut saw = false;
    for raw in inner.lines() {
        let l = strip_line_comment(raw, &["#"]).trim();
        if l.is_empty() {
            continue;
        }
        saw = true;
        if !(l.starts_with("shape:")
            || l.starts_with("label:")
            || l.starts_with("style.")
            || l.starts_with("style:")
            || l.starts_with("icon:"))
        {
            return false;
        }
    }
    saw
}

fn apply_d2_node_attr_block(inner: &str, idx: usize, spec: &mut GraphSpec) -> Option<()> {
    for raw in inner.lines() {
        let l = strip_line_comment(raw, &["#"]).trim();
        if l.is_empty() {
            continue;
        }
        let (k, v) = l.split_once(':')?;
        apply_d2_prop(k.trim(), &unquote(v.trim()), idx, spec);
    }
    Some(())
}

fn apply_d2_prop(prop: &str, val: &str, idx: usize, spec: &mut GraphSpec) {
    match prop.trim().to_ascii_lowercase().as_str() {
        "shape" => spec.nodes[idx].shape = NodeShape::parse(val),
        "label" => spec.nodes[idx].label = val.to_string(),
        "style.fill" | "fill" => spec.nodes[idx].fill = sanitize_svg_color(val),
        "style.stroke" | "stroke" => spec.nodes[idx].stroke = sanitize_svg_color(val),
        "style.font-color" | "fontcolor" => spec.nodes[idx].text_color = sanitize_svg_color(val),
        _ => {}
    }
}

fn split_d2_property(lhs: &str) -> Option<(&str, &str)> {
    for suffix in [".shape", ".label", ".style.fill", ".style.stroke", ".style.font-color"] {
        if let Some(target) = lhs.strip_suffix(suffix) {
            return Some((target.trim(), &suffix[1..]));
        }
    }
    if matches!(lhs, "shape" | "label" | "style.fill" | "style.stroke" | "style.font-color") {
        return Some(("", lhs));
    }
    None
}

fn split_d2_edge_and_label(stmt: &str, after_first_op: usize) -> (&str, Option<String>) {
    // Only split on `:` appearing after the edge operator.
    if let Some(rel) = find_char_outside_quotes(&stmt[after_first_op..], ':') {
        let at = after_first_op + rel;
        let label = unquote(stmt[at + 1..].trim());
        let lbl = (!label.is_empty()).then_some(label);
        (stmt[..at].trim(), lbl)
    } else {
        (stmt.trim(), None)
    }
}

// ---------------------------------------------------------------------------
// Shared token / statement utilities (zero external dependencies)
// ---------------------------------------------------------------------------

fn is_ident(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn is_d2_ident(s: &str) -> bool {
    !s.is_empty()
        && !s.contains('{')
        && !s.contains('}')
        && !s.contains(';')
        && s.chars().all(|c| !c.is_control())
}

fn find_char_outside_quotes(s: &str, target: char) -> Option<usize> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    for (idx, ch) in s.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if ch == '\\' && (in_single || in_double) {
            escape = true;
            continue;
        }
        if ch == '"' && !in_single {
            in_double = !in_double;
        } else if ch == '\'' && !in_double {
            in_single = !in_single;
        } else if !in_single && !in_double && ch == target {
            return Some(idx);
        }
    }
    None
}

fn split_once_outside_quotes(s: &str, sep: char) -> Option<(&str, &str)> {
    let at = find_char_outside_quotes(s, sep)?;
    Some((&s[..at], &s[at + sep.len_utf8()..]))
}

fn contains_outside_quotes(s: &str, needle: &str) -> bool {
    let mut in_quote = false;
    let bytes = s.as_bytes();
    let needle_b = needle.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii() {
            i += 1;
            continue;
        }
        if bytes[i] == b'\\' && in_quote {
            i += 1;
            if i < bytes.len() && bytes[i].is_ascii() {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'"' {
            in_quote = !in_quote;
        } else if !in_quote && bytes[i..].starts_with(needle_b) {
            return true;
        }
        i += 1;
    }
    false
}

fn split_outside_quotes<'a>(s: &'a str, needle: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut in_quote = false;
    let bytes = s.as_bytes();
    let needle_b = needle.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii() {
            i += 1;
            continue;
        }
        if bytes[i] == b'\\' && in_quote {
            i += 1;
            if i < bytes.len() && bytes[i].is_ascii() {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'"' {
            in_quote = !in_quote;
            i += 1;
            continue;
        }
        if !in_quote && bytes[i..].starts_with(needle_b) {
            out.push(&s[start..i]);
            i += needle_b.len();
            start = i;
            continue;
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

fn find_edge_op<'a>(
    s: &str,
    ops: &'a [(&'a str, bool, bool, bool)],
) -> Option<(usize, &'a str, bool, bool, bool)> {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii() {
            i += 1;
            continue;
        }
        if bytes[i] == b'\\' && (in_single || in_double) {
            i += 2;
            continue;
        }
        if bytes[i] == b'"' && !in_single {
            in_double = !in_double;
        } else if bytes[i] == b'\'' && !in_double {
            in_single = !in_single;
        } else if !in_single && !in_double {
            for &(op, a_start, a_end, dashed) in ops {
                if bytes[i..].starts_with(op.as_bytes()) {
                    return Some((i, op, a_start, a_end, dashed));
                }
            }
        }
        i += 1;
    }
    None
}

fn split_edge_rhs_label(rhs_all: &str) -> (&str, Option<String>) {
    if let Some((rhs, lbl)) = split_once_outside_quotes(rhs_all, ':') {
        let rhs_t = rhs.trim();
        let lbl_t = unquote(lbl.trim());
        // Distinguish Mermaid architecture `L:node` from `node: edge label`.
        if rhs_t.len() == 1 && matches!(rhs_t.as_bytes()[0].to_ascii_uppercase(), b'L' | b'R' | b'T' | b'B') {
            return (rhs_all.trim(), None);
        }
        return (rhs_t, (!lbl_t.is_empty()).then_some(lbl_t));
    }
    (rhs_all.trim(), None)
}

/// Split statements separated by `;` or newlines at brace depth 0 (preserving nested `{ ... }` blocks).
fn split_brace_statements(body: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut brace_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut in_quote = false;
    let mut in_line_comment = false;
    let mut escape = false;

    for ch in body.chars() {
        if in_line_comment {
            if ch == '\n' {
                in_line_comment = false;
                if brace_depth == 0 && bracket_depth == 0 {
                    let t = cur.trim();
                    if !t.is_empty() {
                        out.push(t.to_string());
                    }
                    cur.clear();
                } else {
                    cur.push('\n');
                }
            }
            continue;
        }
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if in_quote {
            cur.push(ch);
            if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_quote = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_quote = true;
                cur.push(ch);
            }
            '#' if cur.trim().is_empty() => {
                in_line_comment = true;
            }
            '{' => {
                brace_depth += 1;
                if brace_depth > MAX_DIAGRAM_DEPTH + 1 {
                    return None;
                }
                cur.push(ch);
            }
            '}' => {
                if brace_depth == 0 {
                    return None;
                }
                brace_depth -= 1;
                cur.push(ch);
                if brace_depth == 0 && bracket_depth == 0 {
                    let t = cur.trim();
                    if !t.is_empty() {
                        out.push(t.to_string());
                    }
                    cur.clear();
                }
            }
            '[' => {
                bracket_depth += 1;
                cur.push(ch);
            }
            ']' => {
                if bracket_depth == 0 {
                    return None;
                }
                bracket_depth -= 1;
                cur.push(ch);
            }
            ';' | '\n' if brace_depth == 0 && bracket_depth == 0 => {
                let t = cur.trim();
                if !t.is_empty() {
                    out.push(t.to_string());
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if in_quote || brace_depth != 0 || bracket_depth != 0 {
        return None;
    }
    let tail = cur.trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    Some(out)
}

fn parse_attr_list(inner: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    let mut escape = false;
    for ch in inner.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if in_quote {
            cur.push(ch);
            if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_quote = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_quote = true;
                cur.push(ch);
            }
            ',' | ';' => {
                let t = cur.trim();
                if !t.is_empty() {
                    parts.push(t.to_string());
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let tail = cur.trim();
    if !tail.is_empty() {
        parts.push(tail.to_string());
    }
    for part in parts {
        if let Some((k, v)) = part.split_once('=') {
            out.push((k.trim().to_ascii_lowercase(), unquote_escaped(v.trim())));
        }
    }
    out
}

fn unquote_escaped(s: &str) -> String {
    let raw = unquote(s);
    raw.replace("\\n", "\n").replace("\\\"", "\"").replace("\\\\", "\\")
}

fn split_shell_tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote: Option<char> = None;
    let mut escape = false;
    for ch in s.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if let Some(q) = in_quote {
            cur.push(ch);
            if ch == '\\' {
                escape = true;
            } else if ch == q {
                in_quote = None;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            in_quote = Some(ch);
            cur.push(ch);
        } else if ch.is_whitespace() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}
