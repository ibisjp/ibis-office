// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Markdown text drawn as elements for the panels (K0138: the AI assistant's replies). The Markdown is read by the one reader there is (`ibis_formats::markdown`, the one that opens a `.md` file in the document
//! screen) into the document model's blocks; nothing here parses Markdown. This part turns those blocks into a [`Plan`] (what to draw: the text of each paragraph with its runs' formats, its indent and marker,
//! its shading and border; a table's cells) and draws the plan: a heading is a paragraph that is large and bold, a list item has its marker, a quote has the bar, a code block is boxed, a link can be pressed.
//! The plan is a plain value, so what is drawn is checked without a window (`tests` below).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use ibis_doc_model::{Block, FlowDocument, FlowParagraph, FlowRunKind, Link, Numbering};

use crate::palette::rgb;

/// The size a body paragraph of the model has (10.5 pt, `sz1050` of what the reader makes): the panel's text size stands for it, and everything else is in proportion.
const BODY_PT: f32 = 10.5;
const LINK_COLOR: u32 = 0x1a73e8;
const MARKERS: [&str; 3] = ["\u{2022}", "\u{25e6}", "\u{25aa}"];

/// The format of a stretch of a paragraph's text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub range: Range<usize>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// The typeface of a code span (the model's code font).
    pub code: Option<String>,
    /// The background of the span (a code span's, a highlight).
    pub shade: Option<u32>,
    /// The address of a link (`http`, `https` and `mailto` only).
    pub link: Option<String>,
    /// The span is a formula, shown as its line of text (UnicodeMath style), in italic (#397: a formula is not drawn with its `$`).
    pub math: bool,
}

/// A paragraph to draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlanPara {
    pub text: String,
    pub spans: Vec<Span>,
    /// The size in points as the model has it (a heading is larger than [`BODY_PT`]).
    pub size_pt: f32,
    /// The indent of the text in points.
    pub indent_pt: f32,
    /// A list item's marker (`•`, `1.`).
    pub marker: Option<String>,
    pub shade: Option<u32>,
    /// The colour of a bar at the left (a quote's).
    pub bar: Option<u32>,
    /// A box round the paragraph (a code block's).
    pub boxed: bool,
    /// The whole paragraph is code.
    pub mono: Option<String>,
    pub before_pt: f32,
    pub after_pt: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlanBlock {
    Para(PlanPara),
    /// Rows of cells; a cell holds blocks.
    Table(Vec<Vec<Vec<PlanBlock>>>),
}

/// What a Markdown text is drawn as.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub blocks: Vec<PlanBlock>,
}

ibis_tls::thread_local! {
    /// A document of the reader's own (its styles: the headings, the lists), made once: the Markdown of a piece of text is read into a copy of it.
    static BASE: RefCell<Option<std::sync::Arc<FlowDocument>>> = const { RefCell::new(None) };
    /// The plans of the last texts (a reply is drawn again every frame, and a streamed one grows by a piece at a time).
    static PLANS: RefCell<Vec<(String, Rc<Plan>)>> = const { RefCell::new(Vec::new()) };
}

const KEPT_PLANS: usize = 48;

fn base_document() -> Option<std::sync::Arc<FlowDocument>> {
    BASE.with(|slot| {
        if slot.borrow().is_none() {
            let presentation = ibis_formats::markdown::read_markdown(b"").ok()?;
            *slot.borrow_mut() = presentation.flow;
        }
        slot.borrow().clone()
    })
}

/// The plan of `text`, from the cache when the text was drawn lately; `None` when the reader cannot read it (the text is then drawn as it is).
pub fn plan_of(text: &str) -> Option<Rc<Plan>> {
    if let Some(found) = PLANS.with(|p| p.borrow().iter().find(|(t, _)| t == text).map(|(_, plan)| plan.clone())) {
        return Some(found);
    }
    let plan = Rc::new(make_plan(text)?);
    PLANS.with(|p| {
        let mut p = p.borrow_mut();
        if p.len() >= KEPT_PLANS {
            p.remove(0);
        }
        p.push((text.to_string(), plan.clone()));
    });
    Some(plan)
}

