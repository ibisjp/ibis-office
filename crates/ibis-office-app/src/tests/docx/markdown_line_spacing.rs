// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Markdown default style line spacing (+25%, `w:line="300"` `w:lineRule="auto"`):
//! Real layout line-advance measurements (T02 `ja` Web/Print, T03 `en` Web/Print).
//! Runs on the main thread via `tests/scenarios.rs` so macOS AppKit / GPUI headless layout works on all OSes.

#[cfg(feature = "scenarios")]
use std::sync::Arc;

#[cfg(feature = "scenarios")]
use crate::docx::flow_layout::{self, Item};
#[cfg(feature = "scenarios")]
use crate::render::shape_view::Resources;
#[cfg(feature = "scenarios")]
use ibis_doc_model::{Block, DocumentViewMode, LineHeight, Presentation};

#[cfg(feature = "scenarios")]
pub(crate) fn scenarios() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::md_line_spacing_t02_ja_web_and_print_layout", t02_ja_web_and_print_layout),
        ("docx::md_line_spacing_t03_en_web_and_print_layout", t03_en_web_and_print_layout),
        ("docx::k0272_t02_t03_paragraph_gap_ja_en", k0272_t02_t03_paragraph_gap_ja_en),
        ("docx::k0272_t04_t05_t06_table_margins_and_cell_height", k0272_t04_t05_t06_table_margins_and_cell_height),
        ("docx::k0272_t07_image_block_margins", k0272_t07_image_block_margins),
        ("docx::k0272_t08_tight_vs_loose_list_margins", k0272_t08_tight_vs_loose_list_margins),
        ("docx::k0272_t09_heading_code_quote_margin_collapse", k0272_t09_heading_code_quote_margin_collapse),
    ]
}

#[cfg(feature = "scenarios")]
fn make_resources(pres: &Presentation) -> Resources {
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    cx.update(|app| {
        let r = Resources::new(pres, app);
        r.preload.wait_all();
        r
    })
}

#[cfg(feature = "scenarios")]
fn measure_first_paragraph_dy(pres: &Presentation, mode: DocumentViewMode) -> f32 {
    let mut pres = pres.clone();
    {
        let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
        doc.view_mode = mode;
    }
    let res = make_resources(&pres);
    let pages = flow_layout::pages(pres.flow.as_ref().unwrap(), &res);
    let first_para_id = pres
        .flow
        .as_ref()
        .unwrap()
        .body
        .iter()
        .find_map(|b| match b {
            Block::Paragraph(p) => Some(p.id),
            _ => None,
        })
        .expect("first paragraph");
    let ys: Vec<f32> = pages.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Line { para, y, .. } if *para == first_para_id => Some(*y),
            _ => None,
        })
        .collect();
    assert!(
        ys.len() >= 4,
        "expected >=4 wrapped lines in first paragraph ({mode:?}), got {}",
        ys.len()
    );
    let diffs: Vec<f32> = ys.windows(2).map(|w| w[1] - w[0]).collect();
    diffs.iter().sum::<f32>() / diffs.len() as f32
}

#[cfg(feature = "scenarios")]
fn with_normal_line_height(pres: &Presentation, line: LineHeight) -> Presentation {
    let mut out = pres.clone();
    let doc = Arc::make_mut(out.flow.as_mut().expect("flow"));
    if let Some(normal_id) = doc.styles.default_paragraph.clone()
        && let Some(st) = Arc::make_mut(&mut doc.styles).styles.get_mut(&normal_id)
    {
        st.para.line = Some(line);
    }
    let styles = doc.styles.clone();
    for block in &mut doc.body {
        if let Block::Paragraph(p) = block {
            p.resolve(&styles);
        }
    }
    out
}

