// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The variant character clusters of GJS (the basic edition, no share-alike condition; `data/variant-clusters/basic/README.md`): the characters that may be the same name written with
//! another variant (髙/高, 﨑/崎, 邊/邉/辺), as candidates for a person to check, and the pairs that are only easily mixed up. What `IBIS.FIELDMATCH` asks through
//! `Book::name_variant_cluster`. The files are `ibis-variant-bitmap/1+zstd` and `ibis-variant-pairs/1+zstd` (the format is described at
//! https://moji.sorane.dev/datasets/variant-clusters/): little-endian numbers; a header `u32 count, u32 groups, u32 pages, u32 0`; a directory `u16 x 4352` from the page (`cp >> 8`) to
//! its 1-based number (0: none); pages of 36 bytes (`u32` members before the page, `u32 x 8` bits of `cp & 255`); `u16 x count` group of each member in code point order;
//! `u32 x (groups + 1)` where each group's members begin; `u32 x groups` representatives; `u32 x count` members in group order.

use std::sync::LazyLock;

const CLUSTERS: &[u8] = include_bytes!("../data/variant-clusters/basic/variant-clusters.zst");
const CONFUSABLES: &[u8] = include_bytes!("../data/variant-clusters/basic/confusables.zst");

/// How two characters are mixed up (the `kind` of `confusables.csv`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfusableKind {
    /// 通用字
    Interchangeable,
    /// 分化字
    Differentiated,
    /// 字形類似
    Similar,
    /// 特定用法の異体字
    Specialized,
    /// 紛らわしい字形
    Spoofing,
}

/// The clusters, read from the bytes of `variant-clusters.zst` (decompressed).
pub struct VariantClusters {
    bytes: Vec<u8>,
    count: usize,
    groups: usize,
    pages: usize,
}

impl VariantClusters {
    const DIRECTORY: usize = 4352;

    fn u32_at(&self, at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(self.bytes.get(at..at + 4)?.try_into().ok()?))
    }

    fn u16_at(&self, at: usize) -> Option<u16> {
        Some(u16::from_le_bytes(self.bytes.get(at..at + 2)?.try_into().ok()?))
    }

    /// The dictionary of decompressed `bytes`; `None` if they are not one (too short for what the header says).
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Self> {
        let mut me = Self { bytes, count: 0, groups: 0, pages: 0 };
        me.count = me.u32_at(0)? as usize;
        me.groups = me.u32_at(4)? as usize;
        me.pages = me.u32_at(8)? as usize;
        let total = 16 + Self::DIRECTORY * 2 + me.pages * 36 + me.count * 2 + (me.groups + 1) * 4 + me.groups * 4 + me.count * 4;
        (me.bytes.len() >= total).then_some(me)
    }

    /// The dictionary of `variant-clusters.zst`.
    pub fn from_zstd(compressed: &[u8]) -> Option<Self> {
        Self::from_bytes(zstd_decode(compressed)?)
    }

    /// How many characters it has and how many clusters.
    pub fn len(&self) -> (usize, usize) {
        (self.count, self.groups)
    }

    fn pages_at(&self) -> usize {
        16 + Self::DIRECTORY * 2
    }

    fn group_table_at(&self) -> usize {
        self.pages_at() + self.pages * 36
    }

    fn offsets_at(&self) -> usize {
        self.group_table_at() + self.count * 2
    }

    fn reps_at(&self) -> usize {
        self.offsets_at() + (self.groups + 1) * 4
    }

    fn members_at(&self) -> usize {
        self.reps_at() + self.groups * 4
    }

    /// The number of the cluster `c` is in, if it is in one.
    pub fn cluster_of(&self, c: char) -> Option<u32> {
        let cp = c as u32;
        if (cp >> 8) as usize >= Self::DIRECTORY {
            return None;
        }
        let page = self.u16_at(16 + (cp >> 8) as usize * 2)? as usize;
        if page == 0 || page > self.pages {
            return None;
        }
        let at = self.pages_at() + (page - 1) * 36;
        let before = self.u32_at(at)? as usize;
        let low = (cp & 255) as usize;
        let (word, bit) = (low / 32, low % 32);
        let bits = self.u32_at(at + 4 + word * 4)?;
        if bits >> bit & 1 == 0 {
            return None;
        }
        let mut index = before;
        for w in 0..word {
            index += self.u32_at(at + 4 + w * 4)?.count_ones() as usize;
        }
        index += (bits & ((1u32 << bit) - 1)).count_ones() as usize;
        Some(u32::from(self.u16_at(self.group_table_at() + index * 2)?))
    }

    /// The representative of cluster `group` and its characters.
    pub fn members(&self, group: u32) -> Option<(char, Vec<char>)> {
        let g = group as usize;
        if g >= self.groups {
            return None;
        }
        let (from, to) = (self.u32_at(self.offsets_at() + g * 4)? as usize, self.u32_at(self.offsets_at() + (g + 1) * 4)? as usize);
        let rep = char::from_u32(self.u32_at(self.reps_at() + g * 4)?)?;
        let members = (from..to).filter_map(|i| char::from_u32(self.u32_at(self.members_at() + i * 4)?)).collect();
        Some((rep, members))
    }
}

/// The pairs of characters that are not variants but are easily taken for one another.
pub struct Confusables(Vec<(char, char, ConfusableKind)>);

