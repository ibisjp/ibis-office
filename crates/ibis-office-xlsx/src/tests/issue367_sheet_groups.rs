// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #367 (K0142): a sheet's group read from its file, undone or made again of other shapes with 書式 > グループ化 in the sheet, is saved as it is
//! now and comes back so when the file is opened again. `test/editing/issue372/f16-groups.xlsx`: a group of the rectangles A and B, C and D alone.
//! (`crates/ibis-formats/tests/sheet_groups_save.rs` sets the groups by a command; these go through the sheet's menu, the selection and 保存.)
use crate::shell::scenario::Scenario;
use ibis_doc_model::{GroupMember, ShapeGroup, ShapeId, Slide};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue367_a_files_group_undone_in_the_sheet_is_saved_undone", undone),
        ("xlsx::issue367_a_files_group_made_again_of_other_shapes_in_the_sheet_is_saved", made_again),
    ]
}

const FILE: &str = "test/editing/issue372/f16-groups.xlsx";

fn id(slide: &Slide, name: &str) -> ShapeId {
    slide.shapes.iter().find(|s| slide.shape_names.get(&s.id).map(String::as_str) == Some(name)).map(|s| s.id).unwrap_or_else(|| panic!("shape {name}"))
}

/// The groups by the names of their shapes, sorted.
fn named(slide: &Slide) -> Vec<String> {
    fn text(g: &ShapeGroup, slide: &Slide) -> String {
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

fn select(s: &mut Scenario, names: &[&str]) {
    let names: Vec<String> = names.iter().map(|n| n.to_string()).collect();
    s.update(move |e, _, _| {
        let ids = names.iter().map(|n| id(e.slide(), n)).collect();
        e.set_selection(ids);
    });
}

/// Saves, opens the saved file again (as 開く does) and gives its groups.
fn saved_and_reopened(s: &mut Scenario, name: &str) -> Vec<String> {
    s.save_as(name);
    s.reload_saved();
    s.with(|e, _| named(e.slide()))
}

fn undone() {
    let mut s = Scenario::open(FILE);
    assert_eq!(s.with(|e, _| named(e.slide())), ["A B"], "the file's group");
    select(&mut s, &["A"]);
    s.menu("xlsx.group-shapes.ungroup");
    assert!(s.with(|e, _| e.slide().groups.is_empty()), "ungrouped in the sheet");
    let groups = saved_and_reopened(&mut s, "undone.xlsx");
    assert!(groups.is_empty(), "the group undone came back after a reopen: {groups:?}");
}

fn made_again() {
    let mut s = Scenario::open(FILE);
    select(&mut s, &["A"]);
    s.menu("xlsx.group-shapes.ungroup");
    select(&mut s, &["B", "C", "D"]);
    s.menu("xlsx.group-shapes.group");
    assert_eq!(s.with(|e, _| named(e.slide())), ["B C D"], "grouped in the sheet");
    let groups = saved_and_reopened(&mut s, "made-again.xlsx");
    assert_eq!(groups, ["B C D"], "the group made again after a reopen");
}
