// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! DocuWorks document reader based on the EZPZ File XDW format notes.
//! Dimensions and drawing coordinates are in hundredths of a millimetre.

mod bitmap;
mod path_clip;
mod scan;
mod scan_emf;
mod vector_emf;
mod wmf_text;

use std::borrow::Cow;

use delharc::decode::{Decoder, Lh5Decoder};

const MAX_BLOCK: usize = 128 << 20;
const MAX_FILE: usize = 512 << 20;
const MAX_PAGES: usize = 20_000;
const MAX_OBJECTS: usize = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Protected,
    Binder,
    UnsupportedDrawing,
    Limit,
}

type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy)]
struct Element<'a> {
    tag: u32,
    class: u8,
    value: &'a [u8],
}

fn byte(input: &mut &[u8]) -> Result<u8> {
    let (&value, rest) = input.split_first().ok_or(Error::Invalid)?;
    *input = rest;
    Ok(value)
}

fn element<'a>(input: &mut &'a [u8]) -> Result<Element<'a>> {
    let id = byte(input)?;
    let mut tag = u32::from(id & 31);
    if tag == 31 {
        tag = 0;
        loop {
            let digit = byte(input)?;
            tag = tag
                .checked_mul(128)
                .and_then(|tag| tag.checked_add(u32::from(digit & 127)))
                .ok_or(Error::Invalid)?;
            if digit < 128 {
                break;
            }
        }
    }
    let length = byte(input)?;
    let length = if length < 128 {
        usize::from(length)
    } else {
        let count = length & 127;
        if !(1..=4).contains(&count) {
            return Err(Error::Invalid);
        }
        let mut n = 0usize;
        for _ in 0..count {
            n = n * 256 + usize::from(byte(input)?);
        }
        n
    };
    let (value, rest) = input.split_at_checked(length).ok_or(Error::Invalid)?;
    *input = rest;
    Ok(Element {
        tag,
        class: id & 224,
        value,
    })
}

fn field(mut input: &[u8], tag: u32) -> Result<Option<Element<'_>>> {
    while !input.is_empty() {
        let value = element(&mut input)?;
        if value.tag == tag {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

fn integer(bytes: &[u8]) -> Result<i64> {
    if bytes.is_empty() || bytes.len() > 8 {
        return Err(Error::Invalid);
    }
    let mut value = if bytes[0] & 128 != 0 { -1i64 } else { 0 };
    for &digit in bytes {
        value = (value << 8) | i64::from(digit);
    }
    Ok(value)
}

fn number(input: &[u8], tag: u32) -> Result<usize> {
    let value = field(input, tag)?.ok_or(Error::Invalid)?;
    usize::try_from(integer(value.value)?).map_err(|_| Error::Invalid)
}

fn expand(input: &[u8], length: usize) -> Result<Vec<u8>> {
    if length > MAX_BLOCK || length > input.len().saturating_mul(1000).saturating_add(65536) {
        return Err(Error::Limit);
    }
    let mut output = vec![0; length];
    Lh5Decoder::new(input)
        .fill_buffer(&mut output)
        .map_err(|_| Error::Invalid)?;
    Ok(output)
}

fn trailing_element<'a>(
    input: &'a [u8],
    length: usize,
    tags: &[u8],
) -> Result<(usize, Element<'a>)> {
    let value_start = input.len().checked_sub(length).ok_or(Error::Invalid)?;
    for header in 2..=6 {
        let Some(start) = value_start.checked_sub(header) else {
            break;
        };
        let mut candidate = &input[start..];
        if tags.contains(&candidate[0])
            && let Ok(value) = element(&mut candidate)
            && candidate.is_empty()
            && value.value.len() == length
        {
            return Ok((start, value));
        }
    }
    Err(Error::Invalid)
}

pub struct Document<B> {
    storage: B,
    entries: Vec<u8>,
    body_end: usize,
    properties: Vec<u8>,
}

pub struct Page<'a> {
    /// The document of a binder the page is of (0, 1, ..) in the binder's order; 0 for a document that is a file of its own.
    pub document: usize,
    pub width: u32,
    pub height: u32,
    pub objects: Vec<PageObject<'a>>,
}