/// Read `text` as Markdown (the reader of the document screen) and plan what to draw.
pub fn make_plan(text: &str) -> Option<Plan> {
    let mut doc = (*base_document()?).clone();
    let mut media = Vec::new();
    let blocks = ibis_formats::markdown::parse_markdown_fragment_blocks(text, &mut doc, &mut media).ok()?;
    let numbering = doc.styles.numbering.clone();
    let mut counters = Counters::default();
    Some(Plan { blocks: plan_blocks(&blocks, &numbering, &mut counters) })
}

/// The numbers of the numbered lists, per list and level.
#[derive(Default)]
struct Counters {
    last_list: Option<u32>,
    count: HashMap<(u32, u32), u32>,
}

// limit-ok: it calls itself once, for the paragraphs of a table's cell (the Markdown reader makes no table in a table), so its depth is 2.
fn plan_blocks(blocks: &[Block], numbering: &Numbering, counters: &mut Counters) -> Vec<PlanBlock> {
    let mut out = Vec::new();
    for block in blocks {
        match block {
            Block::Paragraph(p) => out.push(PlanBlock::Para(plan_paragraph(p, numbering, counters))),
            Block::Table(t) => {
                counters.last_list = None;
                let rows = t.rows.iter().map(|row| row.cells.iter().map(|cell| plan_blocks(&cell.blocks, numbering, &mut Counters::default())).collect()).collect();
                out.push(PlanBlock::Table(rows));
            }
        }
    }
    out
}

fn rgb_of(c: ibis_doc_model::Rgb) -> u32 {
    c.0 & 0xff_ffff
}

fn plan_paragraph(p: &FlowParagraph, numbering: &Numbering, counters: &mut Counters) -> PlanPara {
    let mut para = PlanPara { size_pt: BODY_PT, ..Default::default() };
    let mut sized = false;
    for run in &p.runs {
        let linear;
        let piece = match &run.kind {
            FlowRunKind::Text(t) => t.as_str(),
            FlowRunKind::Math { math, .. } => {
                linear = math.linear();
                linear.as_str()
            }
            FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_) => "\n",
            FlowRunKind::Tab => "    ",
            _ => continue,
        };
        let is_math = matches!(run.kind, FlowRunKind::Math { .. });
        let start = para.text.len();
        para.text.push_str(piece);
        let style = &run.style;
        if !sized && !piece.trim().is_empty() && style.size > 0 {
            para.size_pt = style.size as f32 / 100.0;
            sized = true;
        }
        let code = ibis_formats::markdown::is_code_font(style.font.as_deref()).then(|| style.font.clone().unwrap_or_default());
        let link = match &run.link {
            Some(Link::Url(url)) if is_safe_url(url) => Some(url.clone()),
            _ => None,
        };
        let span = Span {
            range: start..para.text.len(),
            bold: style.bold,
            italic: style.italic || is_math,
            underline: style.underline,
            strike: style.strike,
            shade: style.highlight.map(rgb_of),
            code,
            link,
            math: is_math,
        };
        if span.range.is_empty() {
            continue;
        }
        if span != (Span { range: span.range.clone(), ..Default::default() }) {
            para.spans.push(span);
        }
    }
    // The paragraph's own formatting: the indent, the shading, the bars and boxes of a quote and of a code block.
    let pt = |emu: i64| emu as f32 / 12_700.0;
    para.indent_pt = pt(p.left.max(0));
    para.before_pt = pt(p.space_before.max(0));
    para.after_pt = pt(p.space_after.max(0));
    if let Some(Some(color)) = p.direct.shading {
        para.shade = Some(rgb_of(color));
    }
    let borders = &p.direct.borders;
    let present = |i: usize| borders[i].as_ref().and_then(|b| b.as_ref());
    if let Some(left) = present(3) {
        para.bar = Some(rgb_of(left.color));
    }
    para.boxed = (0..4).all(|i| present(i).is_some());
    if para.boxed {
        para.bar = None;
    }
    if para.boxed || (!para.spans.is_empty() && para.spans.iter().all(|s| s.code.is_some() && s.range == (0..para.text.len()))) {
        para.mono = para.spans.first().and_then(|s| s.code.clone()).or_else(|| Some("Courier New".to_string()));
    }
    // A list item's marker: a bullet by its level, a number counted per list and level.
    match p.list {
        Some(list) => {
            let level = numbering.level(list.num_id, list.level);
            let bullet = level.is_none_or(|l| l.format == "bullet");
            if counters.last_list != Some(list.num_id) {
                counters.count.retain(|(num, _), _| *num != list.num_id);
            }
            counters.last_list = Some(list.num_id);
            // A shallower item starts the deeper ones again.
            counters.count.retain(|(num, deeper), _| *num != list.num_id || *deeper <= list.level);
            let number = counters.count.entry((list.num_id, list.level)).or_insert_with(|| level.map_or(1, |l| l.start.max(1)) - 1);
            *number += 1;
            para.marker = Some(if bullet { MARKERS[(list.level as usize).min(MARKERS.len() - 1)].to_string() } else { format!("{number}.") });
        }
        None => counters.last_list = None,
    }
    para
}

