// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/292)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.


use ibis_pdf::{DisplayCmd, scene::PathCmd};
use ibis_vsdx::VsdxContainer;

mod common;

#[test]
fn reads_drawings_saved_by_microsoft_visio() {
    let Some(root) = common::corpus_dir() else { return };
    for (name, (width, height), labels) in [
        (
            "test.vsdx",
            (841.89, 595.276),
            &["This is a test.", "Nothing fancy."][..],
        ),
        (
            "test_text_extraction.vsdx",
            (612.0, 792.0),
            &["Text here", "Text there", "Router here"][..],
        ),
    ] {
        let bytes =
            std::fs::read(root.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
        let document = VsdxContainer::from_bytes(bytes.into())
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(document.page_infos().len(), 1, "{name}");
        let scene = document.interpret_page_scene(0).unwrap();
        assert!((scene.info.crop_box.width() - width).abs() < 0.05, "{name}");
        assert!(
            (scene.info.crop_box.height() - height).abs() < 0.05,
            "{name}"
        );
        assert!(
            scene
                .display_list
                .iter()
                .any(|cmd| matches!(cmd, DisplayCmd::DrawPath { .. })),
            "{name}"
        );
        if name == "test.vsdx" {
            // Visio's embedded thumbnail shows a white body and a blue title band.
            assert!(
                scene.display_list.iter().any(|cmd| matches!(cmd,
                    DisplayCmd::DrawPath { bounds, fill_rgba: Some([255, 255, 255, 255]), .. }
                    if bounds.width() > 350.0 && bounds.height() > 200.0
                )),
                "the large container keeps the white fill from Visio's thumbnail"
            );
            assert!(
                scene.display_list.iter().any(|cmd| matches!(
                    cmd,
                    DisplayCmd::DrawPath {
                        fill_rgba: Some([91, 155, 213, 255]),
                        ..
                    }
                )),
                "the star inherits the theme's blue fill"
            );
        }
        if name == "test_text_extraction.vsdx" {
            assert!(scene.display_list.iter().any(|cmd| {
                matches!(cmd, DisplayCmd::DrawPath { bounds, commands, .. }
                    if bounds.y1 < 130.0 && commands.iter().any(|cmd| matches!(cmd, PathCmd::CubicTo(..))))
            }), "missing inherited curved outline of the router");
            assert!(
                scene.display_list.iter().any(|cmd| matches!(cmd,
                    DisplayCmd::DrawStyledGlyphRun { text, font_size, rgba: [77, 30, 26, 255], .. }
                    if text == "Router here" && (*font_size - 10.0).abs() < 0.05
                )),
                "router's inherited label must fit on one line"
            );
        }
        let text = scene.text_index.plain_text();
        for label in labels {
            assert!(text.contains(label), "{name}: {label}");
        }
        let editable = document.editable_labels(0).unwrap();
        let label = editable
            .iter()
            .find(|label| label.text == labels[0])
            .unwrap_or_else(|| panic!("{name}: no editable label for {}", labels[0]));
        let updated = document
            .replace_label(0, label.shape_id, "Updated <Visio> & text")
            .unwrap();
        let reopened = VsdxContainer::from_bytes(updated.into()).unwrap();
        let updated_scene = reopened.interpret_page_scene(0).unwrap();
        assert_eq!(updated_scene.info.crop_box, scene.info.crop_box);
        let updated_text = updated_scene.text_index.plain_text();
        assert!(
            updated_text.contains("Updated <Visio> & text"),
            "{name}: {updated_text}"
        );
        assert!(!updated_text.contains(labels[0]), "{name}");
        for label in &labels[1..] {
            assert!(updated_text.contains(label), "{name}: {label}");
        }
    }
}

#[test]
fn moves_a_shape_in_a_drawing_saved_by_microsoft_visio() {
    use ibis_vsdx::geometry_edit::GeometryEdit;
    let Some(root) = common::corpus_dir() else { return };
    let original =
        VsdxContainer::from_bytes(std::fs::read(root.join("test.vsdx")).unwrap().into()).unwrap();
    let before = original.interpret_page_scene(0).unwrap();
    let bytes = original
        .edit_geometry(
            0,
            GeometryEdit::Move {
                shape: 8,
                dx: 0.25,
                dy: 0.125,
            },
        )
        .unwrap();
    let reopened = VsdxContainer::from_bytes(bytes.into()).unwrap();
    let after = reopened.interpret_page_scene(0).unwrap();
    let star = |scene: &ibis_pdf::scene::PageScene| {
        scene
            .display_list
            .iter()
            .find_map(|cmd| match cmd {
                DisplayCmd::DrawPath {
                    bounds,
                    fill_rgba: Some([91, 155, 213, 255]),
                    ..
                } => Some(*bounds),
                _ => None,
            })
            .unwrap()
    };
    let before_star = star(&before);
    let after_star = star(&after);
    assert!((after_star.x0 - before_star.x0 - 18.0).abs() < 0.01);
    assert!((after_star.y0 - before_star.y0 + 9.0).abs() < 0.01);
    assert_eq!(
        before.text_index.plain_text(),
        after.text_index.plain_text()
    );
}

#[test]
fn moves_a_visio_group_without_changing_child_positions_relative_to_each_other() {
    use ibis_vsdx::geometry_edit::GeometryEdit;

    let Some(root) = common::corpus_dir() else { return };
    let original_bytes = std::fs::read(root.join("test.vsdx")).unwrap();
    let original = VsdxContainer::from_bytes(original_bytes.clone().into()).unwrap();
    let before = original.interpret_page_scene(0).unwrap();
    let bytes = original
        .edit_geometry(
            0,
            GeometryEdit::Move {
                shape: 3,
                dx: 0.25,
                dy: 0.125,
            },
        )
        .unwrap();
    let children_xml = |bytes: Vec<u8>| {
        let archive = ibis_ooxml::zip::Archive::new(bytes.into()).unwrap();
        let page = archive
            .entries()
            .iter()
            .find(|entry| entry.name == "visio/pages/page1.xml")
            .unwrap();
        let source = String::from_utf8(archive.read(page).unwrap()).unwrap();
        let page = roxmltree::Document::parse(&source).unwrap();
        let children = page
            .descendants()
            .find(|n| n.has_tag_name("Shape") && n.attribute("ID") == Some("3"))
            .unwrap()
            .children()
            .find(|n| n.has_tag_name("Shapes"))
            .unwrap();
        source[children.range()].to_owned()
    };
    assert_eq!(children_xml(original_bytes), children_xml(bytes.clone()));
    let reopened = VsdxContainer::from_bytes(bytes.into()).unwrap();
    let after = reopened.interpret_page_scene(0).unwrap();
    assert_eq!(
        before.text_index.plain_text(),
        after.text_index.plain_text()
    );
    let band = |scene: &ibis_pdf::PageScene| {
        scene
            .display_list
            .iter()
            .find_map(|cmd| match cmd {
                DisplayCmd::DrawPath {
                    bounds,
                    fill_rgba: Some([255, 255, 255, 255]),
                    ..
                } if bounds.width() > 350.0 && bounds.height() > 200.0 => Some(*bounds),
                _ => None,
            })
            .unwrap()
    };
    let old = band(&before);
    let new = band(&after);
    assert!((new.x0 - old.x0 - 18.0).abs() < 0.01);
    assert!((new.y0 - old.y0 + 9.0).abs() < 0.01);
    for phrase in ["This is a test.", "Nothing fancy."] {
        let first = before.text_index.plain_text().find(phrase).unwrap();
        let a = before.text_index.chars[first].rect_pt;
        let b = after.text_index.chars[first].rect_pt;
        // The text overlays are separate top-level shapes in this drawing.
        assert_eq!(a, b);
    }
}

#[test]
fn moves_a_master_child_and_writes_only_a_local_pin_override() {
    use ibis_ooxml::zip::Archive;
    use ibis_vsdx::geometry_edit::GeometryEdit;

    let Some(root) = common::corpus_dir() else { return };
    let bytes = std::fs::read(root.join("test.vsdx")).unwrap();
    let original = VsdxContainer::from_bytes(bytes.clone().into()).unwrap();
    let before = original.interpret_page_scene(0).unwrap();
    let moved = original
        .edit_geometry(
            0,
            GeometryEdit::Move {
                shape: 4,
                dx: 0.25,
                dy: 0.0,
            },
        )
        .unwrap();
    let temp_path = std::env::temp_dir().join(format!(
        "ibis-visio-master-child-{}.vsdx",
        std::process::id()
    ));
    std::fs::write(&temp_path, &moved).unwrap();
    let saved = std::fs::read(&temp_path).unwrap();
    std::fs::remove_file(&temp_path).unwrap();
    let reopened = VsdxContainer::from_bytes(saved.into()).unwrap();
    let after = reopened.interpret_page_scene(0).unwrap();
    let body = |scene: &ibis_pdf::PageScene| {
        scene
            .display_list
            .iter()
            .find_map(|cmd| match cmd {
                DisplayCmd::DrawPath {
                    bounds,
                    fill_rgba: Some([255, 255, 255, 255]),
                    ..
                } if bounds.width() > 350.0 && bounds.height() > 200.0 => Some(*bounds),
                _ => None,
            })
            .unwrap()
    };
    assert!((body(&after).x0 - body(&before).x0 - 18.0).abs() < 0.01);
    let old = Archive::new(bytes.into()).unwrap();
    let new = Archive::new(moved.into()).unwrap();
    for part in old.entries() {
        let updated = new.entries().iter().find(|e| e.name == part.name).unwrap();
        if part.name == "visio/pages/page1.xml" {
            let xml = String::from_utf8(new.read(updated).unwrap()).unwrap();
            let xml = roxmltree::Document::parse(&xml).unwrap();
            let shape = xml
                .descendants()
                .find(|n| n.has_tag_name("Shape") && n.attribute("ID") == Some("4"))
                .unwrap();
            assert_eq!(shape.attribute("MasterShape"), Some("6"));
            let pin = shape
                .children()
                .find(|n| n.attribute("N") == Some("PinX"))
                .unwrap();
            assert_eq!(pin.attribute("F"), None);
        } else {
            assert_eq!(
                old.read(part).unwrap(),
                new.read(updated).unwrap(),
                "{}",
                part.name
            );
        }
    }
}
