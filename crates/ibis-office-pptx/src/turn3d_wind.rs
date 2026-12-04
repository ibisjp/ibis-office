// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The old slide of 風 (`wind`) as a cloth blown off (ibisOffice #88): PowerPoint for Windows (Microsoft 365 16.0.20527, `CreateVideo`, 720p,
//! 30 frames a second, a 2 s transition; the audit deck's slide 39, the option `invX`) shows the page waving: its edge and the lines of
//! the slide's grid bend, and it is shaded by its folds. A rigid card cannot show it (`turn3d_tracks::WIND_OLD` leaves 0.059 at the 70 % frame).
//!
//! The table `turn3d_wind.tsv` is measured on that video by `scripts/transition-fit/k88_meshtrack.py` (and `k88_meshborder.py`, `k88_wind_table.py`):
//! the video's first frame (the page at rest) is the texture, a mesh of 17 x 9 vertices over it, and for each of the following frames (45 frames, 1/30 s
//! apart) the vertices' places on the screen were found by Gauss-Newton on the blurred squared difference of the frame and the texture warped by the
//! mesh (a gain per triangle: the shade; a smoothness term on the mesh; a robust weight against the other slide showing through; sigma 8, 4, 2, 1 px
//! of the 960 x 540 frame, coarse to fine), each frame starting from the previous one's mesh carried on at its velocity. The fit's rms difference of the
//! picture is 1 to 4 levels of 255 for the frames 1 to 12, 4 to 8 to the frame 24 and 8 to 17 to the frame 30 (the folds are sharper). From the
//! frame 31 the page is leaving the picture, and the vertices that nothing in it holds wander; the frames 31 to 40 keep the frame 30's shape and
//! are fitted with a turn, a scale and a shift only (rms 17 to 36). The slide's edge, which the mesh's border vertices hold loosely, was then set by the colour
//! change along each border vertex's outward normal (`k88_meshborder.py`: 1 to 22 px moved). Overlays of the mesh on the frames follow the grid's
//! lines and the page's edge (frames 12, 20, 26, 30 to the eye). The table keeps every second frame, 0 to 40 (px of a 640 px slide, x to the right, y
//! down from the slide's top left; the table's frame is the video frame after the transition's first plus 12, as the other tables'): between its rows
//! the vertices and shades are interpolated in a line, and after the last the old slide is not drawn (what is left of it, a part of the page at the
//! picture's left edge, is not held by anything the fit could see). A triangle is not drawn where the video's picture is not the texture warped by the
//! mesh (mean absolute difference above 28 of 255, or under half of its samples in the picture). The shade is the triangle's gain over the page at rest
//! (the light itself, a direction and a strength, was not separated: the gain is the measured brightness ratio of the same tile, smoothed over the
//! vertex and its eight neighbours, at most 1).
//!
//! Errors (`audit_compare.py`, the audit deck at 2 s, frames at 10, 30, 50, 70 and 90 % of the time; the rigid card of `turn3d_tracks::WIND_OLD` before):
//! 風 0.0130 to 0.0100 (0.0038 0.0115 0.0153 0.0339 0.0005 to 0.0031 0.0172 0.0175 0.0116 0.0005), invX 0.0190 to 0.0131 (0.0021 0.0147 0.0186
//! 0.0591 0.0006 to 0.0032 0.0185 0.0143 0.0289 0.0006).

use crate::turn3d::{Card, Face, Mesh};
use gpui_kit::{MeshVertex, Transform3D};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const NX: usize = 17;
const NY: usize = 9;
/// The video frames over which the page that is leaving becomes a rectangle (a few frames: the video's page goes square to the picture's left edge in a quarter of a second).
const SQUARE_FRAMES: f32 = 6.0;

struct Row {
    frame: f32,
    /// The vertices' places (x, y) in px of a 640 px slide, `NY` rows of `NX`.
    v: Vec<[f32; 2]>,
    /// The gain at each vertex (the mean of the gains of the cells around it that are drawn).
    g: Vec<f32>,
}

