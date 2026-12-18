// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0242 T08: Excel `.xlsx` cell-reference refresh (`chart_refresh`) for `chartEx` `layoutId="regionMap"`.

use crate::shell::scenario::Scenario;
use ibis_doc_model::{CellEdit, CellInput, CellValue, ChartEx, Command, MapColorScale, Rgb, ShapeKind, SheetCommand};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};

const CX_NS: &str = "http://schemas.microsoft.com/office/drawing/2014/chartex";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![("xlsx::k0242_region_map_refreshes_when_cells_change", t08_region_map_refreshes_when_cells_change)]
}

fn build_linked_region_map_xlsx() -> std::path::PathBuf {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let template = std::fs::read(root.join("test/editing/xlsx-chartex-funnel.xlsx")).expect("template xlsx");
    let mut pkg = Package::open(template).expect("open template xlsx");

    // Funnel template defines `_xlchart.v2.0 = Sheet1!$A$2:$A$6`, `_xlchart.v2.1 = Sheet1!$B$1`, `_xlchart.v2.2 = Sheet1!$B$2:$B$6`.
    let sst = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="7" uniqueCount="7"><si><t>Country</t></si><si><t>Score</t></si><si><t>Japan</t></si><si><t>United States</t></si><si><t>France</t></si><si><t>Brazil</t></si><si><t>Australia</t></si></sst>"#;
    let sheet = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><dimension ref="A1:B6"/><sheetViews><sheetView tabSelected="1" workbookViewId="0"/></sheetViews><sheetFormatPr defaultRowHeight="18"/><sheetData><row r="1" spans="1:2"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2" spans="1:2"><c r="A2" t="s"><v>2</v></c><c r="B2"><v>10</v></c></row><row r="3" spans="1:2"><c r="A3" t="s"><v>3</v></c><c r="B3"><v>50</v></c></row><row r="4" spans="1:2"><c r="A4" t="s"><v>4</v></c><c r="B4"><v>100</v></c></row><row r="5" spans="1:2"><c r="A5" t="s"><v>5</v></c><c r="B5"><v>25</v></c></row><row r="6" spans="1:2"><c r="A6" t="s"><v>6</v></c><c r="B6"><v>75</v></c></row></sheetData><drawing r:id="rId1"/></worksheet>"#;
    let chart_ex = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cx:chartSpace xmlns:a="{A_NS}" xmlns:r="{R_NS}" xmlns:cx="{CX_NS}">
  <cx:chartData><cx:data id="0">
    <cx:strDim type="cat"><cx:f>_xlchart.v2.0</cx:f></cx:strDim>
    <cx:numDim type="colorVal"><cx:f>_xlchart.v2.2</cx:f></cx:numDim>
  </cx:data></cx:chartData>
  <cx:chart>
    <cx:plotArea><cx:plotAreaRegion>
      <cx:series layoutId="regionMap">
        <cx:tx><cx:txData><cx:f>_xlchart.v2.1</cx:f><cx:v>Score</cx:v></cx:txData></cx:tx>
        <cx:dataId val="0"/>
        <cx:layoutPr><cx:geography viewedRegionType="world"/></cx:layoutPr>
        <cx:valueColors>
          <cx:minColor><a:srgbClr val="EEF9DB"/></cx:minColor>
          <cx:maxColor><a:srgbClr val="75B800"/></cx:maxColor>
        </cx:valueColors>
        <cx:valueColorPositions count="2"/>
      </cx:series>
    </cx:plotAreaRegion></cx:plotArea>
    <cx:legend pos="b"/>
  </cx:chart>
</cx:chartSpace>"#
    );
    pkg.set_bytes("xl/sharedStrings.xml", sst.as_bytes().to_vec());
    pkg.set_bytes("xl/worksheets/sheet1.xml", sheet.as_bytes().to_vec());
    pkg.set_bytes("xl/charts/chartEx1.xml", chart_ex.as_bytes().to_vec());
    let bytes = pkg.save(SaveOptions::default()).expect("save linked xlsx");

    let dir = root.join("target/k0242-t08");
    std::fs::create_dir_all(&dir).expect("create target/k0242-t08");
    let path = dir.join("linked-region-map.xlsx");
    std::fs::write(&path, bytes).expect("write linked xlsx");
    path
}

fn t08_region_map_refreshes_when_cells_change() {
    let path = build_linked_region_map_xlsx();
    let mut s = Scenario::open(path.to_str().unwrap());

    let read_map = |s: &mut Scenario| {
        s.with(|e, _| {
            let chart = e.presentation().slides[0]
                .shapes
                .iter()
                .find_map(|sh| if let ShapeKind::Chart(c) = &sh.kind { Some((**c).clone()) } else { None })
                .expect("regionMap chart on sheet 1");
            match chart.ex {
                Some(ChartEx::RegionMap(m)) => *m,
                other => panic!("expected RegionMap, got {other:?}"),
            }
        })
    };

    // Initially Japan = 10 (minColor #EEF9DB), France = 100 (maxColor #75B800), scale = [10, 100].
    let before = read_map(&mut s);
    assert_eq!(before.entries.len(), 5);
    assert_eq!(before.entries[0].raw_name, "Japan");
    assert_eq!(before.entries[0].color.rgb, Rgb(0xEEF9DB));
    assert_eq!(before.entries[2].raw_name, "France");
    assert_eq!(before.entries[2].color.rgb, Rgb(0x75B800));
    match &before.scale {
        MapColorScale::Continuous { min_val, max_val, .. } => {
            assert_eq!(min_val.0, 10.0);
            assert_eq!(max_val.0, 100.0);
        }
        other => panic!("expected continuous scale, got {other:?}"),
    }

    // Edit B2 (row 1, col 1: Japan) from 10 -> 200; chart_refresh must update color + legend max_val.
    s.update(|e, _, cx| {
        let slide = e.presentation().slides[0].id;
        e.document
            .execute(vec![Command::Sheet(SheetCommand::SetCells {
                sheet: slide,
                edits: vec![CellEdit { row: 1, column: 1, input: CellInput::Value(CellValue::Number(200.0)) }],
            })])
            .unwrap();
        cx.notify();
    });
    s.settle();

    let after = read_map(&mut s);
    assert_eq!(after.entries[0].raw_name, "Japan");
    assert_eq!(after.entries[0].color.rgb, Rgb(0x75B800), "Japan (200) must now take maxColor #75B800");
    assert_ne!(after.entries[2].color.rgb, Rgb(0x75B800), "France (100) must no longer be maxColor");
    match &after.scale {
        MapColorScale::Continuous { min_val, max_val, .. } => {
            assert_eq!(min_val.0, 25.0, "new min is Brazil (25)");
            assert_eq!(max_val.0, 200.0, "new max is Japan (200)");
        }
        other => panic!("expected continuous scale, got {other:?}"),
    }
}
