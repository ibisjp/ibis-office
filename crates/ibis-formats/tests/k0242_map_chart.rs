// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0242 (`tasks/doc/test-design/K0242-map-chart.md`) parser, color-scale, fallback, roundtrip,
//! edge-case, and large-geoCache performance tests (T02, T03, T04, T09, T10, T11).

use std::time::{Duration, Instant};

use ibis_doc_model::geo::GeoScope;
use ibis_doc_model::{Block, Chart, ChartEx, FlowRunKind, MapColorScale, MapViewedRegion, Rgb, ShapeKind};
use ibis_formats::ibis_ooxml::{Package, SaveOptions};

const CX_NS: &str = "http://schemas.microsoft.com/office/drawing/2014/chartex";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const P_NS: &str = "http://schemas.openxmlformats.org/presentationml/2011/main";
const PML_NS: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const REL_CHART_EX: &str = "http://schemas.microsoft.com/office/2014/relationships/chartEx";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const CT_CHART_EX: &str = "application/vnd.ms-office.chartex+xml";

const VALID_PNG_1X1: [u8; 70] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn wrap_pptx_with_chart_ex(chart_ex_xml: &str, with_fallback_pic: bool) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Presentation).expect("blank pptx");
    let mut pkg = Package::open(blank).expect("open blank pptx");
    pkg.set_bytes("ppt/charts/chartEx1.xml", chart_ex_xml.as_bytes().to_vec());
    let _ = pkg.set_override("ppt/charts/chartEx1.xml", CT_CHART_EX);
    let chart_rid = pkg
        .add_relationship("ppt/slides/slide1.xml", REL_CHART_EX, "../charts/chartEx1.xml", false)
        .expect("chartEx rel");
    let fallback_xml = if with_fallback_pic {
        pkg.set_bytes("ppt/media/fallback1.png", VALID_PNG_1X1.to_vec());
        let img_rid = pkg
            .add_relationship("ppt/slides/slide1.xml", REL_IMAGE, "../media/fallback1.png", false)
            .expect("img rel");
        format!(
            r#"<mc:Fallback><p:pic><p:nvPicPr><p:cNvPr id="5" name="FallbackPic"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="{img_rid}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="457200" y="457200"/><a:ext cx="6400800" cy="4000000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic></mc:Fallback>"#
        )
    } else {
        String::new()
    };
    let slide_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="{A_NS}" xmlns:r="{R_NS}" xmlns:p="{PML_NS}" xmlns:mc="{MC_NS}" xmlns:cx="{CX_NS}">
  <p:cSld>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
      <p:sp><p:nvSpPr><p:cNvPr id="2" name="Note"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="100000" y="100000"/><a:ext cx="1000000" cy="300000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Keep</a:t></a:r></a:p></p:txBody></p:sp>
      <mc:AlternateContent>
        <mc:Choice Requires="cx1" xmlns:cx1="{CX_NS}">
          <p:graphicFrame>
            <p:nvGraphicFramePr><p:cNvPr id="4" name="MapChart"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>
            <p:xfrm><a:off x="457200" y="457200"/><a:ext cx="6400800" cy="4000000"/></p:xfrm>
            <a:graphic><a:graphicData uri="{CX_NS}"><cx:chart r:id="{chart_rid}"/></a:graphicData></a:graphic>
          </p:graphicFrame>
        </mc:Choice>
        {fallback_xml}
      </mc:AlternateContent>
    </p:spTree>
  </p:cSld>
</p:sld>"#
    );
    let _ = P_NS;
    pkg.set_bytes("ppt/slides/slide1.xml", slide_xml.into_bytes());
    pkg.save(SaveOptions::default()).expect("save pptx")
}