/// Only the addresses a person can follow from a reply: the web and mail (nothing that starts a program or opens a file).
fn is_safe_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
}

/// What the panel's selection (K0193) asks of the text of one paragraph as it is drawn.
pub struct LeafMark {
    /// The part of the paragraph's text that is selected (drawn with the selection's colour).
    pub selected: Option<Range<usize>>,
    /// Set when the paragraph's text has been laid out (its layout can be asked where a character is).
    pub ready: Rc<Cell<bool>>,
    /// Set while the pointer is dragging a selection: a link under the pointer is then not followed.
    pub dragging: Rc<Cell<bool>>,
}

/// Asked once for each paragraph, in the order they are drawn: the text, whether it is a table cell beside another (not the first of its row), and its layout (shared with the drawn text).
pub type LeafHook<'a> = Option<&'a dyn Fn(&str, bool, &TextLayout) -> LeafMark>;

/// The colour of the selected text's background (it shows on the panel's light bubbles and in the dark).
pub const SELECTION_COLOR: u32 = 0xb4d5fe;

/// A reply drawn as Markdown: `base_px` is the size of a body paragraph. Text the reader cannot read is drawn as it is.
pub fn markdown_view(text: &str, id: &str, base_px: f32, border: Hsla) -> AnyElement {
    markdown_view_with(text, id, base_px, border, None)
}

/// [`markdown_view`] whose paragraphs can be selected (`hook`).
pub fn markdown_view_with(text: &str, id: &str, base_px: f32, border: Hsla, hook: LeafHook) -> AnyElement {
    match plan_of(text) {
        Some(plan) => draw_blocks(&plan.blocks, id, base_px, border, false, hook),
        None => plain_view(text, hook),
    }
}

/// Words drawn as they are (the user's own, a card's): one selectable text.
pub fn plain_view(text: &str, hook: LeafHook) -> AnyElement {
    let styled = StyledText::new(text.to_string());
    let (highlights, ready, _) = marked(text, styled.layout(), false, Vec::new(), hook);
    let styled = styled.with_highlights(highlights);
    leaf_div(div(), styled.into_any_element(), ready).into_any_element()
}

