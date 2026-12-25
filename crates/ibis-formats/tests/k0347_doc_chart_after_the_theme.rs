// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0347: a chart put in a document is saved after the document's theme colours changed (its colours follow the theme: they are not changes to the chart).

use ibis_doc_model::{Block, ChartType, Command, EmuSize, Fill, FlowCommand, FlowPos, FlowRunKind, Rgb, ShapeId, ShapeKind};
use ibis_formats::NewChartKind;

#[test]
fn k0347_a_new_chart_of_a_document_after_the_theme_changed() {
    let opened = ibis_formats::open(ibis_formats::blank_file(ibis_formats::Kind::Document).unwrap()).unwrap();
    let mut edited = opened.presentation.clone();
    let flow = edited.flow.as_ref().unwrap();
    let id = ShapeId(flow.new_shape_id());
    let para = flow.body.iter().find_map(|b| if let Block::Paragraph(p) = b { Some(p.id) } else { None }).unwrap();
    let at = FlowPos { para, offset: 0 };
    let shape = opened.source.new_doc_chart(&edited, at, id, EmuSize::new(5_000_000, 3_000_000), NewChartKind::ClusteredColumn).unwrap();
    edited.apply(Command::Flow(FlowCommand::InsertChart { at, shape: Box::new(shape) })).unwrap();
    let mut colors = edited.theme_colors.clone();
    colors.iter_mut().find(|(n, _)| n == "accent1").unwrap().1 = Rgb(0x12_3456);
    edited.apply(Command::SetTheme { colors, fonts: edited.theme_fonts.clone() }).unwrap();
    let saved = opened.source.save(&edited, Default::default()).unwrap();
    let again = ibis_formats::open(saved).unwrap().presentation;
    let flow = again.flow.unwrap();
    let chart = flow.body.iter().find_map(|b| {
        let Block::Paragraph(p) = b else { return None };
        p.runs.iter().find_map(|r| match &r.kind {
            FlowRunKind::Shape(s) => if let ShapeKind::Chart(c) = &s.kind { Some(c.clone()) } else { None },
            _ => None,
        })
    });
    let chart = chart.expect("the chart is in the saved document");
    assert!(matches!(chart.groups[0].kind, ChartType::Bar { .. }), "{:?}", chart.groups[0].kind);
    let fill = &chart.groups[0].series[0].fill;
    assert!(matches!(fill, Fill::Solid(c) if c.rgb == Rgb(0x12_3456)), "the first series is in the new accent 1: {fill:?}");
}
