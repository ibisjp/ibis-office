// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #468: Word's 「ダブルクリックすると、空白スペースが表示されなくなります」 (hide the white space between pages in Print Layout).
//! Independent test design: `tasks/doc/test-design/issue-468.md` (T01–T16 + W6 T17 / W7 T18). All tests run in `all()`.
//!
//! What a test looks at is what the screen paints (the document's own words, found among the painted runs) and what the mouse
//! shows (the cursor the window asks for), not the editor's fields: the white space is hidden when the header and the footer are not
//! painted and a page's first line follows the one above it by the body's height only.

use gpui_kit::{CursorStyle, WindowAppearance};
use ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

use crate::ext::*;
use crate::scenarios::DocSteps as _;
use crate::shell::i18n::{self, Language};
use crate::shell::scenario::Scenario;
use crate::shell::scenario::ui_text_probe::PaintedRun;
use ibis_doc_model::Block;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue468_t01_double_click_between_pages_hides_the_margins_and_headers", t01_double_click_between_pages_hides),
        ("docx::issue468_t02_double_click_on_the_line_shows_the_white_space_again", t02_double_click_on_the_line_shows_again),
        ("docx::issue468_t03_a_single_click_on_the_gap_changes_nothing", t03_single_click_changes_nothing),
        ("docx::issue468_t04_double_click_above_the_first_page_hides", t04_double_click_above_the_first_page),
        ("docx::issue468_t05_the_view_menu_does_the_same_and_follows_the_double_click", t05_menu_does_the_same),
        ("docx::issue468_t06_the_tooltip_says_what_a_double_click_does_japanese", t06_tooltip_japanese),
        ("docx::issue468_t07_the_tooltip_says_what_a_double_click_does_english", t07_tooltip_english),
        ("docx::issue468_t08_the_cursor_over_the_gap_and_the_line_is_not_the_text_cursor", t08_cursor),
        ("docx::issue468_t09_hiding_does_not_change_the_document", t09_document_unchanged),
        ("docx::issue468_t10_a_click_on_the_text_while_hidden_puts_the_caret_there", t10_click_text_while_hidden),
        ("docx::issue468_t11_going_to_a_page_while_hidden_shows_that_page", t11_go_to_page_while_hidden),
        ("docx::issue468_t12_web_layout_and_draft_have_no_white_space_switch", t12_other_layouts),
        ("docx::issue468_t13_pdf_while_hidden_has_the_whole_pages", t13_pdf_whole_pages),
        ("docx::issue468_t14_a_one_page_document", t14_one_page_document),
        ("docx::issue468_t15_a_document_saved_with_the_white_space_hidden_opens_hidden", t15_opens_hidden),
        ("docx::issue468_t16_pairs_of_entry_zoom_language_and_theme", t16_pairs),
        ("docx::issue468_t17_tall_header_beyond_top_margin_is_hidden_completely", t17_tall_header_w6),
        ("docx::issue468_t18_per_section_margins_trim_each_page_independently", t18_per_section_margins_w7),
    ]
}

/// The page (US Letter) and its margins, in points: the body is 792 − 72 − 72 = 648 pt high.
const PAGE_H: f32 = 792.0;
const BODY_H: f32 = 648.0;
/// The characters of the fixture's words (for the painted-run decoder).
const CANDIDATES: &str = "TOPABCLINEHDRQFTR0123456789Z";
const HIDE_JA: &str = "ダブルクリックすると、空白スペースが表示されなくなります";
const SHOW_JA: &str = "ダブルクリックすると、空白スペースが表示されます";
const HIDE_EN: &str = "Double-click to hide white space";
const SHOW_EN: &str = "Double-click to show white space";

