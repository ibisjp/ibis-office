// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! ZIP archives as OOXML packages use them: reading the central directory
//! and stored or deflated entries, and writing an archive whose entries are
//! either copied as they were compressed or compressed anew.
//!
//! No encryption, no multi-disk archives, no ZIP64 (packages over 4 GiB are
//! rejected).

use std::sync::Arc;

use crate::Error;

const END_OF_CENTRAL_DIRECTORY: u32 = 0x0605_4b50;
const CENTRAL_DIRECTORY_HEADER: u32 = 0x0201_4b50;
const LOCAL_FILE_HEADER: u32 = 0x0403_4b50;

/// Stored (no compression).
pub const STORED: u16 = 0;
/// Deflate.
pub const DEFLATED: u16 = 8;

/// General purpose flag: sizes and CRC follow the data in a descriptor.
const FLAG_DATA_DESCRIPTOR: u16 = 1 << 3;
/// General purpose flag: the name is UTF-8.
const FLAG_UTF8: u16 = 1 << 11;

/// An entry's header fields, kept to write it back as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryMeta {
    pub version_made_by: u16,
    pub version_needed: u16,
    pub flags: u16,
    pub time: u16,
    pub date: u16,
    pub internal_attributes: u16,
    pub external_attributes: u32,
}

impl EntryMeta {
    /// For a new entry: 1980-01-01 00:00, as Office writes, so that the same
    /// content always makes the same file.
    pub fn new() -> Self {
        Self { version_made_by: 20, version_needed: 20, flags: 0, time: 0, date: 0x0021, internal_attributes: 0, external_attributes: 0 }
    }
}

impl Default for EntryMeta {
    fn default() -> Self {
        Self::new()
    }
}

/// An entry of an archive that was read: where its compressed data is.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub method: u16,
    pub crc: u32,
    pub compressed_size: usize,
    pub size: usize,
    pub meta: EntryMeta,
    /// Offset of the compressed data in the archive.
    data_offset: usize,
    /// The local header (with name and extra field) as written.
    local_header: std::ops::Range<usize>,
    /// The data descriptor after the data, if any, as written.
    descriptor: std::ops::Range<usize>,
    /// The central directory record as written.
    central: std::ops::Range<usize>,
}

impl Entry {
    /// Where the compressed data of the entry is in the archive's file (checked to be inside it when the archive was opened).
    pub fn data(&self) -> std::ops::Range<usize> {
        self.data_offset..self.data_offset + self.compressed_size
    }
}

/// An archive read from bytes.
#[derive(Clone)]
pub struct Archive {
    data: Data,
    /// In the order of the central directory.
    entries: Vec<Entry>,
    /// The archive's comment.
    comment: Vec<u8>,
    /// The most an entry may expand to (`expansion_limit` of the file).
    limit: u64,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// How much an archive may expand to, in times its own size (the same rule as the MCP service's `--max-expansion`, #336, and the OpenDocument readers', #340).
pub const MAX_EXPANSION: u64 = 20;

/// The floor of the limit, in bytes: 64 MiB, as much XML as a spreadsheet of a million short rows needs.
pub const MIN_EXPANSION_LIMIT: u64 = 64 * 1024 * 1024;

/// The most the entries of an archive of `file_len` bytes may expand to (all together, and each alone): 20 times the file, 64 MiB at least. A zip entry declares its own
/// uncompressed size and the inflater stops there, so a few kilobytes can declare (and fill) gigabytes: no entry is read beyond this (#340).
pub fn expansion_limit(file_len: usize) -> u64 {
    (file_len as u64).saturating_mul(MAX_EXPANSION).max(MIN_EXPANSION_LIMIT)
}

impl Archive {
    /// An archive in memory (the whole file is held).
    pub fn new(data: Arc<[u8]>) -> Result<Self, Error> {
        let (entries, comment) = entries_of(&data)?;
        Self::finish(Data::Memory(data), entries, comment)
    }

    /// An archive in a file, read by position (#323 (d)): the end record and the central directory are read first, and a part's bytes only when it is asked for, a few MB at a time.
    /// The file is not mapped (a file another program changes under a map ends the process with a fault; a read says it in an error), and the whole of it is never held.
    /// What the file was when it was opened (its size and its time of change) is kept, and a read of a file that is not that any more is the error "the file was changed"; so is
    /// a read that comes back short and a CRC that does not match at the end of a part.
    #[cfg(not(target_family = "wasm"))]
    pub fn open_file(path: &std::path::Path) -> Result<Self, Error> {
        let bad = || Error::new("ZIP 形式ではないか、壊れています");
        let file = FileData::open(path).map_err(|e| Error::new(format!("{} を開けません: {e}", path.display())))?;
        let len = file.len as usize;
        let search_from = len.saturating_sub(22 + 0xffff);
        let tail = file.read_exact_at(search_from as u64, len - search_from).map_err(|_| bad())?;
        let end = find_end(&tail, search_from, len).ok_or_else(bad)?;
        let (count, at) = end_record(&tail, end - search_from)?;
        let shift = prefix_shift(u32_at(&tail, end - search_from + 12), end, at);
        let at = at.checked_add(shift).ok_or_else(bad)?;
        let central = if at <= end { file.read_exact_at(at as u64, end - at).map_err(|_| bad())? } else { return Err(bad()) };
        let entries = parse_entries(&central, at, shift, count, &mut |local, compressed_size, flags, name| {
            let head = file.read_exact_at(local as u64, 30).map_err(|_| Error::new(format!("{name} の位置が正しくありません")))?;
            if u32_at(&head, 0) != Some(LOCAL_FILE_HEADER) {
                return Err(Error::new(format!("{name} の位置が正しくありません")));
            }
            let (data_offset, data_end) = data_span(&head, local, compressed_size, len, name)?;
            let probe = if flags & FLAG_DATA_DESCRIPTOR == 0 { None } else { file.read_exact_at(data_end as u64, 4.min(len - data_end)).ok() };
            let descriptor_len = descriptor_length(flags, probe.as_deref());
            Ok((data_offset, data_end..(data_end + descriptor_len).min(len)))
        })?;
        let comment_len = u16_at(&tail, end - search_from + 20).unwrap_or(0) as usize;
        let comment = tail.get(end - search_from + 22..end - search_from + 22 + comment_len).unwrap_or(&[]).to_vec();
        Self::finish(Data::File(Arc::new(file)), entries, comment)
    }

    fn finish(data: Data, entries: Vec<Entry>, comment: Vec<u8>) -> Result<Self, Error> {
        let limit = limit_of(&entries, data.len())?;
        Ok(Self { data, entries, comment, limit })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Whether the archive is read by position from a file (`open_file`), not held in memory.
    pub fn is_file_backed(&self) -> bool {
        match &self.data {
            Data::Memory(_) => false,
            #[cfg(not(target_family = "wasm"))]
            Data::File(_) => true,
        }
    }

    /// The size of the file the archive is in, in bytes.
    pub fn file_len(&self) -> usize {
        self.data.len()
    }

    /// The most a part, and all of them together, may expand to (`expansion_limit` of the file).
    pub fn limit(&self) -> u64 {
        self.limit
    }

    /// The archive's comment.
    pub fn comment(&self) -> &[u8] {
        &self.comment
    }

    /// The bytes `range` of the archive's file: borrowed from the memory, or read from the file by position (an error when the file is not what it was at the opening).
    fn bytes(&self, range: std::ops::Range<usize>) -> Result<std::borrow::Cow<'_, [u8]>, Error> {
        self.data.bytes(range)
    }

