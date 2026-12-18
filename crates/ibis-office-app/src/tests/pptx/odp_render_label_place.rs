// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! `tasks/doc/test-design/odp-render-a-b-d.md` T07: a chart's category labels are drawn where the layout gave them their room. The charts are those of
//! `odp-render-a-b-d-data/make_a.py` (the public PowerPoint chart, one setting changed: `tickLblPos`, negative values, bars, reversed axes, `crosses`); where
//! PowerPoint put the labels (above, below or inside the inner plot box, or left of it) is read from `a-measure.tsv`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ibis_doc_model::{AxisKind, Chart, EmuRect, Presentation, ShapeKind, Side};
use ibis_office_render::chart_view::{LabelPlace, axis_label_place, chart_layout_snapshot};
use ibis_office_render::shape_view::Resources;
use ibis_ooxml::zip::{Archive, EntryMeta, Writer};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf()
}

/// `make_a.py`'s edits, in the same order.
fn edited(name: &str) -> Vec<u8> {
    let in_part = |xml: &str, tag: &str, f: &dyn Fn(&str) -> String| {
        let (open, close) = (format!("<c:{tag}>"), format!("</c:{tag}>"));
        let a = xml.find(&open).unwrap();
        let b = xml[a..].find(&close).unwrap() + a + close.len();
        format!("{}{}{}", &xml[..a], f(&xml[a..b]), &xml[b..])
    };
    let label = |p: &'static str| move |x: &str| in_part(x, "catAx", &|a| a.replacen(r#"<c:tickLblPos val="nextTo"/>"#, &format!(r#"<c:tickLblPos val="{p}"/>"#), 1));
    let neg = |x: &str| x.replacen("<c:v>2.5</c:v>", "<c:v>-2.5</c:v>", 1);
    let bar = |x: &str| {
        let x = x.replacen(r#"<c:barDir val="col"/>"#, r#"<c:barDir val="bar"/>"#, 1);
        let x = in_part(&x, "catAx", &|a| a.replace(r#"<c:axPos val="b"/>"#, r#"<c:axPos val="l"/>"#));
        in_part(&x, "valAx", &|a| a.replace(r#"<c:axPos val="l"/>"#, r#"<c:axPos val="b"/>"#))
    };
    let cat_rev = |x: &str| in_part(x, "catAx", &|a| a.replace(r#"<c:orientation val="minMax"/>"#, r#"<c:orientation val="maxMin"/>"#));
    let val_rev = |x: &str| in_part(x, "valAx", &|a| a.replace(r#"<c:orientation val="minMax"/>"#, r#"<c:orientation val="maxMin"/>"#));
    let cross_max = |x: &str| in_part(x, "valAx", &|a| a.replace(r#"<c:crosses val="autoZero"/>"#, r#"<c:crosses val="max"/>"#));
    let steps: Vec<Box<dyn Fn(&str) -> String>> = match name {
        "a01-col-nextTo" => vec![],
        "a02-col-low" => vec![Box::new(label("low"))],
        "a03-col-high" => vec![Box::new(label("high"))],
        "a04-col-none" => vec![Box::new(label("none"))],
        "a05-col-neg-nextTo" => vec![Box::new(neg)],
        "a06-col-neg-low" => vec![Box::new(neg), Box::new(label("low"))],
        "a07-col-neg-high" => vec![Box::new(neg), Box::new(label("high"))],
        "a08-bar-nextTo" => vec![Box::new(bar)],
        "a09-bar-low" => vec![Box::new(bar), Box::new(label("low"))],
        "a10-bar-catrev-low" => vec![Box::new(bar), Box::new(cat_rev), Box::new(label("low"))],
        "a11-bar-catrev-nextTo" => vec![Box::new(bar), Box::new(cat_rev)],
        "a12-col-valrev-low" => vec![Box::new(val_rev), Box::new(label("low"))],
        "a13-col-crossmax-low" => vec![Box::new(cross_max), Box::new(label("low"))],
        "a14-col-crossmax-nextTo" => vec![Box::new(cross_max)],
        "a15-bar-neg-low" => vec![Box::new(neg), Box::new(bar), Box::new(label("low"))],
        "a17-bar-high" => vec![Box::new(bar), Box::new(label("high"))],
        other => panic!("unknown {other}"),
    };
    let raw = std::fs::read(repo_root().join("test/editing/pptx-chart-inserted-by-powerpoint.pptx")).unwrap();
    let archive = Archive::new(Arc::from(raw)).unwrap();
    let mut writer = Writer::new();
    for entry in archive.entries() {
        let mut data = archive.read(entry).unwrap();
        if entry.name == "ppt/charts/chart1.xml" {
            let mut xml = String::from_utf8(data).unwrap();
            for step in &steps {
                let next = step(&xml);
                assert_ne!(next, xml, "{name}: an edit changed nothing");
                xml = next;
            }
            data = xml.into_bytes();
        }
        writer.add(&entry.name, EntryMeta::default(), &data).unwrap();
    }
    writer.finish().unwrap()
}

fn first_chart(pres: &Presentation) -> (&Chart, EmuRect) {
    pres.slides.iter().flat_map(|s| &s.shapes).find_map(|s| if let ShapeKind::Chart(c) = &s.kind { Some((c.as_ref(), s.frame)) } else { None }).expect("a chart")
}

/// Where PowerPoint drew document `name`'s category labels (`a-measure.tsv`): `inner` (`innerv` on bars) and `cat` are boxes in fractions of the frame.
fn powerpoint_place(name: &str) -> LabelPlace {
    let text = std::fs::read_to_string(repo_root().join("tasks/doc/test-design/odp-render-a-b-d-data/a-measure.tsv")).unwrap();
    let line = text.lines().find(|l| l.starts_with(&format!("{name}\t"))).expect("measured");
    let v: serde_json::Value = serde_json::from_str(line.split_once('\t').unwrap().1).unwrap();
    let boxed = |k: &str| v[k].as_array().map(|a| a.iter().map(|n| n.as_f64().unwrap()).collect::<Vec<_>>());
    let cat = boxed("cat").expect("labels");
    match (boxed("inner"), boxed("innerv")) {
        (Some(inner), _) if cat[1] + cat[3] <= inner[1] + 0.005 => LabelPlace::Edge(Side::Top),
        (Some(inner), _) if cat[1] >= inner[1] + inner[3] - 0.005 => LabelPlace::Edge(Side::Bottom),
        (Some(_), _) => LabelPlace::Line,
        (None, Some(inner)) if cat[0] + cat[2] <= inner[0] + 0.005 => LabelPlace::Edge(Side::Left),
        (None, Some(inner)) if cat[0] >= inner[0] + inner[2] - 0.005 => LabelPlace::Edge(Side::Right),
        _ => LabelPlace::Line,
    }
}

/// T07: the place of the labels is PowerPoint's (`axis_label_place`, which both the room around the plot and the drawing of the labels take), and the room is taken on
/// that side: above for labels on top, below for labels below, none for labels beside a line inside the plot (the inner box of `a04`, no labels).
#[test]
fn category_labels_are_drawn_where_their_room_is() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() {
        return;
    }
    let (_platform, mut cx) = crate::export::headless_app();
    cx.allow_parking();
    let mut layout = |name: &str| {
        let pres = ibis_formats::open(edited(name)).expect("open").presentation;
        let res = cx.update(|app| {
            let r = Resources::new(&pres, app);
            r.preload.wait_all();
            r
        });
        let (chart, frame) = first_chart(&pres);
        let axis = chart.axes.iter().find(|a| a.kind == AxisKind::Category).expect("a category axis");
        let bars = chart.groups.iter().any(|g| matches!(g.kind, ibis_doc_model::ChartType::Bar { horizontal: true, .. }));
        (axis_label_place(chart, axis, !bars), chart_layout_snapshot(chart, frame, &res).inner)
    };
    let (_, none) = layout("a04-col-none");
    let near = |a: f32, b: f32| (a - b).abs() <= 0.005;
    for name in [
        "a01-col-nextTo", "a02-col-low", "a03-col-high", "a05-col-neg-nextTo", "a06-col-neg-low", "a07-col-neg-high", "a08-bar-nextTo", "a09-bar-low",
        "a10-bar-catrev-low", "a11-bar-catrev-nextTo", "a12-col-valrev-low", "a13-col-crossmax-low", "a14-col-crossmax-nextTo", "a15-bar-neg-low",
        "a17-bar-high",
    ] {
        let (place, inner) = layout(name);
        assert_eq!(place, powerpoint_place(name), "{name}: where the labels stand");
        let (top, bottom, none_bottom) = (inner.1, inner.1 + inner.3, none.1 + none.3);
        match place {
            LabelPlace::Edge(Side::Top) => assert!(top > none.1 + 0.01 && near(bottom, none_bottom), "{name}: room above, none below: {inner:?} against {none:?}"),
            LabelPlace::Edge(Side::Bottom) => assert!(near(top, none.1) && bottom < none_bottom - 0.01, "{name}: room below, none above: {inner:?} against {none:?}"),
            LabelPlace::Line => assert!(near(top, none.1) && near(bottom, none_bottom), "{name}: no room: {inner:?} against {none:?}"),
            LabelPlace::Edge(Side::Left) => assert!(inner.0 > 0.05, "{name}: room at the left: {inner:?}"),
            // (Labels at the right: the room there, and the plot at the frame's left as PowerPoint's a17 at 0.0219.)
            LabelPlace::Edge(Side::Right) => assert!(inner.0 + inner.2 < 0.95 && inner.0 < 0.05, "{name}: room at the right, none at the left: {inner:?}"),
        }
    }
}
