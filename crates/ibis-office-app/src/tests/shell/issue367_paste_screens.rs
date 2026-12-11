// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #367 T20a (`tasks/doc/test-design/issue-367-copy-and-drag.md`): a shape copied on one screen and pasted on another (the chart's
//! own pastes are `xlsx::issue367_chart_pasted_in_another_file_and_saved`).
use super::Scenario;
use crate::docx::ext::*;
use crate::xlsx::ext::*;
use ibis_doc_model::ShapeKind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("shell::issue367_shapes_pasted_between_the_screens", shapes_pasted_between_the_screens), ("shell::issue367_kinds_pasted_from_a_slide", kinds_pasted_from_a_slide), ("shell::issue367_a_sheets_group_pasted_in_a_document_is_a_group", sheet_group_to_document)]
}

/// The distinct shapes of `kind` (a model's debug text: `kind: Auto(`) in the slides, sheets and the document's text of `p`: a document holds a
/// shape in more than one place (its anchor, its layout).
fn shapes_of(p: &ibis_doc_model::Presentation, kind: &str) -> usize {
    let text = format!("{:?}{:?}", p.slides, p.flow);
    let ids: std::collections::HashSet<&str> = text
        .split("Shape { id: ShapeId(")
        .skip(1)
        .filter(|part| part.split("Shape { id:").next().is_some_and(|own| own.contains(kind)))
        .filter_map(|part| part.split(')').next())
        .collect();
    ids.len()
}

/// T20a, shapes (W4a, Microsoft 365 on Windows, 2026-12-05: a rectangle copied in PowerPoint, Word or Excel and pasted with the default paste into
/// either of the other two arrives as a shape, an `msoAutoShape` rectangle): a rectangle copied on each screen and pasted into the other two
/// screens' files (in windows of the same app) is one more shape there, and a save keeps it.
fn shapes_pasted_between_the_screens() {
    let files = [("xlsx", "test/editing/dup-row-control.xlsx"), ("pptx", "test/editing/k0066-emoji.pptx"), ("docx", "test/editing/autospace-letters.docx")];
    for (from, source) in files {
        let mut s = Scenario::open(source);
        s.size(1200., 800.);
        // A rectangle of the source screen, selected (the document screen selects the one it inserts).
        match from {
            "xlsx" => {
                let id = s.update(|e, _, cx| e.insert_sheet_shape("rect", cx));
                s.update(move |e, _, cx| {
                    e.set_selection(vec![id]);
                    cx.notify();
                });
            }
            "docx" => {
                s.update(|e, _, cx| e.doc_insert_shape("rect", cx));
                s.settle();
                assert!(s.with(|e, _| e.selected_text_box_frame().is_some()), "the inserted rectangle is selected");
            }
            _ => {
                let id = s.with(|e, _| e.slide().shapes.iter().find(|x| matches!(x.kind, ShapeKind::Auto(_))).map(|x| x.id)).expect("a shape on the slide");
                s.update(move |e, _, cx| {
                    e.set_selection(vec![id]);
                    cx.notify();
                });
            }
        }
        s.key("cmd-c");
        for (to, target) in files.into_iter().filter(|(t, _)| *t != from) {
            let other = super::fixture(target);
            let stem = other.file_name().unwrap().to_owned();
            s.with_app(move |app| crate::open_path_in_app(other, app));
            s.settle();
            assert!(s.use_window_showing(move |e| e.path.as_ref().is_some_and(|p| p.file_name() == Some(stem.as_os_str()))), "{target}'s window");
            let before = s.with(|e, _| shapes_of(e.presentation(), "kind: Auto("));
            s.key("cmd-v");
            s.settle();
            let after = s.with(|e, _| shapes_of(e.presentation(), "kind: Auto("));
            assert_eq!(after, before + 1, "{from} -> {to}: the rectangle is pasted as a shape");
            let path = s.save_as(&format!("issue367-shape-{from}-to-{to}.{to}"));
            let opened = s.reopen();
            assert_eq!(shapes_of(&opened, "kind: Auto("), before + 1, "{from} -> {to}: the save keeps it ({})", path.display());
        }
    }
}

/// The shapes of the first group of the current slide (its members, groups inside it too).
fn group_members(g: &ibis_doc_model::ShapeGroup, out: &mut Vec<ibis_doc_model::ShapeId>) {
    for m in &g.children {
        match m {
            ibis_doc_model::GroupMember::Shape(id) => out.push(*id),
            ibis_doc_model::GroupMember::Group(inner) => group_members(inner, out),
        }
    }
}

/// The groups of `p` (slides' and sheets' groups, and the document's `shape_groups`, its `wpg:wgp`).
fn groups_of(p: &ibis_doc_model::Presentation) -> usize {
    p.slides.iter().map(|s| s.groups.len()).sum::<usize>() + p.flow.as_ref().map_or(0, |d| d.shape_groups.len())
}

