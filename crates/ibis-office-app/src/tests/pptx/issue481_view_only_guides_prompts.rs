// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #481 (design: `tasks/doc/test-design/issue-481.md`):
//! in viewing mode (`view=1` / `BaseEditor::is_view_only_window()`), the PPTX screen
//! must draw neither guide lines (from `viewProps.xml`, `presentation.xml`, slide master,
//! or slide layout) nor empty placeholder prompts / dashed frames / quick-action icons
//! (including `hasCustomPrompt="1"` and empty text boxes), while keeping populated text,
//! saved guide/placeholder data, editable-mode #84/#453 behavior, and non-slide-view
//! outputs (slideshow, thumbnails, PDF) intact.
use std::path::PathBuf;

use ibis_formats::Kind;
use ibis_ooxml::{Package, SaveOptions};

use super::Scenario;
use crate::shell::i18n::{self, Language};
use crate::shell::scenario::{drawn_texts, forget_drawn_texts};
use ibis_office_pptx::ext::*;

const TITLE: &str = "pptx.misc.click-add-title";
const SUBTITLE: &str = "pptx.misc.click-add-subtitle";
const TEXT: &str = "pptx.misc.click-add-text";
const CUSTOM_PROMPT: &str = "Custom prompt words for issue481";
const VISIBLE_BODY: &str = "Visible Body Text 481";

const NS_P15: &str = "http://schemas.microsoft.com/office/powerpoint/2012/main";
const URI_PRESENTATION: &str = "{EFAFB233-063F-42B5-8137-9DF3F51BA10A}";
const URI_MASTER: &str = "{27BBF7A9-308A-43DC-89C8-2F10F3537804}";
const URI_PAGE: &str = "{DCECCB84-F9BA-43D5-87BE-67443E8EF086}";
const REL_VIEW_PROPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps";
const CT_VIEW_PROPS: &str = "application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml";

/// All #481 scenarios (T01..T15) active in `all()`.
pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::issue481_t01_view_only_hides_all_four_guide_sources", t01_view_only_hides_all_four_guide_sources as fn()),
        ("pptx::issue481_t02_view_only_hides_all_empty_placeholder_prompts_and_chrome", t02_view_only_hides_prompts_and_chrome as fn()),
        ("pptx::issue481_t03_view_only_with_bars_visible_still_hides_guides_and_prompts", t03_view_only_with_bars_visible as fn()),
        ("pptx::issue481_t04_desktop_read_only_hides_guides_and_prompts", t04_desktop_read_only as fn()),
        ("pptx::issue481_t05_host_api_read_only_and_dynamic_toggle_updates_cache", t05_host_api_dynamic_toggle as fn()),
        ("pptx::issue481_t06_mark_as_final_and_read_only_bar_hide_guides_and_prompts", t06_mark_as_final_and_read_only_bar as fn()),
        ("pptx::issue481_t07_view_only_blocks_guide_hit_test_and_keeps_links_clickable", t07_guide_hit_and_links as fn()),
        ("pptx::issue481_t08_view_only_hides_gridlines_too", t08_view_only_hides_gridlines as fn()),
        ("pptx::issue481_t09_view_only_does_not_destroy_saved_guides_or_placeholders", t09_preserves_saved_guides_and_placeholders as fn()),
        ("pptx::issue481_t10_edge_cases_zero_guides_many_guides_zoom_and_themes", t10_edge_cases as fn()),
        ("pptx::issue481_t11_os_file_read_only_attribute_stays_editable_per_issue331", t11_os_file_read_only_stays_editable as fn()),
        ("pptx::issue481_t12_editable_mode_guides_non_regression", t12_editable_guides_non_regression as fn()),
        ("pptx::issue481_t13_editable_mode_placeholder_prompts_and_typing_non_regression", t13_editable_prompts_non_regression as fn()),
        ("pptx::issue481_t14_slideshow_and_thumbnails_never_draw_guides_or_prompts", t14_slideshow_and_thumbnails as fn()),
        ("pptx::issue481_t15_pdf_export_never_draws_guides_or_prompts", t15_pdf_export as fn()),
    ]
}

/// None waits now (#481 is implemented and T01..T10 are promoted to `all()`).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// Resets process-wide embed/host/i18n flags even when a scenario panics.
struct Restore {
    prev_lang: Language,
}

impl Restore {
    fn new() -> Self {
        crate::shell::embed::set_embed_options(false, false, false, true, true);
        Self { prev_lang: i18n::language() }
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        crate::shell::embed::set_embed_options(false, false, false, true, true);
        crate::shell::host::uninstall();
        i18n::show(self.prev_lang);
    }
}

/// OS read-only attribute RAII guard (matches `issue331_attr.rs`).
struct ReadOnlyAttr(PathBuf);

impl ReadOnlyAttr {
    fn on(path: &std::path::Path) -> Self {
        let mut perms = std::fs::metadata(path).expect("metadata").permissions();
        perms.set_readonly(true);
        std::fs::set_permissions(path, perms).expect("set readonly");
        Self(path.to_path_buf())
    }
}

impl Drop for ReadOnlyAttr {
    fn drop(&mut self) {
        if let Ok(meta) = std::fs::metadata(&self.0) {
            let mut perms = meta.permissions();
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(&self.0, perms);
        }
    }
}

#[derive(Clone, Copy)]
struct GuideSpec {
    id: u32,
    horizontal: bool,
    /// Position in 1/8 pt units (OOXML `pos`), e.g. `2880` = 360 pt = 5 in.
    pos: i32,
    color_hex: &'static str,
}