/// The paragraph's highlights with the selection's part merged in (no two overlap, in order), and the marks the panel reads.
fn marked(text: &str, layout: &TextLayout, beside: bool, highlights: Vec<(Range<usize>, HighlightStyle)>, hook: LeafHook) -> (Vec<(Range<usize>, HighlightStyle)>, Option<Rc<Cell<bool>>>, Option<Rc<Cell<bool>>>) {
    let Some(hook) = hook else { return (highlights, None, None) };
    let mark = hook(text, beside, layout);
    let Some(selected) = mark.selected else { return (highlights, Some(mark.ready), Some(mark.dragging)) };
    let mut cuts: Vec<usize> = vec![selected.start, selected.end];
    for (r, _) in &highlights {
        cuts.extend([r.start, r.end]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = Vec::new();
    for pair in cuts.windows(2) {
        let range = pair[0]..pair[1];
        let mut style = highlights.iter().find(|(r, _)| r.start <= range.start && range.end <= r.end).map(|(_, s)| *s);
        if selected.start <= range.start && range.end <= selected.end {
            style.get_or_insert_with(HighlightStyle::default).background_color = Some(rgb(SELECTION_COLOR).into());
        }
        if let Some(style) = style {
            out.push((range, style));
        }
    }
    (out, Some(mark.ready), Some(mark.dragging))
}

/// The text's holder with the mark that says its layout is done (a canvas over it: it is prepainted after the text).
fn leaf_div(holder: Div, body: AnyElement, ready: Option<Rc<Cell<bool>>>) -> Div {
    let holder = holder.relative().child(body);
    match ready {
        Some(ready) => holder.child(canvas(move |_, _, _| ready.set(true), |_, _, _, _| {}).absolute().inset_0()),
        None => holder,
    }
}

/// The blocks, top to bottom; the first paragraph is the one beside another when `beside` (a table cell that is not its row's first).
fn draw_blocks(blocks: &[PlanBlock], id: &str, base_px: f32, border: Hsla, beside: bool, hook: LeafHook) -> AnyElement {
    let mut column = v_flex().gap(px(base_px * 0.35)).w_full();
    for (n, block) in blocks.iter().enumerate() {
        let id = format!("{id}-{n}");
        column = column.child(match block {
            PlanBlock::Para(p) => draw_paragraph(p, &id, base_px, border, beside && n == 0, hook),
            PlanBlock::Table(rows) => draw_table(rows, &id, base_px, border, hook),
        });
    }
    column.into_any_element()
}

/// A table with its rules in `border` (the theme's border colour, which shows in the light and the dark). Every cell of a row is as high as the row (`items_stretch`), so the rule at the left of a cell runs the whole
/// height of the row even when another cell of the row wraps to more lines.
fn draw_table(rows: &[Vec<Vec<PlanBlock>>], id: &str, base_px: f32, border: Hsla, hook: LeafHook) -> AnyElement {
    let line = border;
    let mut table = v_flex().w_full().border_1().border_color(line);
    for (r, row) in rows.iter().enumerate() {
        let mut line_row = h_flex().w_full().items_stretch();
        if r > 0 {
            line_row = line_row.border_t_1().border_color(line);
        }
        for (c, cell) in row.iter().enumerate() {
            let mut holder = div().flex_1().min_w(px(base_px * 3.)).px(px(base_px * 0.4)).py(px(base_px * 0.2)).child(draw_blocks(cell, &format!("{id}-{r}-{c}"), base_px, border, c > 0, hook));
            if c > 0 {
                holder = holder.border_l_1().border_color(line);
            }
            line_row = line_row.child(holder);
        }
        table = table.child(line_row);
    }
    table.into_any_element()
}

fn draw_paragraph(p: &PlanPara, id: &str, base_px: f32, border: Hsla, beside: bool, hook: LeafHook) -> AnyElement {
    let k = base_px / BODY_PT;
    let size = px(p.size_pt * k);
    let mut highlights: Vec<(Range<usize>, HighlightStyle)> = Vec::new();
    let mut overrides: Vec<(Range<usize>, SharedString)> = Vec::new();
    let mut links: Vec<(Range<usize>, String)> = Vec::new();
    for span in &p.spans {
        let mut style = HighlightStyle::default();
        if span.bold {
            style.font_weight = Some(FontWeight::BOLD);
        }
        if span.italic {
            style.font_style = Some(FontStyle::Italic);
        }
        if span.strike {
            style.strikethrough = Some(StrikethroughStyle { thickness: px(1.), color: None });
        }
        if span.underline {
            style.underline = Some(UnderlineStyle { thickness: px(1.), color: None, wavy: false });
        }
        if let Some(shade) = span.shade {
            style.background_color = Some(rgb(shade).into());
        } else if span.code.is_some() {
            style.background_color = Some(rgb(0xe3e5e8).into());
        }
        if let Some(url) = &span.link {
            style.color = Some(rgb(LINK_COLOR).into());
            style.underline = Some(UnderlineStyle { thickness: px(1.), color: Some(rgb(LINK_COLOR).into()), wavy: false });
            links.push((span.range.clone(), url.clone()));
        }
        if let Some(font) = &span.code {
            overrides.push((span.range.clone(), SharedString::from(font.clone())));
        }
        highlights.push((span.range.clone(), style));
    }
    let styled = StyledText::new(p.text.clone());
    let (highlights, ready, dragging) = marked(&p.text, styled.layout(), beside, highlights, hook);
    let styled = styled.with_highlights(highlights).with_font_family_overrides(overrides);
    let body: AnyElement = if links.is_empty() {
        styled.into_any_element()
    } else {
        let ranges: Vec<Range<usize>> = links.iter().map(|(r, _)| r.clone()).collect();
        let urls: Vec<String> = links.into_iter().map(|(_, u)| u).collect();
        let dragging = dragging.clone();
        InteractiveText::new(SharedString::from(format!("{id}-text")), styled)
            .on_click(ranges, move |at, _, cx| {
                // A press that went on to drag a selection is not a click on the link (K0193).
                if dragging.as_ref().is_some_and(|d| d.get()) {
                    return;
                }
                if let Some(url) = urls.get(at) {
                    crate::links::open_external_url(url, cx);
                }
            })
            .into_any_element()
    };
    let mut text = leaf_div(div().flex_1().min_w_0().text_size(size), body, ready);
    if let Some(font) = &p.mono {
        text = text.font_family(SharedString::from(font.clone()));
    }
    let mut row = h_flex().id(SharedString::from(id.to_string())).w_full().items_start().mt(px(p.before_pt.min(12.) * k)).mb(px(p.after_pt.min(12.) * k));
    if let Some(marker) = &p.marker {
        // The marker hangs in the indent: the indent holds the text and a marker's width.
        let marker_width = (18.0f32 * k).min((p.indent_pt * k).max(12.0 * k));
        row = row.pl(px((p.indent_pt * k - marker_width).max(0.))).child(div().w(px(marker_width)).flex_shrink_0().text_size(size).child(marker.clone()));
    } else {
        row = row.pl(px(p.indent_pt * k));
    }
    if let Some(shade) = p.shade {
        row = row.bg(rgb(shade)).px(px(base_px * 0.4)).py(px(base_px * 0.25)).rounded(px(4.));
    }
    if p.boxed {
        row = row.border_1().border_color(border).rounded(px(4.));
    }
    if let Some(bar) = p.bar {
        row = row.border_l(px(3.)).border_color(rgb(bar)).pl(px(base_px * 0.6));
    }
    row.child(text).into_any_element()
}

#[cfg(test)]
mod tests {
    // (Not `use super::*`: it brings gpui's `test` attribute macro in with the rest of gpui_kit, which then stands in for `#[test]`.)
    use super::{BODY_PT, Plan, PlanBlock, PlanPara, make_plan, plan_of};

    fn paragraphs(plan: &Plan) -> Vec<&PlanPara> {
        plan.blocks.iter().filter_map(|b| if let PlanBlock::Para(p) = b { Some(p) } else { None }).collect()
    }

    /// M1: a heading is large and bold and has no `#`; the body text is not.
    #[test]
    fn a_heading_is_large_and_bold_without_its_marks() {
        let plan = make_plan("### 主な新機能\n\n本文です。\n").unwrap();
        let ps = paragraphs(&plan);
        assert_eq!(ps[0].text, "主な新機能");
        assert!(ps[0].size_pt > BODY_PT, "larger than the body: {}", ps[0].size_pt);
        assert!(ps[0].spans.iter().any(|s| s.bold && s.range == (0..ps[0].text.len())), "bold: {:?}", ps[0].spans);
        assert_eq!((ps[1].size_pt, ps[1].spans.is_empty()), (BODY_PT, true), "the body is plain");
        for level in 1..=4 {
            let plan = make_plan(&format!("{} 見出し\n", "#".repeat(level))).unwrap();
            assert_eq!(paragraphs(&plan)[0].text, "見出し", "level {level}");
        }
    }

    /// M2: strong, emphasis, code: the marks are gone and the formats are there.
    #[test]
    fn strong_emphasis_and_code_have_their_formats() {
        let plan = make_plan("a **太字** b *斜体* c `code` d ~~消~~\n").unwrap();
        let p = paragraphs(&plan)[0];
        assert_eq!(p.text, "a 太字 b 斜体 c code d 消");
        let of = |word: &str| p.spans.iter().find(|s| &p.text[s.range.clone()] == word).unwrap_or_else(|| panic!("{word}: {:?}", p.spans));
        assert!(of("太字").bold && of("斜体").italic && of("code").code.is_some() && of("消").strike);
    }

    /// #397 T18: the Markdown view reads a line of formulas as the document screen does: four formulas, none drawn with its `$`.
    #[test]
    fn issue397_markdown_view_reads_the_same() {
        let plan = make_plan("$\\alpha$, $ \\alpha$, $\\alpha $, $ \\alpha $\n").unwrap();
        let p = paragraphs(&plan)[0];
        assert!(!p.text.contains('$'), "no dollar is drawn: {:?}", p.text);
        let formulas: Vec<&str> = p.spans.iter().filter(|s| s.math).map(|s| &p.text[s.range.clone()]).collect();
        assert_eq!(formulas.len(), 4, "four formulas: {:?} / {:?}", p.text, p.spans);
        assert!(formulas.iter().all(|f| f.trim() == "\u{3b1}"), "each is an alpha: {formulas:?}");
        assert!(p.spans.iter().filter(|s| s.math).all(|s| s.italic), "in italic");
    }

    /// M3, M4: bullets, numbers, two levels; a continued line stays in its item; blank lines make paragraphs, a line break inside an item stays.
    #[test]
    fn lists_have_their_markers_and_levels() {
        let plan = make_plan("- **ChatGPT との連携**\n  - 子 1\n  - 子 2\n- 次\n\n1. 一\n2. 二\n3. 三\n\n段落 A\n\n段落 B\n").unwrap();
        let ps = paragraphs(&plan);
        let marked: Vec<(Option<&str>, f32, &str)> = ps.iter().map(|p| (p.marker.as_deref(), p.indent_pt, p.text.as_str())).collect();
        assert_eq!(marked[0].0, Some("\u{2022}"));
        assert_eq!(marked[1].0, Some("\u{25e6}"), "the second level has its own mark");
        assert!(marked[1].1 > marked[0].1, "and is indented: {marked:?}");
        assert_eq!((marked[3].0, marked[3].2), (Some("\u{2022}"), "次"));
        assert_eq!(marked[4..7].iter().map(|m| m.0).collect::<Vec<_>>(), [Some("1."), Some("2."), Some("3.")], "numbered in order: {marked:?}");
        assert_eq!((marked[7].0, marked[7].2, marked[8].0, marked[8].2), (None, "段落 A", None, "段落 B"));
    }

    /// M3 (a wrapped item): the line that goes on is the same item.
    #[test]
    fn a_continued_line_is_the_same_item() {
        let plan = make_plan("- 項目の一行目\n  続きの行\n- 次\n").unwrap();
        let ps = paragraphs(&plan);
        assert_eq!(ps.len(), 2, "two items: {ps:?}");
        assert!(ps[0].text.contains("項目の一行目") && ps[0].text.contains("続きの行"));
    }

    /// M5: a table has its rows and cells, a code block is boxed and mono, a quote has the bar, a link is a link (and only the web and mail).
    #[test]
    fn tables_code_quotes_and_links() {
        let plan = make_plan("| a | b |\n|---|---|\n| 1 | 2 |\n\n```\nlet x = 1;\n```\n\n> 引用です\n\n[リンク](https://example.com) と [悪い](javascript:alert(1))\n").unwrap();
        let table = plan.blocks.iter().find_map(|b| if let PlanBlock::Table(t) = b { Some(t) } else { None }).expect("a table");
        assert_eq!((table.len(), table[0].len()), (2, 2));
        let ps = paragraphs(&plan);
        let code = ps.iter().find(|p| p.text == "let x = 1;").expect("the code");
        assert!(code.boxed && code.mono.is_some(), "boxed and mono: {code:?}");
        let quote = ps.iter().find(|p| p.text == "引用です").expect("the quote");
        assert!(quote.bar.is_some(), "the bar: {quote:?}");
        let line = ps.iter().find(|p| p.text.contains("リンク")).expect("the link");
        let links: Vec<_> = line.spans.iter().filter_map(|s| s.link.as_deref()).collect();
        assert_eq!(links, ["https://example.com"], "only the web: {line:?}");
    }

    /// M6: a reply that has come in pieces is read at each piece without a failure; a mark not closed yet stays as it is, and at the end it is right.
    #[test]
    fn a_reply_that_is_still_coming_is_read_at_every_piece() {
        let full = "### 見出し\n\n- **太字の項目** と `code`\n- 次の項目\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
        let chars: Vec<char> = full.chars().collect();
        for end in 1..=chars.len() {
            let piece: String = chars[..end].iter().collect();
            assert!(make_plan(&piece).is_some(), "piece {end}: {piece:?}");
        }
        let half = make_plan("- **太字の").unwrap();
        assert!(paragraphs(&half)[0].text.contains("太字の"), "a half-written mark does not lose its text");
        let done = make_plan("- **太字の項目**\n").unwrap();
        let p = paragraphs(&done)[0];
        assert_eq!(p.text, "太字の項目");
        assert!(p.spans.iter().any(|s| s.bold));
    }

    /// M10: a long reply (5,000 characters, a table of 50 rows) is planned well inside a frame (50 ms), and the second time from the cache.
    #[test]
    fn a_long_reply_is_planned_in_time() {
        let mut text = String::new();
        for n in 0..50 {
            text.push_str(&format!("### 見出し {n}\n\n- **項目** {n}: {}\n\n", "文字".repeat(10)));
        }
        text.push_str("| a | b | c |\n|---|---|---|\n");
        for n in 0..50 {
            text.push_str(&format!("| {n} | x | y |\n"));
        }
        assert!(text.chars().count() > 3_000);
        let nanos = || ibis_calc::clock::monotonic_nanos().expect("a clock");
        let started = nanos();
        let plan = plan_of(&text).expect("a plan");
        let first = nanos() - started;
        assert!(plan.blocks.len() > 50);
        let started = nanos();
        let _ = plan_of(&text).expect("a plan");
        assert!(nanos() - started < 5_000_000, "from the cache");
        assert!(first < 50_000_000, "planned in {first} ns");
    }
}
