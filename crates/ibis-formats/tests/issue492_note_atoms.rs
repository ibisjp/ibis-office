// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub #492 (tasks/doc/test-design/issue-492.md): the reader of .docx counts the positions of a paragraph (`ParaRead::atoms`) as the saver does
//! (`save::docx::atom_count`) in the footnotes' and endnotes' separators too (`w:separator`, `w:continuationSeparator`, `w:continuationNotice`). The
//! check is a `debug_assert_eq!` in `docx.rs`: these tests are run with it on, in the release profile:
//!   CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true cargo test --release -p ibis-formats --test issue492_note_atoms
//! Without it they are ignored (they would pass without checking anything), except T01 and T05 (what a release build does, run always).

use std::sync::Arc;

use ibis_ooxml::zip::{Archive, EntryMeta, Writer as ZipWriter};

/// The reporter's Markdown: one footnote.
const ONE_NOTE: &[u8] = b"One[^1].\n\n[^1]: A.\n";

/// The .docx the app saves from the reporter's Markdown.
fn saved_from_markdown(md: &[u8]) -> Vec<u8> {
    let opened = ibis_formats::markdown::open_markdown(md.to_vec()).unwrap();
    opened.source.save(&opened.presentation, Default::default()).unwrap()
}

fn part(bytes: &[u8], name: &str) -> Option<String> {
    let zr = Archive::new(Arc::from(bytes)).unwrap();
    let entry = zr.entries().iter().find(|e| e.name == name)?;
    Some(String::from_utf8(zr.read(entry).unwrap()).unwrap())
}

/// `bytes` with `name` replaced by `text` (the other parts as they are).
fn with_part(bytes: &[u8], name: &str, text: &str) -> Vec<u8> {
    let zr = Archive::new(Arc::from(bytes)).unwrap();
    let mut zw = ZipWriter::new();
    let mut found = false;
    for entry in zr.entries() {
        let data = if entry.name == name {
            found = true;
            text.as_bytes().to_vec()
        } else {
            zr.read(entry).unwrap()
        };
        zw.add(&entry.name, EntryMeta::new(), &data).unwrap();
    }
    if !found {
        zw.add(name, EntryMeta::new(), text.as_bytes()).unwrap();
    }
    zw.finish().unwrap()
}

/// `bytes` with an endnotes part (`text`), its relationship from the document and its content type: the .docx the app saves from
/// Markdown has footnotes only.
fn with_endnotes(bytes: &[u8], text: &str) -> Vec<u8> {
    let rels_name = "word/_rels/document.xml.rels";
    let rels = part(bytes, rels_name).unwrap();
    let rels = rels.replace(
        "</Relationships>",
        r#"<Relationship Id="rIdIssue492En" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/endnotes" Target="endnotes.xml"/></Relationships>"#,
    );
    let types = part(bytes, "[Content_Types].xml").unwrap().replace(
        "</Types>",
        r#"<Override PartName="/word/endnotes.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.endnotes+xml"/></Types>"#,
    );
    let bytes = with_part(bytes, rels_name, &rels);
    let bytes = with_part(&bytes, "[Content_Types].xml", &types);
    with_part(&bytes, "word/endnotes.xml", text)
}

const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