fn p15_ext_xml(uri: &str, guides: &[GuideSpec]) -> String {
    let mut s = format!(r#"<p:extLst><p:ext uri="{uri}"><p15:sldGuideLst xmlns:p15="{NS_P15}">"#);
    for g in guides {
        let orient = if g.horizontal { r#" orient="horz""# } else { "" };
        s.push_str(&format!(
            r#"<p15:guide id="{}"{orient} pos="{}" userDrawn="1"><p15:clr><a:srgbClr val="{}"/></p15:clr></p15:guide>"#,
            g.id, g.pos, g.color_hex
        ));
    }
    s.push_str("</p15:sldGuideLst></p:ext></p:extLst>");
    s
}

fn inject_before_closing_tag(xml: &str, closing: &str, snippet: &str) -> String {
    let idx = xml.rfind(closing).unwrap_or_else(|| panic!("closing tag {closing} not found"));
    format!("{}{}{}", &xml[..idx], snippet, &xml[idx..])
}

fn attach_view_props(package: &mut Package, show_guides: bool, view_guides: &[(bool, i32)]) {
    let guides_xml = if view_guides.is_empty() {
        String::new()
    } else {
        let mut g = String::from("<p:guideLst>");
        for &(horiz, pos) in view_guides {
            let orient = if horiz { r#" orient="horz""# } else { "" };
            g.push_str(&format!(r#"<p:guide{orient} pos="{pos}"/>"#));
        }
        g.push_str("</p:guideLst>");
        g
    };
    let flag = if show_guides { r#" showGuides="1""# } else { r#" showGuides="0""# };
    let vp_xml = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<p:viewPr xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
            r#"xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">"#,
            r#"<p:slideViewPr><p:cSldViewPr{flag}><p:cViewPr varScale="1">"#,
            r#"<p:scale><a:sx n="100" d="100"/><a:sy n="100" d="100"/></p:scale>"#,
            r#"<p:origin x="0" y="0"/></p:cViewPr>{guides_xml}</p:cSldViewPr></p:slideViewPr>"#,
            r#"</p:viewPr>"#
        ),
        flag = flag,
        guides_xml = guides_xml,
    );
    package.set_bytes("ppt/viewProps.xml", vp_xml.into_bytes());

    let rels_path = "ppt/_rels/presentation.xml.rels";
    let rels = String::from_utf8(package.read(rels_path).expect("presentation rels")).expect("utf8");
    if !rels.contains(REL_VIEW_PROPS) {
        let entry = format!(r#"<Relationship Id="rIdViewProps481" Type="{REL_VIEW_PROPS}" Target="viewProps.xml"/>"#);
        package.set_bytes(rels_path, inject_before_closing_tag(&rels, "</Relationships>", &entry).into_bytes());
    }

    let ct_path = "[Content_Types].xml";
    let ct = String::from_utf8(package.read(ct_path).expect("content types")).expect("utf8");
    if !ct.contains("/ppt/viewProps.xml") {
        let entry = format!(r#"<Override PartName="/ppt/viewProps.xml" ContentType="{CT_VIEW_PROPS}"/>"#);
        package.set_bytes(ct_path, inject_before_closing_tag(&ct, "</Types>", &entry).into_bytes());
    }
}

fn replace_shapes(xml: &str, shapes_xml: &str) -> String {
    if let (Some(from), Some(to_start)) = (xml.find("<p:sp>"), xml.rfind("</p:sp>")) {
        let to = to_start + "</p:sp>".len();
        format!("{}{}{}", &xml[..from], shapes_xml, &xml[to..])
    } else {
        inject_before_closing_tag(xml, "</p:spTree>", shapes_xml)
    }
}

fn ph_shape_xml(id: u32, name: &str, ty: Option<&str>, idx: u32, rect: (i64, i64, i64, i64), text: Option<&str>, custom_prompt: bool, sz: u32) -> String {
    let ty_attr = ty.map(|k| format!(r#" type="{k}""#)).unwrap_or_default();
    let custom_attr = if custom_prompt { r#" hasCustomPrompt="1""# } else { "" };
    let run = text.map(|t| format!(r#"<a:r><a:rPr lang="en-US" sz="{sz}"/><a:t>{t}</a:t></a:r>"#)).unwrap_or_default();
    let (x, y, cx, cy) = rect;
    format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>"#,
            r#"<p:nvPr><p:ph{ty_attr} idx="{idx}"{custom_attr}/></p:nvPr></p:nvSpPr>"#,
            r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm></p:spPr>"#,
            r#"<p:txBody><a:bodyPr/><a:lstStyle><a:lvl1pPr><a:defRPr sz="{sz}"/></a:lvl1pPr></a:lstStyle>"#,
            r#"<a:p>{run}<a:endParaRPr lang="en-US" sz="{sz}"/></a:p></p:txBody></p:sp>"#
        ),
        id = id,
        name = name,
        ty_attr = ty_attr,
        idx = idx,
        custom_attr = custom_attr,
        x = x,
        y = y,
        cx = cx,
        cy = cy,
        sz = sz,
        run = run,
    )
}

fn empty_textbox_xml(id: u32, name: &str, rect: (i64, i64, i64, i64)) -> String {
    let (x, y, cx, cy) = rect;
    format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>"#,
            r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>"#,
            r#"<p:txBody><a:bodyPr wrap="none"/><a:lstStyle/><a:p><a:endParaRPr lang="en-US"/></a:p></p:txBody></p:sp>"#
        ),
        id = id,
        name = name,
        x = x,
        y = y,
        cx = cx,
        cy = cy,
    )
}

/// Pure white slide deck with guides from `presentation.xml` (red `#FF0000`),
/// `slideMaster1.xml` (green `#00CC00`), `slideLayout1.xml` (blue `#0066FF`),
/// and `viewProps.xml` (`showGuides="1"`, `p:guideLst`).
fn deck_all_four_guide_sources() -> Vec<u8> {
    let mut package = Package::open(ibis_formats::blank_file(Kind::Presentation).expect("blank")).expect("pkg");
    // Empty slide shapes so every non-white pixel on the slide comes from guides.
    for part in ["ppt/slideLayouts/slideLayout1.xml", "ppt/slides/slide1.xml"] {
        let xml = String::from_utf8(package.read(part).expect(part)).expect("utf8");
        package.set_bytes(part, replace_shapes(&xml, "").into_bytes());
    }
    // 1. viewProps.xml (showGuides="1" + p:guideLst matching presentation.xml positions, as PowerPoint writes)
    attach_view_props(&mut package, true, &[(false, 2400), (true, 1800)]);
    // 2. presentation.xml p15:sldGuideLst (vivid red #FF0000)
    let pres_xml = String::from_utf8(package.read("ppt/presentation.xml").expect("pres")).expect("utf8");
    let pres_ext = p15_ext_xml(
        URI_PRESENTATION,
        &[
            GuideSpec { id: 1, horizontal: false, pos: 2400, color_hex: "FF0000" },
            GuideSpec { id: 2, horizontal: true, pos: 1800, color_hex: "FF0000" },
        ],
    );
    package.set_bytes("ppt/presentation.xml", inject_before_closing_tag(&pres_xml, "</p:presentation>", &pres_ext).into_bytes());
    // 3. slideMaster1.xml p15:sldGuideLst (vivid green #00CC00)
    let master_xml = String::from_utf8(package.read("ppt/slideMasters/slideMaster1.xml").expect("master")).expect("utf8");
    let master_ext = p15_ext_xml(
        URI_MASTER,
        &[GuideSpec { id: 10, horizontal: false, pos: 4200, color_hex: "00CC00" }],
    );
    package.set_bytes("ppt/slideMasters/slideMaster1.xml", inject_before_closing_tag(&master_xml, "</p:sldMaster>", &master_ext).into_bytes());
    // 4. slideLayout1.xml p15:sldGuideLst (vivid blue #0066FF)
    let layout_xml = String::from_utf8(package.read("ppt/slideLayouts/slideLayout1.xml").expect("layout")).expect("utf8");
    let layout_ext = p15_ext_xml(
        URI_PAGE,
        &[GuideSpec { id: 20, horizontal: true, pos: 3000, color_hex: "0066FF" }],
    );
    package.set_bytes("ppt/slideLayouts/slideLayout1.xml", inject_before_closing_tag(&layout_xml, "</p:sldLayout>", &layout_ext).into_bytes());
    package.save(SaveOptions::default()).expect("save")
}

/// Deck with ONLY `ppt/viewProps.xml` (`showGuides="1"`, `p:guideLst`, default grey `#A4A3A4`, no `p15:sldGuideLst`).
fn deck_view_props_guides_only() -> Vec<u8> {
    let mut package = Package::open(ibis_formats::blank_file(Kind::Presentation).expect("blank")).expect("pkg");
    for part in ["ppt/slideLayouts/slideLayout1.xml", "ppt/slides/slide1.xml"] {
        let xml = String::from_utf8(package.read(part).expect(part)).expect("utf8");
        package.set_bytes(part, replace_shapes(&xml, "").into_bytes());
    }
    attach_view_props(&mut package, true, &[(false, 2880), (true, 2160)]);
    package.save(SaveOptions::default()).expect("save")
}

/// Deck combining vivid red guides + all empty placeholder kinds + empty textbox + one populated placeholder.
fn deck_guides_and_placeholders() -> Vec<u8> {
    let mut package = Package::open(ibis_formats::blank_file(Kind::Presentation).expect("blank")).expect("pkg");
    // Layout placeholders (including custom prompt on idx=15).
    let layout_shapes = [
        ph_shape_xml(2, "Title PH", Some("title"), 11, (400_000, 300_000, 5_000_000, 900_000), None, false, 2400),
        ph_shape_xml(3, "SubTitle PH", Some("subTitle"), 12, (6_000_000, 300_000, 5_000_000, 900_000), None, false, 2000),
        ph_shape_xml(4, "Body PH", Some("body"), 13, (400_000, 1_500_000, 5_000_000, 2_200_000), None, false, 1800),
        ph_shape_xml(5, "Untyped PH", None, 14, (6_000_000, 1_500_000, 5_000_000, 1_000_000), None, false, 1700),
        ph_shape_xml(6, "Custom PH", Some("obj"), 15, (6_000_000, 2_700_000, 5_000_000, 1_000_000), Some(CUSTOM_PROMPT), true, 1600),
        ph_shape_xml(7, "Filled PH", Some("body"), 16, (400_000, 4_200_000, 5_000_000, 1_200_000), None, false, 1900),
    ]
    .concat();
    let slide_shapes = [
        ph_shape_xml(2, "Title PH", Some("title"), 11, (400_000, 300_000, 5_000_000, 900_000), None, false, 2400),
        ph_shape_xml(3, "SubTitle PH", Some("subTitle"), 12, (6_000_000, 300_000, 5_000_000, 900_000), None, false, 2000),
        ph_shape_xml(4, "Body PH", Some("body"), 13, (400_000, 1_500_000, 5_000_000, 2_200_000), None, false, 1800),
        ph_shape_xml(5, "Untyped PH", None, 14, (6_000_000, 1_500_000, 5_000_000, 1_000_000), None, false, 1700),
        ph_shape_xml(6, "Custom PH", Some("obj"), 15, (6_000_000, 2_700_000, 5_000_000, 1_000_000), None, false, 1600),
        ph_shape_xml(7, "Filled PH", Some("body"), 16, (400_000, 4_200_000, 5_000_000, 1_200_000), Some(VISIBLE_BODY), false, 1900),
        empty_textbox_xml(8, "Empty TextBox", (6_000_000, 4_200_000, 5_000_000, 1_200_000)),
    ]
    .concat();
    let layout_xml = String::from_utf8(package.read("ppt/slideLayouts/slideLayout1.xml").expect("layout")).expect("utf8");
    package.set_bytes("ppt/slideLayouts/slideLayout1.xml", replace_shapes(&layout_xml, &layout_shapes).into_bytes());
    let slide_xml = String::from_utf8(package.read("ppt/slides/slide1.xml").expect("slide1")).expect("utf8");
    package.set_bytes("ppt/slides/slide1.xml", replace_shapes(&slide_xml, &slide_shapes).into_bytes());

    attach_view_props(&mut package, true, &[(false, 2400), (true, 1800)]);
    let pres_xml = String::from_utf8(package.read("ppt/presentation.xml").expect("pres")).expect("utf8");
    let pres_ext = p15_ext_xml(
        URI_PRESENTATION,
        &[
            GuideSpec { id: 1, horizontal: false, pos: 2400, color_hex: "FF0000" },
            GuideSpec { id: 2, horizontal: true, pos: 1800, color_hex: "FF0000" },
        ],
    );
    package.set_bytes("ppt/presentation.xml", inject_before_closing_tag(&pres_xml, "</p:presentation>", &pres_ext).into_bytes());
    package.save(SaveOptions::default()).expect("save")
}

/// Deck with empty placeholders (`title` + `body` with quick-action icons) + empty textbox ONLY
/// (no populated shapes, no guides) to inspect dashed borders, prompts, and quick-action icons.
fn deck_empty_frames_only() -> Vec<u8> {
    let mut package = Package::open(ibis_formats::blank_file(Kind::Presentation).expect("blank")).expect("pkg");
    let layout_shapes = [
        ph_shape_xml(2, "Title PH", Some("title"), 11, (1_000_000, 400_000, 6_000_000, 1_000_000), None, false, 2400),
        ph_shape_xml(3, "Body PH", Some("body"), 12, (1_000_000, 1_700_000, 6_000_000, 2_200_000), None, false, 1800),
    ]
    .concat();
    let slide_shapes = [
        ph_shape_xml(2, "Title PH", Some("title"), 11, (1_000_000, 400_000, 6_000_000, 1_000_000), None, false, 2400),
        ph_shape_xml(3, "Body PH", Some("body"), 12, (1_000_000, 1_700_000, 6_000_000, 2_200_000), None, false, 1800),
        empty_textbox_xml(8, "Empty TextBox", (1_000_000, 4_200_000, 6_000_000, 1_000_000)),
    ]
    .concat();
    let layout_xml = String::from_utf8(package.read("ppt/slideLayouts/slideLayout1.xml").expect("layout")).expect("utf8");
    package.set_bytes("ppt/slideLayouts/slideLayout1.xml", replace_shapes(&layout_xml, &layout_shapes).into_bytes());
    let slide_xml = String::from_utf8(package.read("ppt/slides/slide1.xml").expect("slide1")).expect("utf8");
    package.set_bytes("ppt/slides/slide1.xml", replace_shapes(&slide_xml, &slide_shapes).into_bytes());
    package.save(SaveOptions::default()).expect("save")
}

/// Deck with zero guides (`showGuides="0"`) and zero shapes.
fn deck_zero_guides_blank() -> Vec<u8> {
    let mut package = Package::open(ibis_formats::blank_file(Kind::Presentation).expect("blank")).expect("pkg");
    for part in ["ppt/slideLayouts/slideLayout1.xml", "ppt/slides/slide1.xml"] {
        let xml = String::from_utf8(package.read(part).expect(part)).expect("utf8");
        package.set_bytes(part, replace_shapes(&xml, "").into_bytes());
    }
    attach_view_props(&mut package, false, &[]);
    package.save(SaveOptions::default()).expect("save")
}

/// Deck with 12 vivid red guides (6 vertical + 6 horizontal) and mixed empty/populated placeholders.
fn deck_many_guides() -> Vec<u8> {
    let mut package = Package::open(deck_guides_and_placeholders()).expect("pkg");
    let mut guides = Vec::new();
    let mut vp_guides = Vec::new();
    for i in 0..6u32 {
        let vx = 800 + (i as i32) * 800;
        let hy = 600 + (i as i32) * 500;
        guides.push(GuideSpec { id: 100 + i, horizontal: false, pos: vx, color_hex: "FF0000" });
        guides.push(GuideSpec { id: 200 + i, horizontal: true, pos: hy, color_hex: "FF0000" });
        vp_guides.push((false, vx));
        vp_guides.push((true, hy));
    }
    attach_view_props(&mut package, true, &vp_guides);
    let pres_xml = String::from_utf8(package.read("ppt/presentation.xml").expect("pres")).expect("utf8");
    // Strip previous extLst to replace with 12 guides.
    let stripped = match (pres_xml.find("<p:extLst>"), pres_xml.rfind("</p:extLst>")) {
        (Some(a), Some(b)) => format!("{}{}", &pres_xml[..a], &pres_xml[b + "</p:extLst>".len()..]),
        _ => pres_xml,
    };
    let ext = p15_ext_xml(URI_PRESENTATION, &guides);
    package.set_bytes("ppt/presentation.xml", inject_before_closing_tag(&stripped, "</p:presentation>", &ext).into_bytes());
    package.save(SaveOptions::default()).expect("save")
}

/// Two-slide deck where Slide 1 has a red vertical guide through the middle of a clickable
/// `nextslide` link shape so clicking on the overlapping point tests guide hit-test vs link click.
fn deck_guide_over_next_slide_link() -> Vec<u8> {
    let mut bytes = deck_zero_guides_blank();
    // Add a second slide cleanly via ibis_formats open + duplicate + save.
    let opened = ibis_formats::open(bytes).expect("open blank");
    let mut doc = ibis_doc_model::Document::new(opened.presentation.clone());
    let slide1_id = doc.presentation().slides[0].id;
    let slide2_id = doc.ids().new_slide_id();
    let mut slide2 = doc.presentation().slides[0].clone();
    slide2.id = slide2_id;
    doc.execute(vec![ibis_doc_model::Command::InsertSlide { index: 1, slide: slide2 }]).expect("insert slide 2");
    // Put a shape with a `NextSlide` link centered at x=2400 (1/8 pt) = 3,810,000 EMU, y=1800 = 2,857,500 EMU.
    let shape_id = doc.ids().new_shape_id();
    let mut box_shape = ibis_doc_model::Shape::text_box(
        shape_id,
        ibis_doc_model::EmuRect::new(2_500_000, 2_000_000, 3_000_000, 1_600_000),
        "Jump to slide 2",
    );
    if let Some(body) = box_shape.text_body_mut() {
        for p in &mut body.paragraphs {
            for r in &mut p.runs {
                r.style.link = Some(ibis_doc_model::SlideLink::NextSlide);
            }
        }
    }
    doc.execute(vec![
        ibis_doc_model::Command::InsertShape { slide: slide1_id, shapes: vec![(0, box_shape)] },
        ibis_doc_model::Command::SetShapeLink { slide: slide1_id, shape: shape_id, link: Some(ibis_doc_model::SlideLink::NextSlide) },
    ]).expect("insert link shape");
    bytes = opened.source.save(doc.presentation(), ibis_formats::SaveOptions::default()).expect("save 2 slides");

    let mut package = Package::open(bytes).expect("pkg");
    attach_view_props(&mut package, true, &[(false, 2400)]);
    let pres_xml = String::from_utf8(package.read("ppt/presentation.xml").expect("pres")).expect("utf8");
    let ext = p15_ext_xml(
        URI_PRESENTATION,
        &[GuideSpec { id: 1, horizontal: false, pos: 2400, color_hex: "FF0000" }],
    );
    package.set_bytes("ppt/presentation.xml", inject_before_closing_tag(&pres_xml, "</p:presentation>", &ext).into_bytes());
    package.save(SaveOptions::default()).expect("save")
}

fn write_temp_pptx(bytes: &[u8], tag: &str) -> PathBuf {
    let dir = crate::test_support::private_dir(&format!("issue481_{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create dir");
    let path = dir.join("deck.pptx");
    std::fs::write(&path, bytes).expect("write deck");
    path
}

fn open_deck(bytes: &[u8], tag: &str) -> Scenario {
    let path = write_temp_pptx(bytes, tag);
    let mut s = Scenario::open(path.to_str().expect("path"));
    // Match production `BaseEditor::apply_opened` -> `Presentation::file_opened` -> `take_view_grid_from_file`.
    s.update(|e, _, cx| {
        e.take_view_grid_from_file();
        cx.notify();
    });
    s
}

/// Logical-to-captured-pixel rectangle of the active slide (`inset_px` shrinks inside the slide border).
fn slide_pixel_rect(s: &mut Scenario, inset_px: f32) -> (u32, Vec<u8>, (u32, u32, u32, u32)) {
    s.settle();
    s.draw_once();
    let (w, rgba) = s.picture();
    let h = (rgba.len() / 4) as u32 / w.max(1);
    let (vp_w, origin, size_px) = s.update(|e, window, _| {
        let vp = window.viewport_size();
        let layout = e.slide_layout().expect("slide laid out");
        let sz = e.presentation().size_of(e.slide());
        (
            f32::from(vp.width).max(1.0),
            (f32::from(layout.origin.x), f32::from(layout.origin.y)),
            (f32::from(layout.to_px(sz.width)), f32::from(layout.to_px(sz.height))),
        )
    });
    let dpr = w as f32 / vp_w;
    let x0 = ((origin.0 + inset_px) * dpr).round().max(0.0) as u32;
    let y0 = ((origin.1 + inset_px) * dpr).round().max(0.0) as u32;
    let x1 = ((origin.0 + size_px.0 - inset_px) * dpr).round().clamp(x0 as f32, w as f32) as u32;
    let y1 = ((origin.1 + size_px.1 - inset_px) * dpr).round().clamp(y0 as f32, h as f32) as u32;
    (w, rgba, (x0, y0, x1, y1))
}

fn count_pixels(w: u32, rgba: &[u8], rect: (u32, u32, u32, u32), pred: impl Fn(u8, u8, u8) -> bool) -> usize {
    let (x0, y0, x1, y1) = rect;
    let mut n = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * w + x) * 4) as usize;
            if pred(rgba[i], rgba[i + 1], rgba[i + 2]) {
                n += 1;
            }
        }
    }
    n
}

fn is_red_guide(r: u8, g: u8, b: u8) -> bool {
    r >= 200 && g <= 70 && b <= 70
}

fn is_green_guide(r: u8, g: u8, b: u8) -> bool {
    g >= 150 && r <= 70 && b <= 70
}

fn is_blue_guide(r: u8, g: u8, b: u8) -> bool {
    b >= 200 && r <= 70 && g <= 140
}

fn is_non_white(r: u8, g: u8, b: u8) -> bool {
    r < 245 || g < 245 || b < 245
}

fn red_guide_pixels_on_slide(s: &mut Scenario) -> usize {
    let (w, rgba, rect) = slide_pixel_rect(s, 4.0);
    count_pixels(w, &rgba, rect, is_red_guide)
}

/// Draws a fresh frame with the text layout cache cleared so `drawn_texts()` captures every text run painted on the slide.
fn fresh_drawn_texts(s: &mut Scenario) -> Vec<String> {
    s.settle();
    ibis_office_render::shape_view::text_system_replaced();
    forget_drawn_texts();
    s.draw_once();
    let _ = s.picture();
    drawn_texts()
}

/// Returns all standard placeholder prompt strings (across all 20 languages) plus `CUSTOM_PROMPT` found in `drawn`.
fn found_prompts(drawn: &[String]) -> Vec<String> {
    let prev = i18n::language();
    let mut found = Vec::new();
    for lang in Language::ALL {
        i18n::show(lang);
        for key in [TITLE, SUBTITLE, TEXT] {
            let text = i18n::text(key).to_string();
            if drawn.iter().any(|t| t == &text) {
                found.push(text);
            }
        }
    }
    i18n::show(prev);
    if drawn.iter().any(|t| t == CUSTOM_PROMPT) {
        found.push(CUSTOM_PROMPT.to_string());
    }
    found.sort();
    found.dedup();
    found
}

/// Counts dark-grey quick-action icon pixels (`#5F6368` icon glyph) inside the center band
/// of the empty `body` placeholder (`(400_000, 1_500_000, 5_000_000, 2_200_000)` in `deck_guides_and_placeholders`).
fn placeholder_icon_pixels(s: &mut Scenario) -> usize {
    s.settle();
    s.draw_once();
    let (w, rgba) = s.picture();
    let h = (rgba.len() / 4) as u32 / w.max(1);
    let (vp_w, rx0, ry0, rx1, ry1) = s.update(|e, window, _| {
        let vp = window.viewport_size();
        let layout = e.slide_layout().expect("slide laid out");
        // Center band of Body PH (x: 1.4M..4.4M, y: 2.2M..3.0M EMU) — clear of top prompt text and outer dashed border.
        let x0 = f32::from(layout.origin.x + layout.to_px(1_400_000));
        let y0 = f32::from(layout.origin.y + layout.to_px(2_200_000));
        let x1 = f32::from(layout.origin.x + layout.to_px(4_400_000));
        let y1 = f32::from(layout.origin.y + layout.to_px(3_000_000));
        (f32::from(vp.width).max(1.0), x0, y0, x1, y1)
    });
    let dpr = w as f32 / vp_w;
    let rect = (
        (rx0 * dpr).round().max(0.0) as u32,
        (ry0 * dpr).round().max(0.0) as u32,
        (rx1 * dpr).round().clamp(0.0, w as f32) as u32,
        (ry1 * dpr).round().clamp(0.0, h as f32) as u32,
    );
    // Quick-action buttons use `#5F6368` glyph on `#F8F9FA` bg with `#D0D5DD` border (all neutral grey, never red).
    count_pixels(w, &rgba, rect, |r, g, b| {
        let max_c = r.max(g).max(b);
        let min_c = r.min(g).min(b);
        (max_c - min_c) <= 20 && r <= 180
    })
}

/// T01: `?view=1&menuBar=0&toolBar=0` hides guides from all 4 OOXML sources
/// (`viewProps.xml`, `presentation.xml`, `slideMaster1.xml`, `slideLayout1.xml`).
fn t01_view_only_hides_all_four_guide_sources() {
    let _restore = Restore::new();
    crate::shell::embed::set_embed_options(false, false, true, false, false);

    // 1. All 4 sources together: vivid red (presentation), green (master), blue (layout) + viewProps grey.
    {
        let mut s = open_deck(&deck_all_four_guide_sources(), "t01_all4");
        assert!(s.with(|e, _| e.is_view_only_window()), "view=1 must report is_view_only_window() == true");
        let (w, rgba, rect) = slide_pixel_rect(&mut s, 4.0);
        let red = count_pixels(w, &rgba, rect, is_red_guide);
        let green = count_pixels(w, &rgba, rect, is_green_guide);
        let blue = count_pixels(w, &rgba, rect, is_blue_guide);
        let any_non_white = count_pixels(w, &rgba, rect, is_non_white);
        assert_eq!(red, 0, "presentation.xml p15:sldGuideLst red guide pixels must be 0 in view=1");
        assert_eq!(green, 0, "slideMaster1.xml master guide pixels must be 0 in view=1");
        assert_eq!(blue, 0, "slideLayout1.xml layout guide pixels must be 0 in view=1");
        assert_eq!(any_non_white, 0, "no guide pixels (including viewProps grey) should be drawn on blank white slide in view=1");
    }

    // 2. viewProps.xml `p:guideLst` alone (no `p15:sldGuideLst`).
    {
        let mut s_vp = open_deck(&deck_view_props_guides_only(), "t01_vp");
        assert!(!s_vp.with(|e, _| e.presentation().guides.is_empty()), "viewProps guides must still be loaded in model");
        let (w2, rgba2, rect2) = slide_pixel_rect(&mut s_vp, 4.0);
        let vp_px = count_pixels(w2, &rgba2, rect2, is_non_white);
        assert_eq!(vp_px, 0, "viewProps.xml p:guideLst guides must not be drawn in view=1");
    }
}

/// T02: `?view=1&menuBar=0&toolBar=0` hides all empty placeholder prompts (20 languages + `hasCustomPrompt`),
/// quick-action insert icons, and dashed borders on empty placeholders/text boxes while keeping populated text visible.
fn t02_view_only_hides_prompts_and_chrome() {
    let _restore = Restore::new();
    crate::shell::embed::set_embed_options(false, false, true, false, false);

    {
        let mut s = open_deck(&deck_guides_and_placeholders(), "t02_prompts");
        for lang in [Language::English, Language::Japanese] {
            i18n::show(lang);
            s.update(|_, w, cx| {
                w.refresh();
                cx.notify();
            });
            let drawn = fresh_drawn_texts(&mut s);
            let prompts = found_prompts(&drawn);
            assert!(prompts.is_empty(), "{}: empty placeholder prompts must be hidden in view=1, got {prompts:?}", lang.code());
            assert!(drawn.iter().any(|t| t.contains(VISIBLE_BODY)), "{}: populated placeholder text must stay visible, got {drawn:?}", lang.code());
            assert_eq!(placeholder_icon_pixels(&mut s), 0, "{}: placeholder quick-action icons must be hidden in view=1", lang.code());
        }
    }

    // Empty placeholders (title + body with quick-action icons) + empty text box only on white slide
    // -> zero dashed border / prompt / quick-action icon pixels in view=1.
    {
        let mut s_frames = open_deck(&deck_empty_frames_only(), "t02_frames");
        let (w, rgba, rect) = slide_pixel_rect(&mut s_frames, 4.0);
        let frame_px = count_pixels(w, &rgba, rect, is_non_white);
        assert_eq!(frame_px, 0, "empty placeholder & empty text box dashed borders/prompts/icons must draw 0 non-white pixels in view=1");
    }
}

/// T03: `?view=1` with menu bar and toolbar visible (`menuBar=1, toolBar=1`) still hides guides, prompts, and icons.
fn t03_view_only_with_bars_visible() {
    let _restore = Restore::new();
    crate::shell::embed::set_embed_options(false, false, true, true, true);

    let mut s = open_deck(&deck_guides_and_placeholders(), "t03_bars");
    assert!(s.with(|e, _| e.is_view_only_window()));
    assert_eq!(red_guide_pixels_on_slide(&mut s), 0, "guides must be hidden in ?view=1 even when bars are shown");
    let drawn = fresh_drawn_texts(&mut s);
    assert!(found_prompts(&drawn).is_empty(), "prompts must be hidden in ?view=1 even when bars are shown");
    assert!(drawn.iter().any(|t| t.contains(VISIBLE_BODY)), "populated text must stay visible");
    assert_eq!(placeholder_icon_pixels(&mut s), 0, "placeholder icons must be hidden in ?view=1");
}

/// T04: Desktop `--read-only` (`editor.read_only = true`) hides guides, prompts, and icons.
fn t04_desktop_read_only() {
    let _restore = Restore::new();
    let mut s = open_deck(&deck_guides_and_placeholders(), "t04_desktop_ro");
    s.update(|e, w, cx| {
        e.read_only = true;
        w.refresh();
        cx.notify();
    });
    assert!(s.with(|e, _| e.is_view_only_window()), "editor.read_only must imply is_view_only_window()");
    assert_eq!(red_guide_pixels_on_slide(&mut s), 0, "desktop --read-only must hide guides");
    let drawn = fresh_drawn_texts(&mut s);
    assert!(found_prompts(&drawn).is_empty(), "desktop --read-only must hide empty placeholder prompts");
    assert!(drawn.iter().any(|t| t.contains(VISIBLE_BODY)), "populated text must stay visible");
    assert_eq!(placeholder_icon_pixels(&mut s), 0, "desktop --read-only must hide placeholder icons");
}

/// T05: Host API `host_load(..., read_only=true)` and 3-round dynamic `host_set_read_only(false <-> true)`
/// immediately toggle guides/prompts/icons without stale `EditedSlideKey` cache artifacts.
fn t05_host_api_dynamic_toggle() {
    let _restore = Restore::new();
    let bytes = deck_guides_and_placeholders();
    let mut s = open_deck(&deck_zero_guides_blank(), "t05_host");
    s.update(move |e, w, cx| {
        e.host_load("issue481.pptx".into(), bytes, "v1".into(), None, true, None, true, w, cx).expect("host_load");
    });

    for round in 0..3 {
        // Read-only phase: hidden.
        assert!(s.with(|e, _| e.is_view_only_window()), "round {round}: read-only expected");
        assert_eq!(red_guide_pixels_on_slide(&mut s), 0, "round {round}: guides must vanish when read_only=true");
        let drawn_ro = fresh_drawn_texts(&mut s);
        assert!(found_prompts(&drawn_ro).is_empty(), "round {round}: prompts must vanish when read_only=true");
        assert_eq!(placeholder_icon_pixels(&mut s), 0, "round {round}: icons must vanish when read_only=true");

        // Editable phase: visible again (cache must invalidate immediately).
        s.update(|e, w, cx| e.host_set_read_only(false, None, w, cx));
        assert!(!s.with(|e, _| e.is_view_only_window()), "round {round}: editable expected");
        assert!(red_guide_pixels_on_slide(&mut s) > 0, "round {round}: guides must reappear when read_only=false");
        let drawn_ed = fresh_drawn_texts(&mut s);
        assert!(!found_prompts(&drawn_ed).is_empty(), "round {round}: prompts must reappear when read_only=false");
        assert!(placeholder_icon_pixels(&mut s) > 0, "round {round}: icons must reappear when read_only=false");

        // Back to read-only for next round.
        s.update(|e, w, cx| e.host_set_read_only(true, Some("locked".into()), w, cx));
    }
}

/// T06: PPTX `mark_as_final` and `#460` `read_only_bar` hide guides/prompts/icons, and lifting them restores both.
fn t06_mark_as_final_and_read_only_bar() {
    let _restore = Restore::new();
    let mut s = open_deck(&deck_guides_and_placeholders(), "t06_final_robar");
    // Baseline: editable -> visible.
    assert!(red_guide_pixels_on_slide(&mut s) > 0, "baseline editable must show guides");
    assert!(!found_prompts(&fresh_drawn_texts(&mut s)).is_empty(), "baseline editable must show prompts");
    assert!(placeholder_icon_pixels(&mut s) > 0, "baseline editable must show placeholder icons");

    // 1. Mark as Final via menu toggle.
    s.menu("pptx.mark-as-final");
    assert!(s.with(|e, _| e.is_pptx_mark_as_final() && e.is_view_only_window()));
    assert_eq!(red_guide_pixels_on_slide(&mut s), 0, "mark_as_final must hide guides");
    assert!(found_prompts(&fresh_drawn_texts(&mut s)).is_empty(), "mark_as_final must hide prompts");
    assert_eq!(placeholder_icon_pixels(&mut s), 0, "mark_as_final must hide icons");

    // Lift Mark as Final.
    s.menu("pptx.mark-as-final");
    assert!(!s.with(|e, _| e.is_view_only_window()));
    assert!(red_guide_pixels_on_slide(&mut s) > 0, "lifting mark_as_final must restore guides");
    assert!(!found_prompts(&fresh_drawn_texts(&mut s)).is_empty(), "lifting mark_as_final must restore prompts");

    // 2. `#460` recommended read-only bar.
    s.update(|e, w, cx| {
        e.set_read_only_bar(true, w);
        cx.notify();
    });
    assert!(s.with(|e, _| e.read_only_bar && e.is_view_only_window()));
    assert_eq!(red_guide_pixels_on_slide(&mut s), 0, "read_only_bar must hide guides");
    assert!(found_prompts(&fresh_drawn_texts(&mut s)).is_empty(), "read_only_bar must hide prompts");
    assert_eq!(placeholder_icon_pixels(&mut s), 0, "read_only_bar must hide icons");

    // Lift read_only_bar.
    s.update(|e, w, cx| e.lift_read_only_bar(w, cx));
    assert!(!s.with(|e, _| e.is_view_only_window()));
    assert!(red_guide_pixels_on_slide(&mut s) > 0, "lifting read_only_bar must restore guides");
    assert!(!found_prompts(&fresh_drawn_texts(&mut s)).is_empty(), "lifting read_only_bar must restore prompts");
}

/// T07: In view-only mode, dragging on a guide's coordinate does not move/grab it, and clicking where a guide
/// overlaps a `NextSlide` hyperlink still follows the link to Slide 2.
fn t07_guide_hit_and_links() {
    let _restore = Restore::new();
    crate::shell::embed::set_embed_options(false, false, true, false, false);

    let mut s = open_deck(&deck_guide_over_next_slide_link(), "t07_hit_link");
    assert!(s.with(|e, _| e.is_view_only_window()));
    let guides_before = s.with(|e, _| e.presentation().guides.clone());
    assert_eq!(guides_before.len(), 1);
    let guide_x_emu = guides_before[0].emu();
    let (drag_pt, click_pt) = s.with(|e, _| {
        let layout = e.slide_layout().expect("layout");
        // Drag on the vertical guide above the link box (y=800_000) so the drag test does not trigger the link on mouse-down;
        // then click directly where the vertical guide overlaps the link box (y=2_800_000).
        let drag_y = 800_000;
        let click_y = 2_800_000;
        let x = f32::from(layout.origin.x + layout.to_px(guide_x_emu));
        ((x, f32::from(layout.origin.y + layout.to_px(drag_y))), (x, f32::from(layout.origin.y + layout.to_px(click_y))))
    });

    // Drag across the hidden guide position: guides must remain completely untouched.
    s.drag(drag_pt, (drag_pt.0 + 80.0, drag_pt.1));
    assert_eq!(s.with(|e, _| e.presentation().guides.clone()), guides_before, "guide must not move on drag in view=1");

    // Single click on the exact guide-over-link point must follow the NextSlide link to slide index 1.
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(0), "start on slide 1");
    s.click((click_pt.0, click_pt.1));
    assert_eq!(s.with(|e, _| e.presentation().slide_index(e.current_slide)), Some(1), "hidden guide must not intercept link click in view=1");
}

/// T08: Turning gridlines on in editable mode and switching to read-only hides gridlines too; returning to editable restores them.
fn t08_view_only_hides_gridlines() {
    let _restore = Restore::new();
    let mut s = open_deck(&deck_zero_guides_blank(), "t08_gridlines");
    s.menu("pptx.gridlines");
    assert!(s.with(|e, _| e.is_pptx_gridlines_enabled()));
    let (w1, rgba1, rect1) = slide_pixel_rect(&mut s, 6.0);
    assert!(count_pixels(w1, &rgba1, rect1, is_non_white) > 0, "editable mode with gridlines ON must draw grid pixels");

    s.update(|e, w, cx| e.host_set_read_only(true, None, w, cx));
    assert!(s.with(|e, _| e.is_view_only_window()));
    let (w2, rgba2, rect2) = slide_pixel_rect(&mut s, 6.0);
    assert_eq!(count_pixels(w2, &rgba2, rect2, is_non_white), 0, "gridlines must be hidden in view-only mode");

    s.update(|e, w, cx| e.host_set_read_only(false, None, w, cx));
    let (w3, rgba3, rect3) = slide_pixel_rect(&mut s, 6.0);
    assert!(count_pixels(w3, &rgba3, rect3, is_non_white) > 0, "gridlines must reappear when returning to editable mode");
}

/// T09 (unaffected settings & file data preserved): opening in view-only hides guides/prompts visually
/// WITHOUT mutating `presentation().guides`, `master_guides`, `layout.guides`, `view_grid.show_guides`,
/// `shape_edit.guides`, or placeholders, and saving/reopening in editable mode restores everything.
fn t09_preserves_saved_guides_and_placeholders() {
    let _restore = Restore::new();
    crate::shell::embed::set_embed_options(false, false, true, false, false);

    let mut s = open_deck(&deck_all_four_guide_sources(), "t09_preserve");
    // Visually hidden in view=1.
    assert_eq!(red_guide_pixels_on_slide(&mut s), 0, "guides must be visually hidden in view=1");
    // Underlying model & view flag remain completely intact.
    let (guides_len, show_guides_flag, shape_edit_guides, master_len, layout_len) = s.with(|e, _| {
        let pres = e.presentation();
        let l = pres.layouts.first().expect("layout");
        (pres.guides.len(), pres.view_grid.show_guides, e.is_pptx_guides_enabled(), l.master_guides.len(), l.guides.len())
    });
    assert_eq!(guides_len, 2, "presentation guides preserved");
    assert!(show_guides_flag, "view_grid.show_guides preserved");
    assert!(shape_edit_guides, "shape_edit.guides preserved");
    assert_eq!(master_len, 1, "master guides preserved");
    assert_eq!(layout_len, 1, "layout guides preserved");

    // Save a copy while view=1, turn off view=1, reopen -> guides reappear intact.
    let saved_path = s.save_as("issue481-t09-copy.pptx");
    drop(s);
    crate::shell::embed::set_embed_options(false, false, false, true, true);
    let mut s2 = Scenario::open(saved_path.to_str().expect("saved path"));
    s2.update(|e, _, cx| {
        e.take_view_grid_from_file();
        cx.notify();
    });
    assert!(!s2.with(|e, _| e.is_view_only_window()));
    assert_eq!(s2.with(|e, _| e.presentation().guides.len()), 2, "saved copy keeps presentation guides");
    assert!(s2.with(|e, _| e.presentation().view_grid.show_guides), "saved copy keeps showGuides=1");
    assert!(red_guide_pixels_on_slide(&mut s2) > 0, "reopened in editable mode shows red guides again");
}

/// T10 (edge cases): zero guides / blank slide (no crash), 12 guides, zoom 50%/150%, light/dark theme in view=1.
fn t10_edge_cases() {
    let _restore = Restore::new();
    crate::shell::embed::set_embed_options(false, false, true, false, false);

    // 1. Zero guides + zero shapes: clean white slide, no panic.
    {
        let mut s0 = open_deck(&deck_zero_guides_blank(), "t10_zero");
        let (w0, rgba0, rect0) = slide_pixel_rect(&mut s0, 4.0);
        assert_eq!(count_pixels(w0, &rgba0, rect0, is_non_white), 0);
    }

    // 2. 12 guides + placeholders across zoom levels and light/dark themes.
    {
        let mut s12 = open_deck(&deck_many_guides(), "t10_many");
        for theme in [gpui_kit::component::ThemeMode::Light, gpui_kit::component::ThemeMode::Dark] {
            s12.update(move |_, w, cx| gpui_kit::component::Theme::change(theme, Some(w), cx));
            for zoom in [Some(0.5), Some(1.5), None] {
                s12.update(move |e, w, cx| e.set_zoom(zoom, w, cx));
                assert_eq!(red_guide_pixels_on_slide(&mut s12), 0, "theme={theme:?} zoom={zoom:?}: 12 guides must draw 0 red pixels in view=1");
                let drawn = fresh_drawn_texts(&mut s12);
                assert!(found_prompts(&drawn).is_empty(), "theme={theme:?} zoom={zoom:?}: prompts must be hidden");
                assert!(drawn.iter().any(|t| t.contains(VISIBLE_BODY)), "theme={theme:?} zoom={zoom:?}: visible text kept");
            }
        }
        s12.update(|_, w, cx| gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Light, Some(w), cx));
    }
}

/// T11 (non-regression of #331): OS file read-only attribute stays editable (`is_view_only_window() == false`),
/// so guides and empty placeholder prompts remain visible and placeholders accept typing.
fn t11_os_file_read_only_stays_editable() {
    let _restore = Restore::new();
    let mut s = open_deck(&deck_guides_and_placeholders(), "t11_os_ro");
    let path = s.with(|e, _| e.path.clone()).expect("opened file path");
    let _attr = ReadOnlyAttr::on(&path);
    s.update(|e, _, cx| {
        e.set_file_path(Some(path.clone()));
        cx.notify();
    });
    assert!(s.with(|e, _| e.file_read_only), "OS readonly attribute detected");
    assert!(!s.with(|e, _| e.is_view_only_window()), "#331: OS readonly file is editable, not view-only");
    assert!(red_guide_pixels_on_slide(&mut s) > 0, "guides stay visible for OS readonly file");
    assert!(!found_prompts(&fresh_drawn_texts(&mut s)).is_empty(), "prompts stay visible for OS readonly file");
}

/// T12 (non-regression of #84): Normal editable mode draws all 4 guide sources, supports dragging, and toggles via menu.
fn t12_editable_guides_non_regression() {
    let _restore = Restore::new();
    let mut s = open_deck(&deck_all_four_guide_sources(), "t12_edit_guides");
    assert!(!s.with(|e, _| e.is_view_only_window()));
    let (w, rgba, rect) = slide_pixel_rect(&mut s, 4.0);
    assert!(count_pixels(w, &rgba, rect, is_red_guide) > 0, "presentation.xml red guide visible in editable mode");
    assert!(count_pixels(w, &rgba, rect, is_green_guide) > 0, "slideMaster1.xml green guide visible in editable mode");
    assert!(count_pixels(w, &rgba, rect, is_blue_guide) > 0, "slideLayout1.xml blue guide visible in editable mode");

    // Drag the vertical red guide right by 60 px and verify model moves, then undo.
    let g0 = s.with(|e, _| e.presentation().guides[0].clone());
    let pt = s.with(|e, _| {
        let layout = e.slide_layout().expect("layout");
        let sz = e.presentation().size_of(e.slide());
        (f32::from(layout.origin.x + layout.to_px(g0.emu())), f32::from(layout.origin.y + layout.to_px(sz.height / 4)))
    });
    s.drag(pt, (pt.0 + 60.0, pt.1));
    assert_ne!(s.with(|e, _| e.presentation().guides[0].pos), g0.pos, "editable guide must drag");
    s.key("secondary-z");
    assert_eq!(s.with(|e, _| e.presentation().guides[0].pos), g0.pos, "undo restores guide position");

    // Menu toggle off hides guides.
    s.menu("pptx.guides");
    assert_eq!(red_guide_pixels_on_slide(&mut s), 0, "menu toggle off hides guides");
}

/// T13 (non-regression of #453): Normal editable mode shows standard + custom placeholder prompts and icons,
/// typing replaces the prompt, and Undo restores it.
fn t13_editable_prompts_non_regression() {
    let _restore = Restore::new();
    i18n::show(Language::English);
    let mut s = open_deck(&deck_guides_and_placeholders(), "t13_edit_prompts");
    let drawn = fresh_drawn_texts(&mut s);
    let prompts = found_prompts(&drawn);
    assert!(prompts.iter().any(|p| p == i18n::text(TITLE).as_ref()), "title prompt visible in editable mode: {prompts:?}");
    assert!(prompts.iter().any(|p| p == CUSTOM_PROMPT), "custom prompt visible in editable mode: {prompts:?}");
    assert!(placeholder_icon_pixels(&mut s) > 0, "placeholder icons visible in editable mode");

    // Type into shape 0 (Title placeholder) -> title prompt disappears, typed text appears; Undo restores prompt.
    s.double_click_shape(0);
    s.type_text("Typed Title 481");
    s.key("escape");
    let after_type = fresh_drawn_texts(&mut s);
    assert!(after_type.iter().any(|t| t.contains("Typed Title 481")), "typed text rendered");
    assert!(!after_type.iter().any(|t| t == i18n::text(TITLE).as_ref()), "title prompt hidden after typing");
    for _ in 0..12 {
        if s.with(|e, _| e.slide().shapes[0].text_body().is_none_or(|b| b.is_empty())) {
            break;
        }
        s.key("secondary-z");
    }
    s.key("escape");
    let after_undo = fresh_drawn_texts(&mut s);
    assert!(after_undo.iter().any(|t| t == i18n::text(TITLE).as_ref()), "title prompt returns after undo");
}

/// T14 (non-regression): Slideshow and left thumbnail strip never draw guide lines or empty placeholder prompts.
fn t14_slideshow_and_thumbnails() {
    let _restore = Restore::new();
    i18n::show(Language::English);
    let mut s = open_deck(&deck_guides_and_placeholders(), "t14_show_thumb");

    // 1. Left thumbnail pane (PANE_WIDTH = 216 logical px; inspect 0..200 px inside the pane,
    // excluding the slide workspace gutter where horizontal guides intentionally extend past the slide)
    // must contain 0 red guide pixels even while the main editable slide shows guides.
    assert!(red_guide_pixels_on_slide(&mut s) > 0, "sanity: main editable slide shows red guides");
    let (w, rgba) = s.picture();
    let h = (rgba.len() / 4) as u32 / w.max(1);
    let thumb_right_x = s.update(|_, window, _| {
        let vp_w = f32::from(window.viewport_size().width).max(1.0);
        let dpr = w as f32 / vp_w;
        (200.0 * dpr).round().clamp(0.0, w as f32) as u32
    });
    if thumb_right_x > 20 {
        let thumb_red = count_pixels(w, &rgba, (0, 60.min(h), thumb_right_x, h), is_red_guide);
        assert_eq!(thumb_red, 0, "left thumbnail strip must not draw red guide lines");
    }

    // 2. Slideshow window: 0 red guide pixels, 0 placeholder prompts, visible body text stays.
    ibis_office_render::shape_view::text_system_replaced();
    forget_drawn_texts();
    s.update(|e, w, cx| e.start_slideshow(w, cx));
    let show_img = s.first_frame();
    let show_red = show_img.pixels().filter(|p| is_red_guide(p[0], p[1], p[2])).count();
    assert_eq!(show_red, 0, "slideshow must not draw red guide lines");
    let show_texts = drawn_texts();
    assert!(found_prompts(&show_texts).is_empty(), "slideshow must not draw empty placeholder prompts: {show_texts:?}");
    assert!(show_texts.iter().any(|t| t.contains(VISIBLE_BODY)), "slideshow must still show populated text, got {show_texts:?}");
    s.key("escape");
}

/// T15 (non-regression): PDF export never draws guide lines (0 red pixels) or empty placeholder prompts,
/// while preserving populated placeholder text.
fn t15_pdf_export() {
    let _restore = Restore::new();
    let pres = ibis_formats::read(&deck_guides_and_placeholders()).expect("read deck");
    let pdf = super::k0265_master_bg_alpha::export_slide1_pdf_bytes_pres(pres, "issue481_t15");
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf.clone()).expect("read PDF");
    let page = ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, 0).expect("page 0");
    let letters: String = page.text_index.chars.iter().map(|c| c.ch).collect();
    assert!(letters.contains(VISIBLE_BODY), "PDF must contain populated text, got {letters:?}");
    assert!(!letters.contains(CUSTOM_PROMPT), "PDF must not contain custom placeholder prompt");
    for lang in [Language::English, Language::Japanese] {
        i18n::show(lang);
        for key in [TITLE, SUBTITLE, TEXT] {
            let prompt = i18n::text(key);
            assert!(!letters.contains(prompt.as_ref()), "PDF must not contain prompt {prompt:?}");
        }
    }
    // Verify no DisplayCmd in the PDF page draws vivid guide colors (red/green/blue).
    use ibis_office_pdf::ibis_pdf::scene::DisplayCmd;
    let is_any_guide_color = |c: [u8; 4]| is_red_guide(c[0], c[1], c[2]) || is_green_guide(c[0], c[1], c[2]) || is_blue_guide(c[0], c[1], c[2]);
    let guide_cmds = page
        .display_list
        .iter()
        .filter(|cmd| match cmd {
            DisplayCmd::DrawPath { fill_rgba, stroke_rgba, .. } => {
                fill_rgba.is_some_and(is_any_guide_color) || stroke_rgba.is_some_and(is_any_guide_color)
            }
            DisplayCmd::DrawRect { fill_rgba, .. } => fill_rgba.is_some_and(is_any_guide_color),
            _ => false,
        })
        .count();
    assert_eq!(guide_cmds, 0, "exported PDF must contain 0 guide-colored path/rect commands");
}
