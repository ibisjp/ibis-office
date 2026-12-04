// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A minimal ZIP reader: the central directory, stored and deflated entries.
//!
//! OOXML packages need nothing more (no encryption, no multi-disk archives).
//! ZIP64 is not supported; packages over 4 GiB are rejected.

use std::collections::HashMap;

use crate::Error;

const END_OF_CENTRAL_DIRECTORY: u32 = 0x0605_4b50;
const CENTRAL_DIRECTORY_HEADER: u32 = 0x0201_4b50;
const LOCAL_FILE_HEADER: u32 = 0x0403_4b50;

#[derive(Clone, Copy, Debug)]
struct Entry {
    method: u16,
    crc: u32,
    compressed_size: usize,
    size: usize,
    local_header: usize,
}

pub struct Archive<'a> {
    data: &'a [u8],
    entries: HashMap<String, Entry>,
    /// The most an entry may expand to, and all of them together: 20 times the file, 64 MiB at least (`ibis_ooxml::zip::expansion_limit`). There is no way to read
    /// more: a zip entry declares its own size and the inflater stops there, so a few kilobytes could declare gigabytes (#340).
    limit: usize,
    /// An archive read by position from a file (`from_ooxml`, #323 (d)): then `data` and `entries` are empty and every call goes to it (and its entries by name).
    positioned: Option<(&'a ibis_ooxml::zip::Archive, HashMap<String, usize>)>,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..)?.get(..2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..)?.get(..4)?.try_into().ok()?))
}

impl<'a> Archive<'a> {
    pub fn new(data: &'a [u8]) -> Result<Self, Error> {
        let bad = || Error::new("ZIP 形式ではないか、壊れています");
        // The end record is 22 bytes plus a comment of up to 64 KiB.
        let search_from = data.len().saturating_sub(22 + 0xffff);
        // The end record (#323 MD04, as `ibis_ooxml::zip`): a signature whose comment ends where the file ends and, of those, the one whose central directory ends right where it begins;
        // failing that the last. A signature inside the comment of the real record is not it.
        let candidates: Vec<usize> = (search_from..data.len().saturating_sub(21))
            .rev()
            .filter(|&i| u32_at(data, i) == Some(END_OF_CENTRAL_DIRECTORY) && u16_at(data, i + 20).is_some_and(|comment| i + 22 + comment as usize == data.len()))
            .collect();
        let ends_here = |i: usize| u32_at(data, i + 16).zip(u32_at(data, i + 12)).is_some_and(|(at, size)| at as u64 + size as u64 == i as u64);
        let end = candidates.iter().copied().find(|&i| ends_here(i)).or_else(|| candidates.first().copied()).ok_or_else(bad)?;
        let count = u16_at(data, end + 10).ok_or_else(bad)? as usize;
        let mut at = u32_at(data, end + 16).ok_or_else(bad)? as usize;
        if at == 0xffff_ffff {
            return Err(Error::new("ZIP64 形式には対応していません"));
        }
        // Data before the zip (a self-extracting program, a mail; #323 MD04): the offsets count from where the zip begins. The central directory ends where the end record begins, so
        // where it begins is known by its size; the difference from the offset that was written is how much is before.
        let shift = match end.checked_sub(u32_at(data, end + 12).ok_or_else(bad)? as usize) {
            Some(begins) if begins > at => begins - at,
            _ => 0,
        };
        at += shift;

        let mut entries = HashMap::with_capacity(count);
        for _ in 0..count {
            let record = data.get(at..end).ok_or_else(bad)?;
            if u32_at(record, 0) != Some(CENTRAL_DIRECTORY_HEADER) {
                return Err(bad());
            }
            let field16 = |offset| u16_at(record, offset).ok_or_else(bad);
            let field32 = |offset| u32_at(record, offset).ok_or_else(bad);
            let method = field16(10)?;
            let crc = field32(16)?;
            let compressed_size = field32(20)? as usize;
            let size = field32(24)? as usize;
            let name_len = field16(28)? as usize;
            let extra_len = field16(30)? as usize;
            let comment_len = field16(32)? as usize;
            let local_header = field32(42)? as usize + shift;
            let len = 46 + name_len + extra_len + comment_len;
            let record = record.get(..len).ok_or_else(bad)?;
            let name = &record[46..46 + name_len];
            let name = String::from_utf8_lossy(name).into_owned();
            entries.insert(name, Entry { method, crc, compressed_size, size, local_header });
            at += len;
        }
        let limit = usize::try_from(ibis_ooxml::zip::expansion_limit(data.len())).unwrap_or(usize::MAX);
        let total = entries.values().fold(0u64, |sum, entry: &Entry| sum.saturating_add(entry.size as u64));
        if total > limit as u64 {
            return Err(Error::new(format!("展開すると {limit} バイトを超える（ファイルの {} 倍より大きい）ので読み込めません", ibis_ooxml::zip::MAX_EXPANSION))); // i18n-ok（読めないファイルの理由）
        }
        Ok(Self { data, entries, limit, positioned: None })
    }

