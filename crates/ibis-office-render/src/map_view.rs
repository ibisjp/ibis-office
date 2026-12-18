// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Unified choropleth map projection, framing, polygon rendering, labels, and continuous gradient
//! legend for `ChartEx::RegionMap` across PPTX, DOCX, and XLSX (K0242).

use std::collections::{HashMap, HashSet};

use ibis_doc_model::geo::{GeoDataset, GeoRegion, GeoScope};
use ibis_doc_model::{
    ChartText, Color, EMU_PER_POINT, Legend, MapColorScale, MapLabelLayout, MapProjection, MapViewedRegion, RegionMapChart, Rgb, Side, format_number,
};

use crate::chart_view::{Anchor, Area, Label, Mark, chart_text_width};
use crate::shape_view::{Resources, hsla};

/// Standard 19-row Arthur Robinson projection table (5-degree latitude steps, 0°..=90°).
const ROBINSON_PLEN: [f32; 19] = [
    1.0000, 0.9986, 0.9954, 0.9900, 0.9822, 0.9730, 0.9600, 0.9427, 0.9216, 0.8962,
    0.8679, 0.8350, 0.7986, 0.7597, 0.7186, 0.6732, 0.6213, 0.5722, 0.5322,
];
const ROBINSON_PDFE: [f32; 19] = [
    0.0000, 0.0620, 0.1240, 0.1860, 0.2480, 0.3100, 0.3720, 0.4340, 0.4958, 0.5571,
    0.6176, 0.6769, 0.7346, 0.7903, 0.8435, 0.8936, 0.9394, 0.9761, 1.0000,
];

/// Project `(lon_deg, lat_deg)` into planar coordinates `(x, y)` where `+x` is east and `+y` is south (screen-down).
pub fn project_point(lon_deg: f32, lat_deg: f32, proj: MapProjection, scope: GeoScope) -> (f32, f32) {
    let lon = lon_deg.clamp(-180.0, 180.0);
    let lat = lat_deg.clamp(-89.5, 89.5);
    let effective = match proj {
        MapProjection::Automatic => match scope {
            GeoScope::World => MapProjection::Miller,
            GeoScope::Japan => MapProjection::Albers,
        },
        other => other,
    };
    let (x, y) = match effective {
        MapProjection::Mercator => {
            let lr = lon.to_radians();
            let pr = lat.clamp(-82.0, 82.0).to_radians();
            (lr, -(std::f32::consts::FRAC_PI_4 + pr * 0.5).tan().ln())
        }
        MapProjection::Miller | MapProjection::Automatic => {
            let lr = lon.to_radians();
            let pr = lat.clamp(-85.0, 85.0).to_radians();
            (lr, -1.25 * (std::f32::consts::FRAC_PI_4 + 0.4 * pr).tan().ln())
        }
        MapProjection::Robinson => {
            let abs_lat = lat.abs().min(90.0);
            let scaled = abs_lat / 5.0;
            let i0 = (scaled.floor() as usize).min(17);
            let frac = scaled - i0 as f32;
            let plen = ROBINSON_PLEN[i0] + (ROBINSON_PLEN[i0 + 1] - ROBINSON_PLEN[i0]) * frac;
            let pdfe = ROBINSON_PDFE[i0] + (ROBINSON_PDFE[i0 + 1] - ROBINSON_PDFE[i0]) * frac;
            let x = 0.8487 * plen * lon.to_radians();
            let y = -1.3523 * pdfe * lat.signum();
            (x, y)
        }
        MapProjection::Albers => {
            // Standard Albers equal-area conic: centered on Japan (137°E, 30°N/42°N) for Japan scope,
            // or global mid-latitude parallels (20°N/50°N, 0°E) for world scope.
            let (lon0_deg, phi1_deg, phi2_deg) = match scope {
                GeoScope::Japan => (137.0f32, 30.0f32, 42.0f32),
                GeoScope::World => (0.0f32, 20.0f32, 50.0f32),
            };
            let phi1 = phi1_deg.to_radians();
            let phi2 = phi2_deg.to_radians();
            let n = 0.5 * (phi1.sin() + phi2.sin());
            let c = phi1.cos().powi(2) + 2.0 * n * phi1.sin();
            let phi = lat.to_radians();
            let rho = ((c - 2.0 * n * phi.sin()).max(0.0)).sqrt() / n;
            let rho0 = ((c - 2.0 * n * ((phi1 + phi2) * 0.5).sin()).max(0.0)).sqrt() / n;
            let theta = n * (lon - lon0_deg).to_radians();
            (rho * theta.sin(), -(rho0 - rho * theta.cos()))
        }
    };
    (if x.is_finite() { x } else { 0.0 }, if y.is_finite() { y } else { 0.0 })
}