// limit-ok: the vertex counts are constants of the transition (and the rows follow the slide's shape, held to 1/56 .. 56 by `slide_aspect`)
fn rows() -> &'static [Row] {
    static ROWS: OnceLock<Vec<Row>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let mut v: BTreeMap<i32, Vec<f32>> = BTreeMap::new();
        let mut g: BTreeMap<i32, Vec<f32>> = BTreeMap::new();
        for line in include_str!("turn3d_wind.tsv").lines() {
            let mut it = line.split_whitespace();
            let (Some(frame), Some(kind)) = (it.next(), it.next()) else { continue };
            let Ok(frame) = frame.parse::<i32>() else { continue };
            let nums: Vec<f32> = it.filter_map(|s| s.parse().ok()).collect();
            if kind == "V" {
                v.insert(frame, nums);
            } else {
                g.insert(frame, nums);
            }
        }
        v.into_iter()
            .filter_map(|(frame, v)| {
                let tri = g.get(&frame)?;
                let v: Vec<[f32; 2]> = v.chunks(2).map(|c| [c[0], c[1]]).collect();
                if v.len() != NX * NY || tri.len() != (NX - 1) * (NY - 1) * 2 {
                    return None;
                }
                // Triangle t of the cell (i, j): 2 (j (NX - 1) + i) the upper one (tl, tr, bl), +1 the lower one (tr, br, bl); a cell is
                // drawn when both its triangles are.
                let cell: Vec<f32> = (0..(NX - 1) * (NY - 1)).map(|c| if tri[2 * c] < 0.0 || tri[2 * c + 1] < 0.0 { -1.0 } else { (tri[2 * c] + tri[2 * c + 1]) / 2.0 }).collect();
                let mut sum = vec![0.0_f32; NX * NY];
                let mut count = vec![0.0_f32; NX * NY];
                for j in 0..NY - 1 {
                    for i in 0..NX - 1 {
                        let c = cell[j * (NX - 1) + i];
                        if c < 0.0 {
                            continue;
                        }
                        for k in [j * NX + i, j * NX + i + 1, (j + 1) * NX + i, (j + 1) * NX + i + 1] {
                            sum[k] += c;
                            count[k] += 1.0;
                        }
                    }
                }
                let raw: Vec<f32> = sum.iter().zip(&count).map(|(s, n)| if *n > 0.0 { s / n } else { 1.0 }).collect();
                // The shade is smooth over the page (the folds are wide): the measured gains of single vertices carry the noise of the
                // lines of the grid, so each is the mean of the vertex and its eight neighbours.
                let g = (0..NX * NY)
                    .map(|n| {
                        let (i, j) = ((n % NX) as i32, (n / NX) as i32);
                        let (mut t, mut c) = (0.0, 0.0);
                        for dj in -1..=1 {
                            for di in -1..=1 {
                                let (x, y) = (i + di, j + dj);
                                if x >= 0 && y >= 0 && x < NX as i32 && y < NY as i32 {
                                    t += raw[y as usize * NX + x as usize];
                                    c += 1.0;
                                }
                            }
                        }
                        t / c
                    })
                    .collect();
                Some(Row { frame: frame as f32, v, g })
            })
            .collect()
    })
}

/// The last table frame of the mesh: after it the old slide is mostly out of the picture and a rigid card carries what is left of it (the mesh
/// there is held by nothing but the flat yellow of the page's last part, which tells no place).
#[cfg(test)]
pub(crate) fn last_frame() -> f32 {
    rows().last().map_or(0.0, |r| r.frame)
}

/// How fast the cloth's right edge goes to the left over the last rows, in px of a 640 px slide per video frame (the farthest right of the vertices, four frames apart: the
/// vertices at the end of the table are held loosely, but the edge's place is what the fit saw).
fn edge_speed(rows: &[Row], hold: &Row) -> f32 {
    let right = |r: &Row| r.v.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
    let last = &rows[rows.len() - 1];
    if last.frame > hold.frame { ((right(hold) - right(last)) / (last.frame - hold.frame)).max(1.0) } else { 1.0 }
}

/// The row whose shape is carried out of the picture: six video frames before the last row (the table's last rows have the page's shape of its frame 30 fitted by a turn, a scale and a
/// shift: the mesh there shrinks into a wad the video's page does not).
fn hold_row(rows: &[Row]) -> &Row {
    let last = &rows[rows.len() - 1];
    rows.iter().rev().find(|r| r.frame <= last.frame - 6.0).unwrap_or(&rows[0])
}