fn wrap_docx_with_chart_ex(chart_ex_xml: &str, with_fallback_pic: bool) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    pkg.set_bytes("word/charts/chartEx1.xml", chart_ex_xml.as_bytes().to_vec());
    let _ = pkg.set_override("word/charts/chartEx1.xml", CT_CHART_EX);
    let chart_rid = pkg
        .add_relationship("word/document.xml", REL_CHART_EX, "charts/chartEx1.xml", false)
        .expect("docx chartEx rel");
    let fallback_xml = if with_fallback_pic {
        pkg.set_bytes("word/media/fallback1.png", VALID_PNG_1X1.to_vec());
        let img_rid = pkg
            .add_relationship("word/document.xml", REL_IMAGE, "media/fallback1.png", false)
            .expect("docx img rel");
        format!(
            r#"<mc:Fallback><w:drawing><wp:inline><wp:extent cx="5000000" cy="3000000"/><wp:docPr id="2" name="FallbackPic"/><a:graphic><a:graphicData uri="{PIC_NS}"><pic:pic xmlns:pic="{PIC_NS}"><pic:nvPicPr><pic:cNvPr id="2" name="FallbackPic"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{img_rid}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="5000000" cy="3000000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Fallback>"#
        )
    } else {
        String::new()
    };
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="{W_NS}" xmlns:r="{R_NS}" xmlns:wp="{WP_NS}" xmlns:a="{A_NS}" xmlns:mc="{MC_NS}" xmlns:cx="{CX_NS}">
  <w:body>
    <w:p><w:r><w:t>Intro</w:t></w:r></w:p>
    <w:p><w:r><mc:AlternateContent><mc:Choice Requires="cx1" xmlns:cx1="{CX_NS}"><w:drawing><wp:inline><wp:extent cx="5000000" cy="3000000"/><wp:docPr id="1" name="MapChart"/><a:graphic><a:graphicData uri="{CX_NS}"><cx:chart r:id="{chart_rid}"/></a:graphicData></a:graphic></wp:inline></w:drawing></mc:Choice>{fallback_xml}</mc:AlternateContent></w:r></w:p>
    <w:sectPr/>
  </w:body>
</w:document>"#
    );
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    pkg.save(SaveOptions::default()).expect("save docx")
}

fn first_slide_chart(pptx: &[u8]) -> Chart {
    let pres = ibis_formats::read(pptx).expect("read pptx");
    pres.slides[0]
        .shapes
        .iter()
        .find_map(|s| if let ShapeKind::Chart(c) = &s.kind { Some((**c).clone()) } else { None })
        .expect("chart on slide 0")
}

fn world_3color_xml(extra_geo_cache: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cx:chartSpace xmlns:cx="{CX_NS}" xmlns:a="{A_NS}" xmlns:r="{R_NS}">
  <cx:chartData>
    <cx:data id="0">
      <cx:strDim type="cat"><cx:lvl ptCount="3">
        <cx:pt idx="0">France</cx:pt>
        <cx:pt idx="1">United States</cx:pt>
        <cx:pt idx="2">Japan</cx:pt>
      </cx:lvl></cx:strDim>
      <cx:numDim type="colorVal"><cx:lvl ptCount="3" formatCode="General">
        <cx:pt idx="0">0</cx:pt>
        <cx:pt idx="1">50</cx:pt>
        <cx:pt idx="2">100</cx:pt>
      </cx:lvl></cx:numDim>
    </cx:data>
  </cx:chartData>
  <cx:chart>
    <cx:title pos="t" align="ctr" overlay="0"><cx:tx><cx:txData><cx:v>World Map</cx:v></cx:txData></cx:tx></cx:title>
    <cx:plotArea><cx:plotAreaRegion>
      <cx:series layoutId="regionMap">
        <cx:tx><cx:txData><cx:v>Score</cx:v></cx:txData></cx:tx>
        <cx:dataId val="0"/>
        <cx:layoutPr>
          <cx:regionLabelLayout val="none"/>
          <cx:geography projectionType="automatic" viewedRegionType="world" cultureLanguage="ja-JP" cultureRegion="JP">{extra_geo_cache}</cx:geography>
        </cx:layoutPr>
        <cx:valueColors>
          <cx:minColor><a:srgbClr val="EEF9DB"/></cx:minColor>
          <cx:midColor><a:srgbClr val="9DDD2B"/></cx:midColor>
          <cx:maxColor><a:srgbClr val="75B800"/></cx:maxColor>
        </cx:valueColors>
        <cx:valueColorPositions count="3"/>
      </cx:series>
    </cx:plotAreaRegion></cx:plotArea>
    <cx:legend pos="b" align="ctr" overlay="0"/>
  </cx:chart>
</cx:chartSpace>"#
    )
}