/// T20a, pictures, groups and tables from a slide (W4a, Microsoft 365 on Windows, 2026-12-05, COM's default paste): a picture arrives as a
/// picture in a sheet and in a document's text (in line there); a group as a group; a table as cells in a sheet and as a table of the document.
fn kinds_pasted_from_a_slide() {
    let cases = [("picture", "test/editing/pptx-picture-color-effects.pptx"), ("group", "test/editing/pptx-nested-groups.pptx"), ("table", "test/editing/k0129-pptx-rtl-table-0.pptx")];
    let mut report = Vec::new();
    for (kind, source) in cases {
        let mut s = Scenario::open(source);
        s.size(1200., 800.);
        let ids: Vec<ibis_doc_model::ShapeId> = s.with(move |e, _| {
            let slide = e.slide();
            match kind {
                "group" => {
                    let mut out = Vec::new();
                    group_members(&slide.groups[0], &mut out);
                    out
                }
                "picture" => slide.shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Picture(_))).map(|x| x.id).take(1).collect(),
                _ => slide.shapes.iter().filter(|x| matches!(x.kind, ShapeKind::Table(_))).map(|x| x.id).take(1).collect(),
            }
        });
        assert!(!ids.is_empty(), "{source}: a {kind}");
        s.update(move |e, _, cx| {
            e.set_selection(ids.clone());
            cx.notify();
        });
        s.key("cmd-c");
        for (to, target) in [("xlsx", "test/editing/dup-row-control.xlsx"), ("docx", "test/editing/autospace-letters.docx")] {
            let other = super::fixture(target);
            let stem = other.file_name().unwrap().to_owned();
            s.with_app(move |app| crate::open_path_in_app(other, app));
            s.settle();
            assert!(s.use_window_showing(move |e| e.path.as_ref().is_some_and(|p| p.file_name() == Some(stem.as_os_str()))), "{target}'s window");
            // (pictures of the slides and sheets, pictures in a document's lines, groups, tables as shapes, tables of a document)
            let look = |p: &ibis_doc_model::Presentation| {
                let flow = format!("{:?}", p.flow);
                (shapes_of(p, "kind: Picture("), flow.matches("Picture { media:").count(), groups_of(p), shapes_of(p, "kind: Table("), flow.matches("Table(FlowTable").count())
            };
            let before = s.with(move |e, _| look(e.presentation()));
            s.key("cmd-v");
            s.settle();
            let after = s.with(move |e, _| look(e.presentation()));
            let path = s.save_as(&format!("issue367-{kind}-to-{to}.{to}"));
            let opened = s.reopen();
            let saved = look(&opened);
            report.push(format!("{kind} -> {to}: {before:?} -> {after:?}, saved {saved:?} ({})", path.display()));
            let (p0, i0, g0, t0, d0) = before;
            let want = match (kind, to) {
                ("picture", "xlsx") => (p0 + 1, i0, g0, t0, d0),
                ("picture", "docx") => (p0, i0 + 1, g0, t0, d0),
                ("group", "xlsx") | ("group", "docx") => (p0, i0, g0 + 1, t0, d0),
                ("table", "xlsx") => (p0, i0, g0, t0, d0),
                ("table", "docx") => (p0, i0, g0, t0, d0 + 1),
                _ => after,
            };
            assert_eq!(after, want, "{kind} pasted in {to}: (pictures, pictures in lines, groups, table shapes, document tables)");
            // A sheet's `xdr:grpSp` is read back as its group (the docx 担当's report 12-05: a click on a sheet's group took one shape of it).
            assert_eq!(saved, want, "{kind} pasted in {to}, saved ({})", path.display());
            if (kind, to) == ("group", "xlsx") {
                let package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&path).unwrap()).unwrap();
                let drawing = package.names().filter(|n| n.starts_with("xl/drawings/drawing") && n.ends_with(".xml")).map(|n| String::from_utf8(package.read(n).unwrap()).unwrap()).find(|x| x.contains("grpSp>"));
                let drawing = drawing.expect("a group in the saved drawing");
                // The slide's group G2 holds a shape and the group G1 of two (pptx-nested-groups.pptx): one anchor, two groups, three shapes.
                let anchor = drawing.split("Anchor").find(|a| a.contains("grpSp>")).unwrap();
                assert_eq!((anchor.matches("</xdr:grpSp>").count(), anchor.matches("</xdr:sp>").count()), (2, 3), "the group in one anchor: {drawing}");
            }
            if (kind, to) == ("group", "docx") {
                // Word's group: one drawing, a `wpg:wgp` holding the inner group (`wpg:grpSp`) and three shapes (#367).
                let package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&path).unwrap()).unwrap();
                let document = String::from_utf8(package.read("word/document.xml").unwrap()).unwrap();
                let group = document.split("<wpg:wgp").nth(1).map(|g| g.split("</wpg:wgp>").next().unwrap_or("").to_string()).expect("a wpg:wgp in the saved document");
                assert_eq!((group.matches("</wpg:grpSp>").count(), group.matches("</wps:wsp>").count()), (1, 3), "the group in one wpg:wgp: {group}");
            }
            if (kind, to) == ("table", "xlsx") {
                // The table's cells (A1 B1 C1 / A2 B2 of the slide's) are the sheet's.
                let package = ibis_formats::ibis_ooxml::Package::open(std::fs::read(&path).unwrap()).unwrap();
                let strings = String::from_utf8(package.read("xl/sharedStrings.xml").unwrap_or_default()).unwrap();
                assert!(["A1", "B1", "C1", "A2", "B2"].iter().all(|t| strings.contains(&format!(">{t}<"))), "the table's text in the cells: {strings}");
            }
        }
    }
    eprintln!("{}", report.join("\n"));
}