    /// The compressed bytes of `entry`, as stored.
    pub fn raw(&self, entry: &Entry) -> Result<std::borrow::Cow<'_, [u8]>, Error> {
        self.bytes(entry.data_offset..entry.data_offset + entry.compressed_size)
    }

    /// The uncompressed bytes of `entry`.
    pub fn read(&self, entry: &Entry) -> Result<Vec<u8>, Error> {
        if entry.size as u64 > self.limit {
            return Err(Error::new(format!("{} が大きすぎます", entry.name)));
        }
        // Where the host bounds the memory (a Quick Look extension): the part is refused when its bytes do not fit in what is left (no more than the bytes of the entry are asked for).
        let _claim = crate::memory_guard::claim_part(&entry.name, entry.size as u64).map_err(Error::new)?;
        decode(entry, &self.raw(entry)?)
    }

    /// The uncompressed bytes of `entry` as a stream (#323 (c)): what is inflated goes to the reader as it is made, so a picture's decoder can read from it without the part being
    /// held whole, and the compressed bytes come from a file a chunk at a time. The same limit as `read`, now counted in the stream: the bytes inflated so far may not pass the entry's
    /// declared size nor the archive's limit (`expansion_limit`), the stream stops with an error at the read that would pass it. The CRC-32 is checked when the stream ends (at its last
    /// read): a part that was changed is an error there, and the bytes read before it must not be used until the end has been read without error.
    pub fn open<'a>(&'a self, entry: &'a Entry) -> Result<EntryReader<'a>, Error> {
        EntryReader::new(&entry.name, Compressed::Archive { archive: self, next: entry.data_offset, end: entry.data_offset + entry.compressed_size }, entry.method, entry.size as u64, self.limit, entry.crc)
    }
}

/// Where an archive's bytes are.
#[derive(Clone)]
enum Data {
    Memory(Arc<[u8]>),
    #[cfg(not(target_family = "wasm"))]
    File(Arc<FileData>),
}

impl Data {
    fn len(&self) -> usize {
        match self {
            Self::Memory(d) => d.len(),
            #[cfg(not(target_family = "wasm"))]
            Self::File(f) => f.len as usize,
        }
    }

    fn bytes(&self, range: std::ops::Range<usize>) -> Result<std::borrow::Cow<'_, [u8]>, Error> {
        match self {
            Self::Memory(d) => d.get(range).map(std::borrow::Cow::Borrowed).ok_or_else(|| Error::new("ZIP の範囲が外です")),
            #[cfg(not(target_family = "wasm"))]
            Self::File(f) => f.read_exact_at(range.start as u64, range.len()).map(std::borrow::Cow::Owned),
        }
    }
}

/// A file opened for positioned reads, with what it was at the opening.
#[cfg(not(target_family = "wasm"))]
struct FileData {
    file: std::fs::File,
    path: std::path::PathBuf,
    len: u64,
    modified: Option<std::time::SystemTime>,
}

#[cfg(not(target_family = "wasm"))]
impl FileData {
    fn open(path: &std::path::Path) -> std::io::Result<Self> {
        let file = std::fs::File::open(path)?;
        let meta = file.metadata()?;
        Ok(Self { file, path: path.to_path_buf(), len: meta.len(), modified: meta.modified().ok() })
    }

    fn changed(&self) -> Error {
        Error::new(format!("{} が変更されました（ほかのアプリがファイルを書き換えた可能性があります）", self.path.display())) // i18n-ok（読めないファイルの理由）
    }

    /// Exactly `len` bytes at `offset`; the error "the file was changed" when the file is not the size and time it was, or the read comes back short.
    fn read_exact_at(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
        if offset.checked_add(len as u64).is_none_or(|end| end > self.len) {
            return Err(Error::new("ZIP の範囲が外です"));
        }
        // A fresh look at the file for each read: what changes under us is told here, before a byte of it is used.
        let meta = self.file.metadata().map_err(|_| self.changed())?;
        if meta.len() != self.len || (self.modified.is_some() && meta.modified().ok() != self.modified) {
            return Err(self.changed());
        }
        // limit-ok: `len` was checked against the length of the file just above (offset + len is inside it)
        let mut out = vec![0u8; len];
        let mut done = 0;
        while done < len {
            #[cfg(windows)]
            let n = std::os::windows::fs::FileExt::seek_read(&self.file, &mut out[done..], offset + done as u64);
            #[cfg(unix)]
            let n = std::os::unix::fs::FileExt::read_at(&self.file, &mut out[done..], offset + done as u64);
            match n {
                Ok(0) => return Err(self.changed()),
                Ok(n) => done += n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return Err(self.changed()),
            }
        }
        Ok(out)
    }
}

/// The entries and the comment of a zip held in memory (`d`), each entry's local header, data and descriptor checked to be inside the file and apart from the others (#374). The one
/// reader of a zip's central directory in memory: `Archive::new`, and the borrowing reader of ibis-formats, use it.
pub fn entries_of(d: &[u8]) -> Result<(Vec<Entry>, Vec<u8>), Error> {
    let bad = || Error::new("ZIP 形式ではないか、壊れています");
    // The end record is 22 bytes plus a comment of up to 64 KiB.
    let search_from = d.len().saturating_sub(22 + 0xffff);
    let end = find_end(&d[search_from..], search_from, d.len()).ok_or_else(bad)?;
    let (count, at) = end_record(d, end)?;
    let shift = prefix_shift(u32_at(d, end + 12), end, at);
    let at = at.checked_add(shift).ok_or_else(bad)?;
    let central = d.get(at..end).ok_or_else(bad)?;
    let entries = parse_entries(central, at, shift, count, &mut |local, compressed_size, flags, name| {
        if u32_at(d, local) != Some(LOCAL_FILE_HEADER) {
            return Err(Error::new(format!("{name} の位置が正しくありません")));
        }
        let head = d.get(local..).ok_or_else(bad)?;
        let (data_offset, data_end) = data_span(head, local, compressed_size, d.len(), name)?;
        let descriptor_len = descriptor_length(flags, d.get(data_end..).and_then(|after| after.get(..4)));
        Ok((data_offset, data_end..data_end.saturating_add(descriptor_len).min(d.len())))
    })?;
    let comment_len = u16_at(d, end + 20).unwrap_or(0) as usize;
    let comment = d.get(end + 22..).and_then(|c| c.get(..comment_len)).unwrap_or(&[]).to_vec();
    Ok((entries, comment))
}

