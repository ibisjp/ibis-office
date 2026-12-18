// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Bundled Public Domain map boundaries (Natural Earth v5.1.1, GADM columns excluded; `data/geo/README.md`)
//! for `chartEx` `layoutId="regionMap"` (K0242): world countries/territories (Admin 0) and Japan's 47 prefectures (Admin 1).

use std::collections::HashMap;
use std::sync::LazyLock;

const GEO_ZST: &[u8] = include_bytes!("../data/geo/world-and-japan.geo.zst");
const MAGIC: &[u8; 8] = b"IBISGEO1";
const LON_SCALE: f32 = 180.0;
const LAT_SCALE: f32 = 360.0;

/// Geographic scope of a region map chart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GeoScope {
    /// World countries and territories (Admin 0).
    #[default]
    World,
    /// Japan's 47 prefectures (Admin 1).
    Japan,
}

/// One geographic region (country/territory or Japan prefecture) with outer boundary rings in degrees `(lon, lat)`.
#[derive(Clone, Debug)]
pub struct GeoRegion {
    /// Canonical code (ISO 3166-1 alpha-2/3 for world; ISO 3166-2 `JP-01..JP-47` for Japan).
    pub code: String,
    /// English display name.
    pub name_en: String,
    /// Japanese display name.
    pub name_ja: String,
    /// Visual label anchor `(lon, lat)` in degrees.
    pub label_lon: f32,
    pub label_lat: f32,
    /// Outer polygon rings in degrees `(lon, lat)`.
    pub rings: Vec<Vec<(f32, f32)>>,
}

/// Loaded boundary dataset and normalized name lookup tables.
pub struct GeoDataset {
    pub world: Vec<GeoRegion>,
    pub japan: Vec<GeoRegion>,
    world_index: HashMap<String, usize>,
    japan_index: HashMap<String, usize>,
}

static DATASET: LazyLock<Option<GeoDataset>> = LazyLock::new(|| GeoDataset::from_zstd(GEO_ZST));

/// Normalize a country or prefecture name for lookup: folds fullwidth ASCII, common Latin diacritics,
/// case, and punctuation into canonical lowercase space-separated words.
pub fn normalize_geo_name(input: &str) -> String {
    // limit-ok: initial capacity capped at 256 bytes for a single region name string.
    let mut out = String::with_capacity(input.len().min(256));
    let mut prev_space = true;
    for raw in input.chars() {
        let ch = match raw {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(raw as u32 - 0xFEE0).unwrap_or(raw),
            '\u{3000}' | '\u{00A0}' => ' ',
            _ => raw,
        };
        let mapped: &str = match ch {
            'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
            'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' | 'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
            'Ď' | 'Đ' | 'ď' | 'đ' => "d",
            'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' | 'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
            'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' | 'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
            'Ĥ' | 'Ħ' | 'ĥ' | 'ħ' => "h",
            'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' | 'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
            'Ĵ' | 'ĵ' => "j",
            'Ķ' | 'ķ' => "k",
            'Ĺ' | 'Ļ' | 'Ľ' | 'Ŀ' | 'Ł' | 'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
            'Ñ' | 'Ń' | 'Ņ' | 'Ň' | 'ñ' | 'ń' | 'ņ' | 'ň' => "n",
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' | 'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
            'Ŕ' | 'Ŗ' | 'Ř' | 'ŕ' | 'ŗ' | 'ř' => "r",
            'Ś' | 'Ŝ' | 'Ş' | 'Š' | 'ś' | 'ŝ' | 'ş' | 'š' => "s",
            'Ţ' | 'Ť' | 'Ŧ' | 'ţ' | 'ť' | 'ŧ' => "t",
            'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' | 'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
            'Ŵ' | 'ŵ' => "w",
            'Ý' | 'Ÿ' | 'Ŷ' | 'ý' | 'ÿ' | 'ŷ' => "y",
            'Ź' | 'Ż' | 'Ž' | 'ź' | 'ż' | 'ž' => "z",
            'ß' => "ss",
            'Æ' | 'æ' => "ae",
            'Œ' | 'œ' => "oe",
            '.' | ',' | '\'' | '"' | '(' | ')' | '[' | ']' | '/' | '&' | '-' | '_' | '’' | '‘' => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
                continue;
            }
            c if c.is_whitespace() => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
                continue;
            }
            // Combining marks (NFD inputs)
            '\u{0300}'..='\u{036F}' => continue,
            _ => {
                for lc in ch.to_lowercase() {
                    out.push(lc);
                }
                prev_space = false;
                continue;
            }
        };
        out.push_str(mapped);
        prev_space = false;
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

