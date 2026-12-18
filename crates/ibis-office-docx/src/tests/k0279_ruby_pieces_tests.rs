// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0279: one ruby over a base set in pieces of different typefaces (かな and 漢字 in the East Asian face, digits in the Latin one), as an EPUB's heading
//! 世界文学大系58カフカ解説 is, is drawn once over the whole base: it was drawn whole over each of the three pieces, three rubies over each other
//! (`flow_layout.rs`, the line's rubies), across and in a column.

use super::flow_layout::Item;
use super::issue380_tests::make;
use crate::shell::scenario::Scenario;
use crate::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::k0279_a_ruby_over_a_base_in_pieces_is_drawn_once", a_ruby_over_a_base_in_pieces_is_drawn_once)]
}

const BASE: &str = "世界文学大系58カフカ解説";
const RUBY: &str = "せかいぶんがくたいけいごじゅうはちかふかかいせつ";

/// How many times the ruby is drawn on the first page: how many ぶ there are (it is in the ruby once, not in the base nor the text around).
fn rubies(vertical: bool) -> usize {
    // 20 pt base, 10 pt ruby raised 9 pt (a new ruby's over 20 pt), as a heading's; the digits in the Latin face, the rest in the East Asian one.
    let fonts = r#"<w:rFonts w:ascii="Arial" w:hAnsi="Arial" w:eastAsia="ＭＳ 明朝"/>"#;
    let ruby = format!(
        r#"<w:r><w:ruby><w:rubyPr><w:rubyAlign w:val="distributeSpace"/><w:hps w:val="20"/><w:hpsRaise w:val="38"/><w:hpsBaseText w:val="40"/><w:lid w:val="ja-JP"/></w:rubyPr><w:rt><w:r><w:rPr>{fonts}<w:sz w:val="20"/></w:rPr><w:t>{RUBY}</w:t></w:r></w:rt><w:rubyBase><w:r><w:rPr>{fonts}<w:sz w:val="40"/></w:rPr><w:t>{BASE}</w:t></w:r></w:rubyBase></w:ruby></w:r>"#
    );
    let p = format!(r#"<w:p><w:r><w:t>前</w:t></w:r>{ruby}<w:r><w:t>後</w:t></w:r></w:p>"#);
    let name = if vertical { "k0279-pieces-v" } else { "k0279-pieces-h" };
    let path = make(name, &p, "");
    if vertical {
        let file = crate::shell::scenario::repo_root().join(&path);
        let mut package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&file).unwrap()).unwrap();
        let xml = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
        // A section of vertical writing: `w:textDirection` after `w:pgMar` (CT_SectPr's order).
        package.set_bytes("word/document.xml", xml.replace(r#" w:gutter="0"/>"#, r#" w:gutter="0"/><w:textDirection w:val="tbRl"/>"#).into_bytes());
        std::fs::write(&file, package.save(ibis_formats::ibis_ooxml::SaveOptions::default()).unwrap()).unwrap();
    }
    let mut s = Scenario::open(&path);
    let pages = s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources));
    pages.pages[0]
        .items
        .iter()
        .map(|item| match item {
            Item::Text { text, .. } | Item::Scaled { text, .. } => text.matches('ぶ').count(),
            _ => 0,
        })
        .sum()
}

fn a_ruby_over_a_base_in_pieces_is_drawn_once() {
    for vertical in [false, true] {
        assert_eq!(rubies(vertical), 1, "vertical {vertical}: the ruby drawn once over the whole base, not once over each piece");
    }
}
