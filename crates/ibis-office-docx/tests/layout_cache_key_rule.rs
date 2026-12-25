// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #388 T14: every setting of the document that the layout reads (`doc.<name>`, not a call) is in the key the laid-out blocks are
//! kept by (`LineSettings`, filled in `line_settings`), or in the table below with the reason it is not: a setting left out of the key keeps
//! the lines of the old setting until the paragraph is edited (#388: the three of 禁則処理).

use std::collections::BTreeSet;

/// What the layout reads of the document that is not a setting of a block's lines, and why.
const NOT_IN_THE_KEY: &[(&str, &str)] = &[
    ("body", "the blocks themselves: the key has the block's id, and the kept block is compared with the block"),
    ("styles", "the key has the styles' address (an edit of the styles makes new ones)"),
    ("page", "the page's size: the key has the width the block is laid out in and the line pitch"),
    ("header", "a header is a document of its own (its own styles and blocks)"),
    ("header_first", "a header is a document of its own"),
    ("header_even", "a header is a document of its own"),
    ("footer", "a footer is a document of its own"),
    ("footer_first", "a footer is a document of its own"),
    ("footer_even", "a footer is a document of its own"),
    ("footnotes", "the notes are documents of their own"),
    ("endnotes", "the notes are documents of their own"),
    ("note_separators", "the separators are drawn by the page, not a block"),
    ("note_separator_blocks", "the separators are laid out with the page, not a block of the document"),
    ("odt_reader_note_paragraphs", "which paragraph of a note the .odt writer leaves out, not a block's lines"),
    ("even_and_odd", "which header a page has, not a block's lines"),
    ("watermark", "drawn behind the page, not a block"),
    ("section_watermarks", "drawn behind the page, not a block"),
    ("genko", "the squares are drawn by the page; the grid that sets the lines is char_grid and char_space in the key"),
    ("page_color", "read by add_genko for the paper-matching fill of inter-line gap strips after pagination (#326), and by mac_page_colour_parts for the headers and footers Word for Mac lays out with a page colour (#400): headers and footers are documents of their own, not a block's lines"),
    ("page_background_hidden", "read only by mac_page_colour_parts (#400) for the headers and footers, which are documents of their own, not a block's lines"),
    ("view_mode", "controls single-page continuous Web Layout pagination and PAGINATIONS cache key (K0261); per-block PIECES already key by layout width"),
    ("shape_groups", "the shapes' groups, drawn by the page"),
    ("inline_group_extents", "immutable per-document <wp:inline><wpg:wgp> extents keyed by first leaf ShapeId (styles Arc distinguishes documents, K0192 Phase H5)"),
    ("font_table", "immutable per-document font table as the file has it (`w:altName` gives a missing typeface's line, `alt_typeface`, K0192); no edit changes it, and the styles' address distinguishes documents"),
    ("floating_group_wrap", "immutable per-document <wp:anchor><wpg:wgp> extents keyed by leaf ShapeId (styles Arc distinguishes documents, K0192)"),
    ("empty_shape_text", "the colour of the text typed into a shape with none, used by the edit only (the shape's text then has it, K0409)"),
    ("properties", "the text of fields (a field's text is the block's, which the key's block holds once it is updated)"),
    ("file_name", "the text of a field"),
    ("update_fields", "whether fields are updated on opening"),
    ("page_number_format", "the text of a page number, laid out by the page"),
    ("comments", "the comments' balloons are drawn in the markup pane beside the page after it is paginated (#400, add_markup_balloons), not a block's lines"),
    ("theme_fonts", "read only for the typefaces of the balloons' headings in the markup pane (#400, balloon_label_typefaces), not a block's lines"),
    ("page_revision", "the page setup before a tracked change (#396 S6): 元の文書 lays out a copy with it as its `page` (with_original_formats), whose width and line pitch are in the key, as `page`'s are"),
    ("clone", "a call"),
];

/// The names `doc.<name>` read in `text` that are not calls (`doc.<name>(`).
fn read_settings(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
        let mut rest = line;
        while let Some(at) = rest.find("doc.") {
            let before = rest[..at].chars().last();
            rest = &rest[at + 4..];
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let name: String = rest.chars().take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_').collect();
            let after = rest[name.len()..].trim_start();
            if !name.is_empty() && !after.starts_with('(') && !after.starts_with("::") {
                out.insert(name);
            }
        }
    }
    out
}

#[test]
fn every_setting_the_layout_reads_is_in_the_key() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/flow_layout.rs")).unwrap();
    let start = source.find("fn line_settings(&self) -> LineSettings").expect("line_settings");
    let end = start + source[start..].find("\n    }\n").expect("its end");
    let key = read_settings(&source[start..end]);
    let allowed: BTreeSet<&str> = NOT_IN_THE_KEY.iter().map(|(n, _)| *n).collect();
    let missing: Vec<_> = read_settings(&source).into_iter().filter(|n| !key.contains(n) && !allowed.contains(n.as_str())).collect();
    assert!(missing.is_empty(), "組みが読む文書の設定が、組みのキャッシュの鍵（LineSettings）に無い（#388）: {missing:?}");
}

#[test]
fn the_rule_reads_settings_not_calls() {
    let read = read_settings("if self.doc.compress_kana && doc.page.size.width > 0 { doc.author_text(x); my_doc.x; }");
    assert_eq!(read.into_iter().collect::<Vec<_>>(), ["compress_kana", "page"]);
}
