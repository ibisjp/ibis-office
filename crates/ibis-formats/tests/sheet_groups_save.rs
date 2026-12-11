// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0142, #367: the groups of a sheet read from its file (`xdr:grpSp`) undone, made of other shapes and nested are saved as they are now, and come back
//! when the file is opened again; the shapes stay where they were. `test/editing/issue372/f16-groups.xlsx` (`scripts/issue372/make_fixtures.py`): a group of
//! the rectangles A and B in one anchor, C and D in anchors of their own.
use ibis_doc_model::{Command, Document, GroupMember, Presentation, ShapeGroup, ShapeId};
use ibis_ooxml::SaveOptions;

fn opened() -> ibis_formats::Opened {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue372/f16-groups.xlsx");
    ibis_formats::open(std::fs::read(path).expect("F16")).expect("a workbook")
}

fn id(p: &Presentation, name: &str) -> ShapeId {
    let slide = &p.slides[0];
    slide.shapes.iter().find(|s| slide.shape_names.get(&s.id).map(String::as_str) == Some(name)).map(|s| s.id).unwrap_or_else(|| panic!("shape {name}"))
}

/// The groups by the names of their shapes (nested groups in brackets), sorted.
fn named(p: &Presentation) -> Vec<String> {
    let slide = &p.slides[0];
    // limit-ok: a test's groups, two levels
    fn text(g: &ShapeGroup, slide: &ibis_doc_model::Slide) -> String {
        let mut parts: Vec<String> = g
            .children
            .iter()
            .map(|c| match c {
                GroupMember::Shape(id) => slide.shape_names.get(id).cloned().unwrap_or_default(),
                GroupMember::Group(inner) => format!("[{}]", text(inner, slide)),
            })
            .collect();
        parts.sort();
        parts.join(" ")
    }
    let mut groups: Vec<String> = slide.groups.iter().map(|g| text(g, slide)).collect();
    groups.sort();
    groups
}

fn frames(p: &Presentation) -> Vec<(String, (i64, i64, i64, i64))> {
    let slide = &p.slides[0];
    let mut v: Vec<_> = ["A", "B", "C", "D"].iter().map(|n| {
        let f = slide.shape(id(p, n)).expect("shape").frame;
        (n.to_string(), (f.x, f.y, f.width, f.height))
    }).collect();
    v.sort();
    v
}

fn group(native_id: &str, children: Vec<GroupMember>) -> ShapeGroup {
    ShapeGroup { native_id: native_id.into(), name: format!("Group {native_id}"), has_unmodelled_children: false, soft_edge: None, children }
}

/// Sets the groups, saves, opens the file again: its groups and frames.
/// With `IBIS_SHEET_GROUPS_OUT` set, the saved file is written there as `<tag>.xlsx` (to open it in Excel).
fn round_trip(tag: &str, groups: impl Fn(&Presentation) -> Vec<ShapeGroup>) -> (Vec<String>, Vec<(String, (i64, i64, i64, i64))>, Vec<(String, (i64, i64, i64, i64))>) {
    let opened = opened();
    let before = frames(&opened.presentation);
    let mut doc = Document::new(opened.presentation.clone());
    let slide = doc.presentation().slides[0].id;
    let groups = groups(doc.presentation());
    doc.execute(vec![Command::SetShapeGroups { slide, groups }]).expect("the groups");
    let saved = opened.source.save(doc.presentation(), SaveOptions::default()).expect("saved");
    if let Ok(dir) = std::env::var("IBIS_SHEET_GROUPS_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(format!("{tag}.xlsx")), &saved).expect("written");
    }
    let again = ibis_formats::read(&saved).expect("opened again");
    (named(&again), frames(&again), before)
}

fn close(a: &[(String, (i64, i64, i64, i64))], b: &[(String, (i64, i64, i64, i64))]) -> bool {
    a.iter().zip(b).all(|((n, f), (m, g))| n == m && (f.0 - g.0).abs() <= 1 && (f.1 - g.1).abs() <= 1 && (f.2 - g.2).abs() <= 1 && (f.3 - g.3).abs() <= 1)
}

#[test]
fn the_files_group_is_read() {
    assert_eq!(named(&opened().presentation), ["A B"]);
}

#[test]
fn a_group_undone_is_saved_undone() {
    let (groups, after, before) = round_trip("undone", |_| Vec::new());
    assert!(groups.is_empty(), "{groups:?}");
    assert!(close(&after, &before), "{after:?} against {before:?}");
}

#[test]
fn a_group_made_again_of_other_shapes_is_saved() {
    let (groups, after, before) = round_trip("other", |p| vec![group("20", vec![GroupMember::Shape(id(p, "B")), GroupMember::Shape(id(p, "C")), GroupMember::Shape(id(p, "D"))])]);
    assert_eq!(groups, ["B C D"]);
    assert!(close(&after, &before), "{after:?} against {before:?}");
}

#[test]
fn a_group_put_in_a_group_is_saved_nested() {
    let (groups, after, before) = round_trip("nested", |p| {
        let mut file = p.slides[0].groups.clone();
        let inner = file.remove(0);
        vec![group("20", vec![GroupMember::Group(Box::new(inner)), GroupMember::Shape(id(p, "C"))])]
    });
    assert_eq!(groups, ["C [A B]"]);
    assert!(close(&after, &before), "{after:?} against {before:?}");
}

#[test]
fn two_groups_of_the_four_are_saved() {
    let (groups, after, before) = round_trip("two", |p| {
        vec![
            group("20", vec![GroupMember::Shape(id(p, "A")), GroupMember::Shape(id(p, "C"))]),
            group("21", vec![GroupMember::Shape(id(p, "B")), GroupMember::Shape(id(p, "D"))]),
        ]
    });
    assert_eq!(groups, ["A C", "B D"]);
    assert!(close(&after, &before), "{after:?} against {before:?}");
}

#[test]
fn groups_not_changed_save_the_same_bytes() {
    let opened = opened();
    let data = std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/issue372/f16-groups.xlsx")).unwrap();
    assert_eq!(opened.source.save(&opened.presentation, SaveOptions::default()).unwrap(), data);
}