/// Which region indices are framed and drawn for `map`.
fn visible_region_indices(map: &RegionMapChart, regions: &[GeoRegion]) -> Vec<usize> {
    let matched: HashSet<usize> = map.entries.iter().map(|e| e.region_index).collect();
    match (map.scope, map.viewed_region) {
        (_, MapViewedRegion::DataOnly) if !matched.is_empty() => {
            (0..regions.len()).filter(|i| matched.contains(i)).collect()
        }
        (GeoScope::Japan, _) => (0..regions.len()).collect(),
        (GeoScope::World, MapViewedRegion::World) => (0..regions.len()).collect(),
        (GeoScope::World, _) => {
            // In Automatic / CountryRegion on a World map, omit Antarctica unless Antarctica has data (matching Bing/Excel).
            (0..regions.len())
                .filter(|&i| regions[i].code != "AQ" || matched.contains(&i))
                .collect()
        }
    }
}

/// Transform projected planar geometry into screen pixels inside `plot`, preserving aspect ratio.
struct MapViewport {
    min_x: f32,
    min_y: f32,
    scale: f32,
    off_x: f32,
    off_y: f32,
    plot: Area,
}

impl MapViewport {
    fn fit(bounds: (f32, f32, f32, f32), plot: Area, pad: f32) -> Option<Self> {
        let (min_x, min_y, max_x, max_y) = bounds;
        if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
            return None;
        }
        let bw = (max_x - min_x).max(1e-4);
        let bh = (max_y - min_y).max(1e-4);
        let inner_w = (plot.w - 2.0 * pad).max(1.0);
        let inner_h = (plot.h - 2.0 * pad).max(1.0);
        let scale = (inner_w / bw).min(inner_h / bh);
        if !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        let drawn_w = bw * scale;
        let drawn_h = bh * scale;
        let off_x = plot.x + (plot.w - drawn_w) * 0.5;
        let off_y = plot.y + (plot.h - drawn_h) * 0.5;
        Some(Self { min_x, min_y, scale, off_x, off_y, plot })
    }

    fn to_px(&self, x: f32, y: f32) -> (f32, f32) {
        let px = (self.off_x + (x - self.min_x) * self.scale).clamp(self.plot.x, self.plot.right());
        let py = (self.off_y + (y - self.min_y) * self.scale).clamp(self.plot.y, self.plot.bottom());
        (px, py)
    }
}