fn paragraph(text: &str, page_break_before: bool) -> String {
    let brk = if page_break_before { r#"<w:r><w:br w:type="page"/></w:r>"# } else { "" };
    format!(r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="360" w:lineRule="exact"/></w:pPr>{brk}<w:r><w:t>{text}</w:t></w:r></w:p>"#)
}

/// `pages` pages (TOPA, TOPB, TOPC… first lines, five lines each), a header HDRQ and a footer FTRQ; with `hidden`, settings.xml has
/// `w:doNotDisplayPageBoundaries` (ECMA-376 Part 1, 17.15.1.39).
fn fixture(name: &str, pages: usize, hidden: bool) -> String {
    let mut body = String::new();
    for p in 0..pages {
        let letter = (b'A' + p as u8) as char;
        body.push_str(&paragraph(&format!("TOP{letter}"), p > 0));
        for n in 1..=5 {
            body.push_str(&paragraph(&format!("LINE{letter}{n}"), false));
        }
    }
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {ns}><w:body>{body}<w:sectPr><w:headerReference w:type="default" r:id="rIdH1"/><w:footerReference w:type="default" r:id="rIdF1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let header = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr {ns}><w:p><w:r><w:t>HDRQ</w:t></w:r></w:p></w:hdr>"#);
    let footer = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:ftr {ns}><w:p><w:r><w:t>FTRQ</w:t></w:r></w:p></w:ftr>"#);
    let settings = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings {ns}>{}<w:defaultTabStop w:val="720"/></w:settings>"#,
        if hidden { "<w:doNotDisplayPageBoundaries/>" } else { "" }
    );
    let types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>"#;
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdH1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/><Relationship Id="rIdF1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/><Relationship Id="rIdS1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#;
    let mut zip = ZipWriter::new();
    for (part, text) in [
        ("[Content_Types].xml", types.to_string()),
        ("_rels/.rels", root_rels.to_string()),
        ("word/_rels/document.xml.rels", doc_rels.to_string()),
        ("word/document.xml", document),
        ("word/header1.xml", header),
        ("word/footer1.xml", footer),
        ("word/settings.xml", settings),
    ] {
        zip.add(part, EntryMeta::default(), text.as_bytes()).unwrap();
    }
    let dir = crate::shell::scenario::repo_root().join("target/scenario-fixtures/issue468");
    std::fs::create_dir_all(&dir).expect("fixture dir");
    let path = dir.join(format!("{name}.docx"));
    crate::shell::scenario::write_input(&path, zip.finish().unwrap()).expect("write fixture");
    path.to_string_lossy().into_owned()
}

/// The fixture opened in a tall window at `zoom`, scrolled to its first page, in Japanese.
fn open(name: &str, pages: usize, zoom: f32) -> Scenario {
    let mut s = Scenario::open(&fixture(name, pages, false));
    i18n::show(Language::Japanese);
    s.size(1200., 1700.);
    s.update(|e, w, cx| e.set_zoom(Some(zoom), w, cx));
    s.page(1);
    s.settle();
    s
}

/// Points to pixels at the current zoom (the page's scale).
fn k(s: &mut Scenario) -> f32 {
    s.with(|e, _| e.page_origin(0)).expect("page 1 is placed").1
}

fn painted(s: &mut Scenario) -> Vec<PaintedRun> {
    s.settle();
    s.ui_painted_runs(CANDIDATES).into_iter().filter(|r| !r.hidden && !r.covered).collect()
}

/// The painted run of the word `token` (the topmost if more).
fn word(s: &mut Scenario, token: &str) -> Option<PaintedRun> {
    painted(s).into_iter().filter(|r| r.text.contains(token)).min_by(|a, b| a.top.total_cmp(&b.top))
}

fn word_at(s: &mut Scenario, token: &str) -> PaintedRun {
    word(s, token).unwrap_or_else(|| panic!("{token} is not painted"))
}

/// Whether a header or a footer is painted.
fn headers_painted(s: &mut Scenario) -> bool {
    painted(s).iter().any(|r| r.text.contains("HDRQ") || r.text.contains("FTRQ"))
}

/// From the first line of page `upper` to the first line of the next page, on the screen.
fn pitch(s: &mut Scenario, upper: &str, lower: &str) -> f32 {
    word_at(s, lower).top - word_at(s, upper).top
}

/// The cursor the window asks for at (x, y).
fn cursor_at(s: &mut Scenario, at: (f32, f32)) -> CursorStyle {
    s.hover(at);
    s.update(|_, w, _| w.requested_cursor_style())
}

fn is_white_space_cursor(c: CursorStyle) -> bool {
    matches!(c, CursorStyle::ResizeUpDown | CursorStyle::ResizeRow | CursorStyle::ResizeUp | CursorStyle::ResizeDown)
}

/// Going up from the top of the word `token`, the first point (within `reach` px) where the mouse shows the white space's cursor:
/// the gap between pages (shown) or the line between them (hidden).
fn switch_above(s: &mut Scenario, token: &str, reach: f32) -> Option<(f32, f32)> {
    let w = word_at(s, token);
    let x = w.left + 40.0;
    (1..reach as i32).map(|dy| (x, w.top - dy as f32)).find(|&at| is_white_space_cursor(cursor_at(s, at)))
}

fn switch_between(s: &mut Scenario, lower: &str) -> (f32, f32) {
    let reach = (PAGE_H - BODY_H) * k(s) + 60.0;
    switch_above(s, lower, reach).unwrap_or_else(|| panic!("no place above {lower} shows the white space's cursor"))
}

/// The white space is hidden as Word hides it: no header nor footer, and each page's first line follows the one above by the body's
/// height and a thin line (`0..=8` px).
fn assert_hidden(s: &mut Scenario, what: &str) {
    let k = k(s);
    assert!(!headers_painted(s), "{what}: a header or a footer is still painted");
    let p = pitch(s, "TOPA", "TOPB");
    let extra = p - BODY_H * k;
    assert!((-1.0..=8.0).contains(&extra), "{what}: page 2's first line is {p:.1} px below page 1's (the body is {:.1} px; {extra:.1} px more)", BODY_H * k);
}

fn assert_shown(s: &mut Scenario, what: &str) {
    let k = k(s);
    assert!(headers_painted(s), "{what}: no header nor footer is painted");
    let p = pitch(s, "TOPA", "TOPB");
    assert!(p > PAGE_H * k, "{what}: page 2's first line is {p:.1} px below page 1's, less than a whole page ({:.1} px)", PAGE_H * k);
}

fn tooltip_text(s: &mut Scenario, at: (f32, f32), text: &str) -> bool {
    s.hover((at.0 + 1.0, at.1));
    s.hover(at);
    for _ in 0..20 {
        s.advance_ms(50);
    }
    s.settle();
    s.update(|_, w, _| w.tooltip_shown()) && s.ui_painted_runs(text).iter().any(|r| !r.hidden && r.text.contains(text))
}

/// T01 (R01, R02, R08): a double-click on the gap between page 1 and page 2 hides the top and bottom margins with the header and the
/// footer, on every page (the boundary between page 2 and page 3 too).
fn t01_double_click_between_pages_hides() {
    let mut s = open("t01", 3, 0.5);
    assert_shown(&mut s, "before");
    let gap = switch_between(&mut s, "TOPB");
    s.double_click(gap);
    assert_hidden(&mut s, "after the double-click");
    s.page(2);
    let k = k(&mut s);
    let p = pitch(&mut s, "TOPB", "TOPC");
    assert!((p - BODY_H * k) <= 8.0 && (p - BODY_H * k) >= -1.0, "page 3 follows page 2 by {p:.1} px, not the body's height {:.1}", BODY_H * k);
}

/// T02 (R03): hidden, a double-click on the line between the pages shows the white space again, as it was.
fn t02_double_click_on_the_line_shows_again() {
    let mut s = open("t02", 3, 0.5);
    let before = pitch(&mut s, "TOPA", "TOPB");
    let gap = switch_between(&mut s, "TOPB");
    s.double_click(gap);
    assert_hidden(&mut s, "hidden");
    let line = switch_between(&mut s, "TOPB");
    s.double_click(line);
    assert_shown(&mut s, "after the second double-click");
    let after = pitch(&mut s, "TOPA", "TOPB");
    assert!((after - before).abs() < 0.5, "the pages are {after:.1} px apart again, not {before:.1}");
}

/// T03 (R04): a single click on the gap neither hides nor shows the white space, and changes nothing in the document.
fn t03_single_click_changes_nothing() {
    let mut s = open("t03", 3, 0.5);
    let doc = s.document();
    let before = pitch(&mut s, "TOPA", "TOPB");
    let gap = switch_between(&mut s, "TOPB");
    s.click(gap);
    s.advance_ms(600);
    s.settle();
    assert_shown(&mut s, "after one click");
    assert!((pitch(&mut s, "TOPA", "TOPB") - before).abs() < 0.5);
    assert_eq!(s.document(), doc, "a click on the gap changed the document");
    // The hidden state likewise: one click on the line keeps it hidden.
    s.double_click(gap);
    assert_hidden(&mut s, "hidden");
    let line = switch_between(&mut s, "TOPB");
    s.click(line);
    s.advance_ms(600);
    assert_hidden(&mut s, "after one click on the line");
}

/// T04 (R05): the gap above the first page is a place to double-click too.
fn t04_double_click_above_the_first_page() {
    let mut s = open("t04", 3, 0.5);
    let reach = (PAGE_H - BODY_H) * k(&mut s) + 60.0;
    let top = switch_above(&mut s, "TOPA", reach).expect("no place above page 1 shows the white space's cursor");
    s.double_click(top);
    assert_hidden(&mut s, "after a double-click above page 1");
}

/// T05 (R06): 表示 > 余白（docx.white-space）hides the white space the same way, and its check follows the double-click.
fn t05_menu_does_the_same() {
    let mut s = open("t05", 3, 0.5);
    assert_eq!(s.menu_state("docx.white-space"), Some((true, true)));
    s.menu("docx.white-space");
    assert_hidden(&mut s, "by the menu");
    let by_menu = pitch(&mut s, "TOPA", "TOPB");
    s.menu("docx.white-space");
    assert_shown(&mut s, "by the menu again");
    let gap = switch_between(&mut s, "TOPB");
    s.double_click(gap);
    assert_hidden(&mut s, "by the double-click");
    assert!((pitch(&mut s, "TOPA", "TOPB") - by_menu).abs() < 0.5, "the double-click and the menu hide it differently");
    assert_eq!(s.menu_state("docx.white-space"), Some((true, false)), "the menu's check does not follow the double-click");
}

/// T06 (R07): the tooltip over the gap is Word's 「ダブルクリックすると、空白スペースが表示されなくなります」; over the line, 「…表示されます」.
fn t06_tooltip_japanese() {
    let mut s = open("t06", 3, 0.5);
    let gap = switch_between(&mut s, "TOPB");
    assert!(tooltip_text(&mut s, gap, HIDE_JA), "no tooltip {HIDE_JA:?} over the gap");
    s.double_click(gap);
    let line = switch_between(&mut s, "TOPB");
    assert!(tooltip_text(&mut s, line, SHOW_JA), "no tooltip {SHOW_JA:?} over the line");
}

/// T07 (R07): the same in English.
fn t07_tooltip_english() {
    let mut s = open("t07", 3, 0.5);
    i18n::show(Language::English);
    s.settle();
    let gap = switch_between(&mut s, "TOPB");
    assert!(tooltip_text(&mut s, gap, HIDE_EN), "no tooltip {HIDE_EN:?} over the gap");
    s.double_click(gap);
    let line = switch_between(&mut s, "TOPB");
    assert!(tooltip_text(&mut s, line, SHOW_EN), "no tooltip {SHOW_EN:?} over the line");
    i18n::show(Language::Japanese);
}

/// T08 (R07): over the body's words the cursor is the text's; over the gap and over the line it is the white space's (found by T01's
/// search), and it is found within the gap: not inside page 2's top margin.
fn t08_cursor() {
    let mut s = open("t08", 3, 0.5);
    let w = word_at(&mut s, "TOPB");
    assert_eq!(cursor_at(&mut s, (w.left + 2.0, (w.top + w.bottom) / 2.0)), CursorStyle::IBeam, "over the words");
    let gap = switch_between(&mut s, "TOPB");
    let k = k(&mut s);
    assert!(w.top - gap.1 > (PAGE_H - BODY_H) / 2.0 * k - 2.0, "the white space's cursor is inside page 2's top margin ({:.1} px above its first line)", w.top - gap.1);
    s.double_click(gap);
    switch_between(&mut s, "TOPB");
}

/// T09 (R08): hiding and showing the white space is a view: the document, its pages and its undo stay as they were, and it is not dirty.
fn t09_document_unchanged() {
    let mut s = open("t09", 3, 0.5);
    let doc = s.document();
    let pages = s.with(|e, _| e.page_sizes().len());
    let gap = switch_between(&mut s, "TOPB");
    s.double_click(gap);
    assert_hidden(&mut s, "hidden");
    assert_eq!(s.document(), doc);
    assert_eq!(s.with(|e, _| e.page_sizes().len()), pages, "the number of pages changed");
    assert!(!s.with(|e, _| e.is_dirty()), "hiding the white space made the document dirty");
    s.key("secondary-z");
    assert_hidden(&mut s, "after undo (undo is for the document, not the view)");
    assert_eq!(s.document(), doc);
}

/// T10 (R09): hidden, a click on a page's words puts the caret in that paragraph, and typing goes there.
fn t10_click_text_while_hidden() {
    let mut s = open("t10", 3, 0.5);
    let gap = switch_between(&mut s, "TOPB");
    s.double_click(gap);
    assert_hidden(&mut s, "hidden");
    let w = word_at(&mut s, "TOPB");
    s.click((w.right + 2.0, (w.top + w.bottom) / 2.0));
    s.type_text("Z");
    let texts: Vec<String> = s.document().body.iter().filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None }).collect();
    assert!(texts.iter().any(|t| t.trim_start_matches('\u{c}') == "TOPBZ"), "the click did not put the caret after TOPB: {texts:?}");
    s.key("secondary-z");
}