/// T02: Real layout line advance (+25%) for Japanese (`ja`) Markdown in both Web Layout
/// (`dy(md) / dy(240) == 1.25 ± 0.02`) and Print Layout (`docGrid 360`: `dy(md) == 22.5 ± 0.2 pt`,
/// neither stuck at 18 pt nor jumped to 36 pt).
#[cfg(feature = "scenarios")]
fn t02_ja_web_and_print_layout() {
    let md = "これは日本語のマークダウン文書における既定の行間レイアウト計測用の長い段落テキストです。複数行にわたって自然に折り返されることで、行送りの差分を正確に実測することができます。印刷レイアウトの行グリッドとウェブレイアウトの双方で二十五パーセント増しが正しく機能することを検証します。さらに文章を追加して十分な行数を確保します。".repeat(3);
    let opened = ibis_formats::markdown::open_markdown_for_locale(md.into_bytes(), "ja").expect("open ja md");
    let base_240 = with_normal_line_height(&opened.presentation, LineHeight::Auto(240));

    let dy_md_web = measure_first_paragraph_dy(&opened.presentation, DocumentViewMode::Web);
    let dy_240_web = measure_first_paragraph_dy(&base_240, DocumentViewMode::Web);
    let ratio_web = dy_md_web / dy_240_web;
    assert!(
        (ratio_web - 1.25).abs() <= 0.02,
        "T02 ja Web: expected dy(md)/dy(240) = 1.25 ± 0.02, got {ratio_web:.4} ({dy_md_web:.3} / {dy_240_web:.3})"
    );

    let dy_md_print = measure_first_paragraph_dy(&opened.presentation, DocumentViewMode::Print);
    let dy_240_print = measure_first_paragraph_dy(&base_240, DocumentViewMode::Print);
    assert!(
        (dy_md_print - 22.5).abs() <= 0.2,
        "T02 ja Print (docGrid 360): expected dy(md) = 22.5 ± 0.2 pt (not 18pt or 36pt), got {dy_md_print:.3} pt (baseline 240: {dy_240_print:.3} pt)"
    );
    assert!(
        (dy_240_print - 18.0).abs() <= 0.2,
        "T02 ja Print baseline: expected dy(240) = 18.0 ± 0.2 pt, got {dy_240_print:.3} pt"
    );
}

/// T03: Real layout line advance (+25%) for English (`en`) Markdown in both Web Layout and Print Layout
/// (`dy(md) / dy(240) == 1.25 ± 0.02` in both).
#[cfg(feature = "scenarios")]
fn t03_en_web_and_print_layout() {
    let md = "This is a sufficiently long English Markdown paragraph intended to wrap cleanly across multiple lines so we can measure the exact line-to-line advance in both Web Layout and Print Layout without any ambiguity. Adding additional prose ensures at least four wrapped lines at standard page and web layout widths. ".repeat(4);
    let opened = ibis_formats::markdown::open_markdown_for_locale(md.into_bytes(), "en").expect("open en md");
    let base_240 = with_normal_line_height(&opened.presentation, LineHeight::Auto(240));

    for mode in [DocumentViewMode::Web, DocumentViewMode::Print] {
        let dy_md = measure_first_paragraph_dy(&opened.presentation, mode);
        let dy_240 = measure_first_paragraph_dy(&base_240, mode);
        let ratio = dy_md / dy_240;
        assert!(
            (ratio - 1.25).abs() <= 0.02,
            "T03 en {mode:?}: expected dy(md)/dy(240) = 1.25 ± 0.02, got {ratio:.4} ({dy_md:.3} / {dy_240:.3})"
        );
    }
}

// ---- K0272 real layout coordinate measurements (T02, T03, T04, T05, T06, T07, T08, T09) ----

#[cfg(feature = "scenarios")]
fn layout_pages_for_mode(pres: &Presentation, mode: DocumentViewMode) -> Arc<flow_layout::Pagination> {
    let mut pres = pres.clone();
    {
        let doc = Arc::make_mut(pres.flow.as_mut().expect("flow"));
        doc.view_mode = mode;
    }
    let res = make_resources(&pres);
    flow_layout::pages(pres.flow.as_ref().unwrap(), &res)
}

#[cfg(feature = "scenarios")]
fn para_lines(pages: &flow_layout::Pagination, para_id: u32) -> Vec<(f32, f32)> {
    pages.pages[0]
        .items
        .iter()
        .filter_map(|it| match it {
            Item::Line { para, y, h, .. } if *para == para_id => Some((*y, *h)),
            _ => None,
        })
        .collect()
}

#[cfg(feature = "scenarios")]
fn table_bounds(pages: &flow_layout::Pagination, table_id: u32) -> (f32, f32, Vec<f32>) {
    let mut top = f32::INFINITY;
    let mut bottom = f32::NEG_INFINITY;
    let mut row_heights = Vec::new();
    for it in &pages.pages[0].items {
        if let Item::Cell { table, col, y, h, .. } = it
            && *table == table_id
        {
            top = top.min(*y);
            bottom = bottom.max(*y + *h);
            if *col == 0 {
                row_heights.push(*h);
            }
        }
    }
    assert!(top.is_finite() && bottom.is_finite(), "table {table_id} not found on page 0");
    (top, bottom, row_heights)
}

