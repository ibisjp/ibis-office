// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The shading of the bent sheets of the 3D transitions, in one place (ibisOffice #88): the cloth (プレステージ, カーテン), the rolled sheet (はがす) and 風. A mesh is shaded at its
//! vertices, from the normal at each (`vertex_normals`: the sum of the normals of the triangles that meet there, each weighted by its area) and the way the surface is lit
//! (`lit_shade`: a light, or `facing_shade`: the viewer's own direction), and the renderers interpolate the brightness across each triangle (`MeshVertex::shade`, Gouraud), so
//! the folds are smooth and not a flat brightness for each triangle (user, 2026-11-29).

use gpui_kit::MeshVertex;

/// The normal at each vertex of a mesh whose triangles are `indices` (three each): the sum of the normals of the triangles that meet at it, each as long as twice its area (the larger a
/// triangle, the more it weighs at its corners). Not made unit (a vertex no triangle meets has a zero normal).
pub(crate) fn vertex_normals(vertices: &[MeshVertex], indices: &[u32]) -> Vec<[f32; 3]> {
    // limit-ok: one normal for each vertex of the mesh (`vertices`, already held).
    let mut normals = vec![[0.0f32; 3]; vertices.len()];
    for tri in indices.chunks_exact(3) {
        let p = |k: usize| vertices[tri[k] as usize].position;
        let (a, b, d) = (p(0), p(1), p(2));
        let (e1, e2) = ([b[0] - a[0], b[1] - a[1], b[2] - a[2]], [d[0] - a[0], d[1] - a[1], d[2] - a[2]]);
        let normal = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
        for &corner in tri {
            let sum = &mut normals[corner as usize];
            sum[0] += normal[0];
            sum[1] += normal[1];
            sum[2] += normal[2];
        }
    }
    normals
}

fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// The brightness of a surface with `normal` lit from the direction `light` (toward the light): `base + range |n . L|` over the share a surface facing the viewer (the z axis) has of
/// it, at most 1 (a sheet that faces the viewer is as it is, one turned from the light or folded is darker). The cloth's law (`turn3d_cloth`).
pub(crate) fn lit_shade(normal: [f32; 3], light: [f32; 3], base: f32, range: f32) -> f32 {
    let (n, l) = (length(normal).max(1e-6), length(light));
    let facing = ((normal[0] * light[0] + normal[1] * light[1] + normal[2] * light[2]) / (n * l)).abs();
    let front = light[2].abs() / l;
    (base + range * (facing / front).min(1.0)).clamp(0.0, 1.0)
}

/// The brightness of a surface with `normal` to a viewer on the z axis: `1 - dark (1 - |n_z|)` (a surface edge-on to the viewer as dark as `1 - dark`; one facing it, or its back, not at
/// all): the rolled sheet's law (`turn3d::ROLL_DARK`).
pub(crate) fn facing_shade(normal: [f32; 3], dark: f32) -> f32 {
    let n = length(normal);
    if n < 1e-6 {
        return 1.0;
    }
    1.0 - dark * (1.0 - (normal[2] / n).abs().clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(tilt: f32) -> (Vec<MeshVertex>, Vec<u32>) {
        // 4 x 3 vertices, rising to the right by `tilt` per column.
        let vertices: Vec<MeshVertex> = (0..12).map(|n| MeshVertex::new([(n % 4) as f32, (n / 4) as f32, tilt * (n % 4) as f32], [0.0, 0.0])).collect();
        let mut indices = Vec::new();
        for j in 0..2u32 {
            for i in 0..3u32 {
                let id = |a: u32, b: u32| b * 4 + a;
                indices.extend([id(i, j), id(i + 1, j), id(i, j + 1), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)]);
            }
        }
        (vertices, indices)
    }

    #[test]
    fn a_flat_grid_faces_the_viewer_and_a_tilted_one_is_darker() {
        let (v, i) = grid(0.0);
        assert!(vertex_normals(&v, &i).iter().all(|&n| (facing_shade(n, 0.6) - 1.0).abs() < 1e-5));
        let (v, i) = grid(1.0);
        let normals = vertex_normals(&v, &i);
        // Rising at 45 degrees: |n_z| = 1 / sqrt 2.
        let shade = facing_shade(normals[5], 0.6);
        assert!((shade - (1.0 - 0.6 * (1.0 - std::f32::consts::FRAC_1_SQRT_2))).abs() < 1e-4, "{shade}");
    }

    #[test]
    fn the_brightness_goes_from_facing_to_edge_on() {
        assert_eq!(facing_shade([0.0, 0.0, 1.0], 0.6), 1.0);
        assert_eq!(facing_shade([0.0, 0.0, -3.0], 0.6), 1.0);
        assert!((facing_shade([1.0, 0.0, 0.0], 0.6) - 0.4).abs() < 1e-6);
        assert_eq!(facing_shade([0.0, 0.0, 0.0], 0.6), 1.0, "a vertex no triangle meets");
    }

    #[test]
    fn a_surface_facing_the_light_is_as_bright_as_it_gets_by_the_cloths_law() {
        let light = [-0.4, -0.5, 1.0];
        let facing_the_light = lit_shade(light, light, 0.55, 0.45);
        assert!((facing_the_light - 1.0).abs() < 1e-5);
        assert!(lit_shade([1.0, 1.0, 0.0], light, 0.55, 0.45) < facing_the_light);
    }
}