/// T11 (R09): hidden, going to page 3 shows page 3's first line in the window.
fn t11_go_to_page_while_hidden() {
    let mut s = open("t11", 3, 1.0);
    s.menu("docx.white-space");
    s.page(3);
    let c = word_at(&mut s, "TOPC");
    assert!(c.top >= 0.0 && c.bottom <= 1700.0, "page 3's first line is not in the window ({:.0}..{:.0})", c.top, c.bottom);
    assert!(!headers_painted(&mut s), "page 3 has its header painted");
}

/// T12 (R10): in Web Layout and Draft there are no pages to hide: no place shows the white space's cursor, and the menu item is off.
fn t12_other_layouts() {
    for (menu, what) in [("docx.view.web-layout", "Web Layout"), ("docx.view.draft", "Draft")] {
        let mut s = open(&format!("t12-{}", what.replace(' ', "-")), 3, 0.5);
        s.menu(menu);
        s.settle();
        assert!(switch_above(&mut s, "TOPB", 200.0).is_none(), "{what}: a place above TOPB shows the white space's cursor");
        assert_eq!(s.menu_state("docx.white-space").map(|m| m.0), Some(false), "{what}: the white space's menu item is enabled");
        s.menu("docx.print-layout");
        assert_shown(&mut s, &format!("{what} then Print Layout"));
    }
}