pub struct PageObject<'a> {
    pub kind: i64,
    pub x: i64,
    pub y: i64,
    pub rotation: i64,
    pub size: Option<(u32, u32)>,
    drawing: Option<DrawingSource<'a>>,
    attributes: &'a [u8],
}

enum DrawingSource<'a> {
    Entry(usize),
    Inline(&'a [u8]),
}

pub struct Drawing<'a> {
    pub kind: usize,
    pub bytes: Cow<'a, [u8]>,
}

impl<B: AsRef<[u8]>> Document<B> {
    pub fn open(storage: B) -> Result<Self> {
        let bytes = storage.as_ref();
        if bytes.len() > MAX_FILE {
            return Err(Error::Limit);
        }
        let header = element(&mut &*bytes)?;
        if header.class != 0x60 || header.tag != 0 || !matches!(number(header.value, 2)?, 7 | 10) {
            return Err(Error::Invalid);
        }
        let length = bytes.last_chunk::<4>().ok_or(Error::Invalid)?;
        let (at, trailer) =
            trailing_element(bytes, u32::from_le_bytes(*length) as usize, &[0x65, 0x68])?;
        let entries = field(trailer.value, 1)?.map_or(&[][..], |item| item.value);
        if entries.len() % 4 != 0 || entries.len() / 4 != number(trailer.value, 0)? {
            return Err(Error::Invalid);
        }
        if entries.len() / 4 > MAX_OBJECTS {
            return Err(Error::Limit);
        }
        let properties_size = number(trailer.value, 4)?;
        let (_, stored) = trailing_element(&bytes[..at], properties_size, &[0x63, 0x66])?;
        if stored.tag == 6 {
            return Err(Error::Protected);
        }
        let checksum = field(trailer.value, 5)?.ok_or(Error::Invalid)?;
        let actual = stored.value.chunks_exact(4).fold(0, |acc, chunk| {
            acc ^ u32::from_le_bytes(chunk.try_into().unwrap())
        });
        if actual != integer(checksum.value)? as u32 {
            return Err(Error::Invalid);
        }
        let properties = expand(stored.value, number(trailer.value, 3)?)?;
        Ok(Self {
            entries: entries.to_vec(),
            storage,
            body_end: at,
            properties,
        })
    }