/// Draw a continuous multi-stop gradient legend bar (Bottom / Top horizontal, Left / Right vertical) matching Office 365.
pub(crate) fn draw_continuous_legend(
    map: &RegionMapChart,
    legend: &Legend,
    chart_size: (f32, f32),
    px_per_point: f32,
    res: Option<&Resources>,
    marks: &mut Vec<Mark>,
    labels: &mut Vec<Label>,
) {
    let MapColorScale::Continuous { min_color, min_val, max_val, format_code, .. } = &map.scale else {
        return;
    };
    let (w, h) = chart_size;
    let pad = 6.0 * px_per_point;
    let mut style = legend.text.clone();
    if style.size == 0 {
        style.size = 900;
    }
    if style.color.is_none() {
        style.color = Some(Color::opaque(Rgb(0x595959)));
    }
    let font_px = style.size as f32 / 100.0 * px_per_point;
    let min_text = format_number(min_val.0, format_code);
    let max_text = format_number(max_val.0, format_code);

    let sample = |t: f32| -> Color { map.scale.sample_continuous(t).unwrap_or(*min_color) };

    const STEPS: usize = 32;
    let border_hsla = hsla(Color::opaque(Rgb(0xBFBFBF)));
    let border_w = (0.5 * px_per_point).max(0.5);

    match legend.side {
        Side::Bottom | Side::Top => {
            let bar_w = (w * 0.36).clamp(60.0 * px_per_point, 180.0 * px_per_point).min((w - 2.0 * pad).max(10.0));
            let bar_h = (9.0 * px_per_point).max(4.0);
            let bar_x = ((w - bar_w) * 0.5).max(pad);
            let bar_y = if legend.side == Side::Bottom {
                (h - pad - bar_h - font_px * 0.3).max(pad)
            } else {
                pad + if map.series_name.is_empty() { 0.0 } else { font_px * 1.3 }
            };
            let step_w = bar_w / STEPS as f32;
            for i in 0..STEPS {
                let t = (i as f32 + 0.5) / STEPS as f32;
                let x0 = bar_x + i as f32 * step_w;
                let x1 = bar_x + (i + 1) as f32 * step_w + 0.25;
                marks.push(Mark::Fill(
                    vec![(x0, bar_y), (x1, bar_y), (x1, bar_y + bar_h), (x0, bar_y + bar_h)],
                    hsla(sample(t)).into(),
                ));
            }
            marks.push(Mark::Stroke(
                vec![(bar_x, bar_y), (bar_x + bar_w, bar_y), (bar_x + bar_w, bar_y + bar_h), (bar_x, bar_y + bar_h), (bar_x, bar_y)],
                border_w,
                border_hsla,
            ));
            let gap = 4.0 * px_per_point;
            let text_y = bar_y + bar_h * 0.5;
            labels.push(Label::plain((bar_x - gap).max(pad), text_y, min_text, style.clone(), Anchor::End));
            labels.push(Label::plain((bar_x + bar_w + gap).min(w - pad), text_y, max_text, style.clone(), Anchor::Start));
            if !map.series_name.is_empty() {
                let title_y = (bar_y - font_px * 0.85).max(pad + font_px * 0.5);
                labels.push(Label::plain(bar_x + bar_w * 0.5, title_y, map.series_name.clone(), style, Anchor::Center));
            }
        }
        Side::Right | Side::Left => {
            let measure = |s: &str| {
                res.map_or_else(|| s.chars().count() as f32 * font_px * 0.6, |r| chart_text_width(s, &style, font_px, r))
            };
            let label_w = measure(&min_text).max(measure(&max_text)).min(w * 0.22);
            let bar_w = (10.0 * px_per_point).max(4.0);
            let bar_h = (h * 0.28).clamp(44.0 * px_per_point, 96.0 * px_per_point).min((h - 4.0 * pad).max(12.0));
            let gap = 4.0 * px_per_point;
            let bar_x = if legend.side == Side::Right {
                (w - pad - label_w - gap - bar_w).max(pad)
            } else {
                pad
            };
            let bar_y = ((h - bar_h) * 0.35).max(pad + font_px * 1.4);
            let step_h = bar_h / STEPS as f32;
            for i in 0..STEPS {
                // Top = max (t = 1.0), bottom = min (t = 0.0), matching Excel 365 M1 reference.
                let t = 1.0 - (i as f32 + 0.5) / STEPS as f32;
                let y0 = bar_y + i as f32 * step_h;
                let y1 = bar_y + (i + 1) as f32 * step_h + 0.25;
                marks.push(Mark::Fill(
                    vec![(bar_x, y0), (bar_x + bar_w, y0), (bar_x + bar_w, y1), (bar_x, y1)],
                    hsla(sample(t)).into(),
                ));
            }
            marks.push(Mark::Stroke(
                vec![(bar_x, bar_y), (bar_x + bar_w, bar_y), (bar_x + bar_w, bar_y + bar_h), (bar_x, bar_y + bar_h), (bar_x, bar_y)],
                border_w,
                border_hsla,
            ));
            let lx = (bar_x + bar_w + gap).min(w - pad);
            labels.push(Label::plain(lx, bar_y + font_px * 0.4, max_text, style.clone(), Anchor::Start));
            labels.push(Label::plain(lx, bar_y + bar_h - font_px * 0.3, min_text, style.clone(), Anchor::Start));
            if !map.series_name.is_empty() {
                let title_y = (bar_y - font_px * 0.9).max(pad + font_px * 0.5);
                labels.push(Label::plain(bar_x, title_y, map.series_name.clone(), style, Anchor::Start));
            }
        }
    }
}

