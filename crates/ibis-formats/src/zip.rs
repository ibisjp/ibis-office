// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A ZIP reader by name over bytes that are borrowed (or over an archive read by position from a file): the central directory is read by `ibis_ooxml::zip` (`entries_of`), the one
//! reader of it (#374), so a zip whose lengths or places point outside the file, or whose entries overlap, is refused here when it is opened just as there.
//!
//! OOXML packages need nothing more (no encryption, no multi-disk archives). ZIP64 is not supported; packages over 4 GiB are rejected.

use std::borrow::Cow;
use std::collections::HashMap;

use ibis_ooxml::zip::Entry;

use crate::Error;

fn from_ooxml_error(e: ibis_ooxml::Error) -> Error {
    Error::new(e.message().to_string())
}

/// Where the entries' bytes are.
enum Source<'a> {
    /// The whole file, borrowed, and its entries.
    Bytes(&'a [u8], Vec<Entry>),
    /// An archive read by position from a file (`from_ooxml`, #323 (d)).
    Positioned(&'a ibis_ooxml::zip::Archive),
}

pub struct Archive<'a> {
    source: Source<'a>,
    /// The index of each entry by its name (of the same name twice, the last, as before).
    names: HashMap<String, usize>,
    /// The most an entry may expand to, and all of them together: 20 times the file, 64 MiB at least (`ibis_ooxml::zip::expansion_limit`). There is no way to read
    /// more: a zip entry declares its own size and the inflater stops there, so a few kilobytes could declare gigabytes (#340).
    limit: usize,
}

fn names_of(entries: &[Entry]) -> HashMap<String, usize> {
    entries.iter().enumerate().map(|(i, e)| (e.name.clone(), i)).collect()
}

impl<'a> Archive<'a> {
    pub fn new(data: &'a [u8]) -> Result<Self, Error> {
        let (entries, _comment) = ibis_ooxml::zip::entries_of(data).map_err(from_ooxml_error)?;
        let limit = ibis_ooxml::zip::limit_of(&entries, data.len()).map_err(from_ooxml_error)?;
        Ok(Self { names: names_of(&entries), source: Source::Bytes(data, entries), limit: usize::try_from(limit).unwrap_or(usize::MAX) })
    }

    /// A reader over an archive that is read by position from a file (`ibis_ooxml::zip::Archive::open_file`): the file is not held in memory, a part is read when it is asked for.
    pub fn from_ooxml(archive: &'a ibis_ooxml::zip::Archive) -> Self {
        Self { names: names_of(archive.entries()), source: Source::Positioned(archive), limit: usize::try_from(archive.limit()).unwrap_or(usize::MAX) }
    }

    fn entries(&self) -> &[Entry] {
        match &self.source {
            Source::Bytes(_, entries) => entries,
            Source::Positioned(archive) => archive.entries(),
        }
    }

    fn entry(&self, name: &str) -> Option<&Entry> {
        self.names.get(name).map(|&at| &self.entries()[at])
    }