/// The old slide of 風 at the table's `frame` (12 is the first moving frame) as cloth: its cards (the triangles in bands of shade), none
/// once it has left. `mirror` -1 for the option that blows to the other side (the table is the right option's: the slide leaves to the left,
/// the file's `invX`); the slide's own picture is not mirrored, only where each part of it goes.
pub(crate) fn wind_old(mirror: f32, frame: f32, w: f32, h: f32) -> Vec<Card> {
    let rows = rows();
    let (Some(first), Some(_last)) = (rows.first(), rows.last()) else { return Vec::new() };
    // The cloth goes out of the picture smoothly (the video's page leaves with a part of it at the picture's left edge to the end; the old slide was dropped at the last row, a pop,
    // #88 風). The last rows' shapes are fitted with a turn, a scale and a shift only (the page has left the picture's middle, and the shape shrinks as the fit's scale), so from `hold_row`
    // on the shape of that row is carried to the left at the speed its right edge had to the last row.
    let hold = hold_row(rows);
    let exit = (frame - hold.frame).max(0.0) * edge_speed(rows, hold);
    // The page leaves squared up: over `SQUARE_FRAMES` frames after the hold row its shape (a slanted right edge, bowed top and bottom) becomes a rectangle, the page's width and the
    // height between the hold row's top and bottom rows, as the video's page goes to the picture's left edge (a rectangle, its folds straight).
    let squared = ((frame - hold.frame) / SQUARE_FRAMES).clamp(0.0, 1.0);
    let squared = squared * squared * (3.0 - 2.0 * squared);
    let right_edge = hold.v.iter().map(|p| p[0]).fold(f32::MIN, f32::max) - exit;
    let mean_y = |row: usize| (0..NX).map(|i| hold.v[row * NX + i][1]).sum::<f32>() / NX as f32;
    let (top, bottom) = (mean_y(0), mean_y(NY - 1));
    if exit > 0.0 && hold.v.iter().all(|p| p[0] - exit < 0.0) {
        return Vec::new();
    }
    let frame = frame.max(first.frame).min(hold.frame);
    let i = rows.windows(2).position(|p| frame <= p[1].frame).unwrap_or(rows.len().saturating_sub(2));
    let (a, b) = (&rows[i], rows.get(i + 1).unwrap_or(&rows[i]));
    let u = if b.frame > a.frame { ((frame - a.frame) / (b.frame - a.frame)).clamp(0.0, 1.0) } else { 0.0 };
    let place = |n: usize| {
        // The mirror takes the vertex of the mirrored column, its place mirrored across the slide's middle.
        let (i, j) = (n % NX, n / NX);
        let src = if mirror < 0.0 { j * NX + (NX - 1 - i) } else { n };
        let x = a.v[src][0] + (b.v[src][0] - a.v[src][0]) * u - exit;
        let y = a.v[src][1] + (b.v[src][1] - a.v[src][1]) * u;
        let (column, row) = ((src % NX) as f32 / (NX - 1) as f32, (src / NX) as f32 / (NY - 1) as f32);
        let x = x + (right_edge - 640.0 * (1.0 - column) - x) * squared;
        let y = y + (top + (bottom - top) * row - y) * squared;
        let x = if mirror < 0.0 { 640.0 - x } else { x };
        let gain = a.g[src] + (b.g[src] - a.g[src]) * u;
        ([(x / 640.0 - 0.5) * w, (y / 360.0 - 0.5) * h, 0.0], gain)
    };
    let placed: Vec<([f32; 3], f32)> = (0..NX * NY).map(place).collect();
    // The brightness is at the vertices (the measured gain there, at most 1: a sheet at its rest brightness is shade 1, a brighter fold is kept at 1) and the renderers interpolate it
    // across each triangle (Gouraud): the folds are smooth, not a flat brightness for each triangle in bands (user, 2026-11-29: the shade looked flat). The wind's mesh is flat (its
    // folds are in the measured brightness, not in a depth: the normals the other sheets shade by, `turn3d_shade`, are all straight toward the viewer here).
    let vertices: Vec<MeshVertex> = placed
        .iter()
        .enumerate()
        .map(|(n, (p, gain))| {
            let mut vertex = MeshVertex::new(*p, [(n % NX) as f32 / (NX - 1) as f32, (n / NX) as f32 / (NY - 1) as f32]);
            vertex.shade = gain.clamp(0.0, 1.0);
            vertex
        })
        .collect();
    let mut indices: Vec<u32> = Vec::with_capacity((NX - 1) * (NY - 1) * 6);
    for j in 0..NY - 1 {
        for i in 0..NX - 1 {
            // Every cell is drawn: the mesh is one connected cloth (a cell the fit found no page under is where the page is out of the picture or the vertices
            // are carried by the turn of the rest; dropping it left holes and rectangular pieces, 18 of the comparison video).
            let id = |x: usize, y: usize| (y * NX + x) as u32;
            let (tl, tr, bl, br) = (id(i, j), id(i + 1, j), id(i, j + 1), id(i + 1, j + 1));
            indices.extend([tl, tr, bl, tr, br, bl]);
        }
    }
    let transform = Transform3D::translate(w / 2.0, h / 2.0, 0.0);
    vec![Card { face: Face::Old, transform, cull_back: false, shade: 1.0, mesh: Some(Mesh { vertices: vertices.into(), indices: indices.into() }), white: 0.0, opacity: 1.0 }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_parses_and_the_slide_starts_at_rest_and_leaves() {
        assert!(!rows().is_empty());
        let start = &rows()[0];
        // At the first row the slide fills the picture (the corners of the mesh at those of the slide, within a few px).
        assert!(start.v[0][0].abs() < 4.0 && start.v[0][1].abs() < 4.0, "{:?}", start.v[0]);
        assert!((start.v[NX * NY - 1][0] - 640.0).abs() < 4.0);
        assert!(!wind_old(1.0, 12.0, 640.0, 360.0).is_empty());
        // It goes on out of the picture after the last row, and is gone only once all of it is out (no pop at the last row).
        assert!(!wind_old(1.0, last_frame() + 1.0, 640.0, 360.0).is_empty());
        assert!(wind_old(1.0, last_frame() + 30.0, 640.0, 360.0).is_empty());
    }

    #[test]
    fn the_other_option_is_the_mirror_image() {
        // A vertex of the right option at x goes to 640 - x for the left one, in the mirrored column.
        let right = wind_old(1.0, 30.0, 640.0, 360.0);
        let left = wind_old(-1.0, 30.0, 640.0, 360.0);
        let at = |cards: &[Card], n: usize| cards[0].mesh.as_ref().map(|m| m.vertices[n].position).unwrap_or_default();
        let (r, l) = (at(&right, 5), at(&left, NX - 1 - 5));
        assert!((r[0] + l[0]).abs() < 0.2 && (r[1] - l[1]).abs() < 0.2, "{r:?} {l:?}");
    }

    #[test]
    fn the_cloth_stays_one_piece_every_cell_is_drawn_and_neighbours_do_not_part() {
        let triangles = |cards: &[Card]| cards.iter().map(|c| c.mesh.as_ref().map_or(0, |m| m.indices.len() / 3)).sum::<usize>();
        let mut previous: Option<Vec<[f32; 3]>> = None;
        let mut frame = 12.0;
        while frame <= last_frame() {
            for mirror in [1.0, -1.0] {
                let cards = wind_old(mirror, frame, 640.0, 360.0);
                assert_eq!(triangles(&cards), (NX - 1) * (NY - 1) * 2, "frame {frame}: no triangle is left out");
            }
            let cards = wind_old(1.0, frame, 640.0, 360.0);
            let now: Vec<[f32; 3]> = cards[0].mesh.as_ref().map(|m| m.vertices.iter().map(|v| v.position).collect()).unwrap_or_default();
            if let Some(before) = &previous {
                // Between frames (1/30 s) the offset of a vertex from its neighbour's changes by a few tens of px of 640 at most (the table's own largest: 46 over two frames).
                for n in 0..NX * NY {
                    let neighbours = [(n % NX + 1 < NX).then_some(n + 1), (n / NX + 1 < NY).then_some(n + NX)];
                    for m in neighbours.into_iter().flatten() {
                        let moved = ((now[m][0] - now[n][0]) - (before[m][0] - before[n][0])).hypot((now[m][1] - now[n][1]) - (before[m][1] - before[n][1]));
                        assert!(moved < 30.0, "frame {frame}: vertices {n} and {m} part by {moved}");
                    }
                }
            }
            previous = Some(now);
            frame += 1.0;
        }
    }
}
