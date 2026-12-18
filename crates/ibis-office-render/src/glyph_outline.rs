// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Glyphs as outlines, for text painted with a gradient or a pattern
//! (`rich_text`): GPUI paints a glyph in one colour, so such text is
//! painted as the polygons of its glyphs instead.

/// Polygons (the glyph's contours, flattened) of glyph `glyph` of the font
/// in `data` (the `index`th of a collection) at `size` pixels and variable-font
/// axis coordinates `variations`, from its origin on the baseline, y down.
/// `None` when the outline cannot be read (the web build reads the bytes of the
/// fonts it carries, `font_data` of gpui-pre-wgpu, with skrifa as the desktop does).
#[cfg(any(all(any(target_os = "macos", target_os = "linux", windows), feature = "export"), target_family = "wasm"))]
pub(crate) fn glyph_polygons(data: &[u8], index: u32, glyph: u32, size: f32, variations: &[([u8; 4], f32)]) -> Option<Vec<Vec<(f32, f32)>>> {
    use skrifa::MetadataProvider as _;
    use skrifa::instance::Size;
    use skrifa::outline::DrawSettings;
    let font = skrifa::FontRef::from_index(data, index).ok()?;
    let location = font.axes().location(variations.iter().map(|(tag, value)| (skrifa::Tag::new(tag), *value)));
    let outlines = font.outline_glyphs();
    let outline = outlines.get(skrifa::GlyphId::new(glyph))?;
    let mut pen = Flatten::default();
    outline.draw(DrawSettings::unhinted(Size::new(size), &location), &mut pen).ok()?;
    pen.close_contour();
    Some(pen.contours)
}

#[cfg(not(any(all(any(target_os = "macos", target_os = "linux", windows), feature = "export"), target_family = "wasm")))]
pub(crate) fn glyph_polygons(_data: &[u8], _index: u32, _glyph: u32, _size: f32, _variations: &[([u8; 4], f32)]) -> Option<Vec<Vec<(f32, f32)>>> {
    None
}

/// Collects a glyph's contours as polygons, curves cut into short lines,
/// y turned down.
#[cfg(any(all(any(target_os = "macos", target_os = "linux", windows), feature = "export"), target_family = "wasm"))]
#[derive(Default)]
struct Flatten {
    contours: Vec<Vec<(f32, f32)>>,
    current: Vec<(f32, f32)>,
}

#[cfg(any(all(any(target_os = "macos", target_os = "linux", windows), feature = "export"), target_family = "wasm"))]
impl Flatten {
    fn close_contour(&mut self) {
        if self.current.len() >= 3 {
            self.contours.push(std::mem::take(&mut self.current));
        } else {
            self.current.clear();
        }
    }

    fn last(&self) -> (f32, f32) {
        self.current.last().copied().unwrap_or((0.0, 0.0))
    }
}

/// Lines a curve is cut into.
#[cfg(any(all(any(target_os = "macos", target_os = "linux", windows), feature = "export"), target_family = "wasm"))]
const STEPS: usize = 8;

#[cfg(any(all(any(target_os = "macos", target_os = "linux", windows), feature = "export"), target_family = "wasm"))]
impl skrifa::outline::OutlinePen for Flatten {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close_contour();
        self.current.push((x, -y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.current.push((x, -y));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let (x0, y0) = self.last();
        let (c, e) = ((cx0, -cy0), (x, -y));
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            self.current.push((u * u * x0 + 2.0 * u * t * c.0 + t * t * e.0, u * u * y0 + 2.0 * u * t * c.1 + t * t * e.1));
        }
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let (x0, y0) = self.last();
        let (a, b, e) = ((cx0, -cy0), (cx1, -cy1), (x, -y));
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            let (k0, k1, k2, k3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.current.push((k0 * x0 + k1 * a.0 + k2 * b.0 + k3 * e.0, k0 * y0 + k1 * a.1 + k2 * b.1 + k3 * e.1));
        }
    }

    fn close(&mut self) {
        self.close_contour();
    }
}

#[cfg(all(test, windows, feature = "export"))]
mod tests {
    use super::*;