/// #367 the rest: a group of a sheet copied and pasted in a document is a group there (`shape_groups`, Word's `wpg:wgp`), selected as one box, kept by a save and a reopen;
/// and copied in the document and pasted in a slide it is a group again (the document's groups go on the clipboard as the others' do).
fn sheet_group_to_document() {
    let mut s = Scenario::open("test/editing/pptx-nested-groups.pptx");
    s.size(1200., 800.);
    let ids: Vec<ibis_doc_model::ShapeId> = s.with(|e, _| {
        let mut out = Vec::new();
        group_members(&e.slide().groups[0], &mut out);
        out
    });
    s.update(move |e, _, cx| {
        e.set_selection(ids.clone());
        cx.notify();
    });
    s.key("cmd-c");
    let open = |s: &mut Scenario, target: &'static str| {
        let other = super::fixture(target);
        let stem = other.file_name().unwrap().to_owned();
        s.with_app(move |app| crate::open_path_in_app(other, app));
        s.settle();
        assert!(s.use_window_showing(move |e| e.path.as_ref().is_some_and(|p| p.file_name() == Some(stem.as_os_str()))), "{target}'s window");
    };
    // The slide's group pasted in a sheet (a group there, selected), copied from the sheet.
    open(&mut s, "test/editing/dup-row-control.xlsx");
    s.key("cmd-v");
    s.settle();
    let in_sheet = s.with(|e, _| (e.slide().groups.len(), e.selected_ids().len()));
    assert_eq!(in_sheet, (1, 3), "the group in the sheet, its three shapes selected");
    s.key("cmd-c");
    // Into the document: one group of the three shapes, selected as one box.
    open(&mut s, "test/editing/autospace-letters.docx");
    let before = s.with(|e, _| groups_of(e.presentation()));
    s.key("cmd-v");
    s.settle();
    // The three shapes selected are the new group's three (its box is what is drawn, K0142 `group_selection`).
    let (groups, selected, whole) = s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let shape_id = |at: ibis_doc_model::FlowPos| {
            doc.body.iter().find_map(|b| match b {
                ibis_doc_model::Block::Paragraph(p) if p.id == at.para => {
                    let mut offset = 0;
                    p.runs.iter().find_map(|r| {
                        let here = offset;
                        offset += r.len();
                        match &r.kind {
                            ibis_doc_model::FlowRunKind::Shape(x) if here == at.offset => Some(x.id),
                            _ => None,
                        }
                    })
                }
                _ => None,
            })
        };
        let ids: Vec<ibis_doc_model::ShapeId> = e.all_selected_shapes().iter().filter_map(|(_, _, at, _)| shape_id(*at)).collect();
        let whole = doc.shape_groups.last().is_some_and(|g| { let leaves = g.leaf_shape_ids(); leaves.len() == ids.len() && leaves.iter().all(|id| ids.contains(id)) });
        (groups_of(e.presentation()), ids.len(), whole)
    });
    assert_eq!((groups, selected, whole), (before + 1, 3, true), "the sheet's group in the document: (groups, shapes selected, the selection is the new group)");
    let path = s.save_as("issue367-sheet-group-to-docx.docx");
    let opened = s.reopen();
    assert_eq!(groups_of(&opened), before + 1, "the group after a save and a reopen ({})", path.display());
    // Copied in the document and pasted in a slide: a group again.
    let pasted_back = {
        s.key("cmd-c");
        open(&mut s, "test/editing/k0066-emoji.pptx");
        let before = s.with(|e, _| e.slide().groups.len());
        s.key("cmd-v");
        s.settle();
        (before, s.with(|e, _| e.slide().groups.len()))
    };
    assert_eq!(pasted_back.1, pasted_back.0 + 1, "the document's group pasted in a slide");
}
