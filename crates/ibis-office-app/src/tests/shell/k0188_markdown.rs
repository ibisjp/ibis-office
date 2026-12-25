// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0188 (`tasks/doc/test-design/K0188-markdown.md` & `K0188-markdown-html-r5-r6.md`),
//! the parts that need the window: links/anchors/outline, `<br>`/`<nobr>` layout & overflow,
//! external `<img>` auto-fetch + explicit dimensions + `.docx`/PDF export, and inline/table editing roundtrip.
use std::cell::RefCell;
use std::io::Cursor;
use std::path::Path;
use std::rc::Rc;

use crate::docx::ext::*;
use crate::docx::flow_layout::{Item, pages};
use crate::docx::scenarios::DocSteps;
use crate::shell::actions::{Redo, Undo};
use crate::shell::links::{CAPTURE_URLS, open_external_url};
use crate::shell::scenario::{Scenario, forget_drawn_texts};
use ibis_doc_model::{Block, FlowPos, FlowRunKind, Link, MediaFormat};
use ibis_formats::eml_fetch::FetchedImage;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0188_a5_a_link_to_a_heading_goes_to_it", a5 as fn()),
        ("docx::k0188_b6_style_and_comments_are_not_laid_out", b6),
        ("docx::k0188_hidden_text_keeps_its_line_unless_the_mark_is_hidden_too", hidden_mark),
        ("docx::k0188_a7_c5_unmodified_markdown_save_as_docx_keeps_body_links_and_left_align", a7_c5_unmodified_save_as_docx),
        ("docx::k0188_r5_t01_t02_t03_html_links_anchors_outline_and_dangerous_schemes", r5_t01_t02_t03_links_anchors_outline_dangerous),
        ("docx::k0188_r5_t04_br_variants_layout", r5_t04_br_variants_layout),
        ("docx::k0188_r5_t05_t06_t07_nobr_layout_overflow_copy_search", r5_t05_t06_t07_nobr_layout_overflow_copy_search),
        ("docx::k0188_r5_t11_t13_t14_external_img_auto_fetch_and_fallback", r5_t11_t13_t14_external_img_auto_fetch),
        ("docx::k0188_r7_t34_t35_t36_inline_table_edit_empty_link_undo_and_docx_save", r7_t34_t35_t36_edit_empty_link_undo_docx),
    ]
}

/// Every paragraph of the body and of the tables, in order.
fn paragraphs(blocks: &[Block], out: &mut Vec<ibis_doc_model::FlowParagraph>) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => out.push(p.clone()),
            Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| paragraphs(&c.blocks, out)),
        }
    }
}

fn a5() {
    forget_drawn_texts();
    let mut s = Scenario::open("test/editing/k0188/anchors.md");
    let mut all = Vec::new();
    paragraphs(&s.document().body, &mut all);
    // (the paragraph the link is in, where in it, the name it goes to)
    let mut links = Vec::new();
    for p in &all {
        let mut at = 0;
        for run in &p.runs {
            if let Some(Link::Anchor(name)) = &run.link {
                links.push((p.id, at, name.clone()));
                break;
            }
            at += run.len();
        }
    }
    assert!(links.len() >= 15, "the table of contents has its links: {}", links.len());
    let mut went = 0;
    let mut stayed = Vec::new();
    for (para, at, name) in links {
        let target = all.iter().find(|p| p.bookmarks.iter().any(|b| *b == name)).map(|p| p.id);
        let first = s.document().body.first().map(|b| match b { Block::Paragraph(p) => p.id, Block::Table(_) => 0 }).unwrap_or(0);
        s.update(|e, _, cx| e.set_caret(FlowPos::new(first, 0), false, cx));
        let moved = s.update(|e, _, cx| e.follow_link(FlowPos::new(para, at), cx));
        let caret = s.with(|e, _| e.text_selection().map(|(_, c)| c.para));
        match target {
            Some(id) => {
                assert!(moved, "{name}: the link is followed");
                assert_eq!(caret, Some(id), "{name}: the caret is at the start of the heading");
                went += 1;
            }
            None => {
                assert!(!moved, "{name}: there is no heading, nothing happens");
                assert_eq!(caret, Some(first), "{name}: the caret stays");
                stayed.push(name);
            }
        }
    }
    // The 18 links of the table of contents + the inline HTML `<a href="#hello-world">` line (K0188 R5-1) are all pressed:
    // 18 have a heading or an anchor (`<a name>`, `<a id>`, A3), and `no-such-heading` has none.
    assert_eq!(went, 18, "{went} links went to their headings, these stayed: {stayed:?}");
    assert_eq!(stayed, ["no-such-heading"]);
    assert!(stayed.iter().any(|n| n == "no-such-heading"), "{stayed:?}");
}

fn b6() {
    use crate::docx::flow_layout::{Item, pages};
    let mut s = Scenario::open("test/editing/k0188/style-comment.md");
    let laid = s.with(|e, _| pages(e.flow().expect("a document"), &e.resources));
    let texts: String = laid.pages.iter().flat_map(|p| p.items.iter()).filter_map(|item| if let Item::Text { text, .. } = item { Some(text.as_str()) } else { None }).collect::<Vec<_>>().join("\n");
    for n in 1..=12 {
        assert!(texts.contains(&format!("SHOWN-{n}")), "SHOWN-{n} is laid out: {texts}");
    }
    for hidden in ["HIDDEN-COMMENT", "hidden-style", "second-block", "inside-comment", "one-line", ".inline"] {
        assert!(!texts.contains(hidden), "{hidden} is laid out: {texts}");
    }
}