/// T13 (R11): a PDF made while the white space is hidden has the whole pages (three pages of 612 × 792 pt).
fn t13_pdf_whole_pages() {
    let mut s = open("t13", 3, 0.5);
    s.menu("docx.white-space");
    assert_hidden(&mut s, "hidden");
    let out = crate::shell::scenario::repo_root().join("target/scenario-input/issue468-t13.pdf");
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let job = s.with(|e, _| e.write_pdf(out.clone())).expect("write_pdf job");
    job().expect("finish pdf");
    let pdf = String::from_utf8_lossy(&std::fs::read(&out).expect("read pdf")).into_owned();
    let _ = std::fs::remove_file(&out);
    assert!(pdf.contains("/Count 3"), "the PDF does not have 3 pages");
    assert!(pdf.contains("612 792"), "the PDF's pages are not the whole 612 × 792 pt");
}

/// T14 (R05, edge): a one-page document has no gap between pages; the gap above its page hides and shows it.
fn t14_one_page_document() {
    let mut s = open("t14", 1, 0.5);
    let reach = (PAGE_H - BODY_H) * k(&mut s) + 60.0;
    let top = switch_above(&mut s, "TOPA", reach).expect("no place above the only page shows the white space's cursor");
    s.double_click(top);
    assert!(!headers_painted(&mut s), "the only page still has its header");
    let line = switch_above(&mut s, "TOPA", reach).expect("hidden, no place above the only page shows the white space's cursor");
    s.double_click(line);
    assert!(headers_painted(&mut s), "the header did not come back");
}

