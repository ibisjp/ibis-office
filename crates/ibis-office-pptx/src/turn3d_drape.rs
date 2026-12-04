// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The new slide of ドレープ (`drape`) as a bent sheet while it comes down (ibisOffice #88; user, 2026-11-29: PowerPoint's page curves, darker toward its
//! lower edge, with the lines of the grid bent; a rigid card is flat and bright). PowerPoint for Windows (Microsoft 365 16.0.20527, `CreateVideo`, 720p, 30 frames a
//! second, a 2 s transition; the audit deck `audit-trans-3d-16x9-dur2000`, slide 36, the option `invX`, the transition's first video frame 4738).
//!
//! The table `turn3d_drape.tsv` is measured on that video with the pipeline of 風 (`turn3d_wind`): `scripts/transition-fit/k88_meshtrack.py` and `k88_wind_table.py`. The
//! page that is at rest at the end of the transition (video frame 4738 + 53, where the picture has not moved for 3 frames) is the texture, and the video is followed
//! **backwards** from it: a mesh of 17 x 9 vertices over the texture, and for each earlier frame the vertices' places on the screen found by Gauss-Newton on the blurred
//! squared difference of the frame and the texture warped by the mesh (a gain per triangle: the shade; a smoothness term; a robust weight against the other slide showing
//! through; sigma 8, 4, 2, 1 px of the 960 x 540 frame, coarse to fine). The fit's rms difference of the picture is 0.1 to 2.1 levels of 255 from the rest back to video frame
//! 16 after the first (table frame 28), 4.7, 5.2 and 8.0 at 15, 14 and 13 (table 27, 26, 25 and on the table the first row 24 is the video's frame 12 after the first,
//! where the page's top is out of the picture and the vertices there are held by the smoothness alone); the frames before are not used: the page is mostly above the picture
//! (errors 37 to 49). The table keeps the frames 24 to 43 (every frame; from 44 the mesh's picture is worse than the rigid card's: 0.0064 to 0.0075 against 0.0047 to 0.0050); the table's frame is the video frame after the transition's first plus 12, as the other tables'.
//! Before the first row (the fall from above) and after the last (the settling, a rigid fit of 0.0018 in `turn3d_tracks::DRAPE_NEW`) the rigid card of that table carries the
//! slide. Errors (the blurred squared difference of 160 x 90 pictures, `scripts/transition-fit`'s `meshfit` measure; the video's frames against `--export ui`'s at the same time): table frames 24 to 43
//! the rigid card 0.0112 (0.0535 at 24, 0.0449 at 25), the mesh 0.0059 (0.0111, 0.0167); frames 26 to 43 0.0069 against 0.0050. (Table frames 12 to 23, the fall from above, are not carried by
//! the mesh: 0.12 to 0.14 at 22 and 23, as before.) The shade is the triangle's gain over the page at rest (the measured brightness ratio of the same tile, smoothed over the vertex and its eight neighbours, at most 1)
//! and is given to the vertices (`MeshVertex::shade`: Gouraud, smooth across the triangles).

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
        for line in include_str!("turn3d_drape.tsv").lines() {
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

/// The first and the last table frame the mesh carries the new slide: before and after it the rigid card does.
#[cfg(test)]
pub(crate) fn frames() -> (f32, f32) {
    let rows = rows();
    (rows.first().map_or(f32::MAX, |r| r.frame), rows.last().map_or(0.0, |r| r.frame))
}

/// The new slide of ドレープ at the table's `frame` as a bent sheet: one card whose mesh has the measured vertices and shades. `mirror` -1 for the other option (the table is
/// the right one's, `invX`); the slide's picture is not mirrored, only where each part goes.
// limit-ok: the vertex counts are constants of the transition (and the rows follow the slide's shape, held to 1/56 .. 56 by `slide_aspect`)
pub(crate) fn drape_new(mirror: f32, frame: f32, w: f32, h: f32) -> Option<Card> {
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
        face: Face::New,
        transform: Transform3D::translate(w / 2.0, h / 2.0, 0.0),
        cull_back: false,
        shade: 1.0,
        mesh: Some(Mesh { vertices: vertices.into(), indices: indices.into() }),
        white: 0.0,
        opacity: 1.0,
    })
}

