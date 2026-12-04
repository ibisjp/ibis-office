// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The old slide of ページめくり (単一, `pageCurlSingle`) as a curled sheet (ibisOffice #88; user, 2026-11-29: in PowerPoint the lines of the grid at the right of the page
//! wave with the curl, in ibisOffice they are straight). PowerPoint for Windows (Microsoft 365 16.0.20527, `CreateVideo`, 720p, 30 frames a second, a 2 s transition; the audit
//! deck `audit-trans-3d-16x9-dur2000`, slide 45, the option `invX`, the transition's first video frame 5961).
//!
//! The table `turn3d_curl.tsv` is measured on that video with the pipeline of 風 (`turn3d_wind`): `scripts/transition-fit/k88_meshtrack.py` and `k88_wind_table.py`, forward
//! from the page at rest (video frame 5961, the texture): a mesh of 17 x 9 vertices over it and, for each of the following frames, the vertices' places found by Gauss-Newton
//! on the blurred squared difference of the frame and the texture warped by the mesh (a gain per triangle: the shade; a smoothness term; sigma 8, 4, 2, 1 px of the 960 x 540
//! frame). The fit's rms difference of the picture is 0.1 to 6 levels of 255 to the video frame 11 after the first, 7 to 17.8 for the frames 12 to 34 (the page is lifted
//! and turned and its back, white, shows: the texture does not tell the places there), 0.9 to 4.8 after. The table keeps the frames 11 to 29 after the first (every frame; the table's frame is
//! the video frame after the transition's first plus 12, as the other tables': 23 to 41). Before it (the page lies and begins to lift) and after it (the page is leaving) the sheet of
//! `turn3d::page_curl_single`'s own table (`PAGE_CURL_SINGLE`) carries the old slide: there the mesh is worse than it (the blurred squared difference against the video, 160 x 90, `k88_drape.py compare`
//! style: frames 14 to 22 0.0034 to 0.012 against 0.0019 to 0.0033, frames 42 to 49 0.052 to 0.091 against 0.0013 to 0.0095). Inside it: table frames 23 to 41 the sheet 0.0067 to 0.0222 (mean 0.0138),
//! the mesh 0.0031 to 0.0055 (mean 0.0040). The shade is the triangle's gain over the page at rest,
//! smoothed over the vertex and its eight neighbours, at most 1, and is given to the vertices (`MeshVertex::shade`: Gouraud).

use crate::turn3d::{Card, Face, Mesh};
use gpui_kit::{MeshVertex, Transform3D};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const NX: usize = 17;
const NY: usize = 9;

struct Row {
    frame: f32,
    /// The vertices' places (x, y) in px of a 640 px slide, `NY` rows of `NX`.
    v: Vec<[f32; 2]>,
    /// The gain at each vertex.
    g: Vec<f32>,
}

