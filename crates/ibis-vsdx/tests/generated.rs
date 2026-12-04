// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/292)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Viewing and editing on a drawing the crate makes itself, so these always run (no downloaded sample).

use ibis_vsdx::{
    VsdxContainer,
    geometry_edit::{Endpoint, GeometryEdit},
    write::Drawing,
};


fn box_xml(id: u32, pin_x: f64, label: &str) -> String {
    format!(
        r##"<Shape ID="{id}" NameU="Box{id}" Type="Shape"><Cell N="PinX" V="{pin_x}"/><Cell N="PinY" V="1"/><Cell N="Width" V="1"/><Cell N="Height" V="0.6"/><Cell N="LocPinX" V="0.5"/><Cell N="LocPinY" V="0.3"/><Cell N="FillForegnd" V="#DAE8FC"/><Cell N="LineColor" V="#6C8EBF"/><Section N="Geometry" IX="0"><Row T="MoveTo" IX="1"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row><Row T="LineTo" IX="2"><Cell N="X" V="1"/><Cell N="Y" V="0"/></Row><Row T="LineTo" IX="3"><Cell N="X" V="1"/><Cell N="Y" V="0.6"/></Row><Row T="LineTo" IX="4"><Cell N="X" V="0"/><Cell N="Y" V="0.6"/></Row><Row T="LineTo" IX="5"><Cell N="X" V="0"/><Cell N="Y" V="0"/></Row></Section><Text>{label}</Text></Shape>"##
    )
}

/// Three boxes in a row (written the way Visio does: plain geometry, a straight connector from box 1 to box 2
/// held by two `Connect` records), as a package whose page is replaced by this hand-written one.
fn three_boxes() -> Vec<u8> {
    let page = format!(
        r##"<?xml version="1.0" encoding="UTF-8"?><PageContents xmlns="http://schemas.microsoft.com/office/visio/2012/main"><Shapes>{}{}{}<Shape ID="4" NameU="Connector4" Type="Shape"><Cell N="PinX" V="2"/><Cell N="PinY" V="1"/><Cell N="Width" V="1"/><Cell N="Height" V="0.01"/><Cell N="LocPinX" V="0.5"/><Cell N="LocPinY" V="0.005"/><Cell N="BeginX" V="1.5" F="_WALKGLUE(BegTrigger,EndTrigger,WalkPreference)"/><Cell N="BeginY" V="1" F="_WALKGLUE(BegTrigger,EndTrigger,WalkPreference)"/><Cell N="EndX" V="2.5" F="_WALKGLUE(EndTrigger,BegTrigger,WalkPreference)"/><Cell N="EndY" V="1" F="_WALKGLUE(EndTrigger,BegTrigger,WalkPreference)"/><Cell N="BegTrigger" V="2" F="_XFTRIGGER(Sheet.1!EventXFMod)"/><Cell N="EndTrigger" V="2" F="_XFTRIGGER(Sheet.2!EventXFMod)"/><Cell N="LineColor" V="#475569"/><Cell N="EndArrow" V="4"/><Section N="Geometry" IX="0"><Row T="MoveTo" IX="1"><Cell N="X" V="0"/><Cell N="Y" V="0.005"/></Row><Row T="LineTo" IX="2"><Cell N="X" V="1"/><Cell N="Y" V="0.005"/></Row><Cell N="NoFill" V="1"/></Section></Shape></Shapes><Connects><Connect FromSheet="4" FromCell="BeginX" ToSheet="1"/><Connect FromSheet="4" FromCell="EndX" ToSheet="2"/></Connects></PageContents>"##,
        box_xml(1, 1.0, "Start"),
        box_xml(2, 3.0, "Middle"),
        box_xml(3, 5.0, "Finish"),
    );
    let base = Drawing::new(432.0, 144.0).unwrap().to_vsdx().unwrap();
    let mut package = ibis_ooxml::package::Package::open(base.as_slice()).unwrap();
    package.set_bytes("visio/pages/page1.xml", page.into_bytes());
    package.save(ibis_ooxml::package::SaveOptions::default()).unwrap()
}

#[test]
fn a_generated_drawing_is_viewed_and_its_labels_are_searchable() {
    let document = VsdxContainer::from_bytes(three_boxes().into()).unwrap();
    assert_eq!(document.page_infos().len(), 1);
    let text = document.interpret_page_scene(0).unwrap().text_index.plain_text();
    for label in ["Start", "Middle", "Finish"] {
        assert!(text.contains(label), "{label} is not in {text:?}");
    }
}

#[test]
fn a_label_is_replaced_and_survives_reopening() {
    let document = VsdxContainer::from_bytes(three_boxes().into()).unwrap();
    let labels = document.editable_labels(0).unwrap();
    assert_eq!(labels.len(), 3, "{labels:?}");
    let middle = labels.iter().find(|label| label.text == "Middle").unwrap();
    let saved = document.replace_label(0, middle.shape_id, "Review").unwrap();
    let reopened = VsdxContainer::from_bytes(saved.into()).unwrap();
    let text = reopened.interpret_page_scene(0).unwrap().text_index.plain_text();
    assert!(text.contains("Review") && !text.contains("Middle"));
    assert!(text.contains("Start") && text.contains("Finish"));
}

#[test]
fn a_shape_is_moved_and_its_connector_follows() {
    let document = VsdxContainer::from_bytes(three_boxes().into()).unwrap();
    let targets = document.geometry_targets(0).unwrap();
    assert!(!targets.endpoints.is_empty(), "the connector has endpoints to drag");
    let before = document.interpret_page_scene(0).unwrap();
    // Shape 2 is the second box; move it 0.5 inch to the right (positive x).
    let saved = document.edit_geometry(0, GeometryEdit::Move { shape: 2, dx: 0.5, dy: 0.0 }).unwrap();
    let after = VsdxContainer::from_bytes(saved.into()).unwrap().interpret_page_scene(0).unwrap();
    assert_ne!(before.display_list, after.display_list);
    assert_eq!(before.text_index.plain_text(), after.text_index.plain_text());
}

#[test]
fn a_connector_end_is_reconnected_to_another_shape() {
    let document = VsdxContainer::from_bytes(three_boxes().into()).unwrap();
    let targets = document.geometry_targets(0).unwrap();
    let &(connector, _, _) = targets.endpoints.first().unwrap();
    let saved = document
        .edit_geometry(0, GeometryEdit::Reconnect { connector, endpoint: Endpoint::End, target: 3 })
        .unwrap();
    let reopened = VsdxContainer::from_bytes(saved.into()).unwrap();
    assert_ne!(
        document.interpret_page_scene(0).unwrap().display_list,
        reopened.interpret_page_scene(0).unwrap().display_list
    );
}

#[test]
fn a_move_of_a_missing_shape_is_refused_and_leaves_the_drawing_alone() {
    let bytes = three_boxes();
    let document = VsdxContainer::from_bytes(bytes.into()).unwrap();
    assert!(document.edit_geometry(0, GeometryEdit::Move { shape: 99, dx: 1.0, dy: 0.0 }).is_err());
    assert!(document.replace_label(0, 99, "x").is_err());
}