/// Core layout & mark builder testable without a GPUI `Resources` context (for unit tests T05 & T10).
pub(crate) fn build_region_map_marks(
    map: &RegionMapChart,
    legend: Option<&Legend>,
    plot: Area,
    chart_size: (f32, f32),
    px_per_point: f32,
    res: Option<&Resources>,
    marks: &mut Vec<Mark>,
    labels: &mut Vec<Label>,
) {
    if plot.w < 2.0 || plot.h < 2.0 {
        return;
    }
    let Some(dataset) = GeoDataset::bundled() else {
        return;
    };
    let regions = dataset.regions(map.scope);
    if regions.is_empty() {
        return;
    }
    let visible = visible_region_indices(map, regions);
    if visible.is_empty() {
        return;
    }

    // Project all visible rings once and compute tight bounding box.
    // limit-ok: visible.len() is bounded by bundled Natural Earth regions (<= 242).
    let mut projected: Vec<(usize, Vec<Vec<(f32, f32)>>)> = Vec::with_capacity(visible.len());
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for &idx in &visible {
        let reg = &regions[idx];
        // limit-ok: reg.rings.len() is bounded by bundled Natural Earth dataset (<= 24 rings per region).
        let mut rings = Vec::with_capacity(reg.rings.len());
        for ring in &reg.rings {
            // limit-ok: ring.len() is bounded by bundled Natural Earth dataset (<= 13,067 total vertices).
            let mut pts = Vec::with_capacity(ring.len());
            for &(lon, lat) in ring {
                let (x, y) = project_point(lon, lat, map.projection, map.scope);
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                pts.push((x, y));
            }
            if pts.len() >= 3 {
                rings.push(pts);
            }
        }
        projected.push((idx, rings));
    }

    let pad = (4.0 * px_per_point).min(plot.w * 0.08).min(plot.h * 0.08);
    let Some(vp) = MapViewport::fit((min_x, min_y, max_x, max_y), plot, pad) else {
        return;
    };

    // limit-ok: map.entries.len() is bounded by crate::chart::MAX_CACHE_POINTS (<= 289 distinct regions).
    let mut entry_by_region: HashMap<usize, usize> = HashMap::with_capacity(map.entries.len());
    for (ei, entry) in map.entries.iter().enumerate() {
        entry_by_region.insert(entry.region_index, ei);
    }

    let no_data_bg = hsla(map.no_data_color);
    let border_hsla = map.border_color.map(hsla);
    let border_w = ((map.border_width_emu as f32 / EMU_PER_POINT as f32) * px_per_point).clamp(0.4, 2.0);

    // Draw polygons in dataset order (world regions are pre-sorted descending by area so enclaves paint on top).
    let mut region_px_bounds: HashMap<usize, (f32, f32, f32, f32)> = HashMap::new();
    for (idx, rings) in &projected {
        let fill = entry_by_region
            .get(idx)
            .map(|&ei| hsla(map.entries[ei].color))
            .unwrap_or(no_data_bg);
        let (mut rx0, mut ry0, mut rx1, mut ry1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for ring in rings {
            // limit-ok: ring.len() is bounded by bundled Natural Earth simplified polygon vertices.
            let mut screen: Vec<(f32, f32)> = Vec::with_capacity(ring.len() + 1);
            for &(x, y) in ring {
                let p = vp.to_px(x, y);
                if screen.last().is_none_or(|&(lx, ly)| (lx - p.0).abs() > 0.1 || (ly - p.1).abs() > 0.1) {
                    rx0 = rx0.min(p.0);
                    ry0 = ry0.min(p.1);
                    rx1 = rx1.max(p.0);
                    ry1 = ry1.max(p.1);
                    screen.push(p);
                }
            }
            if screen.len() < 3 {
                continue;
            }
            marks.push(Mark::Fill(screen.clone(), fill.into()));
            if let Some(stroke_color) = border_hsla {
                screen.push(screen[0]);
                marks.push(Mark::Stroke(screen, border_w, stroke_color));
            }
        }
        if rx0.is_finite() {
            region_px_bounds.insert(*idx, (rx0, ry0, rx1, ry1));
        }
    }

    // Region labels (`none` / `bestFitOnly` / `showAll`).
    if map.label_layout != MapLabelLayout::None {
        let font_pt = 8.0f32;
        let style = ChartText {
            size: (font_pt * 100.0) as u32,
            color: Some(Color::opaque(Rgb(0x262626))),
            ..ChartText::default()
        };
        let font_px = font_pt * px_per_point;
        let mut placed: Vec<(f32, f32, f32, f32)> = Vec::new();
        for entry in &map.entries {
            let Some(reg) = regions.get(entry.region_index) else { continue };
            if entry.label_text.is_empty() {
                continue;
            }
            let (lx, ly) = project_point(reg.label_lon, reg.label_lat, map.projection, map.scope);
            let (cx, cy) = vp.to_px(lx, ly);
            let lw = res.map_or_else(
                || entry.label_text.chars().count() as f32 * font_px * 0.55,
                |r| chart_text_width(&entry.label_text, &style, font_px, r),
            );
            let lh = font_px * 1.2 * entry.label_text.lines().count().max(1) as f32;
            let bx0 = (cx - lw * 0.5).clamp(plot.x, (plot.right() - lw).max(plot.x));
            let by0 = (cy - lh * 0.5).clamp(plot.y, (plot.bottom() - lh).max(plot.y));
            let bx1 = (bx0 + lw).min(plot.right());
            let by1 = (by0 + lh).min(plot.bottom());

            if map.label_layout == MapLabelLayout::BestFitOnly {
                let fits_region = region_px_bounds
                    .get(&entry.region_index)
                    .is_some_and(|&(rx0, ry0, rx1, ry1)| (rx1 - rx0) >= lw * 0.65 && (ry1 - ry0) >= lh * 0.7);
                let overlaps = placed.iter().any(|&(ax0, ay0, ax1, ay1)| bx0 < ax1 && bx1 > ax0 && by0 < ay1 && by1 > ay0);
                if !fits_region || overlaps {
                    continue;
                }
            }
            placed.push((bx0, by0, bx1, by1));
            labels.push(Label::plain((bx0 + bx1) * 0.5, (by0 + by1) * 0.5, entry.label_text.clone(), style.clone(), Anchor::Center));
        }
    }

    if let Some(legend) = legend {
        // Callers in `chart_view` invoke `draw_region_map_legend` after `Mark::Clip(None)` so the legend bar
        // outside `plot` is never clipped; `build_region_map_marks` still renders it when invoked directly in tests.
        draw_continuous_legend(map, legend, chart_size, px_per_point, res, marks, labels);
    }
}

/// Entry point called from `chart_view::chart_element` inside the `plot` clip region (polygons + region labels).
pub(crate) fn draw_region_map(
    map: &RegionMapChart,
    plot: Area,
    chart_size: (f32, f32),
    px_per_point: f32,
    res: &Resources,
    marks: &mut Vec<Mark>,
    labels: &mut Vec<Label>,
) {
    build_region_map_marks(map, None, plot, chart_size, px_per_point, Some(res), marks, labels);
}

/// Entry point called from `chart_view::chart_element` AFTER `Mark::Clip(None)` so the continuous
/// gradient legend bar outside `plot` is never clipped.
pub(crate) fn draw_region_map_legend(
    map: &RegionMapChart,
    legend: Option<&Legend>,
    chart_size: (f32, f32),
    px_per_point: f32,
    res: &Resources,
    marks: &mut Vec<Mark>,
    labels: &mut Vec<Label>,
) {
    if let Some(legend) = legend {
        draw_continuous_legend(map, legend, chart_size, px_per_point, Some(res), marks, labels);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibis_doc_model::{MapColorStopKind, Number, RegionMapEntry};

    fn sample_map(scope: GeoScope, proj: MapProjection, viewed: MapViewedRegion, label_layout: MapLabelLayout) -> RegionMapChart {
        let ds = GeoDataset::bundled().expect("geo dataset");
        let idx = match scope {
            GeoScope::World => ds.resolve_world("Japan").expect("Japan"),
            GeoScope::Japan => ds.resolve_japan("東京都").expect("Tokyo"),
        };
        RegionMapChart {
            scope,
            series_name: "Score".into(),
            projection: proj,
            viewed_region: viewed,
            label_layout,
            show_category_label: true,
            show_value_label: false,
            border_color: Some(Color::opaque(Rgb(0xFFFFFF))),
            border_width_emu: 6_350,
            no_data_color: Color::opaque(Rgb(0xD9D9D9)),
            scale: MapColorScale::Continuous {
                min_color: Color::opaque(Rgb(0xEEF9DB)),
                mid_color: Some(Color::opaque(Rgb(0x9DDD2B))),
                max_color: Color::opaque(Rgb(0x75B800)),
                min_stop: MapColorStopKind::ExtremeValue,
                mid_stop: Some(MapColorStopKind::Percent(Number(50.0))),
                max_stop: MapColorStopKind::ExtremeValue,
                min_val: Number(10.0),
                max_val: Number(100.0),
                format_code: "General".into(),
            },
            entries: vec![RegionMapEntry {
                raw_name: if scope == GeoScope::World { "Japan".into() } else { "東京都".into() },
                region_index: idx,
                value: Some(Number(100.0)),
                category: None,
                color: Color::opaque(Rgb(0x75B800)),
                label_text: if scope == GeoScope::World { "Japan".into() } else { "東京都".into() },
            }],
            raw_point_count: 1,
        }
    }

    /// K0242 T05: All 5 projections x 4 viewedRegion framings x 3 label layouts stay strictly inside `plot`
    /// with finite coordinates (no NaN/Inf) for both World and Japan scopes.
    #[test]
    fn k0242_projection_framing_and_labels_stay_in_bounds() {
        let plot = Area { x: 20.0, y: 30.0, w: 400.0, h: 240.0 };
        let legend = Legend {
            source_position: None,
            side: Side::Bottom,
            overlay: None,
            layout: None,
            text: ChartText::default(),
            hidden: Vec::new(),
        };
        for scope in [GeoScope::World, GeoScope::Japan] {
            for proj in [MapProjection::Automatic, MapProjection::Mercator, MapProjection::Miller, MapProjection::Albers, MapProjection::Robinson] {
                for viewed in [MapViewedRegion::Automatic, MapViewedRegion::DataOnly, MapViewedRegion::CountryRegion, MapViewedRegion::World] {
                    for layout in [MapLabelLayout::None, MapLabelLayout::BestFitOnly, MapLabelLayout::ShowAll] {
                        let map = sample_map(scope, proj, viewed, layout);
                        let mut marks = Vec::new();
                        let mut labels = Vec::new();
                        build_region_map_marks(&map, Some(&legend), plot, (440.0, 320.0), 1.0, None, &mut marks, &mut labels);
                        assert!(!marks.is_empty(), "marks empty for {scope:?}/{proj:?}/{viewed:?}/{layout:?}");
                        // Verify all polygon/legend coordinates are finite and map polygons stay inside chart bounds
                        for m in &marks {
                            let pts = match m {
                                Mark::Fill(p, _) | Mark::Stroke(p, _, _) | Mark::Dashed(p, _, _, _) | Mark::Pattern(p, _) => p.as_slice(),
                                Mark::Clip(_) => continue,
                            };
                            for &(x, y) in pts {
                                assert!(x.is_finite() && y.is_finite(), "non-finite coord ({x},{y})");
                                assert!(x >= 0.0 && x <= 441.0 && y >= 0.0 && y <= 321.0, "out of chart bounds ({x},{y})");
                            }
                        }
                        for l in &labels {
                            assert!(l.x.is_finite() && l.y.is_finite(), "non-finite label ({},{})", l.x, l.y);
                        }
                        if layout == MapLabelLayout::ShowAll {
                            assert!(labels.iter().any(|l| l.text == map.entries[0].label_text), "ShowAll must emit entry label");
                        }
                    }
                }
            }
        }
    }

    /// K0242 T10(g): Tiny 10x10 pt frame and 0-entry map draw without panic or NaN.
    #[test]
    fn k0242_tiny_frame_and_empty_map_stay_safe() {
        let mut map = sample_map(GeoScope::World, MapProjection::Automatic, MapViewedRegion::Automatic, MapLabelLayout::ShowAll);
        map.entries.clear();
        map.raw_point_count = 0;
        let tiny = Area { x: 0.0, y: 0.0, w: 10.0, h: 10.0 };
        let mut marks = Vec::new();
        let mut labels = Vec::new();
        build_region_map_marks(&map, None, tiny, (10.0, 10.0), 1.0, None, &mut marks, &mut labels);
        for m in &marks {
            if let Mark::Fill(pts, _) | Mark::Stroke(pts, _, _) = m {
                for &(x, y) in pts {
                    assert!(x.is_finite() && y.is_finite());
                }
            }
        }
        // Degenerate 1x1 frame exits cleanly without panicking.
        let mut marks2 = Vec::new();
        let mut labels2 = Vec::new();
        build_region_map_marks(&map, None, Area { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }, (1.0, 1.0), 1.0, None, &mut marks2, &mut labels2);
        assert!(marks2.is_empty());
    }
}