/// K0272 T02 (`ja` Web & Print) & T03 (`en` Web & Print):
/// Consecutive paragraphs have extra inter-paragraph gap `5.0 ± 0.3 pt` (collapsed, not doubled to 10 pt).
#[cfg(feature = "scenarios")]
fn k0272_t02_t03_paragraph_gap_ja_en() {
    let ja_p = "これは日本語のマークダウン段落の余白相殺を実測するための十分な長さを持つ文章です。複数行にわたって折り返されることで行内送りと段落間送りの差を正確に計測できます。";
    let en_p = "This is a sufficiently long English Markdown paragraph intended to wrap cleanly across multiple lines so we can measure both intra-paragraph line advance and collapsed inter-paragraph spacing accurately.";
    for (locale, para_text) in [("ja", ja_p), ("en", en_p)] {
        let md = format!("{para_text}\n\n{para_text}\n");
        let opened = ibis_formats::markdown::open_markdown_for_locale(md.into_bytes(), locale).expect("open md");
        let body = &opened.presentation.flow.as_ref().unwrap().body;
        let ids: Vec<u32> = body
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph(p) => Some(p.id),
                _ => None,
            })
            .collect();
        assert_eq!(ids.len(), 2, "K0272 {locale}: 2 paragraphs");
        for mode in [DocumentViewMode::Web, DocumentViewMode::Print] {
            let pages = layout_pages_for_mode(&opened.presentation, mode);
            let lines_a = para_lines(&pages, ids[0]);
            let lines_b = para_lines(&pages, ids[1]);
            assert!(lines_a.len() >= 2 && lines_b.len() >= 2, "K0272 {locale} {mode:?}: expected wrapped lines");
            let dy_intra = lines_a[1].0 - lines_a[0].0;
            let dy_inter = lines_b[0].0 - lines_a.last().unwrap().0;
            let extra = dy_inter - dy_intra;
            assert!(
                (extra - 5.0).abs() <= 0.3,
                "K0272 T02/T03 {locale} {mode:?}: expected inter-para extra gap = 5.0 ± 0.3 pt (not 10 pt), got {extra:.3} pt (dy_intra={dy_intra:.3}, dy_inter={dy_inter:.3})"
            );
        }
    }
}