    fn signed_area(poly: &[(f32, f32)]) -> f64 {
        let n = poly.len();
        if n < 3 {
            return 0.0;
        }
        let mut sum = 0.0f64;
        for i in 0..n {
            let (x0, y0) = poly[i];
            let (x1, y1) = poly[(i + 1) % n];
            sum += f64::from(x0) * f64::from(y1) - f64::from(x1) * f64::from(y0);
        }
        0.5 * sum
    }

    /// Filled area of flattened glyph contours (outer minus inner holes via signed shoelace sum).
    fn total_filled_area(contours: &[Vec<(f32, f32)>]) -> f64 {
        contours.iter().map(|c| signed_area(c)).sum::<f64>().abs()
    }

    /// K0192 Phase H Wave 1 H0-b T24 (R10): `glyph_polygons` applies variable-font `wght` / `wdth`
    /// coordinates rather than staying fixed at `LocationRef::default()`.
    #[test]
    fn k0192_t24_glyph_polygons_reflect_variable_weight_and_width() {
        use skrifa::MetadataProvider as _;

        let fonts = std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")).unwrap_or_else(|| std::path::PathBuf::from("C:/Windows/Fonts"));
        let bahn = std::fs::read(fonts.join("bahnschrift.ttf")).expect("Bahnschrift installed on Windows");
        let font = skrifa::FontRef::from_index(&bahn, 0).expect("parse Bahnschrift");

        for ch in ['H', 'O', 'M', 'A'] {
            let gid = font.charmap().map(ch).expect("glyph in Bahnschrift").to_u32();
            let poly_default = glyph_polygons(&bahn, 0, gid, 72.0, &[]).expect("default polygons");
            let poly_400 = glyph_polygons(&bahn, 0, gid, 72.0, &[(*b"wght", 400.0)]).expect("wght=400 polygons");
            let poly_700 = glyph_polygons(&bahn, 0, gid, 72.0, &[(*b"wght", 700.0)]).expect("wght=700 polygons");
            let poly_300 = glyph_polygons(&bahn, 0, gid, 72.0, &[(*b"wght", 300.0)]).expect("wght=300 polygons");

            let area_default = total_filled_area(&poly_default);
            let area_300 = total_filled_area(&poly_300);
            let area_400 = total_filled_area(&poly_400);
            let area_700 = total_filled_area(&poly_700);

            assert!((area_default - area_400).abs() < 1e-2, "default area should match wght=400 for {ch}");
            assert!(
                area_300 < area_400 && area_700 > area_400 * 1.25,
                "T24: Bahnschrift '{ch}' filled area must grow monotonically with wght: 300={area_300:.1}, 400={area_400:.1}, 700={area_700:.1}"
            );
            assert_ne!(poly_700, poly_default, "T24: wght=700 polygons must differ from LocationRef::default()");
        }

        // Width axis (`wdth=75` Condensed) must produce a narrower horizontal bounding box than `wdth=100`.
        let gid_m = font.charmap().map('M').unwrap().to_u32();
        let bbox_w = |polys: &[Vec<(f32, f32)>]| {
            let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
            for c in polys {
                for &(x, _) in c {
                    lo = lo.min(x);
                    hi = hi.max(x);
                }
            }
            hi - lo
        };
        let w100 = bbox_w(&glyph_polygons(&bahn, 0, gid_m, 72.0, &[(*b"wdth", 100.0)]).unwrap());
        let w75 = bbox_w(&glyph_polygons(&bahn, 0, gid_m, 72.0, &[(*b"wdth", 75.0)]).unwrap());
        assert!(w75 < w100 * 0.90, "T24: Bahnschrift wdth=75 bbox width ({w75:.1}) must be clearly narrower than wdth=100 ({w100:.1})");

        // Static font regression check (Calibri): passing variations does not break outline extraction.
        let calibri = std::fs::read(fonts.join("calibri.ttf")).expect("Calibri installed on Windows");
        let cal_ref = skrifa::FontRef::from_index(&calibri, 0).unwrap();
        let gid_h = cal_ref.charmap().map('H').unwrap().to_u32();
        assert_eq!(
            glyph_polygons(&calibri, 0, gid_h, 72.0, &[(*b"wght", 700.0)]),
            glyph_polygons(&calibri, 0, gid_h, 72.0, &[]),
            "static Calibri outline must be unchanged when variations are passed"
        );
    }
}