/// T15 (R12): a document whose settings say `w:doNotDisplayPageBoundaries` (ECMA-376 17.15.1.39) opens with the white space hidden,
/// and the menu's check is off. (See the design's W1: whether Word writes it when the white space is hidden.)
fn t15_opens_hidden() {
    let mut s = Scenario::open(&fixture("t15", 3, true));
    s.size(1200., 1700.);
    s.update(|e, w, cx| e.set_zoom(Some(0.5), w, cx));
    s.page(1);
    assert_hidden(&mut s, "opened");
    assert_eq!(s.menu_state("docx.white-space"), Some((true, false)));
}

/// T16 (the design's 3): pairs of the way in (between, above, menu) × zoom (50, 100, 200 %) × language × theme: each hides and shows.
fn t16_pairs() {
    let pairs: [(&str, f32, Language, bool); 9] = [
        ("between", 0.5, Language::Japanese, false),
        ("between", 1.0, Language::English, true),
        ("between", 2.0, Language::Japanese, true),
        ("above", 0.5, Language::English, true),
        ("above", 1.0, Language::Japanese, false),
        ("above", 2.0, Language::English, false),
        ("menu", 0.5, Language::Japanese, true),
        ("menu", 1.0, Language::English, false),
        ("menu", 2.0, Language::Japanese, false),
    ];
    for (n, (way, zoom, lang, dark)) in pairs.into_iter().enumerate() {
        let what = format!("pair {n} ({way}, {zoom}, {lang:?}, dark {dark})");
        let mut s = open(&format!("t16-{n}"), 3, zoom);
        i18n::show(lang);
        crate::shell::palette::keep_appearance(|| {
            if dark {
                s.update(|_, w, cx| crate::shell::palette::follow(WindowAppearance::Dark, Some(w), cx));
            }
            s.page(1);
            s.settle();
            let reach = (PAGE_H - BODY_H) * k(&mut s) + 60.0;
            match way {
                "between" => {
                    if word(&mut s, "TOPB").is_none() {
                        s.page(2);
                        s.settle();
                    }
                    let gap = switch_between(&mut s, "TOPB");
                    s.double_click(gap);
                }
                "above" => {
                    let top = switch_above(&mut s, "TOPA", reach).unwrap_or_else(|| panic!("{what}: nothing above page 1"));
                    s.double_click(top);
                }
                _ => s.menu("docx.white-space"),
            }
            assert!(!headers_painted(&mut s), "{what}: the header is still painted");
            if word(&mut s, "TOPB").is_some() && word(&mut s, "TOPA").is_some() {
                assert_hidden(&mut s, &what);
            }
            s.menu("docx.white-space");
            assert!(headers_painted(&mut s), "{what}: the header did not come back");
            if dark {
                s.update(|_, w, cx| crate::shell::palette::follow(WindowAppearance::Light, Some(w), cx));
            }
        });
        i18n::show(Language::Japanese);
    }
}

