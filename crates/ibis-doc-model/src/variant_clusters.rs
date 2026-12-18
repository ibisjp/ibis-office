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

/// The bytes of a dictionary of `clusters` (each a representative first, then the other members; a character in one cluster only), in the format
/// `VariantClusters::from_bytes` reads: for the tests of the downloaded full edition (GitHub issue #257), whose data is not in the repository.
pub fn encode(clusters: &[Vec<char>]) -> Vec<u8> {
    let mut members: Vec<(u32, u16)> = clusters.iter().enumerate().flat_map(|(g, c)| c.iter().map(move |&m| (m as u32, g as u16))).collect();
    members.sort_unstable();
    let mut pages: Vec<(u32, [u32; 8], u32)> = Vec::new(); // (page, bits, members before)
    for (i, &(cp, _)) in members.iter().enumerate() {
        if pages.last().is_none_or(|p| p.0 != cp >> 8) {
            pages.push((cp >> 8, [0; 8], i as u32));
        }
        let low = cp & 255;
        pages.last_mut().expect("a page").1[(low / 32) as usize] |= 1 << (low % 32);
    }
    let mut out = Vec::new();
    for v in [members.len() as u32, clusters.len() as u32, pages.len() as u32, 0] {
        out.extend(v.to_le_bytes());
    }
    let mut directory = vec![0u16; VariantClusters::DIRECTORY]; // limit-ok: a constant of the format (4352 pages), not a number from a file
    for (n, page) in pages.iter().enumerate() {
        directory[page.0 as usize] = n as u16 + 1;
    }
    directory.iter().for_each(|d| out.extend(d.to_le_bytes()));
    for (_, bits, before) in &pages {
        out.extend(before.to_le_bytes());
        bits.iter().for_each(|b| out.extend(b.to_le_bytes()));
    }
    members.iter().for_each(|(_, g)| out.extend(g.to_le_bytes()));
    let mut at = 0u32;
    out.extend(at.to_le_bytes());
    for c in clusters {
        at += c.len() as u32;
        out.extend(at.to_le_bytes());
    }
    clusters.iter().for_each(|c| out.extend((c[0] as u32).to_le_bytes()));
    clusters.iter().flatten().for_each(|&m| out.extend((m as u32).to_le_bytes()));
    out
}

/// The basic edition's clusters (each its representative first) and `more` after them, as `encode` takes them: a full edition for the tests (GitHub issue #257).
#[doc(hidden)]
pub fn basic_with(more: &[Vec<char>]) -> Vec<Vec<char>> {
    let Some(basic) = basic() else { return more.to_vec() };
    let mut clusters: Vec<Vec<char>> = (0..basic.len().1 as u32)
        .filter_map(|g| {
            let (rep, members) = basic.members(g)?;
            Some(std::iter::once(rep).chain(members.into_iter().filter(|m| *m != rep)).collect())
        })
        .collect();
    clusters.extend(more.iter().cloned());
    clusters
}

/// The first two ideographs (from U+4E00) that no cluster of the basic edition has: the tests' full edition makes them a pair, as the MJ map adds pairs to it.
#[doc(hidden)]
pub fn unclustered_pair() -> (char, char) {
    let mut free = ('\u{4E00}'..='\u{9FFF}').filter(|&c| basic_cluster_of(c).is_none());
    let first = free.next().unwrap_or('\u{4E00}');
    (first, free.next().unwrap_or('\u{4E01}'))
}