// limit-ok: the vertex counts are constants of the transition (and the rows follow the slide's shape, held to 1/56 .. 56 by `slide_aspect`)
fn rows() -> &'static [Row] {
    static ROWS: OnceLock<Vec<Row>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let mut v: BTreeMap<i32, Vec<f32>> = BTreeMap::new();
        let mut g: BTreeMap<i32, Vec<f32>> = BTreeMap::new();
        for line in include_str!("turn3d_curl.tsv").lines() {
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
                // Triangle t of the cell (i, j): 2 (j (NX - 1) + i) the upper one, +1 the lower one; a cell counts when both its triangles were found.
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

/// The first and the last table frame of the mesh: before it the slide is at rest and after it the old slide has gone.
#[cfg(test)]
pub(crate) fn frames() -> (f32, f32) {
    let rows = rows();
    (rows.first().map_or(f32::MAX, |r| r.frame), rows.last().map_or(0.0, |r| r.frame))
}

/// The old slide of ページめくり (単一) at the table's `frame` as a curled sheet: one card whose mesh has the measured vertices and shades. `mirror` -1 for the other option (the table is
/// the right one's, `invX`); the slide's picture is not mirrored, only where each part goes.
// limit-ok: the vertex counts are constants of the transition (and the rows follow the slide's shape, held to 1/56 .. 56 by `slide_aspect`)
pub(crate) fn curl_old(mirror: f32, frame: f32, w: f32, h: f32) -> Option<Card> {
    let rows = rows();
    let (first, last) = (rows.first()?, rows.last()?);
    if frame < first.frame || frame > last.frame {
        return None;
    }
    let i = rows.windows(2).position(|p| frame <= p[1].frame).unwrap_or(rows.len().saturating_sub(2));
    let (a, b) = (&rows[i], rows.get(i + 1).unwrap_or(&rows[i]));
    let u = if b.frame > a.frame { ((frame - a.frame) / (b.frame - a.frame)).clamp(0.0, 1.0) } else { 0.0 };
    let vertices: Vec<MeshVertex> = (0..NX * NY)
        .map(|n| {
            let (i, j) = (n % NX, n / NX);
            let src = if mirror < 0.0 { j * NX + (NX - 1 - i) } else { n };
            let x = a.v[src][0] + (b.v[src][0] - a.v[src][0]) * u;
            let y = a.v[src][1] + (b.v[src][1] - a.v[src][1]) * u;
            let x = if mirror < 0.0 { 640.0 - x } else { x };
            let gain = (a.g[src] + (b.g[src] - a.g[src]) * u).clamp(0.0, 1.0);
            MeshVertex::new([(x / 640.0 - 0.5) * w, (y / 360.0 - 0.5) * h, 0.0], [i as f32 / (NX - 1) as f32, j as f32 / (NY - 1) as f32]).with_shade(gain)
        })
        .collect();
    let id = |x: usize, y: usize| (y * NX + x) as u32;
    let mut indices: Vec<u32> = Vec::with_capacity((NX - 1) * (NY - 1) * 6);
    for j in 0..NY - 1 {
        for i in 0..NX - 1 {
            let (tl, tr, bl, br) = (id(i, j), id(i + 1, j), id(i, j + 1), id(i + 1, j + 1));
            indices.extend([tl, tr, bl, tr, br, bl]);
        }
    }
    Some(Card {
        face: Face::Old,
        transform: Transform3D::translate(w / 2.0, h / 2.0, 0.0),
        cull_back: false,
        shade: 1.0,
        mesh: Some(Mesh { vertices: vertices.into(), indices: indices.into() }),
        white: 0.0,
        opacity: 1.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_parses_and_the_slide_is_a_bent_sheet_between_its_first_and_last_frames() {
        let (first, last) = frames();
        assert!(first < last && first >= 20.0, "{first} {last}");
        assert!(curl_old(1.0, first - 1.0, 640.0, 360.0).is_none() && curl_old(1.0, last + 1.0, 640.0, 360.0).is_none());
        let card = curl_old(1.0, first + 10.0, 640.0, 360.0).expect("the mesh in its frames");
        let mesh = card.mesh.as_ref().unwrap();
        assert_eq!(mesh.vertices.len(), NX * NY);
        // The shade is at each vertex (smooth), inside 0 to 1, and not all alike (a bent sheet is darker where it turns from the light).
        let shades: Vec<f32> = mesh.vertices.iter().map(|v| v.shade).collect();
        assert!(shades.iter().all(|s| (0.0..=1.0).contains(s)));
        assert!(shades.iter().cloned().fold(0.0, f32::max) - shades.iter().cloned().fold(1.0, f32::min) > 0.02);
    }

    #[test]
    fn the_other_option_is_the_mirror_image() {
        let (first, _) = frames();
        let at = |mirror: f32, n: usize| curl_old(mirror, first + 4.0, 640.0, 360.0).unwrap().mesh.unwrap().vertices[n].position;
        let (r, l) = (at(1.0, 5), at(-1.0, NX - 1 - 5));
        assert!((r[0] + l[0]).abs() < 0.2 && (r[1] - l[1]).abs() < 0.2, "{r:?} {l:?}");
    }
}