impl Confusables {
    /// The pairs of the decompressed bytes of `confusables.zst`.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let u32_at = |at: usize| bytes.get(at..at + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
        let count = u32_at(0)? as usize;
        // limit-ok: the data bundled with the program (confusables.zst), not a file of the user's
        let mut pairs = Vec::with_capacity(count);
        for i in 0..count {
            let at = 8 + i * 12;
            let kind = match u32_at(at + 8)? {
                1 => ConfusableKind::Interchangeable,
                2 => ConfusableKind::Differentiated,
                3 => ConfusableKind::Similar,
                4 => ConfusableKind::Specialized,
                5 => ConfusableKind::Spoofing,
                _ => return None,
            };
            pairs.push((char::from_u32(u32_at(at)?)?, char::from_u32(u32_at(at + 4)?)?, kind));
        }
        Some(Self(pairs))
    }

    /// How `a` and `b` are mixed up, if they are a pair (in either order).
    pub fn kind_of(&self, a: char, b: char) -> Option<ConfusableKind> {
        self.0.iter().find(|(x, y, _)| (*x == a && *y == b) || (*x == b && *y == a)).map(|(_, _, kind)| *kind)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The bytes of a zstd file: the `zstd` crate on the desktop, `ruzstd` elsewhere (the browser, which `zstd`'s backend does not build for, and iOS and
/// Android, where the `zstd` crate is not a dependency).
///
/// The output is capped at `MAX_DECODED` (RUSTSEC-2026-0344: a tiny zstd input can expand without limit): a dictionary that decodes to more is not read. (The bundled files are small and
/// trusted; the cap holds for any file given to `from_zstd` too.)
const MAX_DECODED: u64 = 16 * 1024 * 1024;

fn read_capped(reader: impl std::io::Read) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::new();
    reader.take(MAX_DECODED + 1).read_to_end(&mut out).ok()?;
    (out.len() as u64 <= MAX_DECODED).then_some(out)
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn zstd_decode(compressed: &[u8]) -> Option<Vec<u8>> {
    read_capped(zstd::stream::read::Decoder::new(compressed).ok()?)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn zstd_decode(compressed: &[u8]) -> Option<Vec<u8>> {
    read_capped(ruzstd::decoding::StreamingDecoder::new(compressed).ok()?)
}

static BASIC: LazyLock<Option<VariantClusters>> = LazyLock::new(|| VariantClusters::from_zstd(CLUSTERS));
static BASIC_CONFUSABLES: LazyLock<Option<Confusables>> =
    LazyLock::new(|| zstd_decode(CONFUSABLES).and_then(|bytes| Confusables::from_bytes(&bytes)));

/// The number of the cluster of the bundled basic dictionary that `c` is in (what `Book::name_variant_cluster` gives).
pub fn basic_cluster_of(c: char) -> Option<u32> {
    BASIC.as_ref()?.cluster_of(c)
}

/// The bundled basic dictionary of variants.
pub fn basic() -> Option<&'static VariantClusters> {
    BASIC.as_ref()
}

/// The bundled basic dictionary of characters that are easily mixed up.
pub fn basic_confusables() -> Option<&'static Confusables> {
    BASIC_CONFUSABLES.as_ref()
}

#[cfg(test)]
mod tests {
    use super::{basic, basic_cluster_of, basic_confusables};

    /// RUSTSEC-2026-0344: a few hundred bytes of zstd that expand to 24 MiB are not decoded (the cap is 16 MiB), by the decoder of the desktop and by `ruzstd`'s (the browser, iOS, Android); one
    /// that expands to 1 MiB is.
    #[test]
    fn a_zstd_that_expands_past_the_cap_is_refused() {
        let bomb = zstd::stream::encode_all(&vec![0u8; 24 * 1024 * 1024][..], 3).expect("encodes");
        assert!(bomb.len() < 4096, "a tiny input ({} bytes)", bomb.len());
        assert!(super::zstd_decode(&bomb).is_none(), "the desktop's decoder stops at the cap");
        assert!(super::read_capped(ruzstd::decoding::StreamingDecoder::new(&bomb[..]).expect("a stream")).is_none(), "ruzstd's decoder stops at the cap");
        let fine = zstd::stream::encode_all(&vec![7u8; 1024 * 1024][..], 3).expect("encodes");
        assert_eq!(super::zstd_decode(&fine).map(|v| v.len()), Some(1024 * 1024));
        assert_eq!(super::read_capped(ruzstd::decoding::StreamingDecoder::new(&fine[..]).expect("a stream")).map(|v| v.len()), Some(1024 * 1024));
    }

    /// The basic edition of dict20261129d has 21,819 characters in 8,476 clusters and 775 pairs that are easily mixed up (its manifest), and every member is found in its own cluster.
    #[test]
    fn the_bundled_basic_dictionary_is_read_whole() {
        let dictionary = basic().expect("the dictionary reads");
        assert_eq!(dictionary.len(), (21819, 8476));
        let mut found = 0;
        for group in 0..8476u32 {
            let (rep, members) = dictionary.members(group).expect("a cluster");
            assert!(members.contains(&rep), "the representative {rep} is a member of cluster {group}");
            for m in members {
                assert_eq!(basic_cluster_of(m), Some(group), "{m} is in cluster {group}");
                found += 1;
            }
        }
        assert_eq!(found, 21819);
        assert_eq!(basic_confusables().expect("the pairs read").len(), 775);
    }

    /// 髙 is a variant of 高, 﨑 of 崎; 托 and 拓 are different characters; a letter is in no cluster.
    #[test]
    fn variants_share_a_cluster() {
        assert!(basic_cluster_of('髙').is_some());
        assert_eq!(basic_cluster_of('髙'), basic_cluster_of('高'));
        assert_eq!(basic_cluster_of('﨑'), basic_cluster_of('崎'));
        assert_ne!(basic_cluster_of('托'), basic_cluster_of('拓'));
        assert_eq!(basic_cluster_of('a'), None);
    }
}