/// A notes part (`w:footnotes` or `w:endnotes`) with the special notes `kinds` (`separator`, `continuationSeparator`, `continuationNotice`) and one
/// ordinary note (id 1) whose text is `A.`.
fn notes_part(root: &str, item: &str, kinds: &[&str]) -> String {
    let mut out = format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:{root} {W}>"#);
    for (i, kind) in kinds.iter().enumerate() {
        let id = -(i as i32) - 1;
        let run = match *kind {
            "separator" => "<w:r><w:separator/></w:r>",
            "continuationSeparator" => "<w:r><w:continuationSeparator/></w:r>",
            _ => "",
        };
        out.push_str(&format!(r#"<w:{item} w:type="{kind}" w:id="{id}"><w:p><w:pPr><w:spacing w:after="0" w:line="240" w:lineRule="auto"/></w:pPr>{run}</w:p></w:{item}>"#));
    }
    out.push_str(&format!(r#"<w:{item} w:id="1"><w:p><w:r><w:rPr><w:vertAlign w:val="superscript"/></w:rPr><w:{item}Ref/></w:r><w:r><w:t xml:space="preserve"> A.</w:t></w:r></w:p></w:{item}></w:{root}>"#));
    out
}

/// The special notes in every combination (each alone, two, three; with the ordinary note).
fn kinds() -> Vec<Vec<&'static str>> {
    let all = ["separator", "continuationSeparator", "continuationNotice"];
    let mut out = Vec::new();
    for mask in 1u32..8 {
        out.push(all.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, k)| *k).collect());
    }
    out
}

/// T01 (R2): the reporter's test, in any build: the footnote is read back once.
#[test]
fn issue492_t01_one_footnote_roundtrips() {
    let docx = saved_from_markdown(ONE_NOTE);
    let doc = ibis_formats::read_docx(&docx).unwrap();
    assert_eq!(doc.flow.unwrap().footnotes.len(), 1);
}

/// T02 (R1): the .docx saved from the reporter's Markdown is read with the reader's check on.
#[test]
#[cfg_attr(not(debug_assertions), ignore = "#492: run with CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true (the check is a debug_assert)")]
fn issue492_t02_saved_footnote_read_with_the_check() {
    let docx = saved_from_markdown(ONE_NOTE);
    assert!(part(&docx, "word/footnotes.xml").is_some_and(|x| x.contains("separator")), "the saved file has the separators");
    let doc = ibis_formats::read_docx(&docx).unwrap();
    assert_eq!(doc.flow.unwrap().footnotes.len(), 1);
}

/// T03 (R1, R3): the 7 combinations of the special notes, in footnotes.xml and in endnotes.xml (14 files), read with the check on; the ordinary
/// note is read once and its text is `A.`.
#[test]
#[cfg_attr(not(debug_assertions), ignore = "#492: run with CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true (the check is a debug_assert)")]
fn issue492_t03_every_combination_of_separators_read_with_the_check() {
    let base = saved_from_markdown(ONE_NOTE);
    let mut wrong = Vec::new();
    for ks in kinds() {
        for (name, root, item) in [("word/footnotes.xml", "footnotes", "footnote"), ("word/endnotes.xml", "endnotes", "endnote")] {
            let text = notes_part(root, item, &ks);
            let docx = if root == "footnotes" {
                assert!(part(&base, name).is_some(), "the saved file has {name}");
                with_part(&base, name, &text)
            } else {
                assert!(part(&base, name).is_none(), "the saved file has no {name}: it is added");
                // The footnotes without separators, so that only the endnotes' are tried.
                let plain = with_part(&base, "word/footnotes.xml", &notes_part("footnotes", "footnote", &[]));
                with_endnotes(&plain, &text)
            };
            let read = std::panic::catch_unwind(|| ibis_formats::read_docx(&docx));
            match read {
                Err(_) => wrong.push(format!("{name} {ks:?}: the reader's check failed")),
                Ok(Err(e)) => wrong.push(format!("{name} {ks:?}: {e}")),
                Ok(Ok(doc)) => {
                    let flow = doc.flow.unwrap();
                    let notes = if root == "footnotes" { &flow.footnotes } else { &flow.endnotes };
                    if notes.len() != 1 {
                        wrong.push(format!("{name} {ks:?}: {} notes", notes.len()));
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Markdown with footnotes and what is around them in a document (the kinds of `markdown.rs` `rich_markdown_roundtrips_and_saves_to_valid_docx`):
/// several notes, a note used twice, a note of two paragraphs, a note with formatting, notes in a table, a list and a quote, beside code and math.
const RICH: [&str; 4] = [
    "# Title\n\nFirst[^a] and second[^b], the first again[^a].\n\n[^a]: Note *a* with **bold** and `code`.\n[^b]: Note b.\n",
    "Text[^long].\n\n[^long]: The first paragraph of the note.\n\n    The second paragraph of the note.\n",
    "| A | B |\n|---|---|\n| one[^t] | two |\n\n- item[^l]\n\n> quote[^q]\n\n[^t]: In a table.\n[^l]: In a list.\n[^q]: In a quote.\n",
    "```rust\nfn main() {}\n```\n\n$$x^2$$\n\nAfter the code[^c].\n\n[^c]: Last.\n",
];

/// T04 (R1): Markdown with footnotes (`RICH`) and the Markdown of every `.md` under test/ (the files of the repository, as found) saved to
/// .docx and read with the check on.
#[test]
#[cfg_attr(not(debug_assertions), ignore = "#492: run with CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS=true (the check is a debug_assert)")]
fn issue492_t04_markdown_of_the_repository_saved_and_read_with_the_check() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test");
    let mut files = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                // Not the private data (it is not everywhere) nor what the issues sent.
                if !p.ends_with("private") && !p.ends_with("github-issue") {
                    stack.push(p);
                }
            } else if p.extension().is_some_and(|x| x == "md") {
                files.push(p);
            }
        }
    }
    assert!(files.len() >= 3, "Markdown files under test/: {}", files.len());
    let mut wrong = Vec::new();
    let mut with_notes = 0;
    // The files under test/ have no footnotes (2026-12-22): these do, with the rest of what a document holds around them.
    let own: Vec<(String, Vec<u8>)> = RICH.iter().enumerate().map(|(i, md)| (format!("RICH[{i}]"), md.as_bytes().to_vec())).collect();
    let found: Vec<(String, Vec<u8>)> = files.iter().map(|f| (f.display().to_string(), std::fs::read(f).unwrap())).collect();
    for (f, md) in own.into_iter().chain(found) {
        if md.windows(2).any(|w| w == b"[^") {
            with_notes += 1;
        }
        // A file of the repository that is not read as Markdown is not this issue's; the test's own must be read and saved.
        let own = f.starts_with("RICH[");
        let Ok(opened) = ibis_formats::markdown::open_markdown(md) else {
            if own {
                wrong.push(format!("{f}: not read"));
            }
            continue;
        };
        let Ok(docx) = opened.source.save(&opened.presentation, Default::default()) else {
            if own {
                wrong.push(format!("{f}: not saved"));
            }
            continue;
        };
        if std::panic::catch_unwind(|| ibis_formats::read_docx(&docx)).is_err() {
            wrong.push(f);
        }
    }
    eprintln!("issue492 T04: {} Markdown files and {} of this test, {with_notes} with footnotes", files.len(), RICH.len());
    assert!(with_notes >= RICH.len(), "the Markdown with footnotes was not read");
    assert!(wrong.is_empty(), "the reader's check failed on:\n{}", wrong.join("\n"));
}

/// T05 (R2): what a release build does with the reporter's file: open it (with its sources), save it again, read it again: one footnote
/// and the separators kept in footnotes.xml.
#[test]
fn issue492_t05_footnote_opened_and_saved_again_keeps_the_separators() {
    let docx = saved_from_markdown(ONE_NOTE);
    let before = part(&docx, "word/footnotes.xml").unwrap();
    let opened = ibis_formats::open(docx.clone()).unwrap();
    let again = opened.source.save(&opened.presentation, Default::default()).unwrap();
    let after = part(&again, "word/footnotes.xml").unwrap();
    for tag in ["<w:separator/>", "<w:continuationSeparator/>"] {
        assert_eq!(before.contains(tag), after.contains(tag), "{tag} kept");
    }
    let doc = ibis_formats::read_docx(&again).unwrap();
    assert_eq!(doc.flow.unwrap().footnotes.len(), 1);
}
