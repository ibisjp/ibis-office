// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A ```` ```svg ```` block (GitHub #394): the SVG written in the Markdown, drawn as a vector picture. What it may not bring into the
//! file is left out first: scripts and what runs them (`on…` attributes, `javascript:`), and what is fetched from outside (links that
//! are not to the picture's own parts, `@import`, `url(…)` of another file), so the picture shows the same offline, on every OS, and
//! nothing runs when it is drawn.

use super::MermaidOutput;

/// The elements left out with what is in them: those that run code, hold another document, or play media.
const DROPPED_ELEMENTS: [&str; 9] = ["script", "foreignObject", "iframe", "object", "embed", "audio", "video", "handler", "listener"];

/// The SVG `source` cleaned (see the module) with its size in px; `None` when it is not an SVG document (the block stays code).
pub fn render_svg_block(source: &str) -> Option<MermaidOutput> {
    let text = source.trim();
    ibis_ooxml::nesting::check("SVG", text).ok()?;
    // Read as a local SVG picture is read (no entities, a root `<svg>`), then cleaned rather than refused.
    let doc = crate::markdown::parse_safe_svg_xml(text.as_bytes())?;
    let root = doc.root_element();
    let mut out = String::with_capacity(text.len());
    write_element(root, None, &mut out);
    let (width_px, height_px) = size_of(root);
    Some(MermaidOutput::Svg { bytes: out.into_bytes(), width_px, height_px })
}

/// Whether an attribute's value fetches from outside or runs code.
fn unsafe_value(value: &str) -> bool {
    let v: String = value.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    if v.contains("javascript:") || v.contains("vbscript:") || v.contains("file:") || v.contains("@import") || v.contains("http://") || v.contains("https://") || v.starts_with("//") { // host-lint-allow: sanitizer rejecting javascript: URLs in SVG attributes
        return true;
    }
    // `url(…)` only to the picture's own parts (`url(#id)`).
    let mut rest = v.as_str();
    while let Some(at) = rest.find("url(") {
        let inside = rest[at + 4..].trim_start_matches(['"', '\'']);
        if !inside.starts_with('#') {
            return true;
        }
        rest = &rest[at + 4..];
    }
    false
}

/// Whether a link (`href`, `xlink:href`) stays: to a part of the picture (`#id`) or a picture inside it (`data:image/…`, not SVG, which
/// could hold a script).
fn safe_link(value: &str) -> bool {
    let v = value.trim().to_ascii_lowercase();
    v.starts_with('#') || (v.starts_with("data:image/") && !v.starts_with("data:image/svg"))
}

fn write_element(node: roxmltree::Node, parent: Option<roxmltree::Node>, out: &mut String) {
    let name = qualified(node, node.tag_name().namespace(), node.tag_name().name());
    out.push('<');
    out.push_str(&name);
    // The namespaces declared here: all on the root, and those a child has that its parent has not.
    for ns in node.namespaces() {
        if ns.uri() == "http://www.w3.org/XML/1998/namespace" {
            continue;
        }
        let inherited = parent.is_some_and(|p| p.namespaces().any(|q| q.name() == ns.name() && q.uri() == ns.uri()));
        // (A namespace's name is a name, not fetched: kept as it is.)
        if inherited {
            continue;
        }
        match ns.name() {
            Some(prefix) => out.push_str(&format!(" xmlns:{prefix}=\"{}\"", escape(ns.uri()))),
            None => out.push_str(&format!(" xmlns=\"{}\"", escape(ns.uri()))),
        }
    }
    if parent.is_none() && node.tag_name().namespace().is_none() {
        out.push_str(" xmlns=\"http://www.w3.org/2000/svg\"");
    }
    for attr in node.attributes() {
        let local = attr.name();
        if local.to_ascii_lowercase().starts_with("on") {
            continue;
        }
        if local == "href" {
            if !safe_link(attr.value()) {
                continue;
            }
        } else if unsafe_value(attr.value()) {
            continue;
        }
        out.push_str(&format!(" {}=\"{}\"", qualified(node, attr.namespace(), local), escape(attr.value())));
    }
    out.push('>');
    for child in node.children() {
        if child.is_element() {
            if DROPPED_ELEMENTS.contains(&child.tag_name().name()) {
                continue;
            }
            if child.tag_name().name() == "style" && child.text().is_some_and(unsafe_value) {
                continue;
            }
            write_element(child, Some(node), out);
        } else if child.is_text() {
            out.push_str(&escape(child.text().unwrap_or("")));
        }
    }
    out.push_str("</");
    out.push_str(&name);
    out.push('>');
}