/// T17 (W6, Word 365 measurement): a tall header (9 lines, taller than the 72 pt top margin) is completely hidden and trimmed,
/// leaving no blank gap above TOPA and trimming the expanded header height from the page pitch.
fn t17_tall_header_w6() {
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let body = format!("{}{}", paragraph("TOPA", false), paragraph("TOPB", true));
    let mut hdr = String::new();
    for i in 1..=9 {
        hdr.push_str(&paragraph(&format!("HDRQ{i}"), false));
    }
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {ns}><w:body>{body}<w:sectPr><w:headerReference w:type="default" r:id="rIdH1"/><w:footerReference w:type="default" r:id="rIdF1"/><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let header = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:hdr {ns}>{hdr}</w:hdr>"#);
    let footer = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:ftr {ns}><w:p><w:r><w:t>FTRQ</w:t></w:r></w:p></w:ftr>"#);
    let settings = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings {ns}><w:defaultTabStop w:val="720"/></w:settings>"#);
    let types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>"#;
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdH1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/><Relationship Id="rIdF1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/><Relationship Id="rIdS1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#;
    let mut zip = ZipWriter::new();
    for (part, text) in [
        ("[Content_Types].xml", types.to_string()),
        ("_rels/.rels", root_rels.to_string()),
        ("word/_rels/document.xml.rels", doc_rels.to_string()),
        ("word/document.xml", document),
        ("word/header1.xml", header),
        ("word/footer1.xml", footer),
        ("word/settings.xml", settings),
    ] {
        zip.add(part, EntryMeta::default(), text.as_bytes()).unwrap();
    }
    let dir = crate::shell::scenario::repo_root().join("target/scenario-fixtures/issue468");
    std::fs::create_dir_all(&dir).expect("fixture dir");
    let path = dir.join("t17-tall-header.docx");
    crate::shell::scenario::write_input(&path, zip.finish().unwrap()).expect("write fixture");
    let mut s = Scenario::open(&path.to_string_lossy());
    s.size(1200., 1700.);
    s.update(|e, w, cx| e.set_zoom(Some(0.5), w, cx));
    s.page(1);
    s.settle();
    assert!(headers_painted(&mut s), "before: tall header should be painted");
    s.menu("docx.white-space");
    assert!(!headers_painted(&mut s), "after: all 9 tall header lines and footer must be hidden");
    let k = k(&mut s);
    let p = pitch(&mut s, "TOPA", "TOPB");
    // 9 lines × 18 pt + 36 pt header top = 198 pt (> 72 pt top margin) + 72 pt bottom margin => body <= 522 pt.
    assert!(
        p < (BODY_H - 80.0) * k,
        "tall header area must be trimmed beyond the nominal 72 pt top margin (pitch={p:.1} px, nominal body={:.1} px)",
        BODY_H * k
    );
}