    /// The compressed bytes of `entry` (inside the file: checked when the archive was opened).
    fn raw(&self, entry: &Entry) -> Result<Cow<'_, [u8]>, Error> {
        match &self.source {
            Source::Bytes(data, _) => data.get(entry.data()).map(Cow::Borrowed).ok_or_else(|| Error::new(format!("cannot decompress {}", entry.name))),
            Source::Positioned(archive) => archive.raw(entry).map_err(from_ooxml_error),
        }
    }

    /// The size of the file, in bytes.
    pub fn file_len(&self) -> usize {
        match &self.source {
            Source::Bytes(data, _) => data.len(),
            Source::Positioned(archive) => archive.file_len(),
        }
    }

    /// The entries' names (in no particular order).
    pub fn names(&self) -> Vec<String> {
        self.names.keys().cloned().collect()
    }

    /// The sum of the entries' declared uncompressed sizes (saturating). A reader checks it against its limit before it expands
    /// anything: the inflater stops at each entry's declared size, so the sum is what could be allocated.
    pub fn expanded_size(&self) -> u64 {
        self.names.values().fold(0u64, |sum, &at| sum.saturating_add(self.entries()[at].size as u64))
    }

    /// The declared uncompressed size of `name` (`None` when there is no such entry).
    pub fn size_of(&self, name: &str) -> Option<u64> {
        self.entry(name).map(|e| e.size as u64)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    /// The uncompressed contents of `name`, or `None` if there is no such entry. Not beyond the archive's limit (20 times the file, 64 MiB at least).
    pub fn read(&self, name: &str) -> Result<Option<Vec<u8>>, Error> {
        self.read_bounded(name, self.limit)
    }

    /// The uncompressed contents of `name` as a stream (#323 (c)): see `ibis_ooxml::zip::Archive::open` (the declared size and the archive's limit counted in the stream, the CRC-32
    /// checked at its end). `None` when there is no such entry.
    pub fn open(&self, name: &str) -> Result<Option<ibis_ooxml::zip::EntryReader<'_>>, Error> {
        let Some(entry) = self.entry(name) else { return Ok(None) };
        let reader = match &self.source {
            Source::Positioned(archive) => archive.open(entry),
            Source::Bytes(data, _) => {
                let raw = data.get(entry.data()).ok_or_else(|| Error::new(format!("cannot decompress {name}")))?;
                ibis_ooxml::zip::EntryReader::from_parts(&entry.name, raw, entry.method, entry.size as u64, self.limit as u64, entry.crc)
            }
        };
        reader.map(Some).map_err(from_ooxml_error)
    }

    /// Read an entry with a cap on its uncompressed size.
    pub fn read_bounded(&self, name: &str, limit: usize) -> Result<Option<Vec<u8>>, Error> {
        let Some(entry) = self.entry(name) else { return Ok(None) };
        let limit = limit.min(self.limit);
        if entry.size > limit || (entry.method == 0 && entry.compressed_size > limit) {
            return Err(Error::new(format!("{name} is too large")));
        }
        // Where the host bounds the memory (a Quick Look extension): the part is refused when its bytes do not fit in what is left (no more than the bytes of the entry are asked for).
        let _claim = ibis_ooxml::memory_guard::claim_part(&entry.name, entry.size as u64).map_err(Error::new)?;
        ibis_ooxml::zip::decode(entry, &self.raw(entry)?).map(Some).map_err(from_ooxml_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const END_OF_CENTRAL_DIRECTORY: u32 = 0x0605_4b50;
    const CENTRAL_DIRECTORY_HEADER: u32 = 0x0201_4b50;
    const LOCAL_FILE_HEADER: u32 = 0x0403_4b50;

    fn u32_at(data: &[u8], at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(data.get(at..)?.get(..4)?.try_into().ok()?))
    }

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
        let too_large = archive.read_bounded("xml", 9).unwrap_err().to_string();
        assert!(too_large.contains("too large"), "expected English error, got: {too_large}");
        assert!(too_large.is_ascii(), "CLI error must not contain Japanese text: {too_large}");

        let cd = u32_at(&zip, zip.len() - 6).unwrap() as usize;
        for size in [0u32, 9, 11] {
            zip[cd + 24..cd + 28].copy_from_slice(&size.to_le_bytes());
            let err = Archive::new(&zip).unwrap().read_bounded("xml", 11).unwrap_err().to_string();
            assert!(err.contains("cannot decompress"), "expected English error, got: {err}");
            assert!(err.is_ascii(), "CLI error must not contain Japanese text: {err}");
        }
    }

    #[test]
    fn rejects_invalid_local_offset() {
        let mut zip = stored_zip("xml", b"<x/>");
        let cd = u32_at(&zip, zip.len() - 6).unwrap() as usize;
        zip[cd + 42..cd + 46].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(Archive::new(&zip).is_err(), "refused when it is opened (#374)");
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