    pub fn pages(&self) -> Result<Vec<Page<'_>>> {
        let mut input = self.properties.as_slice();
        let mut parents = Vec::new();
        let mut pages = Vec::new();
        let mut position = (0, 0);
        let mut object_count = 0;
        let mut binder = false;
        // The index of the document the pages come from: 0 for a document, the position among the binder's documents for a binder.
        let mut document = 0usize;
        let mut documents = 0usize;
        while !input.is_empty() {
            let record = element(&mut input)?;
            if record.class != 0x60 || record.tag != 2 {
                return Err(Error::Invalid);
            }
            let mut attributes = record.value;
            let depth = element(&mut attributes)?;
            let kind = element(&mut attributes)?;
            if depth.class != 0x80 || depth.tag != 0 || kind.class != 0x60 || kind.tag != 2 {
                return Err(Error::Invalid);
            }
            let &[depth] = depth.value else {
                return Err(Error::Invalid);
            };
            let depth = usize::from(depth);
            let kind = integer(kind.value)?;
            if depth > parents.len() || (depth == 0 && !parents.is_empty()) {
                return Err(Error::Invalid);
            }
            parents.truncate(depth);
            if parents.is_empty() {
                match kind {
                    0xc013 => {}
                    0xc014 => binder = true,
                    _ => return Err(Error::Invalid),
                }
            }
            // A binder holds its documents one by one under `0xc014 > 0x1401 > 0x1402`; each is a document as a file of its own is (`0xc013 > 0x1303 > 0x1301 > 0x1302`),
            // so below its `0xc013` the records are read as a document's (`tail`).
            let tail: &[i64] = if binder {
                match parents.as_slice() {
                    [0xc014, 0x1401, 0x1402, rest @ ..] => rest,
                    _ => &[],
                }
            } else {
                parents.as_slice()
            };
            if binder && parents.as_slice() == [0xc014, 0x1401, 0x1402] && kind == 0xc013 {
                document = documents;
                documents += 1;
            }
            match (tail, kind) {
                ([0xc013, 0x1303], 0x1301) => {
                    if pages.len() == MAX_PAGES {
                        return Err(Error::Limit);
                    }
                    let mut dimensions = field(attributes, 5)?.ok_or(Error::Invalid)?.value;
                    let width = dimension(&mut dimensions)?;
                    let height = dimension(&mut dimensions)?;
                    pages.push(Page {
                        document,
                        width,
                        height,
                        objects: Vec::new(),
                    });
                }
                ([0xc013, 0x1303, 0x1301], 0x1302) => {
                    position = if let Some(field) = field(attributes, 52)? {
                        let mut values = field.value;
                        (next_integer(&mut values)?, next_integer(&mut values)?)
                    } else {
                        (0, 0)
                    };
                }
                ([0xc013, 0x1303, 0x1301, 0x1302], _) => {
                    if object_count == MAX_OBJECTS {
                        return Err(Error::Limit);
                    }
                    object_count += 1;
                    let drawing = field(attributes, 7)?
                        .map(|item| {
                            if item.class & 0xc0 == 0xc0 {
                                number(item.value, 1).map(DrawingSource::Entry)
                            } else {
                                Ok(DrawingSource::Inline(item.value))
                            }
                        })
                        .transpose()?;
                    let rotation = field(attributes, 61)?
                        .map(|item| {
                            let mut bytes = item.value;
                            next_integer(&mut bytes)
                        })
                        .transpose()?
                        .unwrap_or(0);
                    let size = field(attributes, 5)?.and_then(|item| {
                        let mut values = item.value;
                        Some((dimension(&mut values).ok()?, dimension(&mut values).ok()?))
                    });
                    pages
                        .last_mut()
                        .ok_or(Error::Invalid)?
                        .objects
                        .push(PageObject {
                            kind,
                            x: position.0,
                            y: position.1,
                            rotation,
                            size,
                            drawing,
                            attributes,
                        });
                }
                _ => {}
            }
            parents.push(kind);
        }
        if pages.is_empty() {
            // A binder with no page of any document has nothing to show.
            return Err(if binder { Error::Binder } else { Error::Invalid });
        }
        Ok(pages)
    }

    pub fn object_drawing<'b>(&'b self, object: &'b PageObject<'_>) -> Result<Option<Drawing<'b>>> {
        match object.drawing {
            Some(DrawingSource::Entry(index)) => self.entry_drawing(index).map(Some),
            Some(DrawingSource::Inline(bytes)) => decode_drawing(bytes).map(Some),
            None => Ok(None),
        }
    }

    /// Load the drawing body addressed by a zero-based trailer entry number.
    fn entry_drawing(&self, index: usize) -> Result<Drawing<'_>> {
        decode_drawing(self.entry_body(index)?)
    }

    fn entry_body(&self, index: usize) -> Result<&[u8]> {
        let slot = index.checked_mul(4).ok_or(Error::Invalid)?;
        let offset = self
            .entries
            .get(slot..)
            .and_then(<[u8]>::first_chunk::<4>)
            .ok_or(Error::Invalid)?;
        let offset = u32::from_le_bytes(*offset) as usize;
        let entry = element(
            &mut self
                .storage
                .as_ref()
                .get(offset..self.body_end)
                .ok_or(Error::Invalid)?,
        )?;
        if entry.class == 0x60 && entry.tag == 7 {
            return Err(Error::Protected);
        }
        if entry.class != 0x60 || entry.tag != 4 {
            return Err(Error::Invalid);
        }
        Ok(field(entry.value, 2)?.ok_or(Error::Invalid)?.value)
    }
}

fn next_integer(input: &mut &[u8]) -> Result<i64> {
    let n = usize::from(byte(input)?);
    let (value, rest) = input.split_at_checked(n).ok_or(Error::Invalid)?;
    *input = rest;
    integer(value)
}

fn dimension(input: &mut &[u8]) -> Result<u32> {
    let value = u32::try_from(next_integer(input)?).map_err(|_| Error::Invalid)?;
    if value == 0 {
        return Err(Error::Invalid);
    }
    Ok(value)
}

