// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A note added to a presentation that has no notes master (one the AI assistant made, a new file) is saved: the notes master (and the theme it refers to) is added, as the file a .ppt is converted to has
//! it (`notes_master.rs`). Tests T1-T4 of the request (2026-12-08): the presentation's `notesMasterIdLst`, the relationship, the content types and the master's theme are all there; a second note does
//! not make a second master; a file that has a notes master is as before.

use ibis_doc_model::{Command, Document};
use ibis_formats::SaveOptions;
use ibis_ooxml::Package;

const REL_NOTES_MASTER: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster";
const REL_THEME: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";

/// A new presentation of two slides, and what saves it.
fn two_slides() -> (Vec<u8>, ibis_formats::Opened, Document) {
    let data = ibis_formats::new_presentation().unwrap();
    let opened = ibis_formats::open(data.clone()).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let first = document.presentation().slides[0].id;
    let id = document.ids().new_slide_id();
    let copy = document.presentation().duplicate_slide(first, id).unwrap();
    document.execute(vec![Command::InsertSlide { index: 1, slide: copy }]).unwrap();
    (data, opened, document)
}

fn notes_masters(package: &Package) -> Vec<String> {
    package.names().filter(|n| n.starts_with("ppt/notesMasters/") && n.ends_with(".xml") && !n.contains("_rels")).map(str::to_string).collect()
}

/// T1, T2: the first note of a presentation with no notes master is saved (no error), reads back, and the file has everything a notes master needs.
#[test]
fn issue_notes_master_t1_t2_the_first_note_adds_the_master() {
    let (data, opened, mut document) = two_slides();
    assert!(notes_masters(&Package::open(data).unwrap()).is_empty(), "the new presentation has no notes master (the premise)");
    let first = document.presentation().slides[0].id;
    document.execute(vec![Command::SetNotes { slide: first, notes: "最初のノート\n二行目".into() }]).unwrap();
    let saved = opened.source.save(document.presentation(), SaveOptions::default()).expect("a note is saved without a notes master");
    // T1: read back.
    let again = ibis_formats::read(&saved).unwrap();
    assert_eq!(again.slides[0].notes, "最初のノート\n二行目");
    assert_eq!(again.slides[1].notes, "");
    // T2: the parts.
    let package = Package::open(saved).unwrap();
    assert_eq!(notes_masters(&package), vec!["ppt/notesMasters/notesMaster1.xml".to_string()]);
    let main = "ppt/presentation.xml";
    let rel = package.relationships(main).unwrap().into_iter().find(|r| r.kind == REL_NOTES_MASTER).expect("the presentation's relationship to the notes master");
    assert_eq!(rel.target_part(main).as_deref(), Some("ppt/notesMasters/notesMaster1.xml"));
    let doc = package.xml(main).unwrap();
    let root = doc.root_element().unwrap();
    let list = doc.child(root, "notesMasterIdLst").expect("notesMasterIdLst");
    let entry = doc.elements(list).next().unwrap();
    assert!(doc.attributes(entry).iter().any(|a| a.name.ends_with("id") && a.value == rel.id), "the list's r:id is the relationship's");
    let order: Vec<&str> = doc.elements(root).map(|n| doc.local_name(n)).collect();
    let at = |name: &str| order.iter().position(|n| *n == name).unwrap_or_else(|| panic!("{name} in {order:?}"));
    assert!(at("sldMasterIdLst") < at("notesMasterIdLst") && at("notesMasterIdLst") < at("sldIdLst"), "the order of the presentation's children: {order:?}");
    assert_eq!(package.content_type("ppt/notesMasters/notesMaster1.xml").unwrap().as_deref(), Some("application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml"));
    let theme = package.relationships("ppt/notesMasters/notesMaster1.xml").unwrap().into_iter().find(|r| r.kind == REL_THEME).and_then(|r| r.target_part("ppt/notesMasters/notesMaster1.xml")).expect("the master's theme");
    assert!(package.contains(&theme), "{theme} is a part");
    assert_eq!(package.content_type(&theme).unwrap().as_deref(), Some("application/vnd.openxmlformats-officedocument.theme+xml"));
    // The notes page points at the master and at the slide.
    let page = package.relationships("ppt/slides/slide1.xml").unwrap().into_iter().find(|r| r.kind.ends_with("/notesSlide")).and_then(|r| r.target_part("ppt/slides/slide1.xml")).expect("the slide's notes page");
    assert!(package.relationships(&page).unwrap().iter().any(|r| r.kind == REL_NOTES_MASTER && r.target_part(&page).as_deref() == Some("ppt/notesMasters/notesMaster1.xml")));
}

/// T3: a note on the second slide too, saved from the file as saved before: the notes master stays one.
#[test]
fn issue_notes_master_t3_a_second_note_does_not_make_a_second_master() {
    let (_, opened, mut document) = two_slides();
    let (first, second) = (document.presentation().slides[0].id, document.presentation().slides[1].id);
    document.execute(vec![Command::SetNotes { slide: first, notes: "一".into() }]).unwrap();
    document.execute(vec![Command::SetNotes { slide: second, notes: "二".into() }]).unwrap();
    let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
    assert_eq!(notes_masters(&Package::open(saved.clone()).unwrap()).len(), 1, "one master for the two notes");
    // Again from what was saved (a file that has the master now): a third change adds none.
    let opened = ibis_formats::open(saved).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let first = document.presentation().slides[0].id;
    document.execute(vec![Command::SetNotes { slide: first, notes: "一の続き".into() }]).unwrap();
    let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
    assert_eq!(notes_masters(&Package::open(saved.clone()).unwrap()).len(), 1);
    let again = ibis_formats::read(&saved).unwrap();
    assert_eq!((again.slides[0].notes.as_str(), again.slides[1].notes.as_str()), ("一の続き", "二"));
}

/// T4: a file that has a notes master is as before: no master is added, and its theme count is the same.
#[test]
fn issue_notes_master_t4_a_file_with_a_master_is_as_before() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/pptx-plan.pptx");
    let Ok(data) = std::fs::read(path) else { return };
    let before = Package::open(data.clone()).unwrap();
    let masters = notes_masters(&before);
    let themes = |p: &Package| p.names().filter(|n| n.starts_with("ppt/theme/") && !n.contains("_rels")).count();
    let opened = ibis_formats::open(data).unwrap();
    let mut document = Document::new(opened.presentation.clone());
    let slide = document.presentation().slides.iter().find(|s| s.notes.is_empty()).map(|s| s.id).unwrap_or(document.presentation().slides[0].id);
    document.execute(vec![Command::SetNotes { slide, notes: "追加のノート".into() }]).unwrap();
    let saved = opened.source.save(document.presentation(), SaveOptions::default()).unwrap();
    let after = Package::open(saved).unwrap();
    assert_eq!(notes_masters(&after), masters, "no notes master added or lost");
    assert_eq!(themes(&after), themes(&before), "no theme added");
}
