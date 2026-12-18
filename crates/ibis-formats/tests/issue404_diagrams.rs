// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #404 stage 3a (2-E Pure-Rust technical diagrams):
//! Tests T01-T06, T09-T15 of `tasks/doc/test-design/issue-404-stage3-diagrams-vault.md`.

use std::path::PathBuf;
use std::time::Instant;

use ibis_doc_model::{MediaFormat, Presentation, Shape, ShapeKind, Slide};
use ibis_formats::markdown::open_markdown_file;
use ibis_formats::mermaid::{
    DiagramTheme, MAX_DIAGRAM_DEPTH, MAX_DIAGRAM_EDGES, MAX_DIAGRAM_NODES,
    MAX_DIAGRAM_SOURCE_BYTES, MermaidOutput, is_diagram_language, render_diagram,
};
use ibis_formats::SaveOptions;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue404-diagrams")
}

fn read_fixture(name: &str) -> Vec<u8> {
    std::fs::read(fixture_dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn open_deck(name: &str) -> ibis_formats::Opened {
    let opened = open_markdown_file(read_fixture(name), Some(&fixture_dir()))
        .unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(opened.presentation.marp.is_some(), "{name} must open as a Marp presentation");
    opened
}

fn slide_svgs(pres: &Presentation, slide_idx: usize) -> Vec<(&Shape, String)> {
    let mut out = Vec::new();
    for shape in &pres.slides[slide_idx].shapes {
        if let ShapeKind::Picture(pic) = &shape.kind
            && let Some(media) = pres.media(pic.media)
            && media.format == MediaFormat::Svg
        {
            let svg = String::from_utf8(media.data.to_vec()).expect("valid utf-8 svg");
            out.push((shape, svg));
        }
    }
    out
}

fn slide_text(slide: &Slide) -> String {
    slide
        .shapes
        .iter()
        .filter_map(|s| s.text_body())
        .flat_map(|b| b.paragraphs.iter())
        .map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Extract `(id, x, y, w, h)` for every `<g data-role="node" ...>` inside a rendered diagram SVG.
fn parse_svg_node_rects(svg: &str) -> Vec<(String, f32, f32, f32, f32)> {
    let doc = roxmltree::Document::parse(svg).expect("valid XML SVG");
    let mut rects = Vec::new();
    for node in doc.descendants() {
        if node.has_tag_name("g") && node.attribute("data-role") == Some("node") {
            let id = node.attribute("data-id").unwrap_or("").to_string();
            let x: f32 = node.attribute("data-x").unwrap().parse().unwrap();
            let y: f32 = node.attribute("data-y").unwrap().parse().unwrap();
            let w: f32 = node.attribute("data-w").unwrap().parse().unwrap();
            let h: f32 = node.attribute("data-h").unwrap().parse().unwrap();
            assert!(x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite(), "non-finite node rect: {id}");
            rects.push((id, x, y, w, h));
        }
    }
    rects
}

fn assert_no_node_overlap(svg: &str) {
    let rects = parse_svg_node_rects(svg);
    assert!(!rects.is_empty(), "expected at least 1 node rect in SVG");
    for i in 0..rects.len() {
        let (id1, x1, y1, w1, h1) = &rects[i];
        for (id2, x2, y2, w2, h2) in &rects[i + 1..] {
            let overlap_x = (x1 + w1).min(x2 + w2) - x1.max(*x2);
            let overlap_y = (y1 + h1).min(y2 + h2) - y1.max(*y2);
            assert!(
                overlap_x <= 0.5 || overlap_y <= 0.5,
                "nodes {id1} and {id2} overlap by ({overlap_x:.1}, {overlap_y:.1})"
            );
        }
    }
}

fn assert_shape_inside_slide(pres: &Presentation, shape: &Shape) {
    let size = pres.slide_size;
    assert!(shape.frame.x >= 0, "shape left out of slide: {:?}", shape.frame);
    assert!(shape.frame.y >= 0, "shape top out of slide: {:?}", shape.frame);
    assert!(
        shape.frame.x + shape.frame.width <= size.width + 1,
        "shape right out of slide: {:?} vs {:?}",
        shape.frame,
        size
    );
    assert!(
        shape.frame.y + shape.frame.height <= size.height + 1,
        "shape bottom out of slide: {:?} vs {:?}",
        shape.frame,
        size
    );
}

// T01: `arch` (3 groups, 6 nodes, directed edges, Japanese labels) -> self-contained SVG, no overlap, fits in slide.
#[test]
fn issue404_diagrams_t01_arch_renders_svg_without_overlap() {
    let opened = open_deck("all-diagrams.md");
    let pres = &opened.presentation;
    assert_eq!(pres.slides.len(), 4);

    let svgs = slide_svgs(pres, 0);
    assert_eq!(svgs.len(), 1, "slide 1 must hold 1 SVG diagram");
    let (shape, svg) = &svgs[0];
    assert_shape_inside_slide(pres, shape);

    // Valid XML with viewBox and all group + node + edge labels present.
    let doc = roxmltree::Document::parse(svg).expect("valid SVG XML");
    assert!(doc.root_element().attribute("viewBox").is_some());
    for label in [
        "マイクロサービス構成",
        "エッジ層",
        "コア処理層",
        "データ層",
        "CDN 配信",
        "API ゲートウェイ",
        "認証サービス",
        "非同期ワーカー",
        "主データベース",
        "キャッシュ",
        "HTTPS",
        "永続化",
    ] {
        assert!(svg.contains(label), "arch SVG missing label {label}");
    }
    let rects = parse_svg_node_rects(svg);
    assert_eq!(rects.len(), 6, "expected 6 arch nodes");
    assert_no_node_overlap(svg);
}

// T02: `bench` (2 series x 4 items, unit ms) -> editable native Office Chart (`ShapeKind::Chart`, `ppt/charts/chart1.xml`).
#[test]
fn issue404_diagrams_t02_bench_renders_native_office_chart() {
    let opened = open_deck("all-diagrams.md");
    let pres = &opened.presentation;

    let charts: Vec<&Shape> = pres.slides[1]
        .shapes
        .iter()
        .filter(|s| matches!(s.kind, ShapeKind::Chart(_)))
        .collect();
    assert_eq!(charts.len(), 1, "slide 2 must contain 1 native Office chart");
    assert_shape_inside_slide(pres, charts[0]);

    let ShapeKind::Chart(chart) = &charts[0].kind else { unreachable!() };
    assert!(
        chart
            .title
            .as_ref()
            .is_some_and(|t| t.text.contains("描画パイプライン応答時間") && t.text.contains("ms")),
        "chart title mismatch: {:?}",
        chart.title
    );
    let series = &chart.groups[0].series;
    assert_eq!(series.len(), 2, "expected 2 benchmark series");
    assert_eq!(series[0].name, "旧方式");
    assert_eq!(series[1].name, "新方式");
    assert_eq!(
        series[0].categories,
        vec!["DOCX 読込", "XLSX 計算", "PPTX 描画", "PDF 書き出し"]
    );
    assert_eq!(
        series[0].values,
        vec![
            Some(ibis_doc_model::Number(420.0)),
            Some(ibis_doc_model::Number(310.0)),
            Some(ibis_doc_model::Number(280.0)),
            Some(ibis_doc_model::Number(540.0)),
        ]
    );
    assert_eq!(
        series[1].values,
        vec![
            Some(ibis_doc_model::Number(130.0)),
            Some(ibis_doc_model::Number(95.0)),
            Some(ibis_doc_model::Number(88.0)),
            Some(ibis_doc_model::Number(165.0)),
        ]
    );

    // Exported `.pptx` must contain `ppt/charts/chart1.xml` with the benchmark categories & series.
    let pptx = opened.source.save(pres, SaveOptions::default()).expect("save pptx");
    let pkg = ibis_ooxml::Package::open(pptx).expect("open pptx");
    let chart_xml = String::from_utf8(pkg.read("ppt/charts/chart1.xml").expect("chart1.xml missing")).unwrap();
    assert!(chart_xml.contains("旧方式") && chart_xml.contains("新方式"));
    assert!(chart_xml.contains("DOCX 読込") && chart_xml.contains("540"));
}

// T03: `dot` and `graphviz` (LR vs TB, shapes, explicit fillcolor, edge labels, `subgraph cluster_*`).
#[test]
fn issue404_diagrams_t03_graphviz_dot_subset_lr_tb_and_clusters() {
    let opened = open_deck("all-diagrams.md");
    let pres = &opened.presentation;
    let svgs = slide_svgs(pres, 2);
    assert_eq!(svgs.len(), 1);
    let (shape, svg) = &svgs[0];
    assert_shape_inside_slide(pres, shape);

    for token in [
        "入力フェーズ",
        "出力フェーズ",
        "構文解析",
        "境界検証",
        "階層配置",
        "OOXML 保存",
        "AST",
        "SVG/Chart",
        "<polygon",   // diamond shape
        "#fef3c7",    // explicit fillcolor
    ] {
        assert!(svg.contains(token), "dot SVG missing {token}");
    }
    assert_no_node_overlap(svg);

    // Verify `rankdir=LR` lays out horizontally (`x` grows) whereas `rankdir=TB` grows vertically (`y` grows).
    let lr_out = render_diagram("dot", "digraph G { rankdir=LR; a -> b; }", None).expect("dot LR");
    let tb_out = render_diagram("graphviz", "digraph G { rankdir=TB; a -> b; }", None).expect("graphviz TB");
    let (MermaidOutput::Svg { bytes: lr_b, .. }, MermaidOutput::Svg { bytes: tb_b, .. }) = (lr_out, tb_out) else {
        panic!("expected SVG");
    };
    let lr_rects = parse_svg_node_rects(std::str::from_utf8(&lr_b).unwrap());
    let tb_rects = parse_svg_node_rects(std::str::from_utf8(&tb_b).unwrap());
    assert!(lr_rects[1].1 > lr_rects[0].1, "LR should place b to the right of a: {lr_rects:?}");
    assert!(tb_rects[1].2 > tb_rects[0].2, "TB should place b below a: {tb_rects:?}");
}

// T04: `d2` (nested containers, shapes, `->`/`--`/`<->`, edge labels, `direction: right` vs `down`).
#[test]
fn issue404_diagrams_t04_d2_subset_containers_and_directions() {
    let opened = open_deck("all-diagrams.md");
    let pres = &opened.presentation;
    let svgs = slide_svgs(pres, 3);
    assert_eq!(svgs.len(), 1);
    let (shape, svg) = &svgs[0];
    assert_shape_inside_slide(pres, shape);

    for token in [
        "クライアント端末",
        "バックエンド基盤",
        "API サーバー",
        "キュー処理",
        "データベース",
        "JSON-RPC",
        "非同期",
        "読取参照",
        "marker-start=", // `<->` bidirectional arrow
    ] {
        assert!(svg.contains(token), "d2 SVG missing {token}");
    }
    assert_no_node_overlap(svg);

    // Direction comparison: `right` vs `down`.
    let right = render_diagram("d2", "direction: right\na -> b", None).expect("d2 right");
    let down = render_diagram("d2", "direction: down\na -> b", None).expect("d2 down");
    let (MermaidOutput::Svg { bytes: rb, .. }, MermaidOutput::Svg { bytes: db, .. }) = (right, down) else {
        panic!("expected SVG");
    };
    let rr = parse_svg_node_rects(std::str::from_utf8(&rb).unwrap());
    let dr = parse_svg_node_rects(std::str::from_utf8(&db).unwrap());
    assert!(rr[1].1 > rr[0].1, "d2 right should place b right of a");
    assert!(dr[1].2 > dr[0].2, "d2 down should place b below a");
}

// T05: existing `mermaid` (`flowchart`, `sequenceDiagram`, `pie`) and `plantuml` work in Marp via the unified dispatcher.
#[test]
fn issue404_diagrams_t05_existing_mermaid_and_plantuml_work_in_marp() {
    let md = "\
---
marp: true
---

# Mermaid Flowchart

```mermaid
flowchart LR
  Start --> End
```

---

# Mermaid Sequence

```mermaid
sequenceDiagram
  Alice->>Bob: Hello
```

---

# Mermaid Pie (Native Chart)

```mermaid
pie title Share
  \"Alpha\" : 60
  \"Beta\" : 40
```

---

# PlantUML

```plantuml
@startuml
Alice -> Bob: Request
Bob --> Alice: Response
@enduml
```
";
    let opened = open_markdown_file(md.as_bytes().to_vec(), None).expect("open mermaid+plantuml deck");
    let pres = &opened.presentation;
    assert_eq!(pres.slides.len(), 4);

    assert_eq!(slide_svgs(pres, 0).len(), 1, "mermaid flowchart must render as SVG");
    assert_eq!(slide_svgs(pres, 1).len(), 1, "mermaid sequenceDiagram must render as SVG");
    assert!(
        pres.slides[2].shapes.iter().any(|s| matches!(s.kind, ShapeKind::Chart(_))),
        "mermaid pie must render as native Chart"
    );
    assert_eq!(slide_svgs(pres, 3).len(), 1, "plantuml must render as SVG");
}

// T06: `theme: gaia` + `brand:` (`primary`, `text`) propagate to diagrams while explicit `fillcolor` wins.
#[test]
fn issue404_diagrams_t06_diagram_colors_follow_theme_and_brand() {
    let opened = open_deck("themed-brand.md");
    let pres = &opened.presentation;
    assert_eq!(pres.slides.len(), 3);

    let (_, arch_svg) = &slide_svgs(pres, 0)[0];
    let arch_lower = arch_svg.to_ascii_lowercase();
    assert!(arch_lower.contains("#1a56db"), "arch stroke/accent must follow brand.primary: {arch_svg}");
    assert!(arch_lower.contains("#111827"), "arch text must follow brand.text: {arch_svg}");
    assert!(arch_lower.contains("#ffaa00"), "explicit node fill=#FFAA00 must override theme fill");

    let (_, dot_svg) = &slide_svgs(pres, 1)[0];
    let dot_lower = dot_svg.to_ascii_lowercase();
    assert!(dot_lower.contains("#1a56db"), "dot must follow brand.primary");
    assert!(dot_lower.contains("#22c55e"), "explicit dot fillcolor must win over theme");

    // Native bench chart also receives brand.primary (`#1A56DB`) on series 0.
    let chart_shape = pres.slides[2]
        .shapes
        .iter()
        .find(|s| matches!(s.kind, ShapeKind::Chart(_)))
        .expect("bench chart on slide 3");
    let ShapeKind::Chart(chart) = &chart_shape.kind else { unreachable!() };
    assert!(
        matches!(
            chart.groups[0].series[0].fill,
            ibis_doc_model::Fill::Solid(ref c) if c.rgb == ibis_doc_model::Rgb(0x1A56DB)
        ),
        "bench series 0 must adopt brand.primary (#1A56DB): {:?}",
        chart.groups[0].series[0].fill
    );
}

// T09: Markdown round-trip preserves untouched slides byte-for-byte and keeps diagram fenced code on edited slides.
#[test]
fn issue404_diagrams_t09_markdown_roundtrip_preserves_diagram_source() {
    let original = String::from_utf8(read_fixture("all-diagrams.md")).unwrap();
    let opened = open_deck("all-diagrams.md");
    let mut pres = opened.presentation.clone();

    // (1) Unedited deck writes back byte-for-byte identical.
    assert_eq!(ibis_formats::marp::write::write(&pres), original);

    // (2) Edit title on slide 1 (arch SVG) AND slide 2 (native bench Chart) -> original fenced code blocks preserved!
    for (idx, new_title) in [(0, "システム構成（改訂）"), (1, "性能比較（改訂）")] {
        let run = pres.slides[idx]
            .shapes
            .iter_mut()
            .find_map(|s| s.text_body_mut())
            .and_then(|b| b.paragraphs.first_mut())
            .and_then(|p| p.runs.first_mut())
            .expect("slide title run");
        run.text = new_title.to_string();
    }
    let rewritten = ibis_formats::marp::write::write(&pres);
    assert!(rewritten.contains("システム構成（改訂）"));
    assert!(rewritten.contains("性能比較（改訂）"));
    assert!(rewritten.contains("```arch\n"), "arch fence lost on rewrite:\n{rewritten}");
    assert!(rewritten.contains("cdn -> gw: HTTPS"), "arch body lost on rewrite:\n{rewritten}");
    assert!(rewritten.contains("```bench\n"), "bench fence lost on rewrite:\n{rewritten}");
    assert!(rewritten.contains("DOCX 読込: 420, 130"), "bench body lost on rewrite:\n{rewritten}");
    assert!(rewritten.contains("```dot\n"), "untouched dot slide lost:\n{rewritten}");
    assert!(rewritten.contains("```d2\n"), "untouched d2 slide lost:\n{rewritten}");

    // Re-opening rewritten Markdown still builds all 4 slides with diagrams & native chart intact.
    let reopened = open_markdown_file(rewritten.into_bytes(), Some(&fixture_dir())).expect("reopen rewritten");
    assert_eq!(reopened.presentation.slides.len(), 4);
    assert_eq!(slide_svgs(&reopened.presentation, 0).len(), 1);
    assert!(reopened.presentation.slides[1].shapes.iter().any(|s| matches!(s.kind, ShapeKind::Chart(_))));
}

// T10: Syntax errors safely fall back to monospace code blocks without breaking neighbouring valid slides.
#[test]
fn issue404_diagrams_t10_syntax_error_falls_back_to_code_block() {
    let opened = open_deck("fallback-and-regular.md");
    let pres = &opened.presentation;
    assert_eq!(pres.slides.len(), 4);

    // Slide 1 (valid arch) and Slide 4 (valid d2) render normally.
    assert_eq!(slide_svgs(pres, 0).len(), 1, "preceding valid arch slide must render");
    assert_eq!(slide_svgs(pres, 3).len(), 1, "following valid d2 slide must render");

    // Slide 2 (all 4 broken diagrams) produces 0 SVGs/Charts and keeps code text in fallback boxes.
    assert!(slide_svgs(pres, 1).is_empty(), "broken diagrams must not emit SVG");
    assert!(
        !pres.slides[1].shapes.iter().any(|s| matches!(s.kind, ShapeKind::Chart(_))),
        "broken bench must not emit Chart"
    );
    let fallback_text = slide_text(&pres.slides[1]);
    assert!(fallback_text.contains("digraph Broken"), "{fallback_text}");
    assert!(fallback_text.contains("not_a_number"), "{fallback_text}");
    assert!(fallback_text.contains("broken_container"), "{fallback_text}");
    assert!(fallback_text.contains("group unclosed"), "{fallback_text}");
}

// T11: SVG output escapes XML special chars and blocks `<script>` / `onload=` attribute injection.
#[test]
fn issue404_diagrams_t11_svg_output_escapes_xml_and_blocks_script_injection() {
    let cases = [
        (
            "arch",
            r#"node evil "<script>alert(1)</script> & \" ' < > 日本語 🚀" fill="red\" onload=\"alert(1)""#,
        ),
        (
            "dot",
            r#"digraph X { a [label="<script>alert(1)</script> & \" ' < > 日本語 🚀", fillcolor="red\" onload=\"x"]; }"#,
        ),
        (
            "d2",
            "a: \"<script>alert(1)</script> & ' < > 日本語 🚀\"\na.style.fill: \"red\\\" onload=\\\"x\"\n",
        ),
    ];
    for (lang, src) in cases {
        let out = render_diagram(lang, src, Some(&DiagramTheme::default()))
            .unwrap_or_else(|| panic!("{lang} must render safely"));
        let MermaidOutput::Svg { bytes, .. } = out else {
            panic!("{lang} must produce SVG");
        };
        let svg = String::from_utf8(bytes).expect("utf-8 svg");
        // Strictly valid XML via roxmltree.
        let doc = roxmltree::Document::parse(&svg)
            .unwrap_or_else(|e| panic!("{lang} produced invalid XML: {e}\n{svg}"));
        assert_eq!(doc.root_element().tag_name().name(), "svg");
        assert!(!svg.to_ascii_lowercase().contains("<script"), "{lang} leaked raw <script>: {svg}");
        assert!(!svg.to_ascii_lowercase().contains("onload="), "{lang} leaked onload=: {svg}");
        assert!(svg.contains("&lt;script&gt;"), "{lang} must XML-escape script tag");
        assert!(svg.contains("日本語"), "{lang} must preserve Japanese UTF-8");
        assert!(svg.contains("🚀"), "{lang} must preserve emoji UTF-8");
    }
}

// T12: Edge cases (empty, single node, self-loop, 3-node cycle, bench 0/negative/single) never panic or emit NaN.
#[test]
fn issue404_diagrams_t12_empty_single_self_loop_and_cycle_safe() {
    for lang in ["arch", "bench", "dot", "graphviz", "d2"] {
        assert!(render_diagram(lang, "", None).is_none(), "{lang} empty must return None");
        assert!(render_diagram(lang, "   \n  ", None).is_none(), "{lang} blank must return None");
    }

    // Single node (0 edges).
    for (lang, src) in [
        ("arch", "node solo \"単独ノード\""),
        ("dot", "digraph S { solo [label=\"単独\"]; }"),
        ("d2", "solo: 単独"),
    ] {
        let out = render_diagram(lang, src, None).unwrap_or_else(|| panic!("{lang} single node failed"));
        let MermaidOutput::Svg { bytes, .. } = out else { panic!("expected SVG") };
        let svg = std::str::from_utf8(&bytes).unwrap();
        assert!(!svg.contains("NaN") && !svg.contains("inf"));
        assert_eq!(parse_svg_node_rects(svg).len(), 1);
    }

    // Self-loop (`a -> a`) and 3-node cycle (`a -> b -> c -> a`).
    for (lang, src) in [
        ("arch", "a -> a: retry\na -> b\nb -> c\nc -> a"),
        ("dot", "digraph C { a -> a [label=\"retry\"]; a -> b -> c -> a; }"),
        ("d2", "a -> a: retry\na -> b\nb -> c\nc -> a"),
    ] {
        let out = render_diagram(lang, src, None).unwrap_or_else(|| panic!("{lang} cycle failed"));
        let MermaidOutput::Svg { bytes, .. } = out else { panic!("expected SVG") };
        let svg = std::str::from_utf8(&bytes).unwrap();
        assert!(!svg.contains("NaN") && !svg.contains("inf"), "{lang} emitted non-finite coords");
        assert_eq!(parse_svg_node_rects(svg).len(), 3);
        assert_no_node_overlap(svg);
    }

    // Bench with 0, negative, and single item.
    let bench_edge = render_diagram("bench", "title: Delta\nZero: 0\nNegative: -12.5", None).expect("bench 0/neg");
    assert!(matches!(bench_edge, MermaidOutput::Chart(_)));
    let bench_single = render_diagram("bench", "OnlyOne: 42", None).expect("bench single");
    assert!(matches!(bench_single, MermaidOutput::Chart(_)));
}

// T13: Deterministic structural limits (201 nodes, 601 edges, depth 9, >128 KiB) rejected cleanly in <1s.
#[test]
fn issue404_diagrams_t13_node_edge_depth_and_byte_limits_enforced() {
    let t0 = Instant::now();

    // 1. >128 KiB source bytes.
    let big = "a -> b\n".repeat((MAX_DIAGRAM_SOURCE_BYTES / 7) + 20);
    assert!(big.len() > MAX_DIAGRAM_SOURCE_BYTES);
    assert!(render_diagram("arch", &big, None).is_none());
    assert!(render_diagram("dot", &format!("digraph G {{ {big} }}"), None).is_none());
    assert!(render_diagram("d2", &big, None).is_none());

    // 2. 201 nodes (> MAX_DIAGRAM_NODES = 200).
    let mut dot_nodes = String::from("digraph Many {\n");
    for i in 0..=MAX_DIAGRAM_NODES {
        dot_nodes.push_str(&format!("  n{i};\n"));
    }
    dot_nodes.push('}');
    assert!(render_diagram("dot", &dot_nodes, None).is_none(), "201 nodes must be rejected");

    // 3. 601 edges (> MAX_DIAGRAM_EDGES = 600).
    let mut d2_edges = String::new();
    for i in 0..=MAX_DIAGRAM_EDGES {
        let a = i % 30;
        let b = (i + 1) % 30;
        d2_edges.push_str(&format!("n{a} -> n{b}\n"));
    }
    assert!(render_diagram("d2", &d2_edges, None).is_none(), "601 edges must be rejected");

    // 4. Nesting depth 9 (> MAX_DIAGRAM_DEPTH = 8).
    let mut nested = String::new();
    for i in 0..=(MAX_DIAGRAM_DEPTH + 1) {
        nested.push_str(&format!("g{i} {{\n"));
    }
    nested.push_str("leaf: X\n");
    for _ in 0..=(MAX_DIAGRAM_DEPTH + 1) {
        nested.push_str("}\n");
    }
    assert!(render_diagram("d2", &nested, None).is_none(), "depth 9 container must be rejected");

    assert!(t0.elapsed().as_secs_f64() < 1.0, "limit checks took {:?}", t0.elapsed());
}

// T14 (structural): Pure Rust reuse of `mermaid/layout.rs` and zero external process invocations.
#[test]
fn issue404_diagrams_t14_pure_rust_and_layout_reuse() {
    let src = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/mermaid/diagrams.rs"),
    )
    .expect("read diagrams.rs");
    assert!(src.contains("layout_with_groups"), "diagrams.rs must reuse mermaid/layout.rs::layout_with_groups");
    assert!(src.contains("route_layered_edge"), "diagrams.rs must reuse mermaid/layout.rs::route_layered_edge");
    assert!(!src.contains("std::process::Command"), "diagrams.rs must never spawn external binaries");
    assert!(!src.contains("Command::new"), "diagrams.rs must never spawn external binaries");
    for lang in ["arch", "bench", "dot", "graphviz", "d2", "mermaid", "plantuml"] {
        assert!(is_diagram_language(lang), "{lang} must be registered in single dispatcher");
    }
}

// T15: Regular code blocks (`rust`, `python`, `json`, unspecified) remain monospace text; DOCX mermaid unchanged.
#[test]
fn issue404_diagrams_t15_regular_code_blocks_and_docx_mermaid_unchanged() {
    for lang in ["rust", "python", "json", ""] {
        assert!(!is_diagram_language(lang), "regular language '{lang}' must not be intercepted");
    }

    let opened = open_deck("fallback-and-regular.md");
    let pres = &opened.presentation;
    // Slide 3 has 4 regular code blocks -> 0 SVGs, 0 Charts, all code text present in monospace TextBoxes.
    assert!(slide_svgs(pres, 2).is_empty());
    assert!(!pres.slides[2].shapes.iter().any(|s| matches!(s.kind, ShapeKind::Chart(_))));
    let text = slide_text(&pres.slides[2]);
    assert!(text.contains("println!(\"hello rust\")"), "{text}");
    assert!(text.contains("def greet():"), "{text}");
    assert!(text.contains("{\"ok\": true}"), "{text}");
    assert!(text.contains("plain code block"), "{text}");

    // Regular Markdown DOCX with mermaid flowchart still works unchanged.
    let docx_md = b"# Doc\n\n```mermaid\nflowchart LR\n  A --> B\n```\n";
    let doc_opened = open_markdown_file(docx_md.to_vec(), None).expect("open docx markdown");
    assert!(doc_opened.presentation.flow.is_some());
    assert!(
        doc_opened.presentation.media.iter().any(|m| m.format == MediaFormat::Svg),
        "Markdown DOCX mermaid SVG must remain intact"
    );
}