impl GeoDataset {
    /// Return the bundled Natural Earth dataset (decompressed once on first access).
    pub fn bundled() -> Option<&'static Self> {
        DATASET.as_ref()
    }

    /// Decode a `world-and-japan.geo.zst` payload.
    pub fn from_zstd(compressed: &[u8]) -> Option<Self> {
        let bytes = crate::variant_clusters::zstd_decode(compressed)?;
        Self::from_bytes(&bytes)
    }

    /// Decode an uncompressed `IBISGEO1` binary stream.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.get(..8) != Some(&MAGIC[..]) {
            return None;
        }
        let mut pos = 8usize;
        let read_u8 = |p: &mut usize| -> Option<u8> {
            let v = *bytes.get(*p)?;
            *p += 1;
            Some(v)
        };
        let read_u16 = |p: &mut usize| -> Option<u16> {
            let slice = bytes.get(*p..*p + 2)?;
            *p += 2;
            Some(u16::from_le_bytes([slice[0], slice[1]]))
        };
        let read_i16 = |p: &mut usize| -> Option<i16> {
            let slice = bytes.get(*p..*p + 2)?;
            *p += 2;
            Some(i16::from_le_bytes([slice[0], slice[1]]))
        };
        let read_str = |p: &mut usize| -> Option<String> {
            let len = read_u16(p)? as usize;
            let slice = bytes.get(*p..*p + len)?;
            *p += len;
            std::str::from_utf8(slice).ok().map(str::to_string)
        };

        let world_count = read_u16(&mut pos)? as usize;
        let jp_count = read_u16(&mut pos)? as usize;
        // limit-ok: bundled dataset has ~290 regions; cap guards arbitrary caller inputs too.
        if world_count > 1024 || jp_count > 1024 {
            return None;
        }

        let mut world = Vec::with_capacity(world_count);
        let mut japan = Vec::with_capacity(jp_count);
        let mut world_index = HashMap::new();
        let mut japan_index = HashMap::new();

        for _ in 0..(world_count + jp_count) {
            let kind = read_u8(&mut pos)?;
            let label_lon = read_i16(&mut pos)? as f32 / LON_SCALE;
            let label_lat = read_i16(&mut pos)? as f32 / LAT_SCALE;
            let code = read_str(&mut pos)?;
            let name_en = read_str(&mut pos)?;
            let name_ja = read_str(&mut pos)?;

            let alias_count = read_u16(&mut pos)? as usize;
            if alias_count > 256 {
                return None;
            }
            let mut aliases = Vec::with_capacity(alias_count);
            for _ in 0..alias_count {
                aliases.push(read_str(&mut pos)?);
            }

            let ring_count = read_u16(&mut pos)? as usize;
            if ring_count > 512 {
                return None;
            }
            let mut rings = Vec::with_capacity(ring_count);
            for _ in 0..ring_count {
                let pt_count = read_u16(&mut pos)? as usize;
                if pt_count > 65_535 {
                    return None;
                }
                let mut ring = Vec::with_capacity(pt_count);
                for _ in 0..pt_count {
                    let lon = read_i16(&mut pos)? as f32 / LON_SCALE;
                    let lat = read_i16(&mut pos)? as f32 / LAT_SCALE;
                    ring.push((lon, lat));
                }
                if ring.len() >= 3 {
                    rings.push(ring);
                }
            }

            let region = GeoRegion { code, name_en, name_ja, label_lon, label_lat, rings };
            match kind {
                0 => {
                    let idx = world.len();
                    world.push(region);
                    for a in aliases {
                        world_index.entry(a).or_insert(idx);
                    }
                }
                1 => {
                    let idx = japan.len();
                    japan.push(region);
                    for a in aliases {
                        japan_index.entry(a).or_insert(idx);
                    }
                }
                _ => return None,
            }
        }
        Some(Self { world, japan, world_index, japan_index })
    }

    /// Look up a world country/territory by English name, Japanese name, or ISO 3166-1 code.
    pub fn resolve_world(&self, name: &str) -> Option<usize> {
        let key = normalize_geo_name(name);
        if key.is_empty() {
            return None;
        }
        self.world_index.get(&key).copied()
    }

    /// Look up a Japan prefecture by Japanese name (with or without 都/道/府/県), English/Romanized name,
    /// or ISO 3166-2:JP code (`JP-01..JP-47`).
    pub fn resolve_japan(&self, name: &str) -> Option<usize> {
        let key = normalize_geo_name(name);
        if key.is_empty() {
            return None;
        }
        if let Some(&idx) = self.japan_index.get(&key) {
            return Some(idx);
        }
        // Fallback: strip trailing English " prefecture" / " ken" / " fu" / " to" or Japanese suffix 都/府/県.
        for suffix in [" prefecture", " metropolis", " ken", " fu", " to"] {
            if let Some(stem) = key.strip_suffix(suffix) {
                if let Some(&idx) = self.japan_index.get(stem.trim()) {
                    return Some(idx);
                }
            }
        }
        for suffix in ['都', '府', '県'] {
            if let Some(stem) = key.strip_suffix(suffix) {
                if let Some(&idx) = self.japan_index.get(stem) {
                    return Some(idx);
                }
            }
        }
        None
    }

    /// Resolve a slice of region names, automatically choosing between World countries and Japan 47 prefectures
    /// (unless `prefer_scope` forces one when matched).
    pub fn resolve_batch(&self, names: &[&str], prefer_scope: Option<GeoScope>) -> (GeoScope, Vec<Option<usize>>) {
        let world_hits: Vec<Option<usize>> = names.iter().map(|n| self.resolve_world(n)).collect();
        let japan_hits: Vec<Option<usize>> = names.iter().map(|n| self.resolve_japan(n)).collect();
        let w_count = world_hits.iter().filter(|h| h.is_some()).count();
        let j_count = japan_hits.iter().filter(|h| h.is_some()).count();

        let scope = match prefer_scope {
            Some(GeoScope::World) if w_count > 0 || j_count == 0 => GeoScope::World,
            Some(GeoScope::Japan) if j_count > 0 || w_count == 0 => GeoScope::Japan,
            _ => {
                if j_count > 0 && j_count >= w_count {
                    GeoScope::Japan
                } else {
                    GeoScope::World
                }
            }
        };
        let hits = match scope {
            GeoScope::World => world_hits,
            GeoScope::Japan => japan_hits,
        };
        (scope, hits)
    }

    /// Regions belonging to `scope`.
    pub fn regions(&self, scope: GeoScope) -> &[GeoRegion] {
        match scope {
            GeoScope::World => &self.world,
            GeoScope::Japan => &self.japan,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K0242 T01: bundled Natural Earth dataset loads 200+ world regions and all 47 Japan prefectures
    /// with non-empty polygons, and resolves English/Japanese/suffix-stripped/ISO/case-whitespace names.
    #[test]
    fn k0242_geo_dataset_loads_world_and_47_japan_prefectures() {
        let ds = GeoDataset::bundled().expect("bundled geo dataset loads");
        assert!(ds.world.len() >= 200, "expected >= 200 world regions, got {}", ds.world.len());
        assert_eq!(ds.japan.len(), 47, "expected all 47 Japan prefectures");
        for r in &ds.world {
            assert!(!r.rings.is_empty(), "world region {} has empty rings", r.code);
            assert!(r.rings.iter().all(|ring| ring.len() >= 3));
        }
        for r in &ds.japan {
            assert!(!r.rings.is_empty(), "Japan prefecture {} has empty rings", r.code);
            assert!(r.rings.iter().all(|ring| ring.len() >= 3));
        }

        // World lookups: English, Japanese, ISO A2/A3, diacritics, case/whitespace variants
        for (a, b) in [
            ("Japan", "日本"),
            ("Japan", "JP"),
            ("Japan", "  japan  "),
            ("United States", "US"),
            ("United States", "アメリカ合衆国"),
            ("United States", "米国"),
            ("France", "フランス"),
            ("United Kingdom", "イギリス"),
            ("Korea, Republic of", "韓国"),
            ("Côte d'Ivoire", "Cote d'Ivoire"),
            ("Viet Nam", "Vietnam"),
        ] {
            let ia = ds.resolve_world(a).unwrap_or_else(|| panic!("world lookup failed for {a:?}"));
            let ib = ds.resolve_world(b).unwrap_or_else(|| panic!("world lookup failed for {b:?}"));
            assert_eq!(ia, ib, "{a:?} and {b:?} must resolve to the same region");
        }

        // Japan 47 prefectures: full JP names, suffix-stripped, English, ISO 3166-2:JP, macrons
        for code_num in 1..=47 {
            let code = format!("JP-{code_num:02}");
            assert!(ds.resolve_japan(&code).is_some(), "missing {code}");
        }
        for (a, b) in [
            ("北海道", "Hokkaido"),
            ("東京都", "東京"),
            ("東京都", "Tokyo"),
            ("東京都", "JP-13"),
            ("大阪府", "大阪"),
            ("大阪府", "Ōsaka"),
            ("京都府", "京都"),
            ("沖縄県", "沖縄"),
            ("沖縄県", "  okinawa prefecture "),
            ("大分県", "Oita"),
            ("高知県", "Kōchi"),
        ] {
            let ia = ds.resolve_japan(a).unwrap_or_else(|| panic!("japan lookup failed for {a:?}"));
            let ib = ds.resolve_japan(b).unwrap_or_else(|| panic!("japan lookup failed for {b:?}"));
            assert_eq!(ia, ib, "{a:?} and {b:?} must resolve to the same prefecture");
        }

        // Also verify ruzstd (the wasm/mobile decoder) decodes the bundled file identically.
        let ruzstd_bytes = {
            use std::io::Read as _;
            let mut out = Vec::new();
            ruzstd::decoding::StreamingDecoder::new(GEO_ZST).expect("ruzstd stream").read_to_end(&mut out).expect("ruzstd decode");
            out
        };
        let ds_wasm = GeoDataset::from_bytes(&ruzstd_bytes).expect("ruzstd decoded dataset parses");
        assert_eq!(ds_wasm.world.len(), ds.world.len());
        assert_eq!(ds_wasm.japan.len(), 47);
    }
}