/// K0272 T04 (GFM table before/after in ja/en Web & Print), T05 (HTML `<table>` before/after),
/// and T06 (cell row height does not bloat by +10 pt compared to explicit zero-margin Normal).
#[cfg(feature = "scenarios")]
fn k0272_t04_t05_t06_table_margins_and_cell_height() {
    let gfm_md = "\
Paragraph before GFM table.

| Col A | Col B |
| --- | --- |
| Val 1 | Val 2 |
| Val 3 | Val 4 |

Paragraph after GFM table.
";
    for locale in ["ja", "en"] {
        let opened = ibis_formats::markdown::open_markdown_for_locale(gfm_md.as_bytes().to_vec(), locale).expect("open gfm");
        let doc = opened.presentation.flow.as_ref().unwrap();
        let (Block::Paragraph(pa), Block::Table(tbl), Block::Paragraph(pb)) = (&doc.body[0], &doc.body[1], &doc.body[2]) else {
            panic!("T04 {locale}: expected Para, Table, Para");
        };
        for mode in [DocumentViewMode::Web, DocumentViewMode::Print] {
            let pages = layout_pages_for_mode(&opened.presentation, mode);
            let la = para_lines(&pages, pa.id);
            let lb = para_lines(&pages, pb.id);
            let (t_top, t_bot, row_hs) = table_bounds(&pages, tbl.id);
            let gap_before = t_top - (la.last().unwrap().0 + la.last().unwrap().1);
            let gap_after = lb[0].0 - t_bot;
            assert!(
                (gap_before - 5.0).abs() <= 0.5,
                "K0272 T04 {locale} {mode:?}: GFM table gap_before expected 5.0 ± 0.5 pt, got {gap_before:.3} pt"
            );
            assert!(
                (gap_after - 5.0).abs() <= 0.5,
                "K0272 T04 {locale} {mode:?}: GFM table gap_after expected 5.0 ± 0.5 pt, got {gap_after:.3} pt"
            );
            // T06: single-line table rows must stay compact (never bloated by +10 pt of cell before+after).
            for (r, rh) in row_hs.iter().enumerate() {
                assert!(
                    *rh < 26.0,
                    "K0272 T06 {locale} {mode:?}: row {r} height {rh:.2} pt unexpectedly bloated"
                );
            }
        }
    }

    // T05: HTML <table> before/after margins & T06 compact row height.
    let html_md = "\
Paragraph before HTML table.

<table>
<tr><th>Header</th></tr>
<tr><td>Data</td></tr>
</table>

Paragraph after HTML table.
";
    let opened_html = ibis_formats::markdown::open_markdown_for_locale(html_md.as_bytes().to_vec(), "ja").expect("open html table");
    let hdoc = opened_html.presentation.flow.as_ref().unwrap();
    let (Block::Paragraph(hpa), Block::Table(htbl), Block::Paragraph(hpb)) = (&hdoc.body[0], &hdoc.body[1], &hdoc.body[2]) else {
        panic!("T05: expected Para, Table, Para");
    };
    for mode in [DocumentViewMode::Web, DocumentViewMode::Print] {
        let pages = layout_pages_for_mode(&opened_html.presentation, mode);
        let la = para_lines(&pages, hpa.id);
        let lb = para_lines(&pages, hpb.id);
        let (t_top, t_bot, row_hs) = table_bounds(&pages, htbl.id);
        let gap_before = t_top - (la.last().unwrap().0 + la.last().unwrap().1);
        let gap_after = lb[0].0 - t_bot;
        assert!(
            (gap_before - 5.0).abs() <= 0.5,
            "K0272 T05 {mode:?}: HTML table gap_before expected 5.0 ± 0.5 pt, got {gap_before:.3} pt"
        );
        assert!(
            (gap_after - 5.0).abs() <= 0.5,
            "K0272 T05 {mode:?}: HTML table gap_after expected 5.0 ± 0.5 pt, got {gap_after:.3} pt"
        );
        for (r, rh) in row_hs.iter().enumerate() {
            assert!(*rh < 26.0, "K0272 T06 HTML {mode:?}: row {r} height {rh:.2} pt unexpectedly bloated");
        }
    }
}

/// K0272 T07: Standalone image paragraphs (Markdown `![](...)` and HTML `<img ...>`) get `5.0 ± 0.5 pt`
/// before and after, and consecutive image paragraphs collapse to `5.0 ± 0.5 pt` (not `+10 pt`).
#[cfg(feature = "scenarios")]
fn k0272_t07_image_block_margins() {
    let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAIAAAACUFjqAAAAFElEQVR4nGP4z8CAB+GTG8HSjCYA8h4B/5nS5GAAAAAASUVORK5CYII=";
    let md = format!(
        "\
Paragraph before images.

![MD Image]({png})

Paragraph between images.

<img src=\"{png}\" alt=\"HTML Image\" width=\"40\" height=\"40\">

![Second Image]({png})
"
    );
    let opened = ibis_formats::markdown::open_markdown_for_locale(md.into_bytes(), "en").expect("open images md");
    let doc = opened.presentation.flow.as_ref().unwrap();
    let ids: Vec<u32> = doc
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p.id),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 5, "T07: expected 5 paragraphs (P, MD-img, P, HTML-img, MD-img2)");
    for mode in [DocumentViewMode::Web, DocumentViewMode::Print] {
        let pages = layout_pages_for_mode(&opened.presentation, mode);
        let spans: Vec<(f32, f32)> = ids
            .iter()
            .map(|&id| {
                let ls = para_lines(&pages, id);
                assert!(!ls.is_empty(), "T07 {mode:?}: missing line for para {id}");
                (ls[0].0, ls.last().unwrap().0 + ls.last().unwrap().1)
            })
            .collect();
        for (pair_label, idx) in [
            ("P -> MD img", 0usize),
            ("MD img -> P", 1),
            ("P -> HTML img", 2),
            ("HTML img -> MD img2", 3),
        ] {
            let gap = spans[idx + 1].0 - spans[idx].1;
            assert!(
                (gap - 5.0).abs() <= 0.5,
                "K0272 T07 {mode:?} [{pair_label}]: expected 5.0 ± 0.5 pt, got {gap:.3} pt"
            );
        }
    }
}