/// The shade of the new slide's rigid card while it comes down, before the mesh's frames (table frames 12 to 23), as (frame, upper edge, lower edge) gains: the brightness of
/// the blue pixels of the video's sheet (slide 36, start 4738; the blue of the slide's lower half, 30 136 229 at rest) over that blue, at the top and the bottom fifth of the rows
/// the sheet covers. The sheet is dark all over (0.78) while its back is toward the viewer and then its lower edge, curving under, darker (0.61 to 0.79) while its upper stays
/// as lit as at rest. (The frames 15 and 16 had no blue to measure: they are between the 14 and the 17.) The user (2026-11-29): the back is not shaded.
const FALL_SHADE: &[(f32, f32, f32)] = &[
    (12.0, 0.78, 0.78),
    (13.0, 0.78, 0.78),
    (14.0, 0.79, 0.78),
    (17.0, 0.93, 0.79),
    (18.0, 0.96, 0.79),
    (19.0, 0.99, 0.66),
    (20.0, 0.99, 0.68),
    (21.0, 0.99, 0.74),
    (22.0, 0.92, 0.67),
    (23.0, 1.0, 0.61),
];

/// `card` (the rigid flat card of the new slide) as a two-row mesh with the shades of `FALL_SHADE` at its table `frame`: the corner that is higher on the screen has the
/// upper edge's gain, the other the lower edge's (the sheet turns over as it falls, so which edge of the slide is the lower one changes).
pub(crate) fn shade_falling(card: Card, frame: f32, w: f32, h: f32) -> Card {
    let t = FALL_SHADE;
    let i = t.iter().position(|r| r.0 >= frame).unwrap_or(t.len() - 1);
    let (a, b) = (t[i.saturating_sub(1)], t[i]);
    let u = if b.0 > a.0 { ((frame - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
    let (upper, lower) = (a.1 + (b.1 - a.1) * u, a.2 + (b.2 - a.2) * u);
    let screen_y = |y: f32| card.transform.project(w / 2.0, y, 0.0).map(|p| p.1);
    let top_is_upper = match (screen_y(0.0), screen_y(h)) {
        (Some(top), Some(bottom)) => top <= bottom,
        _ => true,
    };
    // The gains were measured on the blue of the slide's lower half, so they are the gains at its two ends: the middle of the slide (v 0.5) and its bottom edge (v 1) -
    // `upper` at the end that is higher on the screen, `lower` at the other; the slide's upper half has the gain of the middle.
    let (gain_middle, gain_bottom) = if top_is_upper { (upper, lower) } else { (lower, upper) };
    let vertex = |x: f32, y: f32, gain: f32| MeshVertex::new([x, y, 0.0], [x / w, y / h]).with_shade(gain);
    let vertices = vec![
        vertex(0.0, 0.0, gain_middle),
        vertex(w, 0.0, gain_middle),
        vertex(0.0, h / 2.0, gain_middle),
        vertex(w, h / 2.0, gain_middle),
        vertex(0.0, h, gain_bottom),
        vertex(w, h, gain_bottom),
    ];
    Card { mesh: Some(Mesh { vertices: vertices.into(), indices: vec![0u32, 1, 2, 1, 3, 2, 2, 3, 4, 3, 5, 4].into() }), ..card }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_parses_and_the_slide_is_a_bent_sheet_between_its_first_and_last_frames() {
        let (first, last) = frames();
        assert!(first < last && first >= 20.0, "{first} {last}");
        assert!(drape_new(1.0, first - 1.0, 640.0, 360.0).is_none() && drape_new(1.0, last + 1.0, 640.0, 360.0).is_none());
        let card = drape_new(1.0, first + 3.0, 640.0, 360.0).expect("the mesh in its frames");
        let mesh = card.mesh.as_ref().unwrap();
        assert_eq!(mesh.vertices.len(), NX * NY);
        // The shade is at each vertex (smooth), inside 0 to 1, and not all alike (a bent sheet is darker where it turns from the light).
        let shades: Vec<f32> = mesh.vertices.iter().map(|v| v.shade).collect();
        assert!(shades.iter().all(|s| (0.0..=1.0).contains(s)));
        assert!(shades.iter().cloned().fold(0.0, f32::max) - shades.iter().cloned().fold(1.0, f32::min) > 0.05);
    }

    #[test]
    fn the_other_option_is_the_mirror_image() {
        let (first, _) = frames();
        let at = |mirror: f32, n: usize| drape_new(mirror, first + 4.0, 640.0, 360.0).unwrap().mesh.unwrap().vertices[n].position;
        let (r, l) = (at(1.0, 5), at(-1.0, NX - 1 - 5));
        assert!((r[0] + l[0]).abs() < 0.2 && (r[1] - l[1]).abs() < 0.2, "{r:?} {l:?}");
    }
}