/// Where the data of an entry is (`head` is its local header, at `local` in a file of `len` bytes): from after the header's name and extra field, `compressed_size` bytes, all inside
/// the file. The sums are checked (on a 32-bit target, wasm, a length near 4 GiB would wrap round).
fn data_span(head: &[u8], local: usize, compressed_size: usize, len: usize, name: &str) -> Result<(usize, usize), Error> {
    let bad = || Error::new("ZIP 形式ではないか、壊れています");
    let local_name = u16_at(head, 26).ok_or_else(bad)? as usize;
    let local_extra = u16_at(head, 28).ok_or_else(bad)? as usize;
    let data_offset = local.checked_add(30 + local_name + local_extra).ok_or_else(bad)?;
    match data_offset.checked_add(compressed_size) {
        Some(data_end) if data_end <= len => Ok((data_offset, data_end)),
        _ => Err(Error::new(format!("{name} が途中で切れています"))),
    }
}

/// The most the entries of a file of `file_len` bytes may expand to (`expansion_limit`), or the reason they are not read: their declared sizes add up to more.
pub fn limit_of(entries: &[Entry], file_len: usize) -> Result<u64, Error> {
    let limit = expansion_limit(file_len);
    if entries.iter().fold(0u64, |sum, e: &Entry| sum.saturating_add(e.size as u64)) > limit {
        return Err(Error::new(format!("展開すると {limit} バイトを超える（ファイルの {MAX_EXPANSION} 倍より大きい）ので読み込めません"))); // i18n-ok（読めないファイルの理由）
    }
    Ok(limit)
}

/// The uncompressed bytes of `entry` from its compressed bytes `raw` (stored or deflated), no more than its declared size, and exactly that.
pub fn decode(entry: &Entry, raw: &[u8]) -> Result<Vec<u8>, Error> {
    let bad = || Error::new(format!("{} を展開できません", entry.name));
    let bytes = match entry.method {
        STORED => raw.to_vec(),
        DEFLATED if entry.size > 0 => {
            // Into a buffer of the size the entry says, once: the growing buffer of `decompress_to_vec_with_limit` holds the old one and the new one together while it grows, which is up to twice
            // the part in memory at once (and what a bounded host has asked for, `memory_guard::claim_part`, is the part's size).
            // limit-ok: both callers (`Archive::read` here, `ibis_formats::zip::Zip::read_bounded`) refuse an entry whose size is over the archive's limit before they decode it
            let mut out = vec![0u8; entry.size];
            let mut state = miniz_oxide::inflate::core::DecompressorOxide::new();
            let (status, _, written) = miniz_oxide::inflate::core::decompress(&mut state, raw, &mut out, 0, miniz_oxide::inflate::core::inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF);
            if status != miniz_oxide::inflate::TINFLStatus::Done || written != entry.size {
                return Err(bad());
            }
            out
        }
        DEFLATED => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, entry.size.max(1)).map_err(|_| bad())?,
        _ => return Err(Error::new(format!("{} の圧縮方式には対応していません", entry.name))),
    };
    if bytes.len() != entry.size {
        return Err(bad());
    }
    Ok(bytes)
}

/// The offset of the end record in `window` (the last bytes of a file of `total` bytes, beginning at `base`): a signature whose comment ends where the file ends (#323 MD04) and, of those,
/// the one whose central directory ends right where it begins (offset + size is its own place); failing that the last of them. A signature inside the comment of the real record (the
/// bytes of a zip in a comment) has a comment that reaches the end too, but names no central directory that ends at it.
fn find_end(window: &[u8], base: usize, total: usize) -> Option<usize> {
    let candidates: Vec<usize> = (0..window.len().saturating_sub(21))
        .rev()
        .filter(|&i| u32_at(window, i) == Some(END_OF_CENTRAL_DIRECTORY) && u16_at(window, i + 20).is_some_and(|comment| base + i + 22 + comment as usize == total))
        .collect();
    let ends_here = |i: usize| u32_at(window, i + 16).zip(u32_at(window, i + 12)).is_some_and(|(at, size)| at as u64 + size as u64 == (base + i) as u64);
    candidates.iter().copied().find(|&i| ends_here(i)).or_else(|| candidates.first().copied()).map(|i| base + i)
}

/// The number of entries and the offset of the central directory from the end record at `end` of `d`.
fn end_record(d: &[u8], end: usize) -> Result<(usize, usize), Error> {
    let bad = || Error::new("ZIP 形式ではないか、壊れています");
    let count = u16_at(d, end + 10).ok_or_else(bad)? as usize;
    let at = u32_at(d, end + 16).ok_or_else(bad)? as usize;
    if at == 0xffff_ffff || count == 0xffff {
        return Err(Error::new("ZIP64 形式には対応していません"));
    }
    Ok((count, at))
}

/// How many bytes come before the zip in the file (a self-extracting program, a mail, another file that the zip was put behind; #323 MD04): the offsets in the central directory count from
/// the start of the zip, so each is that much more in the file. Known when the central directory (its size is in the end record) ends right where the end record begins and the offset
/// that was written is less than where it is; else 0, as before.
fn prefix_shift(size: Option<u32>, end: usize, at: usize) -> usize {
    let Some(size) = size else { return 0 };
    match end.checked_sub(size as usize) {
        Some(begins) if begins > at => begins - at,
        _ => 0,
    }
}

/// The length of the data descriptor after an entry's data (the flag says it has one; `after` is the first bytes after the data): with its signature 16, without 12, none 0.
fn descriptor_length(flags: u16, after: Option<&[u8]>) -> usize {
    if flags & FLAG_DATA_DESCRIPTOR == 0 {
        0
    } else if after.and_then(|a| u32_at(a, 0)) == Some(0x0807_4b50) {
        16
    } else {
        12
    }
}

/// The entries of a central directory (`central`, which begins at `base` in the file); `local` says, for an entry's local header offset, compressed size, flags and name, where its
/// data is and where its descriptor is (or an error).
fn parse_entries(central: &[u8], base: usize, shift: usize, count: usize, local: &mut dyn FnMut(usize, usize, u16, &str) -> Result<(usize, std::ops::Range<usize>), Error>) -> Result<Vec<Entry>, Error> {
    let bad = || Error::new("ZIP 形式ではないか、壊れています");
    // limit-ok: cut to 65,536
    let mut entries = Vec::with_capacity(count.min(1 << 16));
    let mut at = 0usize;
    for _ in 0..count {
        if u32_at(central, at) != Some(CENTRAL_DIRECTORY_HEADER) {
            return Err(bad());
        }
        let f16 = |offset| u16_at(central, at + offset).ok_or_else(bad);
        let f32 = |offset| u32_at(central, at + offset).ok_or_else(bad);
        let meta = EntryMeta {
            version_made_by: f16(4)?,
            version_needed: f16(6)?,
            flags: f16(8)?,
            time: f16(12)?,
            date: f16(14)?,
            internal_attributes: f16(36)?,
            external_attributes: f32(38)?,
        };
        let method = f16(10)?;
        let crc = f32(16)?;
        let compressed_size = f32(20)? as usize;
        let size = f32(24)? as usize;
        let name_len = f16(28)? as usize;
        let extra_len = f16(30)? as usize;
        let comment_len = f16(32)? as usize;
        // The record with its name, extra field and comment is inside the central directory before anything it says is followed (#374).
        let central_len = 46 + name_len + extra_len + comment_len;
        if at + central_len > central.len() {
            return Err(bad());
        }
        let local_offset = (f32(42)? as usize).checked_add(shift).ok_or_else(bad)?;
        let name = central.get(at + 46..at + 46 + name_len).ok_or_else(bad)?;
        let name = String::from_utf8_lossy(name).into_owned();
        let (data_offset, descriptor) = local(local_offset, compressed_size, meta.flags, &name)?;
        entries.push(Entry {
            name,
            method,
            crc,
            compressed_size,
            size,
            meta,
            data_offset,
            local_header: local_offset..data_offset,
            descriptor,
            central: base + at..base + at + central_len,
        });
        at += central_len;
    }
    // Each entry's local header, data and descriptor end before the central directory begins, and no two of them share a byte (#374): two records naming one local header, or data
    // that runs into the next entry or into the directory, would read a part from another's bytes.
    let mut spans: Vec<(usize, usize, &str)> = entries.iter().map(|e| (e.local_header.start, e.descriptor.end, e.name.as_str())).collect();
    spans.sort_unstable();
    for (i, &(_, end, name)) in spans.iter().enumerate() {
        if end > base || spans.get(i + 1).is_some_and(|&(next, _, _)| next < end) {
            return Err(Error::new(format!("{name} が他の部分と重なっています")));
        }
    }
    Ok(entries)
}