    /// A reader over an archive that is read by position from a file (`ibis_ooxml::zip::Archive::open_file`): the file is not held in memory, a part is read when it is asked for.
    pub fn from_ooxml(archive: &'a ibis_ooxml::zip::Archive) -> Self {
        let names = archive.entries().iter().enumerate().map(|(i, e)| (e.name.clone(), i)).collect();
        Self { data: &[], entries: HashMap::new(), limit: usize::try_from(archive.limit()).unwrap_or(usize::MAX), positioned: Some((archive, names)) }
    }

    /// The size of the file, in bytes.
    pub fn file_len(&self) -> usize {
        match &self.positioned {
            Some((archive, _)) => archive.file_len(),
            None => self.data.len(),
        }
    }

    /// The entries' names (in no particular order).
    pub fn names(&self) -> Vec<String> {
        if let Some((archive, _)) = &self.positioned {
            return archive.entries().iter().map(|e| e.name.clone()).collect();
        }
        self.entries.keys().cloned().collect()
    }

    /// The sum of the entries' declared uncompressed sizes (saturating). A reader checks it against its limit before it expands
    /// anything: the inflater stops at each entry's declared size, so the sum is what could be allocated.
    pub fn expanded_size(&self) -> u64 {
        if let Some((archive, _)) = &self.positioned {
            return archive.entries().iter().fold(0u64, |sum, e| sum.saturating_add(e.size as u64));
        }
        self.entries.values().fold(0u64, |sum, entry| sum.saturating_add(entry.size as u64))
    }

    pub fn contains(&self, name: &str) -> bool {
        if let Some((_, names)) = &self.positioned {
            return names.contains_key(name);
        }
        self.entries.contains_key(name)
    }

    /// The uncompressed contents of `name`, or `None` if there is no such entry. Not beyond the archive's limit (20 times the file, 64 MiB at least).
    pub fn read(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        self.read_bounded(name, self.limit)
    }

