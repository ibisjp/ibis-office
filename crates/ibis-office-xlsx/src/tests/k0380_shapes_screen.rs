// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0380, K0365 on the screen: each setting of a shape of a sheet set by the sheet's own operation, saved and opened again, is as it was set.
//! (`crates/ibis-formats/tests/k0365_sheet_shape_settings.rs`: every setting of every kind of shape, by commands, and what `shapes.xlsx` holds.)
use crate::shell::editor::BaseEditor;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use crate::shell::shape_items::Order;
use gpui_kit::{Context, Window};
use ibis_doc_model::{ShapeId, ShapeKind, Slide};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![("xlsx::k0380_what_is_set_on_a_sheets_shapes_is_saved", settings), ("xlsx::k0380_a_group_and_a_shape_in_it_moved_are_saved", places)]
}

const FILE: &str = "test/fixtures/k0380-shapes/shapes.xlsx";

fn id(slide: &Slide, name: &str) -> ShapeId {
    slide.shapes.iter().find(|s| slide.shape_names.get(&s.id).map(String::as_str) == Some(name)).map(|s| s.id).unwrap_or_else(|| panic!("shape {name}"))
}

/// The sheet's shapes from the back to the front, each with what the sheet keeps of it; without ids.
fn shapes(slide: &Slide) -> Vec<String> {
    let mut out = Vec::new();
    for s in slide.shapes.iter().filter(|s| !matches!(s.kind, ShapeKind::Sheet(_))) {
        let mut shape = s.clone();
        shape.id = ShapeId(0);
        let stroke = match &mut shape.kind {
            ShapeKind::Picture(p) => {
                p.media = ibis_doc_model::MediaId(0);
                p.name.clear();
                p.stroke.as_mut()
            }
            ShapeKind::Auto(a) => a.stroke.as_mut(),
            ShapeKind::Line(l) => Some(l),
            _ => None,
        };
        // The least width a line is drawn with is the reader's, not a setting.
        if let Some(stroke) = stroke {
            stroke.min_drawn_width = 0;
        }
        // A paragraph mark the writer makes says its size, which was the styles' (the same size).
        if let Some(body) = shape.text_body_mut() {
            body.paragraphs.iter_mut().for_each(|p| p.end_style.size_inherited = false);
        }
        out.push(format!("{shape:?} {:?} hidden {} locked {}", slide.shape_names.get(&s.id), slide.hidden_shapes.contains(&s.id), slide.aspect_locked.contains(&s.id)));
    }
    out
}

type Act = fn(&mut BaseEditor, ShapeId, &mut Window, &mut Context<BaseEditor>);

/// Each of `acts` on the shape named, on a book of its own.
fn each(acts: &[(&str, &str, Act)]) {
    let mut bad = Vec::new();
    for &(what, name, act) in acts {
        let mut s = Scenario::open(FILE);
        let before = s.with(|e, _| shapes(e.slide()));
        s.update(move |e, window, cx| {
            let shape = id(e.slide(), name);
            e.set_selection(vec![shape]);
            act(e, shape, window, cx);
        });
        let want = s.with(|e, _| shapes(e.slide()));
        assert_ne!(before, want, "{what}: nothing was set");
        s.save_as("k0380.xlsx");
        s.reload_saved();
        let got = s.with(|e, _| shapes(e.slide()));
        for (g, w) in got.iter().zip(&want).filter(|(g, w)| g != w) {
            bad.push(format!("{what}:\n  {g}\n  not {w}"));
        }
        if got.len() != want.len() {
            bad.push(format!("{what}: {} shapes, not {}", got.len(), want.len()));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

fn settings() {
    each(&[
        ("bold", "n3", |e, _, window, cx| e.format_sheet_text_bold(window, cx)),
        ("size", "n4", |e, _, window, cx| e.format_sheet_text_size(20, window, cx)),
        ("colour of the text", "n3", |e, _, window, cx| e.format_sheet_text_color(ibis_doc_model::Rgb(0x0000FF), window, cx)),
        ("centred", "n4", |e, _, window, cx| e.format_sheet_text_align(ibis_doc_model::TextAlign::Center, window, cx)),
        ("middle", "n13", |e, _, _, cx| e.format_sheet_text_vertical(ibis_doc_model::VerticalAnchor::Middle, cx)),
        ("inset", "n4", |e, _, _, cx| e.format_sheet_text_insets(ibis_doc_model::Insets { left: 0, top: 0, right: 0, bottom: 0 }, cx)),
        ("text warp", "n3", |e, _, _, cx| e.set_sheet_text_warp(Some("textWave1"), cx)),
        ("round rectangle", "n3", |e, _, _, cx| e.change_sheet_shape("roundRect", cx)),
        ("star", "n13", |e, _, _, cx| e.change_sheet_shape("star5", cx)),
        ("fill", "n4", |e, _, _, cx| e.fill_sheet_shape(ibis_doc_model::Fill::Solid(ibis_doc_model::Color::opaque(ibis_doc_model::Rgb(0x00AA00))), cx)),
        ("hidden", "n5", |e, shape, _, cx| e.toggle_sheet_shape_hidden(shape, cx)),
        ("to the back", "n4", |e, _, _, cx| e.order_sheet_shape(Order::Back, cx)),
        ("to the front", "n2", |e, _, _, cx| e.order_sheet_shape(Order::Front, cx)),
    ]);
}

fn places() {
    fn by(e: &mut BaseEditor, ids: Vec<ShapeId>, cx: &mut Context<BaseEditor>) {
        let slide = e.current_slide;
        let frames = ids.into_iter().filter_map(|id| Some((id, { let mut f = e.slide().shape(id)?.frame; f.x += 254_000; f.y += 127_000; f }))).collect();
        e.run_sheet(vec![ibis_doc_model::Command::SetFrame { slide, frames, with_attached: true }], cx);
    }
    each(&[
        ("a shape of the group", "n13", |e, shape, _, cx| by(e, vec![shape], cx)),
        ("the group", "n13", |e, _, _, cx| { let ids = ["n12", "n13", "n15"].map(|n| id(e.slide(), n)).to_vec(); by(e, ids, cx) }),
        ("a shape alone", "n3", |e, shape, _, cx| by(e, vec![shape], cx)),
    ]);
}