/// Where an `EntryReader` takes the compressed bytes from.
enum Compressed<'a> {
    /// A slice that is all of them (the readers of other archive kinds, `from_parts`).
    Slice { raw: &'a [u8], position: usize },
    /// The archive's bytes, a chunk at a time: from `next` to `end`.
    Archive { archive: &'a Archive, next: usize, end: usize },
}

/// The most of a part's compressed bytes that are taken from the file at a time.
const CHUNK: usize = 4 << 20;

/// A part of an archive being read (`Archive::open`).
pub struct EntryReader<'a> {
    name: &'a str,
    compressed: Compressed<'a>,
    /// The chunk being inflated and how far in it.
    chunk: std::borrow::Cow<'a, [u8]>,
    at: usize,
    inflater: Option<Box<miniz_oxide::inflate::stream::InflateState>>,
    written: u64,
    size: u64,
    limit: u64,
    crc: u32,
    expected_crc: u32,
    done: bool,
}

impl<'a> EntryReader<'a> {
    /// A stream of a part from its parts: its `raw` (compressed) bytes, `method` (0 stored, 8 deflated), declared `size`, the `limit` of the archive and the `crc` the archive says (the
    /// readers of the other archive kinds, `ibis_formats::zip`, make theirs with this).
    pub fn from_parts(name: &'a str, raw: &'a [u8], method: u16, size: u64, limit: u64, crc: u32) -> Result<Self, Error> {
        Self::new(name, Compressed::Slice { raw, position: 0 }, method, size, limit, crc)
    }

    fn new(name: &'a str, compressed: Compressed<'a>, method: u16, size: u64, limit: u64, crc: u32) -> Result<Self, Error> {
        if size > limit {
            return Err(Error::new(format!("{name} が大きすぎます")));
        }
        let inflater = match method {
            STORED => None,
            DEFLATED => Some(miniz_oxide::inflate::stream::InflateState::new_boxed(miniz_oxide::DataFormat::Raw)),
            _ => return Err(Error::new(format!("{name} の圧縮方式には対応していません"))),
        };
        Ok(Self { name, compressed, chunk: std::borrow::Cow::Borrowed(&[]), at: 0, inflater, written: 0, size, limit, crc: 0xffff_ffff, expected_crc: crc, done: false })
    }

    fn broken(&self, what: &str) -> std::io::Error {
        std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{} {what}", self.name))
    }

    /// The compressed bytes not taken yet: what is left of the chunk, and the next chunk when it is used up (empty at the end of the part).
    fn input(&mut self) -> std::io::Result<&[u8]> {
        if self.at >= self.chunk.len() {
            match &mut self.compressed {
                Compressed::Slice { raw, position } => {
                    self.chunk = std::borrow::Cow::Borrowed(&raw[*position..]);
                    *position = raw.len();
                }
                Compressed::Archive { archive, next, end } => {
                    let to = (*next + CHUNK).min(*end);
                    let bytes = archive.bytes(*next..to).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.message().to_string()))?;
                    self.chunk = bytes;
                    *next = to;
                }
            }
            self.at = 0;
        }
        Ok(&self.chunk[self.at..])
    }

    /// Takes `out[..n]` into the count, the limit and the CRC.
    fn account(&mut self, out: &[u8]) -> std::io::Result<()> {
        self.written += out.len() as u64;
        if self.written > self.size.min(self.limit) {
            return Err(self.broken("が宣言した大きさより大きく展開されます")); // i18n-ok（読めないファイルの理由）
        }
        self.crc = crc32_update(self.crc, out);
        Ok(())
    }

    fn finish(&mut self) -> std::io::Result<()> {
        self.done = true;
        if self.written != self.size {
            return Err(self.broken("を展開できません（大きさが合いません）")); // i18n-ok（読めないファイルの理由）
        }
        if self.crc ^ 0xffff_ffff != self.expected_crc {
            return Err(self.broken("の CRC が合いません（ファイルが変更された可能性があります）")); // i18n-ok（読めないファイルの理由）
        }
        Ok(())
    }
}

impl std::io::Read for EntryReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.done || buf.is_empty() {
            return Ok(0);
        }
        if self.inflater.is_none() {
            // Stored: the bytes as they are.
            let input = self.input()?;
            let n = buf.len().min(input.len());
            buf[..n].copy_from_slice(&input[..n]);
            self.at += n;
            self.account(&buf[..n])?;
            if n == 0 {
                self.finish()?;
            }
            return Ok(n);
        }
        loop {
            let (consumed, n, status) = {
                self.input()?;
                let (chunk, at) = (std::mem::take(&mut self.chunk), self.at);
                let inflater = self.inflater.as_mut().expect("deflated");
                let result = miniz_oxide::inflate::stream::inflate(inflater, &chunk[at..], buf, miniz_oxide::MZFlush::None);
                self.chunk = chunk;
                (result.bytes_consumed, result.bytes_written, result.status)
            };
            self.at += consumed;
            match status {
                Ok(miniz_oxide::MZStatus::StreamEnd) => {
                    self.account(&buf[..n])?;
                    self.finish()?;
                    return Ok(n);
                }
                Ok(_) | Err(miniz_oxide::MZError::Buf) if n > 0 => {
                    self.account(&buf[..n])?;
                    return Ok(n);
                }
                // The chunk is used up and the part has more (the next read takes the next chunk).
                Ok(_) | Err(miniz_oxide::MZError::Buf) if consumed > 0 => {}
                Ok(_) => {}
                // No output and no input to go on with: the data ends before the stream does.
                Err(miniz_oxide::MZError::Buf) => return Err(self.broken("が途中で切れています")), // i18n-ok（読めないファイルの理由）
                Err(_) => return Err(self.broken("を展開できません")), // i18n-ok（読めないファイルの理由）
            }
        }
    }
}