/// `name` with the prefix its namespace has where `node` is (none for the default namespace).
fn qualified(node: roxmltree::Node, namespace: Option<&str>, name: &str) -> String {
    match namespace.and_then(|uri| node.lookup_prefix(uri)) {
        Some(prefix) if !prefix.is_empty() => format!("{prefix}:{name}"),
        _ => name.to_string(),
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The picture's size in px: its `width` and `height` (px, or no unit), else its `viewBox`, else SVG's default of 300 × 150 (the
/// size a browser gives an SVG that says none).
fn size_of(root: roxmltree::Node) -> (u32, u32) {
    let length = |name: &str| root.attribute(name).and_then(|v| v.trim().trim_end_matches("px").trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0);
    let view: Option<Vec<f64>> = root.attribute("viewBox").map(|v| v.split([' ', ',']).filter(|s| !s.is_empty()).filter_map(|s| s.parse::<f64>().ok()).collect());
    let (vw, vh) = match view.as_deref() {
        Some([_, _, w, h]) if *w > 0.0 && *h > 0.0 => (Some(*w), Some(*h)),
        _ => (None, None),
    };
    let (w, h) = match (length("width"), length("height")) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, vw.zip(vh).map_or(150.0, |(a, b)| w * b / a)),
        (None, Some(h)) => (vw.zip(vh).map_or(300.0, |(a, b)| h * a / b), h),
        (None, None) => (vw.unwrap_or(300.0), vh.unwrap_or(150.0)),
    };
    let clamp = |v: f64| v.round().clamp(1.0, 10_000.0) as u32;
    (clamp(w), clamp(h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cleaned(svg: &str) -> String {
        match render_svg_block(svg) {
            Some(MermaidOutput::Svg { bytes, .. }) => String::from_utf8(bytes).unwrap(),
            _ => panic!("not an SVG"),
        }
    }

    #[test]
    fn keeps_shapes_and_drops_scripts_and_links() {
        let out = cleaned("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"10\" height=\"20\" onload=\"x()\"><script>alert(1)</script><a xlink:href=\"https://example.com\"><rect width=\"10\" height=\"10\" fill=\"url(#g)\"/></a><image href=\"https://example.com/a.png\"/><use xlink:href=\"#r\"/><style>@import url(https://x/y.css);</style></svg>");
        assert!(out.contains("<rect") && out.contains("url(#g)") && out.contains("xlink:href=\"#r\""), "{out}");
        assert!(!out.contains("script") && !out.contains("https://") && !out.contains("onload") && !out.contains("@import"), "{out}");
        assert!(roxmltree::Document::parse(&out).is_ok(), "{out}");
    }

    #[test]
    fn size_from_attributes_or_view_box() {
        assert!(matches!(render_svg_block("<svg width=\"200\" height=\"100\"/>"), Some(MermaidOutput::Svg { width_px: 200, height_px: 100, .. })));
        assert!(matches!(render_svg_block("<svg viewBox=\"0 0 40 30\"/>"), Some(MermaidOutput::Svg { width_px: 40, height_px: 30, .. })));
        assert!(matches!(render_svg_block("<svg/>"), Some(MermaidOutput::Svg { width_px: 300, height_px: 150, .. })));
        assert!(render_svg_block("<html/>").is_none() && render_svg_block("not xml").is_none());
    }
}