/// `bytes` in a zstd frame of stored (raw) blocks, which every zstd decoder reads (RFC 8878 3.1.1): the tests' dictionaries, with no compressor.
#[doc(hidden)]
pub fn stored_zstd(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![0x28, 0xB5, 0x2F, 0xFD, 0xA0]; // the magic number; one segment, the content size in 4 bytes, no checksum
    out.extend((bytes.len() as u32).to_le_bytes());
    let blocks: Vec<&[u8]> = if bytes.is_empty() { vec![&[][..]] } else { bytes.chunks(128 * 1024).collect() };
    for (i, block) in blocks.iter().enumerate() {
        let last = u32::from(i + 1 == blocks.len());
        out.extend(&((block.len() as u32) << 3 | last).to_le_bytes()[..3]); // type 0: raw
        out.extend(*block);
    }
    out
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
pub(crate) fn zstd_decode(compressed: &[u8]) -> Option<Vec<u8>> {
    read_capped(zstd::stream::read::Decoder::new(compressed).ok()?)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub(crate) fn zstd_decode(compressed: &[u8]) -> Option<Vec<u8>> {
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

// ---- The full edition, downloaded with セットアップ (GitHub issue #257) ----------------------------------------------------------
//
// The full edition (the basic one and IPA's MJ 縮退マップ, CC BY-SA 2.1 JP) is not bundled: セットアップ downloads it when the user checks it (the app's
// `resources/<id>/` folder, or the browser's IndexedDB). It takes the place of the basic edition for `cluster_of` once it is installed. The app names where it
// is (`set_installed_source`): read the first time a character is looked up, so a start or a command line export does not wait for it.

use std::sync::{Arc, OnceLock, RwLock};

/// The full edition installed, if any (`None`: the basic edition answers).
static INSTALLED: RwLock<Option<Arc<VariantClusters>>> = RwLock::new(None);
/// Where the app keeps the installed full edition: called once, at the first look-up.
static SOURCE: OnceLock<fn() -> Option<Vec<u8>>> = OnceLock::new();
static SOURCE_READ: std::sync::Once = std::sync::Once::new();

/// The app's way to the downloaded full edition's `variant-clusters.zst` (its bytes, `None` when it is not there). Set once, at the start.
pub fn set_installed_source(source: fn() -> Option<Vec<u8>>) {
    let _ = SOURCE.set(source);
}

/// Use the full edition of `compressed` (`variant-clusters.zst`) from now on: its characters and clusters, or `None` (and nothing changes) when it is not one
/// (broken, cut, or decoding to more than the cap).
/// (What it says comes after the app's source: the source is not read over it at the first look-up.)
pub fn install(compressed: &[u8]) -> Option<(usize, usize)> {
    let dictionary = VariantClusters::from_zstd(compressed)?;
    SOURCE_READ.call_once(|| {});
    Some(put(Some(dictionary)))
}

/// Back to the bundled basic edition (the full edition's file was removed).
pub fn uninstall() {
    SOURCE_READ.call_once(|| {});
    put(None);
}

/// The full edition that answers from now on (`None`: the basic one), and its characters and clusters.
fn put(dictionary: Option<VariantClusters>) -> (usize, usize) {
    let len = dictionary.as_ref().map_or((0, 0), VariantClusters::len);
    *INSTALLED.write().unwrap_or_else(|e| e.into_inner()) = dictionary.map(Arc::new);
    len
}

/// The dictionary that answers: the installed full edition, else the basic one. (The app's source is read the first time.)
pub fn current() -> Option<Arc<VariantClusters>> {
    SOURCE_READ.call_once(read_source);
    INSTALLED.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Read the app's source again (`set_installed_source`): its full edition answers, or the basic edition when it has none or the file is not a dictionary (cut,
/// broken, over the cap: the names are compared as before it was downloaded). What a start does; the tests of a restart call it.
pub fn reload() {
    SOURCE_READ.call_once(|| {});
    read_source();
}

fn read_source() {
    put(SOURCE.get().and_then(|source| source()).and_then(|bytes| VariantClusters::from_zstd(&bytes)));
}

/// The number of the cluster `c` is in, in the dictionary that answers (what `Book::name_variant_cluster` gives): the full edition when it is installed.
/// (The numbers of the two editions are not the same: compare two characters' numbers from one call of this to the next only while no edition is installed between.)
pub fn cluster_of(c: char) -> Option<u32> {
    match current() {
        Some(full) => full.cluster_of(c),
        None => basic_cluster_of(c),
    }
}

/// The bundled basic dictionary of characters that are easily mixed up.
pub fn basic_confusables() -> Option<&'static Confusables> {
    BASIC_CONFUSABLES.as_ref()
}

/// For the tests of the full edition (here and `sheet_calc`): one test at a time changes the edition that answers.
#[cfg(test)]
pub(crate) fn tests_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}


/// The tests' full edition: the basic edition's clusters and `unclustered_pair`, compressed.
#[cfg(test)]
pub(crate) fn tests_full_edition() -> Vec<u8> {
    let (a, b) = unclustered_pair();
    assert!(basic_cluster_of(a).is_none() && basic_cluster_of(b).is_none(), "the pair is not in the basic edition");
    let encoded = encode(&basic_with(&[vec![a, b]]));
    let compressed = zstd::stream::encode_all(&encoded[..], 3).expect("encodes");
    assert_eq!(zstd_decode(&stored_zstd(&encoded)), Some(encoded), "a frame of stored blocks reads as the same bytes");
    compressed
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

    /// GitHub issue #257 T04, T05: a full edition installed answers for the basic one: its own pair (not in the basic edition) is one cluster, the basic pairs
    /// stay, characters that are not variants stay apart; a file that is not one (empty, cut, broken, over the cap) changes nothing; uninstalled, the basic
    /// edition answers again. (The basic edition's clusters with one more pair: the MJ map itself is not in the repository.)
    #[test]
    fn issue257_runtime_full_dictionary_overrides_basic_clusters() {
        let _one = super::tests_lock();
        let full = super::tests_full_edition();
        let (a, b) = super::unclustered_pair();
        assert!(super::cluster_of(a).is_none() && super::cluster_of(b).is_none(), "before: not in the basic edition");
        for bad in [Vec::new(), full[..full.len() / 2].to_vec(), b"not zstd".to_vec(), zstd::stream::encode_all(&vec![0u8; 24 * 1024 * 1024][..], 3).unwrap()] {
            assert_eq!(super::install(&bad), None, "a file that is not a dictionary is refused");
            assert_eq!(super::cluster_of('髙'), basic_cluster_of('髙'), "the basic edition still answers");
        }
        assert_eq!(super::install(&full), Some((21819 + 2, 8476 + 1)));
        assert!(super::cluster_of(a).is_some());
        assert_eq!(super::cluster_of(a), super::cluster_of(b), "the full edition's own pair");
        assert_eq!(super::cluster_of('髙'), super::cluster_of('高'));
        assert_eq!(super::cluster_of('﨑'), super::cluster_of('崎'));
        assert!(super::cluster_of('托').is_none() || super::cluster_of('托') != super::cluster_of('拓'), "托/拓 are not one cluster");
        assert!(super::cluster_of('佑').is_none() || super::cluster_of('佑') != super::cluster_of('祐'), "佑/祐 are not one cluster");
        assert_eq!(super::cluster_of('a'), None);
        super::uninstall();
        assert!(super::cluster_of(a).is_none(), "after: the basic edition again");
        assert_eq!(super::cluster_of('髙'), basic_cluster_of('髙'));
    }

    /// GitHub issue #257 T05: at a start (`reload`), the app's file answers when it is a dictionary; none, an empty one, a cut one or one that is not zstd leaves the
    /// basic edition (no panic), and a good one installed before is dropped when its file is gone.
    #[test]
    fn issue257_missing_or_corrupt_full_dictionary_falls_back_to_basic() {
        static FILE: std::sync::Mutex<Option<Vec<u8>>> = std::sync::Mutex::new(None);
        fn source() -> Option<Vec<u8>> {
            FILE.lock().unwrap().clone()
        }
        let _one = super::tests_lock();
        super::set_installed_source(source);
        let full = super::tests_full_edition();
        let (a, b) = super::unclustered_pair();
        let paired = || super::cluster_of(a).is_some() && super::cluster_of(a) == super::cluster_of(b);
        for (file, want, what) in [
            (None, false, "none downloaded"),
            (Some(full.clone()), true, "the full edition"),
            (Some(Vec::new()), false, "an empty file"),
            (Some(full.clone()), true, "the full edition again"),
            (Some(full[..full.len() - 10].to_vec()), false, "a cut file"),
            (Some(b"<html>404</html>".to_vec()), false, "not zstd"),
            (None, false, "removed"),
        ] {
            *FILE.lock().unwrap() = file;
            super::reload();
            assert_eq!(paired(), want, "{what}");
            assert_eq!(super::cluster_of('髙'), super::cluster_of('高'), "{what}: the basic pairs answer either way");
            assert!(super::cluster_of('髙').is_some());
        }
        super::uninstall();
    }

    /// GitHub issue #257 T07: the app carries the basic edition only (its size and counts as published, `data/variant-clusters/basic/`); no full edition is in the
    /// repository's data (the MJ map, CC BY-SA, is downloaded with セットアップ only).
    #[test]
    fn issue257_full_dictionary_is_not_bundled_in_app() {
        assert_eq!(basic().map(super::VariantClusters::len), Some((21819, 8476)), "the bundled one is the basic edition");
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/variant-clusters");
        let folders: Vec<String> = std::fs::read_dir(&data).unwrap().flatten().filter(|f| f.path().is_dir()).map(|f| f.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(folders, ["basic"], "no other edition's folder");
        let source = include_str!("variant_clusters.rs");
        let bundled: Vec<&str> = source.lines().filter(|l| l.contains("include_bytes!(") && !l.trim_start().starts_with("//") && !l.contains("filter(")).collect();
        assert!(bundled.iter().all(|l| l.contains("/basic/")), "only the basic files are bundled: {bundled:?}");
        assert_eq!(bundled.len(), 2);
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