/// Where a `Writer` puts what it writes: in memory (`Writer::new`, `finish`), or on to a stream as it goes (`Writer::streaming`, `finish_streaming`: the archive is never held whole).
struct Out {
    memory: Vec<u8>,
    stream: Option<Box<dyn std::io::Write + Send>>,
    /// The bytes written so far (the length of `memory`, or what went to the stream).
    written: u64,
    /// The first error of the stream (the writes after it do nothing; `finish_streaming` gives it).
    error: Option<std::io::Error>,
}

impl Out {
    fn len(&self) -> usize {
        self.written as usize
    }

    fn extend_from_slice(&mut self, bytes: &[u8]) {
        self.written += bytes.len() as u64;
        match &mut self.stream {
            None => self.memory.extend_from_slice(bytes),
            Some(stream) if self.error.is_none() => {
                if let Err(e) = stream.write_all(bytes) {
                    self.error = Some(e);
                }
            }
            Some(_) => {}
        }
    }

    fn extend<B: std::borrow::Borrow<u8>>(&mut self, bytes: impl IntoIterator<Item = B>) {
        let bytes: Vec<u8> = bytes.into_iter().map(|b| *b.borrow()).collect();
        self.extend_from_slice(&bytes);
    }
}

/// Writes an archive, entry by entry.
pub struct Writer {
    out: Out,
    central: Vec<u8>,
    count: usize,
    comment: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self { out: Out { memory: Vec::new(), stream: None, written: 0, error: None }, central: Vec::new(), count: 0, comment: Vec::new() }
    }

    /// A writer that puts the archive on `stream` as it goes (a file, buffered here): nothing of it is held but the central directory. Ends with `finish_streaming`.
    pub fn streaming(stream: impl std::io::Write + Send + 'static) -> Self {
        let mut writer = Self::new();
        writer.out.stream = Some(Box::new(std::io::BufWriter::with_capacity(1 << 20, stream)));
        writer
    }

    /// Set the archive's comment.
    pub fn set_comment(&mut self, comment: &[u8]) {
        self.comment = comment[..comment.len().min(0xffff)].to_vec();
    }

    /// Copy `entry` of `archive` exactly as it was written there: local
    /// header (with its extra field), data, data descriptor and central
    /// directory record (only its offset changes).
    pub fn copy(&mut self, archive: &Archive, entry: &Entry) -> Result<(), Error> {
        if self.out.len() > u32::MAX as usize {
            return Err(Error::new("4 GiB を超えるファイルは保存できません"));
        }
        let offset = self.out.len() as u32;
        self.out.extend_from_slice(&archive.bytes(entry.local_header.clone())?);
        self.out.extend_from_slice(&archive.raw(entry)?);
        self.out.extend_from_slice(&archive.bytes(entry.descriptor.clone())?);
        let start = self.central.len();
        self.central.extend_from_slice(&archive.bytes(entry.central.clone())?);
        self.central[start + 42..start + 46].copy_from_slice(&offset.to_le_bytes());
        self.count += 1;
        Ok(())
    }

    /// Add an entry whose data is already compressed with `method`.
    #[allow(clippy::too_many_arguments)]
    pub fn add_raw(&mut self, name: &str, meta: EntryMeta, method: u16, crc: u32, size: usize, raw: &[u8]) -> Result<(), Error> {
        if self.out.len() > u32::MAX as usize || raw.len() > u32::MAX as usize || size > u32::MAX as usize {
            return Err(Error::new("4 GiB を超えるファイルは保存できません"));
        }
        // Sizes and CRC go in the headers; no data descriptor follows.
        let mut flags = meta.flags & !FLAG_DATA_DESCRIPTOR;
        if !name.is_ascii() {
            flags |= FLAG_UTF8;
        }
        let offset = self.out.len() as u32;
        let name_bytes = name.as_bytes();
        let o = &mut self.out;
        o.extend(LOCAL_FILE_HEADER.to_le_bytes());
        o.extend(meta.version_needed.to_le_bytes());
        o.extend(flags.to_le_bytes());
        o.extend(method.to_le_bytes());
        o.extend(meta.time.to_le_bytes());
        o.extend(meta.date.to_le_bytes());
        o.extend(crc.to_le_bytes());
        o.extend((raw.len() as u32).to_le_bytes());
        o.extend((size as u32).to_le_bytes());
        o.extend((name_bytes.len() as u16).to_le_bytes());
        o.extend(0u16.to_le_bytes());
        o.extend(name_bytes);
        o.extend(raw);

        let c = &mut self.central;
        c.extend(CENTRAL_DIRECTORY_HEADER.to_le_bytes());
        c.extend(meta.version_made_by.to_le_bytes());
        c.extend(meta.version_needed.to_le_bytes());
        c.extend(flags.to_le_bytes());
        c.extend(method.to_le_bytes());
        c.extend(meta.time.to_le_bytes());
        c.extend(meta.date.to_le_bytes());
        c.extend(crc.to_le_bytes());
        c.extend((raw.len() as u32).to_le_bytes());
        c.extend((size as u32).to_le_bytes());
        c.extend((name_bytes.len() as u16).to_le_bytes());
        c.extend(0u16.to_le_bytes()); // extra
        c.extend(0u16.to_le_bytes()); // comment
        c.extend(0u16.to_le_bytes()); // disk
        c.extend(meta.internal_attributes.to_le_bytes());
        c.extend(meta.external_attributes.to_le_bytes());
        c.extend(offset.to_le_bytes());
        c.extend(name_bytes);
        self.count += 1;
        Ok(())
    }

    /// Add an entry, compressing `data` with deflate (or storing it when it is empty).
    pub fn add(&mut self, name: &str, meta: EntryMeta, data: &[u8]) -> Result<(), Error> {
        let crc = crc32(data);
        // An empty entry, and the `mimetype` of an OpenDocument package (which the specification wants stored, so that the kind of
        // file can be told from its first bytes), are stored as they are.
        if data.is_empty() || name == "mimetype" {
            return self.add_raw(name, meta, STORED, crc, data.len(), data);
        }
        // A big part (a sheet of tens of thousands of cells) is compressed fast: saving it took seconds at level 6, for a few percent more size.
        let compressed = miniz_oxide::deflate::compress_to_vec(data, if data.len() > 2_000_000 { 1 } else { 6 });
        self.add_raw(name, meta, DEFLATED, crc, data.len(), &compressed)
    }

    /// Writes the central directory and the end record.
    fn write_end(&mut self) -> Result<(), Error> {
        if self.count > 0xfffe {
            return Err(Error::new("パーツが多すぎて保存できません"));
        }
        let offset = self.out.len() as u32;
        let size = self.central.len() as u32;
        let central = std::mem::take(&mut self.central);
        self.out.extend_from_slice(&central);
        let o = &mut self.out;
        o.extend(END_OF_CENTRAL_DIRECTORY.to_le_bytes());
        o.extend(0u16.to_le_bytes());
        o.extend(0u16.to_le_bytes());
        o.extend((self.count as u16).to_le_bytes());
        o.extend((self.count as u16).to_le_bytes());
        o.extend(size.to_le_bytes());
        o.extend(offset.to_le_bytes());
        o.extend((self.comment.len() as u16).to_le_bytes());
        o.extend_from_slice(&self.comment);
        Ok(())
    }

    pub fn finish(mut self) -> Result<Vec<u8>, Error> {
        if self.out.stream.is_some() {
            return Err(Error::new("このライターはストリームへ書いています"));
        }
        self.write_end()?;
        Ok(self.out.memory)
    }

    /// Ends an archive written to a stream (`Writer::streaming`): the end record is written, the stream is flushed, and the number of bytes it has is given. An error of the stream, at any
    /// write, is the error here.
    pub fn finish_streaming(mut self) -> Result<u64, Error> {
        self.write_end()?;
        if let Some(mut stream) = self.out.stream.take() {
            if self.out.error.is_none() {
                if let Err(e) = stream.flush() {
                    self.out.error = Some(e);
                }
            }
        }
        match self.out.error {
            Some(e) => Err(Error::new(format!("書き込めません: {e}"))), // i18n-ok（書き込みの失敗の理由）
            None => Ok(self.out.written),
        }
    }
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

