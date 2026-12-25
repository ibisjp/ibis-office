// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0360: Word's list numbers written by a pattern (001, 002…: `w:numFmt w:val="custom"` in an `mc:AlternateContent`) are read, shown and saved, and another format given to
//! the level takes their place.

use ibis_doc_model::flow::CUSTOM_NUMBER_FORMAT;
use ibis_doc_model::{Command, Document, FlowCommand, NoteFormat, NoteSettings, Presentation, format_list_number, list_labels};
use ibis_formats::SaveOptions;
use ibis_ooxml::zip::{EntryMeta, Writer};
use ibis_ooxml::{Package, XmlDocument};

const NUMBERING: &str = "word/numbering.xml";
const PATTERN: &str = "001, 002, 003, ...";

/// Word's own form of the format 001, 002…
fn of_word() -> String {
    format!(
        r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" Requires="w14"><w:numFmt w:val="custom" w:format="{PATTERN}"/></mc:Choice><mc:Fallback><w:numFmt w:val="decimal"/></mc:Fallback></mc:AlternateContent>"#
    )
}

/// Two numbered paragraphs, their level's format said by `format` (XML).
fn docx(format: &str) -> Vec<u8> {
    docx_with_notes(format, "")
}

/// The same, with `notes` in the section's properties.
fn docx_with_notes(format: &str, notes: &str) -> Vec<u8> {
    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
    const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const MAIN: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";
    let item = r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="1"/></w:numPr></w:pPr><w:r><w:t>item</w:t></w:r></w:p>"#;
    let mut zip = Writer::new();
    for (name, data) in [
        (
            "[Content_Types].xml",
            format!(
                r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{MAIN}.document.main+xml"/><Override PartName="/word/numbering.xml" ContentType="{MAIN}.numbering+xml"/></Types>"#
            ),
        ),
        ("_rels/.rels", format!(r#"<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{OFFICE}/officeDocument" Target="word/document.xml"/></Relationships>"#)),
        ("word/_rels/document.xml.rels", format!(r#"<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{OFFICE}/numbering" Target="numbering.xml"/></Relationships>"#)),
        ("word/document.xml", format!(r#"<w:document xmlns:w="{W}"><w:body>{item}{item}<w:sectPr>{notes}</w:sectPr></w:body></w:document>"#)),
        (
            NUMBERING,
            format!(
                r#"<w:numbering xmlns:w="{W}"><w:abstractNum w:abstractNumId="0"><w:multiLevelType w:val="singleLevel"/><w:lvl w:ilvl="0"><w:start w:val="1"/>{format}<w:lvlText w:val="%1"/><w:lvlJc w:val="left"/></w:lvl></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="0"/></w:num></w:numbering>"#
            ),
        ),
    ] {
        zip.add(name, EntryMeta::new(), data.as_bytes()).unwrap();
    }
    zip.finish().unwrap()
}

fn labels(p: &Presentation) -> Vec<String> {
    let mut all: Vec<_> = list_labels(p.flow.as_deref().unwrap()).into_iter().collect();
    all.sort();
    all.into_iter().map(|(_, label)| label.to_string()).collect()
}

/// `bytes` with the format of the list's level set to `format`, saved; undone, the save is `bytes`.
fn reformatted(bytes: &[u8], format: &str) -> Vec<u8> {
    let opened = ibis_formats::open(bytes.to_vec()).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let mut numbering = document.presentation().flow.as_deref().unwrap().styles.numbering.clone();
    numbering.abstracts.values_mut().next().unwrap().levels[0].format = format.into();
    document.execute(vec![Command::Flow(FlowCommand::SetNumbering { numbering })]).unwrap();
    let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
    document.undo();
    assert!(opened.source.save(document.presentation(), SaveOptions::default()).unwrap() == bytes, "undone, the file is the one opened");
    saved
}

/// The children of the level (their names, in order) and each `w:numFmt` under it (`w:val`, `w:format`).
fn level(bytes: &[u8]) -> (Vec<String>, Vec<(String, Option<String>)>) {
    let doc = XmlDocument::parse(&Package::open(bytes.to_vec()).unwrap().read(NUMBERING).unwrap()).unwrap();
    let all = doc.descendants(doc.root_element().unwrap());
    let named = |name: &str| all.iter().copied().filter(|&n| doc.is_element(n) && doc.local_name(n) == name).collect::<Vec<_>>();
    let lvl = named("lvl")[0];
    let formats = named("numFmt").into_iter().map(|n| (doc.attr(n, "w:val").unwrap().to_string(), doc.attr(n, "w:format").map(str::to_string))).collect();
    (doc.elements(lvl).map(|n| doc.local_name(n).to_string()).collect(), formats)
}

#[test]
fn a_pattern_is_read_and_shown() {
    let bytes = docx(&of_word());
    let opened = ibis_formats::open(bytes.clone()).unwrap();
    assert_eq!(labels(&opened.presentation), ["001", "002"]);
    // Without the alternate, as a file of another program may have it.
    let plain = ibis_formats::read(&docx(&format!(r#"<w:numFmt w:val="custom" w:format="{PATTERN}"/>"#))).unwrap();
    assert_eq!(labels(&plain), ["001", "002"]);
    // The pattern is the width: a longer number is written whole, and one that is no width is the plain number.
    let shown = |n, pattern: &str| format_list_number(n, &format!("{CUSTOM_NUMBER_FORMAT}{pattern}"));
    assert_eq!([shown(7, "0001, 0002, 0003, ..."), shown(12, "00001, 00002, 00003, ..."), shown(1234, PATTERN)], ["0007", "00012", "1234"]);
    assert_eq!([shown(3, "x, y, z"), shown(3, "")], ["3", "3"]);
}

#[test]
fn another_format_takes_the_place_of_a_pattern() {
    let bytes = docx(&of_word());
    let saved = reformatted(&bytes, "upperRoman");
    assert_eq!(level(&saved), (["start", "numFmt", "lvlText", "lvlJc"].map(String::from).to_vec(), vec![("upperRoman".into(), None)]));
    assert_eq!(labels(&ibis_formats::read(&saved).unwrap()), ["I", "II"]);
    // One written with no alternate.
    let saved = reformatted(&docx(&format!(r#"<w:numFmt w:val="custom" w:format="{PATTERN}"/>"#)), "decimal");
    assert_eq!(level(&saved).1, [("decimal".to_string(), None)]);
}

#[test]
fn a_pattern_is_written_as_word_does() {
    let saved = reformatted(&docx(r#"<w:numFmt w:val="decimal"/>"#), &format!("{CUSTOM_NUMBER_FORMAT}{PATTERN}"));
    assert_eq!(level(&saved), (["start", "AlternateContent", "lvlText", "lvlJc"].map(String::from).to_vec(), vec![("custom".into(), Some(PATTERN.into())), ("decimal".into(), None)]));
    assert_eq!(labels(&ibis_formats::read(&saved).unwrap()), ["001", "002"]);
    // Another pattern in its place: one alternate, not two.
    let again = reformatted(&saved, &format!("{CUSTOM_NUMBER_FORMAT}0001, 0002, 0003, ..."));
    assert_eq!(level(&again).0.iter().filter(|n| *n == "AlternateContent").count(), 1);
    assert_eq!(labels(&ibis_formats::read(&again).unwrap()), ["0001", "0002"]);
}

/// The numbers of the footnotes written by a pattern: another format takes its place; with only the first number changed it stays, once, in its place.
#[test]
fn the_notes_pattern_goes_with_another_format_only() {
    let bytes = docx_with_notes(r#"<w:numFmt w:val="decimal"/>"#, &format!(r#"<w:footnotePr>{}<w:numStart w:val="2"/></w:footnotePr>"#, of_word()));
    let opened = ibis_formats::open(bytes).unwrap();
    let saved = |change: &dyn Fn(&mut NoteSettings)| {
        let mut p = opened.presentation.clone();
        let mut flow = p.flow.as_deref().unwrap().clone();
        change(&mut flow.page.footnotes);
        p.flow = Some(flow.into());
        let data = opened.source.save(&p, SaveOptions::default()).unwrap();
        let doc = XmlDocument::parse(&Package::open(data).unwrap().read("word/document.xml").unwrap()).unwrap();
        let all = doc.descendants(doc.root_element().unwrap());
        let notes = all.iter().copied().find(|&n| doc.is_element(n) && doc.local_name(n) == "footnotePr").unwrap();
        doc.elements(notes).map(|n| (doc.local_name(n).to_string(), doc.attr(n, "w:val").unwrap_or("").to_string())).collect::<Vec<_>>()
    };
    let pairs = |all: &[(&str, &str)]| all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
    assert_eq!(saved(&|n| n.format = NoteFormat::LowerRoman), pairs(&[("pos", "pageBottom"), ("numFmt", "lowerRoman"), ("numStart", "2"), ("numRestart", "continuous")]));
    assert_eq!(saved(&|n| n.start = 5), pairs(&[("pos", "pageBottom"), ("AlternateContent", ""), ("numStart", "5"), ("numRestart", "continuous")]));
}