/// K0242 T02: World 3-color continuous regionMap parses and interpolates min -> mid -> max exactly.
#[test]
fn k0242_reads_region_map_world_3color_gradient() {
    let pptx = wrap_pptx_with_chart_ex(&world_3color_xml(""), false);
    let chart = first_slide_chart(&pptx);
    assert!(chart.legend.is_some());
    let Some(ChartEx::RegionMap(map)) = chart.ex else {
        panic!("expected ChartEx::RegionMap, got {:?}", chart.ex);
    };
    assert_eq!(map.scope, GeoScope::World);
    assert_eq!(map.viewed_region, MapViewedRegion::World);
    assert_eq!(map.entries.len(), 3);
    assert_eq!(map.entries[0].color.rgb, Rgb(0xEEF9DB), "min value gets minColor");
    assert_eq!(map.entries[1].color.rgb, Rgb(0x9DDD2B), "50% value gets midColor");
    assert_eq!(map.entries[2].color.rgb, Rgb(0x75B800), "max value gets maxColor");
}

/// K0242 T03: Japan 47 prefectures 2-color continuous regionMap resolves all 47 names and frames to Japan.
#[test]
fn k0242_reads_region_map_japan_prefectures_2color() {
    let prefs = [
        "北海道", "青森県", "岩手県", "宮城県", "秋田県", "山形県", "福島県", "茨城県", "栃木県", "群馬県",
        "埼玉県", "千葉県", "東京都", "神奈川県", "新潟県", "富山県", "石川県", "福井県", "山梨県", "長野県",
        "岐阜県", "静岡県", "愛知県", "三重県", "滋賀県", "京都府", "大阪府", "兵庫県", "奈良県", "和歌山県",
        "鳥取県", "島根県", "岡山県", "広島県", "山口県", "徳島県", "香川県", "愛媛県", "高知県", "福岡県",
        "佐賀県", "長崎県", "熊本県", "大分県", "宮崎県", "鹿児島県", "沖縄県",
    ];
    let cat_pts: String = prefs.iter().enumerate().map(|(i, p)| format!(r#"<cx:pt idx="{i}">{p}</cx:pt>"#)).collect();
    // Leave last prefecture (沖縄県) without a value to verify partial-missing data leaves it uncolored (no_data_color).
    let val_pts: String = (0..46).map(|i| format!(r#"<cx:pt idx="{i}">{}</cx:pt>"#, i * 10)).collect();
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cx:chartSpace xmlns:cx="{CX_NS}" xmlns:a="{A_NS}" xmlns:r="{R_NS}">
  <cx:chartData><cx:data id="0">
    <cx:strDim type="cat"><cx:lvl ptCount="47">{cat_pts}</cx:lvl></cx:strDim>
    <cx:numDim type="colorVal"><cx:lvl ptCount="46" formatCode="General">{val_pts}</cx:lvl></cx:numDim>
  </cx:data></cx:chartData>
  <cx:chart>
    <cx:plotArea><cx:plotAreaRegion>
      <cx:series layoutId="regionMap">
        <cx:dataId val="0"/>
        <cx:layoutPr><cx:geography viewedRegionType="countryRegion"/></cx:layoutPr>
        <cx:valueColors>
          <cx:minColor><a:srgbClr val="D9E8F5"/></cx:minColor>
          <cx:maxColor><a:srgbClr val="1F4E79"/></cx:maxColor>
        </cx:valueColors>
        <cx:valueColorPositions count="2"/>
      </cx:series>
    </cx:plotAreaRegion></cx:plotArea>
    <cx:legend pos="r"/>
  </cx:chart>
</cx:chartSpace>"#
    );
    let pptx = wrap_pptx_with_chart_ex(&xml, false);
    let chart = first_slide_chart(&pptx);
    let Some(ChartEx::RegionMap(map)) = chart.ex else { panic!("expected RegionMap") };
    assert_eq!(map.scope, GeoScope::Japan);
    assert_eq!(map.entries.len(), 46, "46 valued prefectures resolved; 1 missing value stays no-data gray");
    assert_eq!(map.entries[0].color.rgb, Rgb(0xD9E8F5));
    assert_eq!(map.entries[45].color.rgb, Rgb(0x1F4E79));
    assert_eq!(map.no_data_color.rgb, Rgb(0xD9D9D9));
}

/// K0242 T04: Discrete categorical regionMap (`cx:strDim type="colorStr"`) builds per-category colors & legend entries.
#[test]
fn k0242_reads_region_map_categorical_colors() {
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cx:chartSpace xmlns:cx="{CX_NS}" xmlns:a="{A_NS}" xmlns:r="{R_NS}">
  <cx:chartData><cx:data id="0">
    <cx:strDim type="cat"><cx:lvl ptCount="4"><cx:pt idx="0">Japan</cx:pt><cx:pt idx="1">France</cx:pt><cx:pt idx="2">Germany</cx:pt><cx:pt idx="3">Brazil</cx:pt></cx:lvl></cx:strDim>
    <cx:strDim type="colorStr"><cx:lvl ptCount="4"><cx:pt idx="0">APAC</cx:pt><cx:pt idx="1">EMEA</cx:pt><cx:pt idx="2">EMEA</cx:pt><cx:pt idx="3">AMER</cx:pt></cx:lvl></cx:strDim>
  </cx:data></cx:chartData>
  <cx:chart><cx:plotArea><cx:plotAreaRegion><cx:series layoutId="regionMap"><cx:dataId val="0"/></cx:series></cx:plotAreaRegion></cx:plotArea><cx:legend pos="b"/></cx:chart>
</cx:chartSpace>"#
    );
    let pptx = wrap_pptx_with_chart_ex(&xml, false);
    let chart = first_slide_chart(&pptx);
    let Some(ChartEx::RegionMap(map)) = chart.ex else { panic!("expected RegionMap") };
    let MapColorScale::Categorical { categories } = &map.scale else {
        panic!("expected Categorical scale, got {:?}", map.scale);
    };
    assert_eq!(categories.len(), 3);
    assert_eq!(categories[0].0, "APAC");
    assert_eq!(categories[1].0, "EMEA");
    assert_eq!(categories[2].0, "AMER");
    assert_eq!(map.entries[1].color, map.entries[2].color, "France and Germany share EMEA color");
    assert_ne!(map.entries[0].color, map.entries[1].color, "APAC and EMEA have distinct colors");
}

/// K0242 T09: Roundtrip saving in pptx, docx, and xlsx preserves `chartEx*.xml` (including `cx:geoCache`)
/// and `<mc:AlternateContent>` verbatim when unrelated content is edited.
#[test]
fn k0242_roundtrip_preserves_chart_ex_and_geo_cache() {
    let sentinel = "DUMMY_GEOCACHE_SENTINEL_BYTES_1234567890";
    let xml = world_3color_xml(&format!("<cx:geoCache provider=\"test\"><cx:binary>{sentinel}</cx:binary></cx:geoCache>"));

    let read_part = |pkg: &Package, name: &str| -> String {
        String::from_utf8(pkg.read(name).expect(name)).expect("utf8 xml")
    };

    // 1. PPTX roundtrip
    let pptx = wrap_pptx_with_chart_ex(&xml, true);
    let loaded = ibis_formats::open(pptx.as_slice()).expect("open pptx");
    let saved = loaded.source.save(&loaded.presentation, SaveOptions::default()).expect("save pptx");
    let pkg = Package::open(saved.clone()).expect("open saved pptx");
    let kept_chart = read_part(&pkg, "ppt/charts/chartEx1.xml");
    assert!(kept_chart.contains(sentinel), "pptx roundtrip must preserve cx:geoCache verbatim");
    let kept_slide = read_part(&pkg, "ppt/slides/slide1.xml");
    assert!(kept_slide.contains("AlternateContent"), "pptx roundtrip must preserve mc:AlternateContent");
    assert!(matches!(first_slide_chart(&saved).ex, Some(ChartEx::RegionMap(_))));

    // 2. DOCX roundtrip (edit unrelated intro paragraph and save)
    let docx = wrap_docx_with_chart_ex(&xml, true);
    let mut loaded_doc = ibis_formats::open(docx.as_slice()).expect("open docx");
    if let Some(flow) = loaded_doc.presentation.flow.as_mut() {
        let f = std::sync::Arc::make_mut(flow);
        if let Some(Block::Paragraph(p)) = f.body.first_mut() {
            if let Some(r) = p.runs.first_mut() {
                r.kind = FlowRunKind::Text("Edited intro".into());
            }
        }
    }
    let saved_docx = loaded_doc.source.save(&loaded_doc.presentation, SaveOptions::default()).expect("save docx");
    let dpkg = Package::open(saved_docx.clone()).expect("open saved docx");
    let kept_dchart = read_part(&dpkg, "word/charts/chartEx1.xml");
    assert!(kept_dchart.contains(sentinel), "docx roundtrip must preserve cx:geoCache verbatim");
    let kept_dxml = read_part(&dpkg, "word/document.xml");
    assert!(kept_dxml.contains("AlternateContent"), "docx roundtrip must preserve mc:AlternateContent");
    let reopened_doc = ibis_formats::read(&saved_docx).expect("reopen saved docx");
    let has_map = reopened_doc
        .flow
        .as_ref()
        .unwrap()
        .body
        .iter()
        .any(|b| match b {
            Block::Paragraph(p) => p.runs.iter().any(|r| {
                matches!(&r.kind, FlowRunKind::Shape(s) if matches!(&s.kind, ShapeKind::Chart(c) if matches!(c.ex, Some(ChartEx::RegionMap(_)))))
            }),
            _ => false,
        });
    assert!(has_map, "reopened docx still has RegionMap chart");

    // 3. XLSX roundtrip (based on public test/editing/xlsx-chartex-funnel.xlsx)
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let template = std::fs::read(root.join("test/editing/xlsx-chartex-funnel.xlsx")).expect("template xlsx");
    let mut xpkg = Package::open(template).expect("open template xlsx");
    xpkg.set_bytes("xl/charts/chartEx1.xml", xml.as_bytes().to_vec());
    let xlsx = xpkg.save(SaveOptions::default()).expect("save synthetic xlsx");
    let loaded_x = ibis_formats::open(xlsx.as_slice()).expect("open xlsx");
    let saved_x = loaded_x.source.save(&loaded_x.presentation, SaveOptions::default()).expect("save xlsx");
    let xpkg2 = Package::open(saved_x.clone()).expect("open saved xlsx");
    let kept_xchart = read_part(&xpkg2, "xl/charts/chartEx1.xml");
    assert!(kept_xchart.contains(sentinel), "xlsx roundtrip must preserve cx:geoCache verbatim");
    let reopened_x = ibis_formats::read(&saved_x).expect("reopen saved xlsx");
    let x_has_map = reopened_x.slides.iter().flat_map(|s| &s.shapes).any(|sh| {
        matches!(&sh.kind, ShapeKind::Chart(c) if matches!(c.ex, Some(ChartEx::RegionMap(_))))
    });
    assert!(x_has_map, "reopened xlsx still has RegionMap chart");
}

/// K0242 T10: Edge cases — 0 items, 1 region only, min==max, negative+positive, unknown regions
/// with `<mc:Fallback>` image vs without, empty/whitespace/`#N/A` mixed.
#[test]
fn k0242_region_map_edge_cases_and_unknown_regions() {
    let make_xml = |cats: &[&str], vals: &[&str]| -> String {
        let cp: String = cats.iter().enumerate().map(|(i, c)| format!(r#"<cx:pt idx="{i}">{c}</cx:pt>"#)).collect();
        let vp: String = vals.iter().enumerate().map(|(i, v)| format!(r#"<cx:pt idx="{i}">{v}</cx:pt>"#)).collect();
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cx:chartSpace xmlns:cx="{CX_NS}" xmlns:a="{A_NS}" xmlns:r="{R_NS}">
  <cx:chartData><cx:data id="0">
    <cx:strDim type="cat"><cx:lvl ptCount="{}">{cp}</cx:lvl></cx:strDim>
    <cx:numDim type="colorVal"><cx:lvl ptCount="{}" formatCode="General">{vp}</cx:lvl></cx:numDim>
  </cx:data></cx:chartData>
  <cx:chart><cx:plotArea><cx:plotAreaRegion><cx:series layoutId="regionMap"><cx:dataId val="0"/></cx:series></cx:plotAreaRegion></cx:plotArea></cx:chart>
</cx:chartSpace>"#,
            cats.len(),
            vals.len()
        )
    };

    // (a) 0 points -> blank map, no panic
    let c0 = first_slide_chart(&wrap_pptx_with_chart_ex(&make_xml(&[], &[]), false));
    assert!(matches!(&c0.ex, Some(ChartEx::RegionMap(m)) if m.entries.is_empty()));

    // (b) 1 region only (World + Japan)
    let c1w = first_slide_chart(&wrap_pptx_with_chart_ex(&make_xml(&["Japan"], &["42"]), false));
    assert!(matches!(&c1w.ex, Some(ChartEx::RegionMap(m)) if m.scope == GeoScope::World && m.entries.len() == 1));
    let c1j = first_slide_chart(&wrap_pptx_with_chart_ex(&make_xml(&["東京都"], &["42"]), false));
    assert!(matches!(&c1j.ex, Some(ChartEx::RegionMap(m)) if m.scope == GeoScope::Japan && m.entries.len() == 1));

    // (c) All values equal (min == max) -> finite colors, no NaN/div0
    let ceq = first_slide_chart(&wrap_pptx_with_chart_ex(&make_xml(&["Japan", "France"], &["50", "50"]), false));
    if let Some(ChartEx::RegionMap(m)) = ceq.ex {
        assert_eq!(m.entries.len(), 2);
        assert_eq!(m.entries[0].color, m.entries[1].color);
    } else {
        panic!("expected RegionMap");
    }

    // (d) Negative + positive values
    let cneg = first_slide_chart(&wrap_pptx_with_chart_ex(&make_xml(&["Japan", "France", "Brazil"], &["-100", "0", "100"]), false));
    if let Some(ChartEx::RegionMap(m)) = cneg.ex {
        assert_eq!(m.entries.len(), 3);
        assert_ne!(m.entries[0].color, m.entries[2].color);
    } else {
        panic!("expected RegionMap");
    }

    // (e1) Unknown regions ONLY + WITH <mc:Fallback> picture -> falls back to Picture (PPTX & DOCX)
    let unk_xml = make_xml(&["Unknownshire-99999", "Atlantis County"], &["10", "20"]);
    let pptx_fb = ibis_formats::read(&wrap_pptx_with_chart_ex(&unk_xml, true)).expect("read pptx fallback");
    assert!(
        pptx_fb.slides[0].shapes.iter().any(|s| matches!(s.kind, ShapeKind::Picture { .. })),
        "0-match regionMap with mc:Fallback picture must display fallback picture in PPTX"
    );
    let docx_fb = ibis_formats::read(&wrap_docx_with_chart_ex(&unk_xml, true)).expect("read docx fallback");
    let docx_has_pic = docx_fb.flow.as_ref().unwrap().body.iter().any(|b| match b {
        Block::Paragraph(p) => p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Picture { .. })),
        _ => false,
    });
    assert!(docx_has_pic, "0-match regionMap with mc:Fallback picture must display fallback picture in DOCX");

    // (e2) Unknown regions ONLY + WITHOUT <mc:Fallback> -> safe blank RegionMap
    let c_unk = first_slide_chart(&wrap_pptx_with_chart_ex(&unk_xml, false));
    assert!(matches!(&c_unk.ex, Some(ChartEx::RegionMap(m)) if m.entries.is_empty()));

    // (f) Empty / whitespace / #N/A / NaN mixed
    let cmix = first_slide_chart(&wrap_pptx_with_chart_ex(
        &make_xml(&["", "  ", "Japan", "France", "Germany"], &["10", "20", "#N/A", "NaN", "75"]),
        false,
    ));
    if let Some(ChartEx::RegionMap(m)) = cmix.ex {
        assert_eq!(m.entries.len(), 1, "only Germany has a valid finite numeric value");
    } else {
        panic!("expected RegionMap");
    }
}

/// K0242 T11: A 10 MB dummy `<cx:geoCache><cx:binary>` payload is skipped fast without bloat,
/// and the bundled geo dataset file stays well below 10 MB (`check-large-files`).
#[test]
fn k0242_large_geo_cache_is_skipped_fast_without_bloat() {
    let payload = "A".repeat(10 * 1024 * 1024);
    let xml = world_3color_xml(&format!("<cx:geoCache provider=\"dummy\"><cx:binary>{payload}</cx:binary></cx:geoCache>"));
    let pptx = wrap_pptx_with_chart_ex(&xml, false);

    let t0 = Instant::now();
    let chart = first_slide_chart(&pptx);
    let elapsed = t0.elapsed();
    assert!(matches!(chart.ex, Some(ChartEx::RegionMap(_))));
    assert!(elapsed < Duration::from_secs(3), "10 MB geoCache parse took too long: {elapsed:?}");

    let geo_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-doc-model/data/geo/world-and-japan.geo.zst");
    let size = std::fs::metadata(&geo_path).expect("bundled geo zst exists").len();
    assert!(size > 10_000 && size < 1_000_000, "bundled geo dataset size unexpected: {size} bytes");
}