fn decode_drawing(body: &[u8]) -> Result<Drawing<'_>> {
    let kind = number(body, 0)?;
    let data = field(body, 6)?.ok_or(Error::Invalid)?.value;
    let compression = field(body, 10)?;
    let length = field(body, 1)?
        .map(|item| integer(item.value))
        .transpose()?;
    let compressed = match compression {
        Some(flag) => integer(flag.value)? == 1,
        None => kind != 7 && length.is_some_and(|length| length > data.len() as i64),
    };
    let bytes = if compressed {
        let length = length
            .and_then(|value| usize::try_from(value).ok())
            .ok_or(Error::Invalid)?;
        Cow::Owned(expand(data, length)?)
    } else {
        Cow::Borrowed(data)
    };
    Ok(Drawing { kind, bytes })
}

/// #254: the property tree of a binder, built by hand (no sample file needed): the pages of its documents are read in the binder's order.
#[cfg(test)]
mod binder_tests {
    use super::*;

    fn tlv(id: u8, value: &[u8]) -> Vec<u8> {
        assert!(value.len() < 128);
        [&[id, value.len() as u8][..], value].concat()
    }

    /// A record of the property tree: its depth, its kind and its fields.
    fn record(depth: u8, kind: u16, fields: &[u8]) -> Vec<u8> {
        let kind = [0, (kind >> 8) as u8, kind as u8];
        tlv(0x62, &[tlv(0x80, &[depth]), tlv(0x62, &kind), fields.to_vec()].concat())
    }

    /// The size field of a page (hundredths of a millimetre).
    fn size(width: u16, height: u16) -> Vec<u8> {
        tlv(0x85, &[&[2][..], &width.to_be_bytes(), &[2], &height.to_be_bytes()].concat())
    }

    fn page(depth: u8, width: u16, height: u16) -> Vec<u8> {
        [record(depth, 0x1301, &size(width, height)), record(depth + 1, 0x1302, &[])].concat()
    }

    fn document_with(properties: Vec<u8>) -> Document<Vec<u8>> {
        Document { storage: Vec::new(), entries: Vec::new(), body_end: 0, properties }
    }

    #[test]
    fn k254_the_pages_of_a_binders_documents_come_in_the_binders_order() {
        let properties = [
            record(0, 0xc014, &[]),
            record(1, 0x1401, &[]),
            record(2, 0x1402, &[]),
            record(3, 0xc013, &[]),
            record(4, 0x1303, &[]),
            page(5, 21000, 29700),
            record(4, 0x1304, &[]),
            record(2, 0x1402, &[]),
            record(3, 0xc013, &[]),
            record(4, 0x1303, &[]),
            page(5, 29700, 21000),
            page(5, 10000, 20000),
            record(1, 0x1304, &[]),
        ]
        .concat();
        let document = document_with(properties);
        let pages = document.pages().unwrap();
        assert_eq!(pages.iter().map(|p| (p.document, p.width, p.height)).collect::<Vec<_>>(), [(0, 21000, 29700), (1, 29700, 21000), (1, 10000, 20000)]);
    }

    #[test]
    fn k254_a_document_of_its_own_is_document_zero() {
        let properties = [record(0, 0xc013, &[]), record(1, 0x1303, &[]), page(2, 21000, 29700)].concat();
        let document = document_with(properties);
        let pages = document.pages().unwrap();
        assert_eq!(pages.iter().map(|p| p.document).collect::<Vec<_>>(), [0]);
    }

    #[test]
    fn k254_a_binder_with_no_page_is_the_binder_error() {
        let empty = [record(0, 0xc014, &[]), record(1, 0x1401, &[]), record(2, 0x1402, &[]), record(3, 0xc013, &[]), record(4, 0x1303, &[])].concat();
        assert_eq!(document_with(empty).pages().err(), Some(Error::Binder));
        assert_eq!(document_with(record(0, 0xc014, &[])).pages().err(), Some(Error::Binder));
        // a document with no page is still the invalid error
        assert_eq!(document_with([record(0, 0xc013, &[]), record(1, 0x1303, &[])].concat()).pages().err(), Some(Error::Invalid));
    }
}