    /// The uncompressed contents of `name` as a stream (#323 (c)): see `ibis_ooxml::zip::Archive::open` (the declared size and the archive's limit counted in the stream, the CRC-32
    /// checked at its end). `None` when there is no such entry.
    pub fn open(&self, name: &str) -> Result<Option<ibis_ooxml::zip::EntryReader<'_>>, Error> {
        if let Some((archive, names)) = &self.positioned {
            let Some(&at) = names.get(name) else { return Ok(None) };
            return archive.open(&archive.entries()[at]).map(Some).map_err(|e| Error::new(e.message().to_string()));
        }
        let Some((key, entry)) = self.entries.get_key_value(name) else { return Ok(None) };
        let bad = || Error::new(format!("{name} を展開できません"));
        let local = self.data.get(entry.local_header..).ok_or_else(bad)?;
        if u32_at(local, 0) != Some(LOCAL_FILE_HEADER) {
            return Err(bad());
        }
        let name_len = u16_at(local, 26).ok_or_else(bad)? as usize;
        let extra_len = u16_at(local, 28).ok_or_else(bad)? as usize;
        let start = 30 + name_len + extra_len;
        let raw = local.get(start..).and_then(|tail| tail.get(..entry.compressed_size)).ok_or_else(bad)?;
        let reader = ibis_ooxml::zip::EntryReader::from_parts(key, raw, entry.method, entry.size as u64, self.limit as u64, entry.crc).map_err(|e| Error::new(e.message().to_string()))?;
        Ok(Some(reader))
    }

    /// Read an entry with a cap on its uncompressed size.
    pub fn read_bounded(&self, name: &str, limit: usize) -> Result<Option<Vec<u8>>, Error> {
        if let Some((archive, names)) = &self.positioned {
            let Some(&at) = names.get(name) else { return Ok(None) };
            let entry = &archive.entries()[at];
            if entry.size > limit.min(self.limit) || (entry.method == 0 && entry.compressed_size > limit.min(self.limit)) {
                return Err(Error::new(format!("{name} が大きすぎます")));
            }
            return archive.read(entry).map(Some).map_err(|e| Error::new(e.message().to_string()));
        }
        let Some(entry) = self.entries.get(name) else { return Ok(None) };
        let limit = limit.min(self.limit);
        if entry.size > limit || (entry.method == 0 && entry.compressed_size > limit) {
            return Err(Error::new(format!("{name} が大きすぎます")));
        }
        let bad = || Error::new(format!("{name} を展開できません"));
        let local = self.data.get(entry.local_header..).ok_or_else(bad)?;
        if u32_at(local, 0) != Some(LOCAL_FILE_HEADER) {
            return Err(bad());
        }
        // The local header repeats name and extra field with its own lengths.
        let name_len = u16_at(local, 26).ok_or_else(bad)? as usize;
        let extra_len = u16_at(local, 28).ok_or_else(bad)? as usize;
        let start = 30 + name_len + extra_len;
        let raw = local.get(start..).and_then(|tail| tail.get(..entry.compressed_size)).ok_or_else(bad)?;
        let bytes = match entry.method {
            0 if raw.len() == entry.size => raw.to_vec(),
            0 => return Err(bad()),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, entry.size.max(1))
                .map_err(|_| bad())?,
            _ => return Err(Error::new(format!("{name} の圧縮方式には対応していません"))),
        };
        if bytes.len() != entry.size {
            return Err(bad());
        }
        Ok(Some(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-entry archive, stored without compression.
    fn stored_zip(name: &str, body: &[u8]) -> Vec<u8> {
        let mut z = Vec::new();
        let n = name.len() as u16;
        let len = body.len() as u32;
        z.extend(LOCAL_FILE_HEADER.to_le_bytes());
        z.extend([20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // version..crc
        z.extend(len.to_le_bytes());
        z.extend(len.to_le_bytes());
        z.extend(n.to_le_bytes());
        z.extend(0u16.to_le_bytes());
        z.extend(name.as_bytes());
        z.extend(body);
        let cd = z.len() as u32;
        z.extend(CENTRAL_DIRECTORY_HEADER.to_le_bytes());
        z.extend([20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // versions..crc
        z.extend(len.to_le_bytes());
        z.extend(len.to_le_bytes());
        z.extend(n.to_le_bytes());
        z.extend([0; 12]); // extra, comment, disk, attributes
        z.extend(0u32.to_le_bytes()); // local header offset
        z.extend(name.as_bytes());
        let cd_len = z.len() as u32 - cd;
        z.extend(END_OF_CENTRAL_DIRECTORY.to_le_bytes());
        z.extend([0, 0, 0, 0, 1, 0, 1, 0]);
        z.extend(cd_len.to_le_bytes());
        z.extend(cd.to_le_bytes());
        z.extend(0u16.to_le_bytes());
        z
    }

    #[test]
    fn reads_stored_entry() {
        let zip = stored_zip("a/b.xml", b"<x/>");
        let archive = Archive::new(&zip).unwrap();
        assert!(archive.contains("a/b.xml"));
        assert_eq!(archive.read("a/b.xml").unwrap().as_deref(), Some(&b"<x/>"[..]));
        assert_eq!(archive.read("missing").unwrap(), None);
    }

    #[test]
    fn bounded_read_rejects_large_stored_metadata() {
        let bytes = stored_zip("metadata", b"0123456789");
        let archive = Archive::new(&bytes).unwrap();
        assert!(archive.read_bounded("metadata", 9).is_err());
        assert_eq!(archive.read_bounded("metadata", 10).unwrap().as_deref(), Some(&b"0123456789"[..]));
    }

    #[test]
    fn bounded_read_checks_deflated_output_size() {
        use ibis_ooxml::zip::{EntryMeta, Writer, crc32};

        let body = b"0123456789";
        let compressed = miniz_oxide::deflate::compress_to_vec(body, 6);
        let mut writer = Writer::new();
        writer.add_raw("xml", EntryMeta::new(), 8, crc32(body), body.len(), &compressed).unwrap();
        let mut zip = writer.finish().unwrap();
        let archive = Archive::new(&zip).unwrap();
        assert_eq!(archive.read_bounded("xml", 10).unwrap().as_deref(), Some(body.as_slice()));
        assert!(archive.read_bounded("xml", 9).unwrap_err().to_string().contains("大きすぎます"));

        let cd = u32_at(&zip, zip.len() - 6).unwrap() as usize;
        for size in [0u32, 9, 11] {
            zip[cd + 24..cd + 28].copy_from_slice(&size.to_le_bytes());
            assert!(Archive::new(&zip).unwrap().read_bounded("xml", 11)
                .unwrap_err().to_string().contains("展開できません"));
        }
    }

    #[test]
    fn rejects_invalid_local_offset() {
        let mut zip = stored_zip("xml", b"<x/>");
        let cd = u32_at(&zip, zip.len() - 6).unwrap() as usize;
        zip[cd + 42..cd + 46].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Archive::new(&zip).unwrap().read_bounded("xml", 10).is_err());
    }

    #[test]
    fn rejects_non_zip() {
        assert!(Archive::new(b"not a zip file at all, just some text").is_err());
    }

    /// #323 (c) and MD04 for this reader: `open` gives what `read` gives (and checks the CRC at the end), and a false end record in the comment is not taken for the real one.
    #[test]
    fn k0323_open_gives_what_read_gives_and_the_end_record_is_the_real_one() {
        use std::io::Read;
        let mut w = ibis_ooxml::zip::Writer::new();
        let data = b"<a>text text text</a>".repeat(300);
        w.add("a.xml", ibis_ooxml::zip::EntryMeta::new(), &data).unwrap();
        w.add("mimetype", ibis_ooxml::zip::EntryMeta::new(), b"stored").unwrap();
        let mut comment = END_OF_CENTRAL_DIRECTORY.to_le_bytes().to_vec();
        comment.extend_from_slice(&[0u8; 18]);
        w.set_comment(&comment);
        let bytes = w.finish().unwrap();
        let archive = Archive::new(&bytes).unwrap();
        assert_eq!(archive.names().len(), 2, "the false end record in the comment is not the end record");
        for name in ["a.xml", "mimetype"] {
            let mut streamed = Vec::new();
            archive.open(name).unwrap().unwrap().read_to_end(&mut streamed).unwrap();
            assert_eq!(Some(streamed), archive.read(name).unwrap(), "{name}");
        }
        assert!(archive.open("missing").unwrap().is_none());
        // A changed byte of the stored part: an error at the end of the stream.
        let mut changed = bytes.clone();
        let at = changed.windows(6).position(|x| x == b"stored").unwrap();
        changed[at] ^= 1;
        let archive = Archive::new(&changed).unwrap();
        let mut out = Vec::new();
        assert!(archive.open("mimetype").unwrap().unwrap().read_to_end(&mut out).is_err(), "the CRC is checked");
    }

    /// #323 MD04: a zip with data before it is read from where it begins.
    #[test]
    fn k0323_a_zip_after_other_bytes_is_read() {
        let mut w = ibis_ooxml::zip::Writer::new();
        w.add("a.xml", ibis_ooxml::zip::EntryMeta::new(), b"<x/>").unwrap();
        let mut bytes = b"MZ self-extracting program".repeat(10);
        bytes.extend_from_slice(&w.finish().unwrap());
        let archive = Archive::new(&bytes).unwrap();
        assert_eq!(archive.read("a.xml").unwrap(), Some(b"<x/>".to_vec()));
    }

    /// #323 (d): a reader over an archive read by position from a file gives what a reader over the bytes gives (names, sizes, `read`, `read_bounded`, `open`), and a file changed meanwhile
    /// is an error.
    #[test]
    fn k0323_d_a_reader_over_a_positioned_archive_is_the_one_over_the_bytes() {
        use std::io::Read;
        let mut w = ibis_ooxml::zip::Writer::new();
        w.add("[Content_Types].xml", ibis_ooxml::zip::EntryMeta::new(), b"<Types/>").unwrap();
        w.add("a/b.xml", ibis_ooxml::zip::EntryMeta::new(), &b"<x>text</x>".repeat(2000)).unwrap();
        w.add("mimetype", ibis_ooxml::zip::EntryMeta::new(), b"stored").unwrap();
        let bytes = w.finish().unwrap();
        let dir = std::env::temp_dir().join(format!("ibis-k0323-formats-zip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.zip");
        std::fs::write(&path, &bytes).unwrap();
        let opened = ibis_ooxml::zip::Archive::open_file(&path).unwrap();
        let positioned = Archive::from_ooxml(&opened);
        let plain = Archive::new(&bytes).unwrap();
        let (mut a, mut b) = (positioned.names(), plain.names());
        a.sort();
        b.sort();
        assert_eq!(a, b);
        assert_eq!(positioned.expanded_size(), plain.expanded_size());
        assert!(positioned.contains("a/b.xml") && !positioned.contains("nope"));
        for name in &a {
            assert_eq!(positioned.read(name).unwrap(), plain.read(name).unwrap(), "{name}");
            let mut streamed = Vec::new();
            positioned.open(name).unwrap().unwrap().read_to_end(&mut streamed).unwrap();
            assert_eq!(Some(streamed), plain.read(name).unwrap());
        }
        assert_eq!(positioned.read("nope").unwrap(), None);
        assert!(positioned.read_bounded("a/b.xml", 100).is_err(), "bounded by the caller's limit");
        let package = crate::package::Package::from_archive(Archive::from_ooxml(&opened)).unwrap();
        assert_eq!(package.read("[Content_Types].xml").unwrap(), b"<Types/>");
        // The file changed: an error.
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        std::fs::write(&path, [&bytes[..], b"x"].concat()).unwrap();
        assert!(positioned.read("a/b.xml").is_err());
    }
}

