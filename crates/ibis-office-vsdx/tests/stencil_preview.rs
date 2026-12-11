// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #292 F16-20, F16-21 (the design `tasks/doc/test-design/issue-292-stencil-preview.md`): the polygon a stencil's preview draws is the outline of the shape the stencil places, for
//! every stencil of the table and for a stencil of any kind and size (one made here), in the preview's box.
use ibis_doc_model::diagram::{Diagram, DiagramShapeKind};
use ibis_office_vsdx::editor::{PREVIEW_BOX, outline, preview, preview_scale};
use ibis_office_vsdx::stencil::{STENCILS, StencilItem, place};

/// The points made 0 to 1 in their box (the box's left and top at 0).
fn normalized(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let (x0, y0) = points.iter().fold((f64::MAX, f64::MAX), |(x, y), p| (x.min(p.0), y.min(p.1)));
    let (x1, y1) = points.iter().fold((f64::MIN, f64::MIN), |(x, y), p| (x.max(p.0), y.max(p.1)));
    points.iter().map(|p| ((p.0 - x0) / (x1 - x0), (p.1 - y0) / (y1 - y0))).collect()
}

/// The preview of `item` at `scale` as it is drawn: its points in the preview's box (pixels).
fn drawn(item: &StencilItem, scale: f32) -> Vec<(f64, f64)> {
    let p = preview(item, scale);
    p.points.iter().map(|(x, y)| (f64::from(p.offset.0) + x * f64::from(p.scale), f64::from(p.offset.1) + y * f64::from(p.scale))).collect()
}

/// Whether the preview of `item` at `scale` is the outline of the shape `item` places, and inside the box.
fn check(item: &StencilItem, scale: f32) -> Result<(), String> {
    let mut d = Diagram::new();
    let placed = place(&mut d, item, None, false, None, "x").map_err(|e| format!("{e:?}"))?;
    let shape = d.shape(placed.shape).unwrap();
    let (a, b) = (drawn(item, scale), outline(shape));
    if a.len() != b.len() {
        return Err(format!("{}: {} points, the outline {}", item.id, a.len(), b.len()));
    }
    for (p, q) in normalized(&a).iter().zip(normalized(&b)) {
        if (p.0 - q.0).abs() > 1e-9 || (p.1 - q.1).abs() > 1e-9 {
            return Err(format!("{}: {p:?} against the outline's {q:?}", item.id));
        }
    }
    let (w, h) = (f64::from(PREVIEW_BOX.0), f64::from(PREVIEW_BOX.1));
    if a.iter().any(|p| p.0 < -1e-6 || p.1 < -1e-6 || p.0 > w + 1e-6 || p.1 > h + 1e-6) {
        return Err(format!("{}: out of the box {w} x {h}", item.id));
    }
    Ok(())
}

#[test]
fn every_stencil_preview_is_the_outline_of_the_shape_it_places() {
    let scale = preview_scale(&STENCILS);
    let errors: Vec<String> = STENCILS.iter().filter_map(|item| check(item, scale).err()).collect();
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    // One scale (D2 A): the widest fills the box's width or the highest its height.
    let widest = STENCILS.iter().map(|s| s.width).fold(0.0, f64::max) * f64::from(scale);
    let highest = STENCILS.iter().map(|s| s.height).fold(0.0, f64::max) * f64::from(scale);
    assert!((widest - f64::from(PREVIEW_BOX.0)).abs() < 1e-3 || (highest - f64::from(PREVIEW_BOX.1)).abs() < 1e-3, "{widest} x {highest}");
}

/// Every kind of shape (the match fails to build when a kind is added, so that it is added here).
fn every_kind() -> Vec<DiagramShapeKind> {
    use DiagramShapeKind::*;
    let all = [Rectangle, RoundedRectangle, Ellipse, Diamond, Parallelogram];
    for kind in all {
        match kind {
            Rectangle | RoundedRectangle | Ellipse | Diamond | Parallelogram => {}
        }
    }
    all.to_vec()
}

#[test]
fn a_stencil_of_any_kind_and_size_previews_as_its_outline() {
    let mut errors = Vec::new();
    for kind in every_kind() {
        for (width, height) in [(200.0, 80.0), (100.0, 300.0), (120.0, 120.0)] {
            let item = StencilItem { id: "vsdx-stencil-test", kind, label_key: "", default_text_key: "", color: 0x123456, width, height };
            let scale = preview_scale(&[item]);
            if let Err(e) = check(&item, scale) {
                errors.push(format!("{kind:?} {width} x {height}: {e}"));
            }
            let (w, h) = (width * f64::from(scale), height * f64::from(scale));
            if (w - f64::from(PREVIEW_BOX.0)).abs() > 1e-3 && (h - f64::from(PREVIEW_BOX.1)).abs() > 1e-3 {
                errors.push(format!("{kind:?} {width} x {height}: {w} x {h} does not fill the box"));
            }
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}
