// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0275 §7: the line of a typeface Word lacks is the line of the typeface Word draws it with (`tasks/doc/requests/2026-12-16-K0275-line-height.md` 2.1 and 4: Word 365 on
//! Japanese Windows, 10.5 pt, the pitch of the lines of one paragraph). Without a font table entry the Japanese and the mixed lines are ＭＳ 明朝's, 13.6 pt, and a Latin line
//! is Cambria's, 12.3 pt; with charset 0x80 every line is 游ゴシック's, 17.6 pt; the same for Hiragino Sans, Hiragino Mincho ProN and YuGothic. The metrics are of Word's
//! typefaces (the Office table), so the test runs on every PC.

use super::flow_layout::Item;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use ibis_formats::ibis_ooxml::zip::{EntryMeta, Writer as ZipWriter};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("docx::k0275_t19_the_line_of_a_typeface_word_lacks_is_that_of_its_stand_in", the_line_of_a_typeface_word_lacks_is_that_of_its_stand_in)]
}

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A document of one paragraph of `text` in typeface `name` at 10.5 pt; the font table lists `name` with `entry` (its attributes' XML) or, `None`, only Century.
fn document(name: &str, entry: Option<&str>, text: &str) -> Vec<u8> {
    let table = match entry {
        Some(inner) => format!(r#"<w:font w:name="{name}">{inner}</w:font>"#),
        None => r#"<w:font w:name="Century"><w:charset w:val="00"/><w:family w:val="roman"/></w:font>"#.to_string(),
    };
    let parts: Vec<(&str, String)> = vec![
        ("[Content_Types].xml", r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/></Types>"#.to_string()),
        ("_rels/.rels", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}/officeDocument" Target="word/document.xml"/></Relationships>"#)),
        ("word/_rels/document.xml.rels", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{R}/fontTable" Target="fontTable.xml"/></Relationships>"#)),
        ("word/fontTable.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:fonts xmlns:w="{W}">{table}</w:fonts>"#)),
        ("word/document.xml", format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W}" xmlns:r="{R}"><w:body><w:p><w:r><w:rPr><w:rFonts w:ascii="{name}" w:hAnsi="{name}" w:eastAsia="{name}"/><w:sz w:val="21"/><w:szCs w:val="21"/></w:rPr><w:t xml:space="preserve">{text}</w:t></w:r></w:p><w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#)),
    ];
    let mut z = ZipWriter::new();
    for (path, xml) in &parts {
        z.add(path, EntryMeta::new(), xml.as_bytes()).expect("add zip entry");
    }
    z.finish().expect("finish zip")
}

/// The pitch of the second and third lines of the document's paragraph (the first line's room above is not in it).
fn pitch(file: &str, bytes: &[u8]) -> f32 {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).expect("create target/scenario-input");
    crate::shell::scenario::write_input(dir.join(file), bytes).expect("write docx");
    let mut s = Scenario::open(&format!("target/scenario-input/{file}"));
    let pages = s.with(|e, _| super::flow_layout::pages(e.flow().expect("a document"), &e.resources));
    let mut baselines: Vec<f32> = Vec::new();
    for it in &pages.pages[0].items {
        if let Item::Text { y, .. } = it
            && !baselines.iter().any(|b| (b - y).abs() < 0.8)
        {
            baselines.push(*y);
        }
    }
    baselines.sort_by(f32::total_cmp);
    assert!(baselines.len() >= 3, "{file}: three lines or more: {baselines:?}");
    baselines[2] - baselines[1]
}

fn the_line_of_a_typeface_word_lacks_is_that_of_its_stand_in() {
    let japanese = "\u{6c38}\u{3042}".repeat(60);
    let mixed = "\u{6c38}A".repeat(80);
    let latin = "Abc def ".repeat(30);
    // (the font table's entry, Word's pitch of Japanese and mixed lines, of Latin lines)
    let rows = [(None, 13.6f32, 12.3f32), (Some(r#"<w:charset w:val="80"/><w:family w:val="swiss"/>"#), 17.6, 17.6)];
    let mut wrong = Vec::new();
    for (k, (entry, east, west)) in rows.iter().enumerate() {
        for (n, name) in ["Hiragino Sans", "Hiragino Mincho ProN", "YuGothic"].iter().enumerate() {
            for (m, (text, want)) in [(&japanese, east), (&mixed, east), (&latin, west)].iter().enumerate() {
                let got = pitch(&format!("k0275-t19-{k}-{n}-{m}.docx"), &document(name, *entry, text));
                if (got - **want).abs() > 0.25 {
                    wrong.push(format!("{entry:?}, {name}, text {m}: {got:.2} pt, Word {want}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} of 18 not Word's:\n{}", wrong.len(), wrong.join("\n"));
}