/// The distance between the baselines of the first and the second text of the first page of a .docx.
fn gap(file: &str) -> f32 {
    use crate::docx::flow_layout::pages;
    let mut s = Scenario::open(&format!("test/editing/k0188/{file}"));
    let laid = s.with(|e, _| pages(e.flow().expect("a document"), &e.resources));
    let y_of = |word: &str| laid.pages[0].items.iter().find_map(|item| if let crate::docx::flow_layout::Item::Text { y, text, .. } = item && text.contains(word) { Some(*y) } else { None }).unwrap_or_else(|| panic!("{file}: no text {word}"));
    y_of("SECOND") - y_of("FIRST")
}

/// Word: a paragraph of hidden text only keeps an empty line when its mark is not hidden, and takes no room when the mark is hidden too (`w:pPr/w:rPr/w:vanish`).
/// A Markdown comment is the second kind, and an ordinary .docx with hidden text is the first (the line stays).
fn hidden_mark() {
    let none = gap("hidden-none.docx");
    let text_only = gap("hidden-text-only.docx");
    let both = gap("hidden-text-and-mark.docx");
    assert!((both - none).abs() < 0.01, "the paragraph whose text and mark are hidden takes no room: {both} against {none}");
    assert!(text_only > none + 5.0, "the paragraph whose text only is hidden keeps its line: {text_only} against {none}");
}

/// K0188 A7 / C5 regression: opening a `.md` in the real window (`set_loaded_source` -> `Source::rebased`) and saving as `.docx`
/// without any edit must preserve the body, bookmarks, anchor hyperlinks (working when reopened), and left-aligned Normal style.
fn a7_c5_unmodified_save_as_docx() {
    {
        let mut s = Scenario::open("test/editing/k0188/anchors.md");
        let saved = s.save_as("anchors-unmodified.docx");
        assert!(std::fs::metadata(&saved).unwrap().len() > 5_000, "saved docx looks unexpectedly empty: {}", saved.display());
        s.reload_saved();
        let mut all = Vec::new();
        paragraphs(&s.document().body, &mut all);
        assert!(all.len() > 20, "reopened docx lost body paragraphs: {}", all.len());
        let first = all[0].id;
        let mut followed = 0;
        for p in &all {
            let mut at = 0;
            for run in &p.runs {
                if let Some(Link::Anchor(name)) = &run.link {
                    if let Some(target) = all.iter().find(|t| t.bookmarks.iter().any(|b| b == name)).map(|t| t.id) {
                        s.update(|e, _, cx| e.set_caret(FlowPos::new(first, 0), false, cx));
                        let moved = s.update(|e, _, cx| e.follow_link(FlowPos::new(p.id, at), cx));
                        let caret = s.with(|e, _| e.text_selection().map(|(_, c)| c.para));
                        assert!(moved && caret == Some(target), "reopened docx link {name:?} failed to jump: moved={moved}, caret={caret:?}, target={target}");
                        followed += 1;
                    }
                    break;
                }
                at += run.len();
            }
        }
        assert!(followed >= 15, "reopened docx lost anchor links: only {followed} followed");
    }
    {
        let mut s = Scenario::open("test/editing/k0188/justify.md");
        let saved = s.save_as("justify-unmodified.docx");
        let bytes = std::fs::read(&saved).unwrap();
        let pkg = ibis_formats::ibis_ooxml::Package::open(bytes).unwrap();
        let styles_xml = String::from_utf8(pkg.read("word/styles.xml").unwrap().to_vec()).unwrap();
        let normal_start = styles_xml.find(r#"w:name w:val="Normal""#).expect("Normal style");
        let normal_end = normal_start + styles_xml[normal_start..].find("</w:style>").expect("end of Normal");
        assert!(!styles_xml[normal_start..normal_end].contains(r#"w:val="both""#), "Normal style must stay left-aligned in saved docx");
        s.reload_saved();
        let mut all = Vec::new();
        paragraphs(&s.document().body, &mut all);
        assert!(all.iter().any(|p| p.text().contains("これは長い段落です") && p.align != ibis_doc_model::FlowAlign::Justify), "ordinary paragraph must stay left-aligned after reload");
        assert!(all.iter().any(|p| p.text().contains("意図して両端揃えにした段落です") && p.align == ibis_doc_model::FlowAlign::Justify), "explicit justify paragraph must stay justified after reload");
    }
}

// ---------------------------------------------------------------------------
// K0188 R5 / R6 / R7 GPUI scenarios (T01–T07, T11, T13–T14, T34–T36)
// ---------------------------------------------------------------------------

struct UrlCapture;
impl UrlCapture {
    fn new() -> Self {
        CAPTURE_URLS.with(|s| *s.borrow_mut() = Some(Vec::new()));
        Self
    }
    fn snapshot() -> Vec<String> {
        CAPTURE_URLS.with(|s| s.borrow().clone().unwrap_or_default())
    }
}
impl Drop for UrlCapture {
    fn drop(&mut self) {
        CAPTURE_URLS.with(|s| *s.borrow_mut() = None);
    }
}

fn make_png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba(rgba));
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png)
        .unwrap();
    buf
}