/// T18 (W7, Word 365 measurement): a multi-section document with different top/bottom margins per section
/// (Sec1: 36/36 pt -> body 720 pt; Sec2: 144/144 pt -> body 504 pt) trims each page by its own section's margins.
fn t18_per_section_margins_w7() {
    let ns = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
    let body = format!(
        r#"<w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="360" w:lineRule="exact"/><w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="720" w:right="1440" w:bottom="720" w:left="1440" w:header="360" w:footer="360" w:gutter="0"/></w:sectPr></w:pPr><w:r><w:t>TOPA</w:t></w:r></w:p>{}{}"#,
        paragraph("TOPB", false),
        paragraph("TOPC", true)
    );
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {ns}><w:body>{body}<w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="2880" w:right="1440" w:bottom="2880" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    let settings = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:settings {ns}><w:defaultTabStop w:val="720"/></w:settings>"#);
    let types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/settings.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml"/></Types>"#;
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdS1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings" Target="settings.xml"/></Relationships>"#;
    let mut zip = ZipWriter::new();
    for (part, text) in [
        ("[Content_Types].xml", types.to_string()),
        ("_rels/.rels", root_rels.to_string()),
        ("word/_rels/document.xml.rels", doc_rels.to_string()),
        ("word/document.xml", document),
        ("word/settings.xml", settings),
    ] {
        zip.add(part, EntryMeta::default(), text.as_bytes()).unwrap();
    }
    let dir = crate::shell::scenario::repo_root().join("target/scenario-fixtures/issue468");
    std::fs::create_dir_all(&dir).expect("fixture dir");
    let path = dir.join("t18-section-margins.docx");
    crate::shell::scenario::write_input(&path, zip.finish().unwrap()).expect("write fixture");
    let mut s = Scenario::open(&path.to_string_lossy());
    s.size(1200., 1700.);
    s.update(|e, w, cx| e.set_zoom(Some(0.5), w, cx));
    s.page(1);
    s.settle();
    s.menu("docx.white-space");
    let k = k(&mut s);
    let p12 = pitch(&mut s, "TOPA", "TOPB");
    let p23 = pitch(&mut s, "TOPB", "TOPC");
    let sec1_body = 792.0 - 36.0 - 36.0;
    let sec2_body = 792.0 - 144.0 - 144.0;
    assert!((-1.0..=8.0).contains(&(p12 - sec1_body * k)), "Sec1 (36/36 pt margins): pitch={p12:.1} px, expected body {:.1} + 0..=8 px", sec1_body * k);
    assert!((-1.0..=8.0).contains(&(p23 - sec2_body * k)), "Sec2 (144/144 pt margins): pitch={p23:.1} px, expected body {:.1} + 0..=8 px", sec2_body * k);
}