/// CRC-32 (IEEE 802.3), as ZIP uses.
pub fn crc32(data: &[u8]) -> u32 {
    crc32_update(0xffff_ffff, data) ^ 0xffff_ffff
}

/// The running form of [`crc32`]: start from 0xffffffff, feed the pieces, and end with `^ 0xffffffff`.
pub fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (i, entry) in table.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *entry = c;
        }
        table
    });
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xff) as usize] ^ (crc >> 8);
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_of_known_input() {
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn written_archive_reads_back() {
        let mut w = Writer::new();
        w.add("[Content_Types].xml", EntryMeta::new(), b"<Types/>").unwrap();
        w.add("a/\u{3042}.xml", EntryMeta::new(), &b"<x>hello hello hello</x>".repeat(50)).unwrap();
        w.add("empty", EntryMeta::new(), b"").unwrap();
        let bytes = w.finish().unwrap();
        let archive = Archive::new(bytes.into()).unwrap();
        let names: Vec<_> = archive.entries().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["[Content_Types].xml", "a/\u{3042}.xml", "empty"]);
        assert_eq!(archive.read(&archive.entries()[1]).unwrap(), b"<x>hello hello hello</x>".repeat(50));
        assert_eq!(archive.entries()[1].method, DEFLATED);
        assert_eq!(archive.read(&archive.entries()[2]).unwrap(), b"");
    }

    #[test]
    fn raw_copy_keeps_the_bytes() {
        let mut w = Writer::new();
        w.add("x", EntryMeta { time: 0x1234, date: 0x5678, ..EntryMeta::new() }, &b"abc".repeat(100)).unwrap();
        let first = w.finish().unwrap();
        let a = Archive::new(first.clone().into()).unwrap();
        let e = &a.entries()[0];
        let mut w = Writer::new();
        w.add_raw(&e.name, e.meta, e.method, e.crc, e.size, &a.raw(e).unwrap()).unwrap();
        assert_eq!(w.finish().unwrap(), first);
    }

    #[test]
    fn verbatim_copy_keeps_extra_fields_and_descriptors() {
        // An entry with a padded local header and a data descriptor, as Excel writes.
        let mut z = Vec::new();
        let body = b"hello";
        let crc = crc32(body);
        z.extend(LOCAL_FILE_HEADER.to_le_bytes());
        z.extend([20, 0, 8, 0, 0, 0, 0, 0, 0, 0]); // version, flags (descriptor), method, time, date
        z.extend([0u8; 12]); // crc and sizes in the descriptor
        z.extend(1u16.to_le_bytes());
        z.extend(4u16.to_le_bytes());
        z.extend(b"a");
        z.extend([0u8; 4]);
        z.extend(body);
        z.extend(0x0807_4b50u32.to_le_bytes());
        z.extend(crc.to_le_bytes());
        z.extend(5u32.to_le_bytes());
        z.extend(5u32.to_le_bytes());
        let cd = z.len() as u32;
        z.extend(CENTRAL_DIRECTORY_HEADER.to_le_bytes());
        z.extend([20, 0, 20, 0, 8, 0, 0, 0, 0, 0, 0, 0]);
        z.extend(crc.to_le_bytes());
        z.extend(5u32.to_le_bytes());
        z.extend(5u32.to_le_bytes());
        z.extend(1u16.to_le_bytes());
        z.extend([0; 12]);
        z.extend(0u32.to_le_bytes());
        z.extend(b"a");
        let cd_len = z.len() as u32 - cd;
        z.extend(END_OF_CENTRAL_DIRECTORY.to_le_bytes());
        z.extend([0, 0, 0, 0, 1, 0, 1, 0]);
        z.extend(cd_len.to_le_bytes());
        z.extend(cd.to_le_bytes());
        z.extend(2u16.to_le_bytes());
        z.extend(b"hi");
        let a = Archive::new(z.clone().into()).unwrap();
        assert_eq!(a.read(&a.entries()[0]).unwrap(), body);
        let mut w = Writer::new();
        w.set_comment(a.comment());
        w.copy(&a, &a.entries()[0]).unwrap();
        assert_eq!(w.finish().unwrap(), z);
    }

    /// #374 T16 (R6, V19, the web version where `usize` is 32 bits): the sums of a place and a length are checked, so a place near the end of the address space and a length that
    /// passes it is an error, not a wrapped range; the same on a 64-bit machine with `usize::MAX`. (No test runs on wasm32 in this repository yet; `cargo check --target
    /// wasm32-unknown-unknown` builds this code.)
    #[test]
    fn issue374_t16_sums_that_pass_the_address_space_are_errors() {
        let mut head = vec![0u8; 30];
        head[26..28].copy_from_slice(&0xffffu16.to_le_bytes());
        assert!(data_span(&head, usize::MAX - 40, 0, usize::MAX, "a").is_err(), "the header's end passes usize::MAX");
        assert!(data_span(&head, 0, usize::MAX, usize::MAX, "a").is_err(), "the data's end passes usize::MAX");
        assert!(data_span(&head, 0xffff_ffc0, 0xffff, 0xffff_ffff, "a").is_err(), "V19's numbers: past a 32-bit file");
        assert!(data_span(&[0u8; 30], 0, 10, 40, "a").is_ok());
    }

    #[test]
    fn rejects_non_zip() {
        assert!(Archive::new(Arc::from(&b"not a zip file at all, just some text"[..])).is_err());
    }

    fn one_entry(data: &[u8]) -> Vec<u8> {
        let mut w = Writer::new();
        w.add("a.xml", EntryMeta::new(), data).unwrap();
        w.finish().unwrap()
    }

    /// #323 MD03, measured before the streaming (what the code does now): the sizes a package declares decide. A declared size over the limit is refused when the package is opened (the
    /// sum of the declared sizes), and a part whose declared size is smaller than its real one is refused when it is read (the inflater stops at the declared size and the count differs).
    /// Nothing is inflated past the declared size, and a declared size that is a lie in the other direction (too big for what is there) is refused by the same count.
    #[test]
    fn k0323_md03_declared_sizes_decide_today() {
        let zeros = vec![0u8; 1_000_000];
        let bytes = one_entry(&zeros);
        let a = Archive::new(bytes.clone().into()).unwrap();
        assert_eq!(a.read(&a.entries()[0]).unwrap().len(), 1_000_000);
        // The central record's uncompressed size (offset 24 from its start) made small: the part cannot be read.
        let mut lie = bytes.clone();
        let central = lie.windows(4).rposition(|w| w == CENTRAL_DIRECTORY_HEADER.to_le_bytes()).unwrap();
        lie[central + 24..central + 28].copy_from_slice(&1000u32.to_le_bytes());
        let a = Archive::new(lie.into()).unwrap();
        assert!(a.read(&a.entries()[0]).is_err(), "a declared size smaller than the real one");
        // Made huge (over 20 times the file and over 64 MiB): the package is refused at the opening.
        let mut huge = bytes;
        huge[central + 24..central + 28].copy_from_slice(&0x7000_0000u32.to_le_bytes());
        assert!(Archive::new(huge.into()).is_err(), "a declared size over the limit");
    }

    /// #323 MD04: ZIP64 is refused; a zip with data before it (a self-extracting file, a mail) is read from where it begins (before the fix its offsets were taken from the start of the file: refused); a false end record
    /// inside the comment is not the end record (measured before the fix: the last one found was taken and the package opened with no part).
    #[test]
    fn k0323_md04_zip64_prefix_and_false_end_record() {
        let bytes = one_entry(b"<x/>");
        // A prefix.
        let mut prefixed = b"MZ-not-a-zip-but-some-bytes".to_vec();
        prefixed.extend_from_slice(&bytes);
        let archive = Archive::new(prefixed.into()).expect("data before the zip is allowed for");
        assert_eq!(archive.read(&archive.entries()[0]).unwrap(), b"<x/>", "a self-extracting file, a mail: read from where the zip begins");
        // ZIP64 markers.
        let mut z64 = bytes.clone();
        let end = z64.windows(4).rposition(|w| w == END_OF_CENTRAL_DIRECTORY.to_le_bytes()).unwrap();
        z64[end + 16..end + 20].copy_from_slice(&0xffff_ffffu32.to_le_bytes());
        let error = Archive::new(z64.into()).err().expect("ZIP64 is refused");
        assert!(error.message().contains("ZIP64"), "{}", error.message());
        // A false end record in the comment: the last one found is the false one.
        let mut w = Writer::new();
        w.add("a.xml", EntryMeta::new(), b"<x/>").unwrap();
        let mut comment = END_OF_CENTRAL_DIRECTORY.to_le_bytes().to_vec();
        comment.extend_from_slice(&[0u8; 18]);
        w.set_comment(&comment);
        let with_comment = w.finish().unwrap();
        let archive = Archive::new(with_comment.into()).unwrap();
        assert_eq!(archive.entries().len(), 1, "the end record is the one whose comment length reaches the end of the file: the package has its part");
        assert_eq!(archive.read(&archive.entries()[0]).unwrap(), b"<x/>");
    }

    fn read_all(archive: &Archive, entry: &Entry) -> std::io::Result<Vec<u8>> {
        use std::io::Read;
        let mut out = Vec::new();
        archive.open(entry).map_err(|e| std::io::Error::other(e.message().to_string()))?.read_to_end(&mut out)?;
        Ok(out)
    }

    /// #323 MD06: `open` gives what `read` gives, byte for byte: stored and deflated parts, sizes of 0, 1 and either side of the buffers' edges, read in pieces of odd sizes.
    #[test]
    fn k0323_md06_open_gives_what_read_gives() {
        use std::io::Read;
        let mut w = Writer::new();
        let sizes = [0usize, 1, 2, 8191, 8192, 8193, 65535, 65536, 65537, 1_048_575, 1_048_576, 1_048_577];
        for (i, size) in sizes.iter().enumerate() {
            let data: Vec<u8> = (0..*size).map(|k| (k.wrapping_mul(2654435761) >> 7) as u8 ^ (i as u8)).collect();
            w.add(&format!("part{i}.bin"), EntryMeta::new(), &data).unwrap();
        }
        w.add("mimetype", EntryMeta::new(), b"application/zip-stored").unwrap();
        let archive = Archive::new(w.finish().unwrap().into()).unwrap();
        for entry in archive.entries() {
            let whole = archive.read(entry).unwrap();
            assert_eq!(read_all(&archive, entry).unwrap(), whole, "{}", entry.name);
            // In pieces of 1, 7 and 4097 bytes.
            for piece in [1usize, 7, 4097] {
                if whole.len() > 70_000 && piece == 1 {
                    continue;
                }
                let mut reader = archive.open(entry).unwrap();
                let (mut out, mut buf) = (Vec::new(), vec![0u8; piece]);
                loop {
                    let n = reader.read(&mut buf).unwrap();
                    if n == 0 {
                        break;
                    }
                    out.extend_from_slice(&buf[..n]);
                }
                assert_eq!(out, whole, "{} in pieces of {piece}", entry.name);
            }
        }
    }

    /// #323 MD06 with the packages of the repository: every part of every zip in `test/editing` and `test/benchmark` (up to 40 MB a file) is the same by both ways.
    #[test]
    fn k0323_md06_every_part_of_the_repository_packages_is_the_same() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut checked = 0;
        for folder in ["test/editing", "test/benchmark"] {
            let Ok(entries) = std::fs::read_dir(root.join(folder)) else { continue };
            for file in entries.flatten() {
                let path = file.path();
                if !matches!(path.extension().and_then(|e| e.to_str()), Some("docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp")) || file.metadata().map_or(true, |m| m.len() > 40_000_000) {
                    continue;
                }
                let Ok(archive) = Archive::new(std::fs::read(&path).unwrap().into()) else { continue };
                for entry in archive.entries() {
                    if let Ok(whole) = archive.read(entry) {
                        assert_eq!(read_all(&archive, entry).unwrap(), whole, "{} in {}", entry.name, path.display());
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 50, "only {checked} parts found");
    }

    /// #323 MD03 in the stream: a part that declares less than it holds stops at the read that passes its declared size (not after inflating all of it), and a stream cannot pass the
    /// archive's limit. The bytes inflated stay within the declared size plus one buffer.
    #[test]
    fn k0323_md03_the_stream_stops_at_the_declared_size() {
        use std::io::Read;
        let bytes = one_entry(&vec![0u8; 5_000_000]);
        let mut lie = bytes;
        let central = lie.windows(4).rposition(|w| w == CENTRAL_DIRECTORY_HEADER.to_le_bytes()).unwrap();
        lie[central + 24..central + 28].copy_from_slice(&1000u32.to_le_bytes());
        let archive = Archive::new(lie.into()).unwrap();
        let mut reader = archive.open(&archive.entries()[0]).unwrap();
        let (mut got, mut buf) = (0usize, vec![0u8; 4096]);
        let error = loop {
            match reader.read(&mut buf) {
                Ok(0) => panic!("the stream ended"),
                Ok(n) => got += n,
                Err(e) => break e,
            }
        };
        assert!(got <= 1000, "{got} bytes were given before the error");
        assert!(error.to_string().contains("宣言"), "{error}");
    }

    /// #323 MD05: a part changed (a byte of a stored part, and of a deflated one) is an error at the end of the stream, in the CRC (or the inflater's own error); never `Ok` with other bytes.
    #[test]
    fn k0323_md05_a_changed_part_is_an_error_at_the_end() {
        // Stored: the `mimetype` part, one byte of its data changed.
        let mut w = Writer::new();
        w.add("mimetype", EntryMeta::new(), b"application/vnd.test").unwrap();
        let mut bytes = w.finish().unwrap();
        let at = bytes.windows(11).position(|x| x == b"application").unwrap() + 3;
        bytes[at] ^= 1;
        let archive = Archive::new(bytes.into()).unwrap();
        let error = read_all(&archive, &archive.entries()[0]).unwrap_err();
        assert!(error.to_string().contains("CRC"), "{error}");
        // Deflated: every position of the compressed bytes changed in turn: none gives other bytes with an Ok.
        let data = b"<a>some text some text some text</a>".repeat(40);
        let good = one_entry(&data);
        let a = Archive::new(good.clone().into()).unwrap();
        let (start, len) = (a.entries()[0].data_offset, a.entries()[0].compressed_size);
        for i in start..start + len {
            let mut changed = good.clone();
            changed[i] ^= 0x10;
            let a = Archive::new(changed.into()).unwrap();
            // A change that leaves what is inflated as it was (the unused bits at the end of the last block) is no harm; any other bytes with an Ok are the failure.
            if let Ok(out) = read_all(&a, &a.entries()[0]) {
                assert_eq!(out, data, "a changed byte {i} was read as other bytes without an error");
            }
        }
    }

    fn temp_zip(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("ibis-k0323-zip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn sample_zip() -> Vec<u8> {
        let mut w = Writer::new();
        let big: Vec<u8> = (0..6_000_000usize).map(|k| ((k.wrapping_mul(2654435761) >> 11) as u8) ^ (k as u8 / 3)).collect();
        w.add("[Content_Types].xml", EntryMeta::new(), b"<Types/>").unwrap();
        w.add("ppt/media/big.bin", EntryMeta::new(), &big).unwrap();
        w.add("ppt/slides/slide1.xml", EntryMeta::new(), &b"<p>text text text</p>".repeat(500)).unwrap();
        w.add("mimetype", EntryMeta::new(), b"stored part").unwrap();
        w.set_comment(b"a comment");
        w.finish().unwrap()
    }

    /// #323 (d): an archive opened from a file by position gives what the same archive in memory gives: the entries, every part by `read` and by `open`, the comment, and the copy of a
    /// part into a writer (what a save does with the parts that were not changed); a zip with data before it is read from where it begins, in a file as in memory.
    #[test]
    fn k0323_d_a_file_archive_is_the_memory_archive() {
        use std::io::Read;
        let bytes = sample_zip();
        let memory = Archive::new(bytes.clone().into()).unwrap();
        let path = temp_zip("sample.zip", &bytes);
        let file = Archive::open_file(&path).unwrap();
        assert_eq!(file.comment(), memory.comment());
        assert_eq!(file.entries().iter().map(|e| e.name.clone()).collect::<Vec<_>>(), memory.entries().iter().map(|e| e.name.clone()).collect::<Vec<_>>());
        let (mut a, mut b) = (Writer::new(), Writer::new());
        for (m, f) in memory.entries().iter().zip(file.entries()) {
            let whole = memory.read(m).unwrap();
            assert_eq!(file.read(f).unwrap(), whole, "{}", f.name);
            let mut streamed = Vec::new();
            file.open(f).unwrap().read_to_end(&mut streamed).unwrap();
            assert_eq!(streamed, whole, "{} streamed", f.name);
            a.copy(&memory, m).unwrap();
            b.copy(&file, f).unwrap();
        }
        assert_eq!(a.finish().unwrap(), b.finish().unwrap(), "the copy from the file is the copy from memory");
        // With data before the zip.
        let mut prefixed = b"#!/bin/sh
exit
".repeat(100);
        prefixed.extend_from_slice(&bytes);
        let path = temp_zip("prefixed.zip", &prefixed);
        let file = Archive::open_file(&path).unwrap();
        assert_eq!(file.read(&file.entries()[2]).unwrap(), b"<p>text text text</p>".repeat(500));
        let memory = Archive::new(prefixed.into()).unwrap();
        assert_eq!(memory.read(&memory.entries()[2]).unwrap(), b"<p>text text text</p>".repeat(500));
        // Not a zip, and nothing.
        assert!(Archive::open_file(&temp_zip("not.zip", b"not a zip at all")).is_err());
        assert!(Archive::open_file(&temp_zip("empty.zip", b"")).is_err());
        assert!(Archive::open_file(&std::env::temp_dir().join("ibis-k0323-there-is-no-such-file.zip")).is_err());
    }

    /// #323 MC01 to MC04, MC07: another program changes the file after it was opened: the bytes of a part changed (the size the same), the file cut short, the file written longer. Every read of
    /// it is an error that says the file was changed (or the CRC does not match at the end), never a panic and never other bytes taken for the part's; and a save's copy of a part says it too.
    #[test]
    fn k0323_mc_a_file_changed_after_it_was_opened_is_an_error_not_a_crash() {
        use std::io::{Read, Seek, SeekFrom, Write};
        let bytes = sample_zip();
        // Bytes changed in the middle of a part.
        let path = temp_zip("changed.zip", &bytes);
        let file = Archive::open_file(&path).unwrap();
        let big = file.entries().iter().find(|e| e.name.ends_with("big.bin")).unwrap().clone();
        let at = big.data_offset + big.compressed_size / 2;
        std::thread::sleep(std::time::Duration::from_millis(30));
        let mut f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        f.seek(SeekFrom::Start(at as u64)).unwrap();
        f.write_all(&[0xA5, 0x5A, 0xA5]).unwrap();
        drop(f);
        let mut out = Vec::new();
        let error = file.open(&big).and_then(|mut r| r.read_to_end(&mut out).map_err(|e| Error::new(e.to_string()))).unwrap_err();
        assert!(error.message().contains("変更") || error.message().contains("CRC"), "{}", error.message());
        assert!(file.read(&big).is_err());
        let mut copy = Writer::new();
        assert!(copy.copy(&file, &big).is_err(), "a save does not copy a part of a file that was changed");
        // Cut short.
        let path = temp_zip("short.zip", &bytes);
        let file = Archive::open_file(&path).unwrap();
        std::fs::OpenOptions::new().write(true).open(&path).unwrap().set_len(bytes.len() as u64 / 2).unwrap();
        for entry in file.entries() {
            assert!(file.read(entry).is_err(), "{} of a file cut short", entry.name);
        }
        // Written longer.
        let path = temp_zip("longer.zip", &bytes);
        let file = Archive::open_file(&path).unwrap();
        let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        f.write_all(b"more").unwrap();
        drop(f);
        assert!(file.read(&file.entries()[0]).is_err());
        // Removed while it is open: where the system lets it (not on Windows), the open file goes on being read, with the same bytes.
        let path = temp_zip("removed.zip", &bytes);
        let file = Archive::open_file(&path).unwrap();
        if std::fs::remove_file(&path).is_ok() {
            assert_eq!(file.read(&file.entries()[0]).unwrap(), b"<Types/>");
        }
    }
}