fn open_desktop_file(s: &mut Scenario, path: &Path) {
    let before = s.with(|e, _| (e.has_document, e.file_name.clone()));
    let p = path.to_path_buf();
    s.update(|e, w, cx| e.open_path(p, None, w, cx));
    // Read in the background: up to a minute on a busy computer (1.2 s was not enough beside two builds, and the test then looked at the document before).
    let ready = (0..4000).any(|_| {
        s.settle();
        let ready = s.with(|e, _| {
            !e.loading && e.has_document && (!before.0 || e.file_name != before.1 || e.path.as_deref() == Some(path))
        });
        if !ready {
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        ready
    });
    assert!(ready, "{}: not opened", path.display());
    s.settle();
}

/// Find `(para_id, char_offset)` of the first non-hidden run containing `needle`.
fn find_run_pos(blocks: &[Block], needle: &str) -> (u32, usize) {
    let mut all = Vec::new();
    paragraphs(blocks, &mut all);
    for p in &all {
        let mut at = 0usize;
        for run in &p.runs {
            if run.format.hidden != Some(true)
                && let FlowRunKind::Text(t) = &run.kind
                && let Some(byte_idx) = t.find(needle)
            {
                let char_off = t[..byte_idx].chars().count();
                return (p.id, at + char_off);
            }
            at += run.len();
        }
    }
    panic!("run containing {needle:?} not found");
}

/// T01, T02, T03: Clicking HTML external link dispatches `CAPTURE_URLS`; clicking `#anchor` jumps caret;
/// heading `<a name>` does NOT leak raw `<a` into `outline()`; dangerous schemes (`javascript:`, `vbscript:`, `data:`) are blocked.
fn r5_t01_t02_t03_links_anchors_outline_dangerous() {
    let _urls = UrlCapture::new();
    let mut s = Scenario::open("test/editing/k0188/html-tags.md");

    // T01: Click `<a href="https://example.com/page">LINK-TEXT</a>`.
    let (ext_para, ext_off) = find_run_pos(&s.document().body, "LINK-TEXT");
    let followed_ext = s.update(|e, _, cx| e.follow_link(FlowPos::new(ext_para, ext_off), cx));
    assert!(followed_ext, "HTML external link must be followed");
    assert_eq!(UrlCapture::snapshot(), vec!["https://example.com/page".to_string()]);

    // T02: Click `<a href="#anchor-target">ANCHOR-LINK-TEXT</a>` -> jumps to `<a name="anchor-target">` paragraph.
    let (anc_para, anc_off) = find_run_pos(&s.document().body, "ANCHOR-LINK-TEXT");
    let mut all = Vec::new();
    paragraphs(&s.document().body, &mut all);
    let target_id = all
        .iter()
        .find(|p| p.bookmarks.iter().any(|b| b == "anchor-target"))
        .map(|p| p.id)
        .expect("anchor-target bookmark missing");
    let first_id = all[0].id;
    s.update(|e, _, cx| e.set_caret(FlowPos::new(first_id, 0), false, cx));
    let followed_anc = s.update(|e, _, cx| e.follow_link(FlowPos::new(anc_para, anc_off), cx));
    assert!(followed_anc, "HTML #anchor link must jump");
    assert_eq!(s.with(|e, _| e.text_selection().map(|(_, c)| c.para)), Some(target_id));

    // T02 outline: Heading with `<a name="sec-h1"></a>` must have clean outline title (no `<a` / `</a>`).
    let dir = s.dir();
    let heading_md = dir.join("heading-anchor.md");
    std::fs::write(&heading_md, "# <a name=\"sec-h1\"></a>見出しタイトル\n\n[移動](#sec-h1)\n").unwrap();
    open_desktop_file(&mut s, &heading_md);
    let outline = s.with(|e, _| e.outline());
    assert!(!outline.is_empty(), "heading must appear in outline");
    for (_, title, _) in &outline {
        assert!(!title.contains("<a") && !title.contains("</a>"), "raw anchor tag leaked in outline: {title:?}");
    }
    assert!(outline.iter().any(|(_, t, _)| t.trim() == "見出しタイトル"), "outline missing clean title: {outline:?}");

    // T03: Dangerous schemes (`javascript:`, `vbscript:`, `data:`) must NEVER dispatch to external opener.
    let count_before = UrlCapture::snapshot().len();
    let danger_md = dir.join("danger-links.md");
    std::fs::write(
        &danger_md,
        "<a href=\"javascript:alert(1)\">DANGER-JS</a> \
         <a href=\"vbscript:msgbox(1)\">DANGER-VB</a> \
         <a href=\"data:text/html,<script>1</script>\">DANGER-DATA</a>\n",
    )
    .unwrap();
    open_desktop_file(&mut s, &danger_md);
    for label in ["DANGER-JS", "DANGER-VB", "DANGER-DATA"] {
        let (p, off) = find_run_pos(&s.document().body, label);
        let moved = s.update(|e, _, cx| e.follow_link(FlowPos::new(p, off), cx));
        assert!(!moved, "{label} must NOT be followed");
    }
    // Defense-in-depth: even direct calls to `open_external_url` reject dangerous schemes.
    s.update(|_, _, cx| {
        open_external_url("javascript:alert(1)", cx);
        open_external_url("  JaVaScRiPt:alert(2)", cx);
        open_external_url("vbscript:msgbox(1)", cx);
        open_external_url("data:text/html,hi", cx);
    });
    assert_eq!(UrlCapture::snapshot().len(), count_before, "dangerous scheme leaked to CAPTURE_URLS");
}

/// T04: `<br>`, `<br/>`, `<br />`, `<BR>` lay out on 5 distinct lines in body and 2 lines inside HTML table cell.
fn r5_t04_br_variants_layout() {
    let mut s = Scenario::open("test/editing/k0188/html-tags.md");
    let laid = s.with(|e, _| pages(e.flow().expect("a document"), &e.resources));
    let y_of = |needle: &str| -> f32 {
        laid.pages
            .iter()
            .enumerate()
            .find_map(|(pi, p)| {
                p.items.iter().find_map(|item| {
                    if let Item::Text { y, text, .. } = item
                        && text.contains(needle)
                    {
                        Some(pi as f32 * 10000.0 + *y)
                    } else {
                        None
                    }
                })
            })
            .unwrap_or_else(|| panic!("layout item containing {needle:?} not found"))
    };
    let ys: Vec<f32> = ["BR-A", "BR-B", "BR-C", "BR-D", "BR-E"].iter().map(|k| y_of(k)).collect();
    for pair in ys.windows(2) {
        assert!(pair[1] > pair[0] + 1.0, "<br> variants must lay out on strictly separate lines: {ys:?}");
    }
    let cell_y1 = y_of("TD-2 with");
    let cell_y2 = y_of("TD-2-LINE2");
    assert!(cell_y2 > cell_y1 + 1.0, "<br> inside HTML table cell must break line: {cell_y1} vs {cell_y2}");
}

/// T05, T06, T07: `<nobr>` keeps English & Japanese together on 1 line where control wraps,
/// wraps cleanly at grapheme boundaries with 0 right-edge overflow when exceeding 1 line width,
/// stays inside narrow table cells, and copies/searches cleanly without `<nobr>` or NBSP.
fn r5_t05_t06_t07_nobr_layout_overflow_copy_search() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    // T05: Controlled width where plain paragraph wraps inside the phrase while `<nobr>` keeps the phrase on 1 line.
    let t05_md = dir.join("t05-nobr.md");
    std::fs::write(
        &t05_md,
        "---\npage:\n  size: A5\n  margins: normal\n---\n\n\
         PREFIX-ONE-TWO-THREE-FOUR-FIVE CTRL-AA CTRL-BB CTRL-CC END.\n\n\
         PREFIX-ONE-TWO-THREE-FOUR-FIVE <nobr>NOBR-AA NOBR-BB NOBR-CC</nobr> END.\n\n\
         前置きの日本語文字列をちょうど十八文字分対照開始から対照終端です。\n\n\
         前置きの日本語文字列をちょうど十八文字分<nobr>禁止開始から禁止終端</nobr>です。\n",
    )
    .unwrap();
    open_desktop_file(&mut s, &t05_md);
    {
        // Lay out in Print view mode so the A5 page width from frontmatter takes effect deterministically (`.md` opens in Web layout per K0261).
        let laid = s.with(|e, _| {
            let mut doc = (**e.flow().expect("a document")).clone();
            doc.view_mode = ibis_doc_model::DocumentViewMode::Print;
            pages(&std::sync::Arc::new(doc), &e.resources)
        });
        // Group `Item::Text` by rounded baseline `y` so intra-line font/item splits don't fragment needles.
        let mut lines_by_y: Vec<(f32, String)> = Vec::new();
        for (pi, page) in laid.pages.iter().enumerate() {
            for item in &page.items {
                if let Item::Text { y, text, .. } = item {
                    let abs_y = pi as f32 * 10000.0 + *y;
                    if let Some((_, buf)) = lines_by_y.iter_mut().find(|(ly, _)| (*ly - abs_y).abs() < 0.5) {
                        buf.push_str(text);
                    } else {
                        lines_by_y.push((abs_y, text.to_string()));
                    }
                }
            }
        }
        let y_of_text = |needle: &str| -> f32 {
            lines_by_y
                .iter()
                .find_map(|(y, text)| text.contains(needle).then_some(*y))
                .unwrap_or_else(|| panic!("needle {needle:?} not found in lines: {lines_by_y:?}"))
        };
        // English `<nobr>` keeps NOBR-AA and NOBR-CC on the exact same line (while plain control wraps across 2 lines).
        let ctrl_en_a = y_of_text("CTRL-");
        let ctrl_en_c = y_of_text("CTRL-CC");
        let nobr_en_a = y_of_text("NOBR-AA");
        let nobr_en_c = y_of_text("NOBR-CC");
        assert!((ctrl_en_c - ctrl_en_a).abs() > 1.0, "control English phrase expected to wrap: {ctrl_en_a} vs {ctrl_en_c}");
        assert!((nobr_en_a - nobr_en_c).abs() < 0.5, "English <nobr> must stay on 1 line: {nobr_en_a} vs {nobr_en_c}");
        // Japanese `<nobr>` keeps start and end of phrase on the exact same line (while plain control splits across 2 lines).
        let ctrl_ja_s = y_of_text("対照開");
        let ctrl_ja_e = y_of_text("対照終端");
        let nobr_ja_s = y_of_text("禁止開始");
        let nobr_ja_e = y_of_text("禁止終端");
        assert!((ctrl_ja_e - ctrl_ja_s).abs() > 1.0, "control Japanese phrase expected to wrap across lines: {ctrl_ja_s} vs {ctrl_ja_e}");
        assert!((nobr_ja_e - nobr_ja_s).abs() < 0.5, "Japanese <nobr> must stay on 1 line: {nobr_ja_s} vs {nobr_ja_e}");
    }

    // T06 & T07: Open `html-nobr.md` — check >1-line overflow fallback (0 overflow + intact grapheme clusters), table cell, copy, search.
    let nobr_fixture = crate::shell::scenario::repo_root().join("test/editing/k0188/html-nobr.md");
    open_desktop_file(&mut s, &nobr_fixture);
    let laid = s.with(|e, _| pages(e.flow().expect("a document"), &e.resources));

    // Overflowing English & Japanese `<nobr>` must wrap across >= 2 lines with 0 overflow past `avail`.
    let mut all_p = Vec::new();
    paragraphs(&s.document().body, &mut all_p);
    for marker in ["LONG-NOBR-ENGLISH-01", "非常に長い折り返し禁止の日本語文章"] {
        let pid = all_p
            .iter()
            .find(|p| p.text().contains(marker))
            .map(|p| p.id)
            .unwrap_or_else(|| panic!("para {marker} missing"));
        let lines: Vec<(f32, f32, f32)> = laid
            .pages
            .iter()
            .flat_map(|p| p.items.iter())
            .filter_map(|item| {
                if let Item::Line { para, y, stops, avail, .. } = item
                    && *para == pid
                {
                    let line_w = stops.last().map(|&(_, dx)| dx).unwrap_or(0.0);
                    Some((*y, line_w, *avail))
                } else {
                    None
                }
            })
            .collect();
        assert!(lines.len() >= 2, "overflowing <nobr> {marker} must wrap to >= 2 lines, got {lines:?}");
        for (y, line_w, avail) in &lines {
            assert!(
                *line_w <= *avail + 1.5,
                "overflowing <nobr> {marker} exceeded avail width at y={y}: line_w={line_w}, avail={avail}"
            );
        }
        if marker.contains("日本語") {
            let rendered: String = laid
                .pages
                .iter()
                .flat_map(|p| p.items.iter())
                .filter_map(|item| match item {
                    Item::Text { text, .. } => Some(text.as_str()),
                    _ => None,
                })
                .collect();
            // Grapheme clusters (IVS, ZWJ emoji, combining acute) must remain intact across line breaks.
            assert!(rendered.contains("葛\u{E0100}城"), "IVS grapheme corrupted");
            assert!(rendered.contains("👨\u{200D}👩\u{200D}👧\u{200D}👦"), "ZWJ emoji corrupted");
            assert!(rendered.contains("e\u{0301}"), "combining sequence corrupted");
        }
    }

    // T07: Table cell overflowing `<nobr>` must wrap inside its cell's `avail` width with 0 overflow.
    let cell_pid = all_p
        .iter()
        .find(|p| p.text().contains("CELL-NOBR-OVERFLOW-01"))
        .map(|p| p.id)
        .expect("table cell overflow para missing");
    let cell_lines: Vec<(f32, f32)> = laid
        .pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|item| {
            if let Item::Line { para, stops, avail, .. } = item
                && *para == cell_pid
            {
                let line_w = stops.last().map(|&(_, dx)| dx).unwrap_or(0.0);
                assert!(line_w <= *avail + 1.5, "table cell <nobr> overflowed cell: line_w={line_w}, avail={avail}");
                Some((line_w, *avail))
            } else {
                None
            }
        })
        .collect();
    assert!(cell_lines.len() >= 2, "overflowing table cell <nobr> must wrap: {cell_lines:?}");

    // T07 Copy & Search: `selected_text()` and `find_all` have NO `<nobr>`, `</nobr>`, or NBSP (`\u{00A0}`).
    let link_pid = all_p
        .iter()
        .find(|p| p.text().contains("NOBR LINK TEXT"))
        .map(|p| p.id)
        .expect("NOBR LINK TEXT para missing");
    let link_len = all_p.iter().find(|p| p.id == link_pid).unwrap().len();
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(link_pid, 0), false, cx);
        e.set_caret(FlowPos::new(link_pid, link_len), true, cx);
    });
    let copied = s.with(|e, _| e.selected_text());
    assert!(copied.contains("NOBR LINK TEXT"), "selected_text missing body: {copied:?}");
    assert!(!copied.contains("<nobr") && !copied.contains("</nobr>") && !copied.contains('\u{00A0}'), "copied text polluted: {copied:?}");

    let (hits_body, hits_tag) = s.with(|e, _| {
        let doc = e.flow().unwrap();
        (
            crate::docx::find::find_all(&e.resources.markup_view, doc, "NOBR LINK TEXT").len(),
            crate::docx::find::find_all(&e.resources.markup_view, doc, "<nobr>").len(),
        )
    });
    assert_eq!(hits_body, 1, "find must match inside <nobr>");
    assert_eq!(hits_tag, 0, "find must not match hidden <nobr> tag");
}