/// K0272 T08: Tight list items have `0.0 ± 0.2 pt` between consecutive items (`contextual_spacing`),
/// `5.0 ± 0.5 pt` at outer list boundaries (before item 1 and after item 3), and loose list items
/// preserve `9.0 ± 0.5 pt` between items.
#[cfg(feature = "scenarios")]
fn k0272_t08_tight_vs_loose_list_margins() {
    let md = "\
Paragraph A.

- Tight 1
- Tight 2
- Tight 3

Paragraph B.

- Loose X

- Loose Y
";
    let opened = ibis_formats::markdown::open_markdown_for_locale(md.as_bytes().to_vec(), "en").expect("open lists md");
    let doc = opened.presentation.flow.as_ref().unwrap();
    let ids: Vec<u32> = doc
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p.id),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 7, "T08: Para A, Tight 1..3, Para B, Loose X..Y");
    for mode in [DocumentViewMode::Web, DocumentViewMode::Print] {
        let pages = layout_pages_for_mode(&opened.presentation, mode);
        let spans: Vec<(f32, f32)> = ids
            .iter()
            .map(|&id| {
                let ls = para_lines(&pages, id);
                (ls[0].0, ls.last().unwrap().0 + ls.last().unwrap().1)
            })
            .collect();
        let gap = |i: usize| spans[i + 1].0 - spans[i].1;
        assert!((gap(0) - 5.0).abs() <= 0.5, "T08 {mode:?} ParaA->Tight1: got {:.3}", gap(0));
        assert!(gap(1).abs() <= 0.2, "T08 {mode:?} Tight1->Tight2: expected 0, got {:.3}", gap(1));
        assert!(gap(2).abs() <= 0.2, "T08 {mode:?} Tight2->Tight3: expected 0, got {:.3}", gap(2));
        assert!((gap(3) - 5.0).abs() <= 0.5, "T08 {mode:?} Tight3->ParaB: got {:.3}", gap(3));
        assert!((gap(5) - 9.0).abs() <= 0.5, "T08 {mode:?} LooseX->LooseY: got {:.3}", gap(5));
    }
}

/// K0272 T09: Headings (H1 `after=6pt`), code blocks (`after=6pt`), and blockquotes (`after=4pt`)
/// collapse cleanly with Normal paragraphs (`before=5pt`) without double-adding (`6pt`, not `11pt`).
#[cfg(feature = "scenarios")]
fn k0272_t09_heading_code_quote_margin_collapse() {
    let md = "\
# Main Heading

Paragraph after H1.

```rust
let x = 1;
```

Paragraph after code.

> Quoted line.

Paragraph after quote.
";
    let opened = ibis_formats::markdown::open_markdown_for_locale(md.as_bytes().to_vec(), "en").expect("open blocks md");
    let doc = opened.presentation.flow.as_ref().unwrap();
    let ids: Vec<u32> = doc
        .body
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p.id),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 6, "T09: H1, P, Code, P, Quote, P");
    // The code block's bottom edge is its border, which stands `space` below the text: the gap is seen from the border.
    let Block::Paragraph(code) = &doc.body[2] else { panic!("T09: the code block") };
    let edge = code.direct.borders[2].flatten().expect("the code block has a border below");
    let code_edge = (edge.space + edge.width) as f32 / ibis_doc_model::EMU_PER_POINT as f32;
    for mode in [DocumentViewMode::Web, DocumentViewMode::Print] {
        let pages = layout_pages_for_mode(&opened.presentation, mode);
        let spans: Vec<(f32, f32)> = ids
            .iter()
            .map(|&id| {
                let ls = para_lines(&pages, id);
                (ls[0].0, ls.last().unwrap().0 + ls.last().unwrap().1)
            })
            .collect();
        let gap_h1 = spans[1].0 - spans[0].1;
        let gap_code = spans[3].0 - spans[2].1 - code_edge;
        let gap_quote = spans[5].0 - spans[4].1;
        assert!((gap_h1 - 6.0).abs() <= 0.3, "T09 {mode:?} H1->P: expected 6.0 ± 0.3 pt (not 11 pt), got {gap_h1:.3}");
        assert!((gap_code - 6.0).abs() <= 0.3, "T09 {mode:?} Code->P: expected 6.0 ± 0.3 pt (not 11 pt), got {gap_code:.3}");
        assert!((gap_quote - 5.0).abs() <= 0.3, "T09 {mode:?} Quote->P: expected max(4,5)=5.0 ± 0.3 pt, got {gap_quote:.3}");
    }
}