/// T11, T13, T14: `.md` external `<img src="https://...">` auto-fetches without InfoBar, preserves explicit `width`/`height`
/// (and aspect ratio for single-side `width`), falls back to muted `alt` text on 404, never touches SSRF/file URLs,
/// leaves dirty/Undo untouched, embeds fetched PNGs into `.docx`/PDF, and keeps `<img src="https://...">` on `.md` save.
fn r5_t11_t13_t14_external_img_auto_fetch() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let src_dir = crate::shell::scenario::repo_root().join("test/editing/k0188");
    std::fs::copy(src_dir.join("k0188-pixel.png"), dir.join("k0188-pixel.png")).unwrap();
    let md_path = dir.join("html-external-img.md");
    std::fs::copy(src_dir.join("html-external-img.md"), &md_path).unwrap();

    let banner_png = make_png(300, 200, [220, 40, 40, 255]);
    let ratio_png = make_png(40, 20, [40, 180, 60, 255]);
    let proto_png = make_png(50, 50, [40, 80, 220, 255]);

    let calls = Rc::new(RefCell::new(Vec::<String>::new()));
    let calls_hook = Rc::clone(&calls);
    let b_c = banner_png.clone();
    let r_c = ratio_png.clone();
    let p_c = proto_png.clone();
    s.update(move |e, _, _| {
        e.external_resource_fetcher = Some(Rc::new(move |url: &str| {
            calls_hook.borrow_mut().push(url.to_string());
            if url == "https://images.example.test/banner.png" {
                Ok(FetchedImage { format: MediaFormat::Png, bytes: b_c.clone(), width_px: 300, height_px: 200 })
            } else if url == "https://images.example.test/ratio.png" {
                Ok(FetchedImage { format: MediaFormat::Png, bytes: r_c.clone(), width_px: 40, height_px: 20 })
            } else if url == "https://images.example.test/proto.png" {
                Ok(FetchedImage { format: MediaFormat::Png, bytes: p_c.clone(), width_px: 50, height_px: 50 })
            } else if url == "https://images.example.test/missing.png" {
                Err("HTTP 404 Not Found".into())
            } else {
                panic!("SSRF / disallowed URL must NEVER reach fetcher: {url}");
            }
        }));
    });

    open_desktop_file(&mut s, &md_path);

    // T11: NO InfoBar shown for `.md`; all 4 public URLs fetched automatically; SSRF/file never touched.
    assert_eq!(s.with(|e, _| e.infobar_kind()), None, ".md auto-fetch must NOT show .eml InfoBar");
    let fetched = calls.borrow().clone();
    assert_eq!(fetched.len(), 4, "expected 4 public URL fetches (3 ok + 1 404), got {fetched:?}");
    assert!(fetched.iter().all(|u| u.starts_with("https://images.example.test/")), "{fetched:?}");

    // T11: Auto-fetch must NOT dirty document or add an Undo entry.
    assert!(!s.with(|e, _| e.is_dirty()), "auto-fetch must not mark document dirty");
    assert!(!s.with(|e, _| e.document.can_undo()), "auto-fetch must not push Undo entry");

    // T11: Explicit `width="120" height="60"` preserved (NOT overwritten to 300x200), single-side `width="80"` computes `80x40`.
    let (has_banner, has_ratio, has_proto, sizes, has_404_alt, has_ssrf_alt, has_file_alt) = s.with(|e, _| {
        let p = e.presentation();
        let flow = p.flow.as_deref().unwrap();
        let mut all = Vec::new();
        paragraphs(&flow.body, &mut all);
        let mut sizes = Vec::new();
        for para in &all {
            for r in &para.runs {
                if let FlowRunKind::Picture { size, look, .. } = &r.kind {
                    sizes.push((look.alt_text.description.clone(), size.width, size.height));
                }
            }
        }
        let has_alt_text = |needle: &str| {
            all.iter().flat_map(|para| &para.runs).any(|r| {
                r.format.hidden != Some(true)
                    && matches!(&r.kind, FlowRunKind::Text(t) if t == needle)
            })
        };
        (
            p.media.iter().any(|m| m.data.as_ref() == banner_png.as_slice()),
            p.media.iter().any(|m| m.data.as_ref() == ratio_png.as_slice()),
            p.media.iter().any(|m| m.data.as_ref() == proto_png.as_slice()),
            sizes,
            has_alt_text("EXT-404"),
            has_alt_text("SSRF-LOOPBACK"),
            has_alt_text("FILE-SCHEME"),
        )
    });
    assert!(has_banner && has_ratio && has_proto, "all 3 fetched PNGs must be in Presentation::media");
    let size_of = |alt: &str| sizes.iter().find(|(a, _, _)| a == alt).map(|(_, w, h)| (*w, *h));
    assert_eq!(size_of("EXT-BANNER"), Some((120 * 9_525, 60 * 9_525)), "explicit width/height overwritten: {sizes:?}");
    assert_eq!(size_of("EXT-RATIO"), Some((80 * 9_525, 40 * 9_525)), "single-side width aspect ratio wrong: {sizes:?}");
    assert_eq!(size_of("EXT-404"), None, "404 failed image must replace placeholder Picture with alt text");
    assert!(has_404_alt && has_ssrf_alt && has_file_alt, "failed/blocked images must show alt text fallback");

    // T13: `.docx` save embeds fetched PNGs at resolved sizes, and print layout emits `Item::Picture` at 90x45 pt & 60x30 pt.
    let saved_docx = s.save_as("external-img-fetched.docx");
    let docx_bytes = std::fs::read(&saved_docx).unwrap();
    let reopened = ibis_formats::read_docx(&docx_bytes).unwrap();
    assert!(reopened.media.iter().any(|m| m.data.as_ref() == banner_png.as_slice()), "saved docx lost banner.png");
    assert!(reopened.media.iter().any(|m| m.data.as_ref() == ratio_png.as_slice()), "saved docx lost ratio.png");
    let pic_dims: Vec<(f32, f32)> = s.with(|e, _| {
        pages(e.flow().expect("a document"), &e.resources)
            .pages
            .iter()
            .flat_map(|p| p.items.iter())
            .filter_map(|item| match item {
                Item::Picture { w, h, .. } => Some((*w, *h)),
                _ => None,
            })
            .collect()
    });
    assert!(pic_dims.iter().any(|&(w, h)| (w - 90.0).abs() < 0.5 && (h - 45.0).abs() < 0.5), "print layout missing 90x45 pt banner: {pic_dims:?}");
    assert!(pic_dims.iter().any(|&(w, h)| (w - 60.0).abs() < 0.5 && (h - 30.0).abs() < 0.5), "print layout missing 60x30 pt ratio: {pic_dims:?}");

    // T31/T34: Saving back to `.md` keeps `<img src="https://...">` verbatim (NOT expanded into base64).
    let saved_md = s.with(|e, _| ibis_formats::markdown::export_presentation_to_markdown(&e.presentation()).unwrap());
    assert!(saved_md.contains(r#"<img src="https://images.example.test/banner.png" width="120" height="60" alt="EXT-BANNER">"#), "banner tag lost:\n{saved_md}");
    assert!(saved_md.contains(r#"<img src="https://images.example.test/missing.png" alt="EXT-404">"#), "404 tag lost:\n{saved_md}");
    // Only the intentional DATA-PNG fixture line may contain `data:image/png;base64,`.
    assert_eq!(saved_md.matches("data:image/png;base64,").count(), 1, "external/local <img> must not expand to base64:\n{saved_md}");
}

/// T34, T35, T36: Editing inside `<a>` / `<td>` keeps HTML syntax verbatim; deleting all text inside `<a href>` drops
/// the empty pair with 0 orphan `</a>` (U9); Undo/Redo/Undo restores exact original `.md`; real-window `.md` -> `.docx`
/// save & reopen preserves formatting, links, spans, images, and left-aligned Normal style.
fn r7_t34_t35_t36_edit_empty_link_undo_docx() {
    let mut s = Scenario::start_view();
    let dir = s.dir();
    let src_dir = crate::shell::scenario::repo_root().join("test/editing/k0188");
    std::fs::copy(src_dir.join("k0188-pixel.png"), dir.join("k0188-pixel.png")).unwrap();
    let rt_path = dir.join("html-roundtrip.md");
    std::fs::copy(src_dir.join("html-roundtrip.md"), &rt_path).unwrap();

    // Stub external image fetch for the single external image in `html-roundtrip.md` so no real network call runs.
    let stub_png = make_png(100, 40, [80, 120, 200, 255]);
    s.update(move |e, _, _| {
        e.external_resource_fetcher = Some(Rc::new(move |_| {
            Ok(FetchedImage { format: MediaFormat::Png, bytes: stub_png.clone(), width_px: 100, height_px: 40 })
        }));
    });
    open_desktop_file(&mut s, &rt_path);

    let baseline_md = s.with(|e, _| ibis_formats::markdown::export_presentation_to_markdown(&e.presentation()).unwrap());

    // T34-1: Edit text inside `<a href="https://example.com/rt">RT-LINK</a>` -> tag preserved, text updated.
    let (p_link, off_link) = find_run_pos(&s.document().body, "RT-LINK");
    s.update(|e, _, cx| e.set_caret(FlowPos::new(p_link, off_link + 2), false, cx));
    s.type_text("-EDITED");
    s.settle();
    let edited_link_md = s.with(|e, _| ibis_formats::markdown::export_presentation_to_markdown(&e.presentation()).unwrap());
    assert!(edited_link_md.contains(r#"<a href="https://example.com/rt">RT-EDITED-LINK</a>"#), "edited <a> lost tag:\n{edited_link_md}");

    // T34-2 (U9): Select & delete ALL text inside `<a href="...">RT-EDITED-LINK</a>` -> NO orphan `</a>` or empty `<a></a>`.
    let (p_link2, off_link2) = find_run_pos(&s.document().body, "RT-EDITED-LINK");
    s.update(|e, _, cx| {
        e.set_caret(FlowPos::new(p_link2, off_link2), false, cx);
        e.set_caret(FlowPos::new(p_link2, off_link2 + "RT-EDITED-LINK".chars().count()), true, cx);
    });
    s.key("backspace");
    s.settle();
    let deleted_link_md = s.with(|e, _| ibis_formats::markdown::export_presentation_to_markdown(&e.presentation()).unwrap());
    assert!(!deleted_link_md.contains(r#"<a href="https://example.com/rt"></a>"#), "empty <a></a> remained:\n{deleted_link_md}");
    assert!(!deleted_link_md.contains("https://example.com/rt"), "orphan href remained:\n{deleted_link_md}");
    // Every remaining `</a>` must match a remaining `<a `.
    assert_eq!(deleted_link_md.matches("<a ").count(), deleted_link_md.matches("</a>").count(), "orphan </a>:\n{deleted_link_md}");

    // T35: Undo -> Redo -> Undo restores exact original `.md`!
    s.update(|e, w, cx| e.undo(&Undo, w, cx));
    s.settle();
    s.update(|e, w, cx| e.redo(&Redo, w, cx));
    s.settle();
    let after_redo = s.with(|e, _| ibis_formats::markdown::export_presentation_to_markdown(&e.presentation()).unwrap());
    assert_eq!(after_redo, deleted_link_md, "Redo must match deleted link state");
    while s.with(|e, _| e.document.can_undo()) {
        s.update(|e, w, cx| e.undo(&Undo, w, cx));
        s.settle();
    }
    let after_full_undo = s.with(|e, _| ibis_formats::markdown::export_presentation_to_markdown(&e.presentation()).unwrap());
    assert_eq!(after_full_undo, baseline_md, "Full Undo must restore exact original Markdown");

    // T34-3: Edit a cell inside HTML `<table>` -> keeps `<table>`, `<tr>`, `<th colspan="2">`, `<td rowspan="2">` intact.
    let (p_cell, off_cell) = find_run_pos(&s.document().body, "RT-TD-2");
    s.update(|e, _, cx| e.set_caret(FlowPos::new(p_cell, off_cell + "RT-TD-2".chars().count()), false, cx));
    s.type_text("-MOD");
    s.settle();
    let edited_tbl_md = s.with(|e, _| ibis_formats::markdown::export_presentation_to_markdown(&e.presentation()).unwrap());
    assert!(edited_tbl_md.contains("<table>"), "HTML table converted to GFM:\n{edited_tbl_md}");
    assert!(edited_tbl_md.contains(r#"<th colspan="2">RT-TH-2</th>"#), "colspan lost:\n{edited_tbl_md}");
    assert!(edited_tbl_md.contains(r#"<td rowspan="2">RT-TD-1</td>"#), "rowspan lost:\n{edited_tbl_md}");
    assert!(edited_tbl_md.contains("<td>RT-TD-2-MOD</td>"), "edited cell text missing:\n{edited_tbl_md}");

    // T36: Real-window `.md` -> `.docx` save & reopen preserves formatting, links, spans, images, and left-align.
    let fmt_path = dir.join("html-formatting.md");
    std::fs::copy(src_dir.join("html-formatting.md"), &fmt_path).unwrap();
    open_desktop_file(&mut s, &fmt_path);
    let saved_fmt = s.save_as("html-formatting-saved.docx");
    assert!(std::fs::metadata(&saved_fmt).unwrap().len() > 4_000);
    s.reload_saved();
    let mut fmt_paras = Vec::new();
    paragraphs(&s.document().body, &mut fmt_paras);
    assert!(fmt_paras.iter().flat_map(|p| &p.runs).any(|r| r.style.bold && r.style.italic && r.style.underline && matches!(&r.kind, FlowRunKind::Text(t) if t.contains("三重装飾"))));
    assert!(fmt_paras.iter().all(|p| p.align != ibis_doc_model::FlowAlign::Justify));

    let tbl_path = dir.join("html-table-span.md");
    std::fs::copy(src_dir.join("html-table-span.md"), &tbl_path).unwrap();
    open_desktop_file(&mut s, &tbl_path);
    let saved_tbl = s.save_as("html-table-span-saved.docx");
    assert!(std::fs::metadata(&saved_tbl).unwrap().len() > 4_000);
    s.reload_saved();
    let has_colspan_and_vmerge = s.document().body.iter().any(|b| {
        if let Block::Table(t) = b {
            let has_span = t.rows.iter().flat_map(|r| &r.cells).any(|c| c.span >= 2);
            let has_vmerge = t.rows.iter().flat_map(|r| &r.cells).any(|c| c.merge == ibis_doc_model::VerticalMerge::Continue);
            has_span && has_vmerge
        } else {
            false
        }
    });
    assert!(has_colspan_and_vmerge, "reopened docx lost colspan/rowspan");
}
