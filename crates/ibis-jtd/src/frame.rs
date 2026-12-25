// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/80#issuecomment-6868471583)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Read-only observations of one embedding/frame record shape, not placement.
use ibis_formats::Error;
use std::collections::BTreeMap;

const MAX_ROWS: usize = 4096;
const MAX_INFO: usize = 4 * 1024 * 1024;
const MAX_LINKS: usize = 16384;

/// Raw values from a candidate Frame record. Units and page are unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameCandidate {
    pub row: usize,
    pub id: u16,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

/// A candidate link, including every ID match to expose ambiguity.
#[derive(Debug, PartialEq, Eq)]
pub struct FrameLink {
    pub embedding_index: u32,
    pub frame_ref: u32,
    pub width: u32,
    pub height: u32,
    /// Presence of the observed stream name, not validity or renderability.
    pub embedded_press_present: bool,
    pub matches: Vec<FrameCandidate>,
}

/// Inspect one observed record shape. No image, geometry or page is reconstructed.
pub fn inspect_frame_links(data: &[u8]) -> Result<Vec<FrameLink>, Error> {
    let document = super::source_document(data)?;
    let entries = ibis_ooxml::cfb::directory(&document).map_err(|e| Error::new(e.to_string()))?;
    let exists = |path: &str| entries.iter().any(|e| !e.is_storage && e.path == path);
    match (exists("EmbedItems/EmbeddingInfo"), exists("Frame")) {
        (false, false) => return Ok(Vec::new()),
        (true, true) => {}
        _ => return Err(bad()),
    }
    let info = ibis_ooxml::cfb::stream_path(&document, "EmbedItems/EmbeddingInfo")
        .map_err(|e| Error::new(e.to_string()))?;
    let frame =
        ibis_ooxml::cfb::stream_path(&document, "Frame").map_err(|e| Error::new(e.to_string()))?;
    if info.len() > MAX_INFO || frame.len() > MAX_INFO {
        return Err(bad());
    }
    let mut links = parse(&info, &frame)?;
    for link in &mut links {
        link.embedded_press_present = exists(&format!(
            "EmbedItems/Embedding {}/\u{3}EmbeddedPress",
            link.embedding_index
        ));
    }
    Ok(links)
}

fn bad() -> Error {
    Error::new("埋め込み枠の診断データが破損しているか未対応です")
}
fn le32(b: &[u8], at: usize) -> Result<u32, Error> {
    Ok(u32::from_le_bytes(
        b.get(at..at.checked_add(4).ok_or_else(bad)?)
            .ok_or_else(bad)?
            .try_into()
            .map_err(|_| bad())?,
    ))
}
fn be16(b: &[u8], at: usize) -> Result<u16, Error> {
    Ok(u16::from_be_bytes(
        b.get(at..at.checked_add(2).ok_or_else(bad)?)
            .ok_or_else(bad)?
            .try_into()
            .map_err(|_| bad())?,
    ))
}
fn parse(info: &[u8], frame: &[u8]) -> Result<Vec<FrameLink>, Error> {
    let info_count = le32(info, 0)? as usize;
    let frame_count = be16(frame, 14)? as usize;
    if info_count > MAX_ROWS
        || frame_count > MAX_ROWS
        || info.len() < 16
        || frame.len() < 16 + frame_count * 60
    {
        return Err(bad());
    }
    let mut frames: BTreeMap<u32, Vec<FrameCandidate>> = BTreeMap::new();
    for row in 0..frame_count {
        let b = &frame[16 + row * 60..16 + (row + 1) * 60];
        let candidate = FrameCandidate {
            row,
            id: be16(b, 6)?,
            x: be16(b, 28)?,
            y: be16(b, 32)?,
            width: be16(b, 36)?,
            height: be16(b, 40)?,
        };
        frames
            .entry(u32::from(candidate.id))
            .or_default()
            .push(candidate);
    }
    let mut cursor = 16usize;
    let mut links = Vec::with_capacity(info_count);
    let mut matched_count = 0usize;
    for _ in 0..info_count {
        let class_len = le32(info, cursor.checked_add(42).ok_or_else(bad)?)? as usize;
        if class_len == 0 || class_len % 2 != 0 {
            return Err(bad());
        }
        let tail = cursor
            .checked_add(46)
            .and_then(|v| v.checked_add(class_len))
            .ok_or_else(bad)?;
        let next = tail.checked_add(80).ok_or_else(bad)?;
        if next > info.len() {
            return Err(bad());
        }
        let embedding_index = le32(info, cursor + 8)?;
        let frame_ref = le32(info, tail)?;
        let candidates = frames
            .get(&frame_ref)
            .map(Vec::as_slice)
            .unwrap_or_default();
        matched_count = matched_count
            .checked_add(candidates.len())
            .ok_or_else(bad)?;
        if matched_count > MAX_LINKS {
            return Err(bad());
        }
        let matches = candidates.to_vec();
        links.push(FrameLink {
            embedding_index,
            frame_ref,
            width: le32(info, tail + 4)?,
            height: le32(info, tail + 8)?,
            embedded_press_present: false,
            matches,
        });
        cursor = next;
    }
    // Unknown trailing bytes might be a different version; do not imply a full parse.
    if cursor != info.len() {
        return Err(bad());
    }
    Ok(links)
}

/// A frame of text (kind 2) of the `Frame` stream: where it is on the paper, in hundredths of a millimetre (#80 K01). The origin is the paper's corner (provisional: K09).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TextFrame {
    /// The number of the frame: the same as the number of its stream in `LayoutBoxText`.
    pub number: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// The frame is anchored to the paper (`at(16) == ANCHOR_PAPER = 2`): its x and y are from the paper's corner.
    pub paper: bool,
    /// The frame is anchored to a paragraph (`at(16) == ANCHOR_PARAGRAPH = 1`, `K0290-paragraph-anchor-frame.md` R1):
    /// its x is from the left margin (clamped at the right margin) and its y is from the anchor paragraph's top.
    pub paragraph: bool,
}

/// A vector figure frame (`KIND_FIGURE = 4`) of the `Frame` stream (`K0290-fdm-vector-basic.md` R1):
/// `figure_index` is its 0-based order among `KIND_FIGURE` rows, matching the `Figure` stream's `0x0601` links 1:1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FigureFrame {
    pub number: u32,
    pub figure_index: usize,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub paper: bool,
    pub paragraph: bool,
}

/// What the `Frame` stream of a document says.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct FrameTable {
    pub text_frames: Vec<TextFrame>,
    /// Vector figure frames (`KIND_FIGURE = 4`), in `Frame` row order (`K0290-fdm-vector-basic.md` R1).
    pub figure_frames: Vec<FigureFrame>,
    /// How many frames of other kinds (figures, lines, ...) are there: they are not placed.
    pub other_kinds: usize,
    /// Frame number 0 is a container: it is the first record, a frame of text, and every other frame lies inside its width and height (its extent is the same as the children's
    /// in the public forms read so far). The x and y of the others are then from its top left corner, and they are added to its own here (so a child's place is from where the
    /// container is). Where the container itself is (a paragraph's, the paper's) is not known yet.
    pub contained: bool,
    /// The stream is there but cannot be read (the length is not 16 + 60 n, the count is wrong or over the limit): no frame is placed and the body is kept (K06).
    pub broken: bool,
    /// The groups of frames anchored to a paragraph (K0290): a frame of text whose u16 at 46 is 5 holds the frames of text after it (theirs is 1 or 4)
    /// up to the next such frame, while they lie inside its width and height. The frame is anchored to a paragraph by its number (`decode::frame_anchor`).
    pub groups: Vec<FrameGroup>,
}

/// A group of frames anchored to a paragraph (K0290): the frame that holds them and the frames inside it. Its x and y are from the paragraph (the y
/// from the top of the paragraph's first line, the x as `read` places it); the children's are from the group's top left corner. In hundredths of a mm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FrameGroup {
    pub number: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// (number, x, y, width, height) of each frame of text inside it.
    pub children: Vec<(u32, i32, i32, u32, u32)>,
    /// The rules of the sides of its frames, by number (`FrameLooks::sides`): none when `HyperLinkFrame` does not say.
    pub sides: BTreeMap<u32, [Rule; 4]>,
    /// Its rows (`FrameLooks::rows`).
    pub rows: Vec<(Vec<u32>, u32)>,
}

const RECORD: usize = 60;
const HEAD: usize = 16;
/// The kind of a frame of text.
const KIND_TEXT: u16 = 2;
/// The kind of a vector figure frame (`Figure` + `FigureData/main_data/FDMVector`, K0290 Round 30C-1).
const KIND_FIGURE: u16 = 4;
/// The u16 at 46 of the record of a frame that holds the frames after it (K0290: 5; a frame inside a group has 1 or 4, see `FrameTable::groups`).
const ROLE_GROUP: u16 = 5;
/// The anchor of a frame in the u16 at 16 of its record: to a paragraph (K0290).
const ANCHOR_PARAGRAPH: u16 = 1;
/// The anchor of a frame in the u16 at 16 of its record: to the paper (x and y from its corner; checked with the borders of the publisher's PDFs of noin1 and noin2 of Akita city, both pages).
const ANCHOR_PAPER: u16 = 2;

/// Read the `Frame` stream (one record of 60 bytes for each frame after a head of 16: the count is the big-endian u16 at 14; in a record the number is the u32 at 4, the kind
/// the u16 at 8, then x, y (signed), width and height at 28, 32, 36 and 40, each a u16 in hundredths of a millimetre).
pub(crate) fn read_frame_table(frame: &[u8]) -> FrameTable {
    let mut table = FrameTable::default();
    let count = frame.len().checked_sub(HEAD).map(|n| (n % RECORD == 0).then_some(n / RECORD));
    let Some(Some(count)) = count else {
        table.broken = true;
        return table;
    };
    if count > MAX_ROWS || be16(frame, 14).map(usize::from) != Ok(count) {
        table.broken = true;
        return table;
    }
    // The container: the first record's place and size, and whether the rest fit inside it.
    let record = |row: usize| &frame[HEAD + row * RECORD..HEAD + (row + 1) * RECORD];
    let word = |row: usize, o: usize| u16::from_be_bytes([record(row)[o], record(row)[o + 1]]);
    let container = (count > 1 && word(0, 8) == KIND_TEXT && u32::from_be_bytes([record(0)[4], record(0)[5], record(0)[6], record(0)[7]]) == 0).then(|| {
        (i32::from(word(0, 28) as i16), i32::from(word(0, 32) as i16), i32::from(word(0, 36)), i32::from(word(0, 40)))
    });
    if let Some((_, _, w0, h0)) = container {
        table.contained = w0 > 0 && h0 > 0 && (1..count).all(|r| {
            let (x, y, w, h) = (i32::from(word(r, 28) as i16), i32::from(word(r, 32) as i16), i32::from(word(r, 36)), i32::from(word(r, 40)));
            x >= 0 && y >= 0 && x + w <= w0 && y + h <= h0
        });
    }
    // The groups anchored to a paragraph: a frame of text with the role of a group and the frames of text after it that lie inside it.
    let place = |row: usize| (i32::from(word(row, 28) as i16), i32::from(word(row, 32) as i16), u32::from(word(row, 36)), u32::from(word(row, 40)));
    let number = |row: usize| u32::from_be_bytes([record(row)[4], record(row)[5], record(row)[6], record(row)[7]]);
    let mut row = 0;
    while row < count {
        if !(word(row, 8) == KIND_TEXT && word(row, 46) == ROLE_GROUP && word(row, 16) == ANCHOR_PARAGRAPH) {
            row += 1;
            continue;
        }
        let (x, y, width, height) = place(row);
        let mut group = FrameGroup { number: number(row), x, y, width, height, children: Vec::new(), sides: BTreeMap::new(), rows: Vec::new() };
        row += 1;
        while row < count && word(row, 46) != ROLE_GROUP {
            let (cx, cy, cw, ch) = place(row);
            if cx < 0 || cy < 0 || cx as u32 + cw > width || cy as u32 + ch > height {
                break;
            }
            if word(row, 8) == KIND_TEXT && cw > 0 && ch > 0 {
                group.children.push((number(row), cx, cy, cw, ch));
            }
            row += 1;
        }
        if width > 0 && height > 0 && !group.children.is_empty() {
            table.groups.push(group);
        }
    }
    for row in 0..count {
        let b = &frame[HEAD + row * RECORD..HEAD + (row + 1) * RECORD];
        let at = |o: usize| u16::from_be_bytes([b[o], b[o + 1]]);
        if at(8) != KIND_TEXT {
            table.other_kinds += 1;
            if at(8) == KIND_FIGURE {
                let figure_index = table.figure_frames.len();
                table.figure_frames.push(FigureFrame {
                    number: u32::from_be_bytes([b[4], b[5], b[6], b[7]]),
                    figure_index,
                    x: i32::from(at(28) as i16) + if table.contained && row > 0 { container.map_or(0, |c| c.0) } else { 0 },
                    y: i32::from(at(32) as i16) + if table.contained && row > 0 { container.map_or(0, |c| c.1) } else { 0 },
                    width: u32::from(at(36)),
                    height: u32::from(at(40)),
                    paper: at(16) == ANCHOR_PAPER,
                    paragraph: at(16) == ANCHOR_PARAGRAPH,
                });
            }
            continue;
        }
        let (width, height) = (u32::from(at(36)), u32::from(at(40)));
        if width == 0 || height == 0 {
            table.broken = true;
            table.text_frames.clear();
            table.figure_frames.clear();
            table.groups.clear();
            return table;
        }
        table.text_frames.push(TextFrame {
            number: u32::from_be_bytes([b[4], b[5], b[6], b[7]]),
            x: i32::from(at(28) as i16) + if table.contained && row > 0 { container.map_or(0, |c| c.0) } else { 0 },
            y: i32::from(at(32) as i16) + if table.contained && row > 0 { container.map_or(0, |c| c.1) } else { 0 },
            width,
            height,
            paper: at(16) == ANCHOR_PAPER,
            paragraph: at(16) == ANCHOR_PARAGRAPH,
        });
    }
    table
}

/// A rule on a side of a frame of a group (K0290), from the `HyperLinkFrame` stream: its kind (0 none, 1 a line, 3 a double line, 7 a dotted line),
/// width in 1/600 inch and colour (Ichitaro draws a width of 4 as filled rectangles 0.169 mm thick and 12 as 0.508 mm, both 1/600 inch times the
/// width, in the PDFs of akita shiteiishi_shinseisyo and fukushima 458057; its double line of width 4 is a line, a gap and a line of 4 each, 0.508 mm
/// in all; its dotted line of width 4 is dots 8 long, 8 apart, in the moj forms 001320161 and others).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Rule {
    pub kind: u8,
    pub width: u32,
    /// Red, green and blue: the rule's bytes 8, 7 and 6 (a copy of akita shiteiishi_shinseisyo with byte 7 of a rule made ff, the others 0, has
    /// that rule blue in Ichitaro's PDF; the moj forms' 00 ff ff are cyan there). 0 is black.
    pub rgb: [u8; 3],
}

/// The kind of a double rule and of a dotted one.
pub(crate) const RULE_DOUBLE: u8 = 3;
pub(crate) const RULE_DOTTED: u8 = 7;

/// A rule's width of 1/600 inch in EMU.
pub(crate) const RULE_UNIT_EMU: i64 = 914_400 / 600;

impl Rule {
    /// How thick the rule is, in 1/600 inch: none, one line, or a double line (a line, the same gap and a line). A kind not seen is drawn as one line.
    pub fn thickness(self) -> u32 {
        match self.kind {
            0 => 0,
            RULE_DOUBLE => self.width.saturating_mul(3),
            _ => self.width,
        }
    }
}

/// What the `HyperLinkFrame` stream says of the frames of groups (K0290): the rules of each frame's sides (top, left, bottom, right) and the rows of
/// each group, the frames of a row and its height (hundredths of a mm).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct FrameLooks {
    pub sides: BTreeMap<u32, [Rule; 4]>,
    pub rows: BTreeMap<u32, Vec<(Vec<u32>, u32)>>,
}

/// The piece of a group in `HyperLinkFrame` (its rows), and that of a frame (its rules).
const PIECE_GROUP: u8 = 0x0d;
const PIECE_FRAME: u8 = 0x0e;

/// Read the `HyperLinkFrame` stream: after a head of 8 bytes, pieces of a tag (08, then the kind), a big-endian u16 length and that many bytes, the
/// first four the frame's number. A frame's piece (0e) has five rules of 10 bytes from 14 (the kind, the width as a u32, then the colour, `Rule`;
/// the fifth's use is not known), top, left, bottom and right as the borders of the publisher's PDFs show them (fukushima 458040: frame 2 has the top, left and right, 14
/// the left, right and bottom, 1 the right and 13 the left). A group's piece (0d) has the count of rows as the u16 at 70, then each row: the count of
/// frames (u16), their numbers (u32 each), the height (u32) and a u32. The stream ends with ff ff 00 00. A stream that does not read so gives nothing.
pub(crate) fn read_frame_looks(stream: &[u8]) -> FrameLooks {
    let mut looks = FrameLooks::default();
    let be32 = |b: &[u8], at: usize| b.get(at..at + 4).map(|v| u32::from_be_bytes([v[0], v[1], v[2], v[3]]));
    let be16 = |b: &[u8], at: usize| b.get(at..at + 2).map(|v| usize::from(u16::from_be_bytes([v[0], v[1]])));
    let mut at = 8;
    while at < stream.len() {
        if stream[at..] == [0xff, 0xff, 0, 0] {
            break;
        }
        let (Some(&8), Some(&kind), Some(length)) = (stream.get(at), stream.get(at + 1), be16(stream, at + 2)) else { return FrameLooks::default() };
        let Some(piece) = stream.get(at + 4..at + 4 + length) else { return FrameLooks::default() };
        at += 4 + length;
        let Some(number) = be32(piece, 0) else { continue };
        if kind == PIECE_FRAME {
            let rule = |o: usize| Some(Rule { kind: *piece.get(o)?, width: be32(piece, o + 1)?, rgb: [*piece.get(o + 8)?, *piece.get(o + 7)?, *piece.get(o + 6)?] });
            if let (Some(top), Some(left), Some(bottom), Some(right)) = (rule(14), rule(24), rule(34), rule(44)) {
                looks.sides.insert(number, [top, left, bottom, right]);
            }
        } else if kind == PIECE_GROUP {
            let Some(count) = be16(piece, 70) else { continue };
            let mut rows = Vec::new();
            let mut o = 72;
            for _ in 0..count.min(MAX_ROWS) {
                let Some(frames) = be16(piece, o) else { break };
                let numbers: Option<Vec<u32>> = (0..frames).map(|k| be32(piece, o + 2 + 4 * k)).collect();
                let (Some(numbers), Some(height)) = (numbers, be32(piece, o + 2 + 4 * frames)) else { break };
                rows.push((numbers, height));
                o += 2 + 4 * frames + 8;
            }
            looks.rows.insert(number, rows);
        }
    }
    looks
}

/// Where the frames of a group are drawn (K0290), in EMU from the group's top: the top and bottom of each frame (its top rule is from its top, its
/// bottom rule from its bottom), and the group's height with the bottom rules. A frame's height grows by its top rule, but is never less than its
/// own: it is the larger of its height and its row's (`FrameLooks::rows`) with the rule. A frame starts at the bottom of the frames that end where it
/// starts, the lowest of them, so a row's rule is one across the group. So Ichitaro draws them in akita shiteiishi_shinseisyo (rows whose height is
/// the frames' grow 0.169 mm or 0.508 mm for a double rule; the row of frames 10 and 11, 5.80 mm with frames of 6.52 mm, and the next, 14.25 mm with
/// frames of 31.92 mm, do not; the 9 rows are 126.71 mm, 1.57 mm more than the 125.14 mm of the frames) and fukushima 458040 (a row of 1.34 mm with
/// frames of 7.57 mm does not grow) and 458057 (a top rule of 0.508 mm adds that). Without rules nothing grows.
pub(crate) fn drawn_rows(group: &FrameGroup) -> (BTreeMap<u32, (i64, i64)>, i64) {
    let emu = |v: i64| v * 360;
    let rule = |number: u32, side: usize| group.sides.get(&number).map_or(0, |s| i64::from(s[side].thickness()) * RULE_UNIT_EMU);
    let row_height = |number: u32| group.rows.iter().find(|(frames, _)| frames.contains(&number)).map(|(_, h)| i64::from(*h));
    let mut edges: Vec<i64> = group.children.iter().flat_map(|c| [i64::from(c.2), i64::from(c.2) + i64::from(c.4)]).collect();
    edges.sort_unstable();
    edges.dedup();
    let mut drawn: BTreeMap<i64, i64> = BTreeMap::new();
    for &edge in &edges {
        let ends = group.children.iter().filter(|c| i64::from(c.2) + i64::from(c.4) == edge).filter_map(|c| {
            let top = *drawn.get(&i64::from(c.2))?;
            let (height, rule) = (emu(i64::from(c.4)), rule(c.0, 0));
            Some(top + height.max(row_height(c.0).map_or(height, |h| emu(h) + rule)))
        });
        let at = ends.max().unwrap_or_else(|| {
            let shift = drawn.range(..edge).next_back().map_or(0, |(e, d)| d - emu(*e));
            emu(edge) + shift
        });
        drawn.insert(edge, at);
    }
    let mut frames = BTreeMap::new();
    let mut height = emu(i64::from(group.height));
    for c in &group.children {
        let (top, bottom) = (drawn[&i64::from(c.2)], drawn[&(i64::from(c.2) + i64::from(c.4))]);
        frames.insert(c.0, (top, bottom));
        height = height.max(bottom + rule(c.0, 2));
    }
    (frames, height)
}

/// Box layout attributes read from one `"fh"` block of the `LayoutBox` stream (K0290 B-3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct LayoutBoxProps {
    /// Inner insets (top, bottom, left, right) in 1/100 mm, from record `0x6006` (bits 2..=5).
    pub inset_top: u16,
    pub inset_bottom: u16,
    pub inset_left: u16,
    pub inset_right: u16,
    /// Vertical alignment from `0x6005[16]` (0 = Top, 1 = Middle, 2 = Bottom).
    pub valign: u8,
    /// Default character size in 1/100 mm from `0x6004[5..7]` when within `35..=35_278`.
    pub default_size: Option<u16>,
    /// Line gap from `0x6009` when `b6 == 1` (`K0290-line-gap-mode.md` / `K0290-line-gap-permille.md` R2).
    pub line_gap: Option<crate::LineGap>,
    /// Background solid fill COLORREF (`0x00_BB_GG_RR`) from `LayoutBox` tag `0x0403` when `fill_enabled == 1`
    /// (`K0290-fdm-vector-bezier-fill-clip.md` R4b, copy `k05`).
    pub fill_color: Option<u32>,
}

impl LayoutBoxProps {
    /// Inner insets in EMU (`1/100 mm = HUNDREDTH_MM` EMU).
    pub(crate) fn insets(self) -> ibis_doc_model::text::Insets {
        ibis_doc_model::text::Insets {
            left: i64::from(self.inset_left) * crate::HUNDREDTH_MM,
            top: i64::from(self.inset_top) * crate::HUNDREDTH_MM,
            right: i64::from(self.inset_right) * crate::HUNDREDTH_MM,
            bottom: i64::from(self.inset_bottom) * crate::HUNDREDTH_MM,
        }
    }

    /// Vertical anchor inside the box (`0 = Top`, `1 = Middle`, `2 = Bottom`, others = `Top`).
    pub(crate) fn vertical_anchor(self) -> ibis_doc_model::VerticalAnchor {
        match self.valign {
            1 => ibis_doc_model::VerticalAnchor::Middle,
            2 => ibis_doc_model::VerticalAnchor::Bottom,
            _ => ibis_doc_model::VerticalAnchor::Top,
        }
    }

    /// Default character size in hundredths of a point (via `hundredth_mm_to_size`), if specified and valid.
    pub(crate) fn default_size_half_pt(self) -> Option<u32> {
        self.default_size.and_then(|sz| crate::hundredth_mm_to_size(u32::from(sz)))
    }
}

/// Read the `LayoutBox` stream: each `"fh"` block corresponds in order to a `KIND_TEXT` record of `Frame`.
/// Returns an empty list on an unrecognized header; stops cleanly on truncation without panicking.
pub(crate) fn read_layout_boxes(data: &[u8]) -> Vec<LayoutBoxProps> {
    if data.get(..8) != Some(&[0x00, 0x01, 0x00, 0x04, 0x00, 0x01, 0x00, 0x01]) {
        return Vec::new();
    }
    let u16_be = |slice: &[u8], at: usize| -> Option<u16> {
        let bytes = slice.get(at..at + 2)?;
        Some(u16::from_be_bytes([bytes[0], bytes[1]]))
    };
    let u32_be = |slice: &[u8], at: usize| -> Option<u32> {
        let bytes = slice.get(at..at + 4)?;
        Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    let mut out = Vec::new();
    let mut pos = 8usize;
    while pos < data.len() {
        if data.get(pos..pos + 2) == Some(b"fh") {
            let Some(len_bytes) = data.get(pos + 2..pos + 6) else { break };
            let blen = u32::from_be_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]]) as usize;
            let Some(end) = pos.checked_add(6).and_then(|s| s.checked_add(blen)).filter(|&e| e <= data.len()) else { break };
            let sub = &data[pos + 6..end];
            let mut props = LayoutBoxProps::default();
            let mut sp = 0usize;
            while sp + 4 <= sub.len() {
                let Some(tag) = u16_be(sub, sp) else { break };
                let Some(rlen) = u16_be(sub, sp + 2).map(usize::from) else { break };
                let Some(next) = sp.checked_add(4).and_then(|s| s.checked_add(rlen)).filter(|&n| n <= sub.len()) else { break };
                let val = &sub[sp + 4..next];
                match tag {
                    0x6006 => {
                        if let Some(&mask) = val.first()
                            && mask & !0x3c == 0
                        {
                            let mut at = 1usize;
                            for (bit, slot) in [
                                (2u8, &mut props.inset_top),
                                (3, &mut props.inset_bottom),
                                (4, &mut props.inset_left),
                                (5, &mut props.inset_right),
                            ] {
                                if mask & (1 << bit) != 0 {
                                    if let Some(v) = u16_be(val, at) {
                                        *slot = v;
                                    }
                                    at += 2;
                                }
                            }
                        }
                    }
                    0x6005 => {
                        if let Some(&v) = val.get(16) {
                            props.valign = v;
                        }
                    }
                    0x6004 => {
                        if let Some(sz) = u16_be(val, 5)
                            && (35..=35_278).contains(&sz)
                        {
                            props.default_size = Some(sz);
                        }
                    }
                    0x6009 => {
                        props.line_gap = crate::parse_line_gap(val);
                    }
                    0xffff => break,
                    _ => {}
                }
                sp = next;
            }
            out.push(props);
            pos = end;
        } else {
            let Some(tag) = u16_be(data, pos) else { break };
            let Some(rlen) = u16_be(data, pos + 2).map(usize::from) else { break };
            let Some(next) = pos.checked_add(4).and_then(|s| s.checked_add(rlen)).filter(|&n| n <= data.len()) else { break };
            // K0290 (`K0290-fdm-vector-bezier-fill-clip.md` R4b, copy `k05`):
            // `0x0403` `[len=8, fill_enabled: u32 BE, colorref: u32 BE]` sets the preceding `"fh"` box's background fill.
            if tag == 0x0403
                && rlen == 8
                && let (Some(en), Some(col), Some(last)) = (u32_be(data, pos + 4), u32_be(data, pos + 8), out.last_mut())
            {
                last.fill_color = (en == 1).then_some(col);
            }
            pos = next;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibis_ooxml::cfb::{self, Item};

    fn info(entries: &[(u32, u32, u32, u32)]) -> Vec<u8> {
        let mut data = vec![0u8; 16];
        data[..4].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        for &(index, reference, width, height) in entries {
            let mut row = vec![0u8; 46];
            row[8..12].copy_from_slice(&index.to_le_bytes());
            row[42..46].copy_from_slice(&4u32.to_le_bytes());
            data.extend(row);
            data.extend([b'A', 0, 0, 0]);
            let mut tail = [0u8; 80];
            tail[..4].copy_from_slice(&reference.to_le_bytes());
            tail[4..8].copy_from_slice(&width.to_le_bytes());
            tail[8..12].copy_from_slice(&height.to_le_bytes());
            data.extend(tail);
        }
        data
    }
    fn frame(entries: &[(u16, u16, u16)]) -> Vec<u8> {
        let mut data = vec![0u8; 16];
        data[14..16].copy_from_slice(&(entries.len() as u16).to_be_bytes());
        for &(id, width, height) in entries {
            let mut row = [0u8; 60];
            row[6..8].copy_from_slice(&id.to_be_bytes());
            row[36..38].copy_from_slice(&width.to_be_bytes());
            row[40..42].copy_from_slice(&height.to_be_bytes());
            data.extend(row);
        }
        data
    }
    #[test]
    fn links_by_id_including_zero_and_exposes_ambiguity_and_mismatch() {
        let links = parse(
            &info(&[(7, 0, 100, 200), (3, 5, 4, 6), (4, 8, 1, 2)]),
            &frame(&[(5, 4, 5), (0, 100, 200), (5, 4, 6)]),
        )
        .unwrap();
        assert_eq!(links[0].matches.len(), 1);
        assert_eq!(links[0].matches[0].row, 1);
        assert_eq!(links[0].matches[0].width, 100);
        assert_eq!(links[1].matches.len(), 2);
        assert_ne!(u32::from(links[1].matches[0].height), links[1].height);
        assert!(links[2].matches.is_empty());
    }
    #[test]
    fn rejects_truncated_excessive_and_unknown_data_without_partial_results() {
        let valid_info = info(&[(1, 0, 1, 2)]);
        let valid_frame = frame(&[(0, 1, 2)]);
        for n in 0..valid_info.len() {
            assert!(parse(&valid_info[..n], &valid_frame).is_err());
        }
        for n in 0..valid_frame.len() {
            assert!(parse(&valid_info, &valid_frame[..n]).is_err());
        }
        let mut tail = valid_info.clone();
        tail.push(0);
        assert!(parse(&tail, &valid_frame).is_err());
        let mut count = valid_info.clone();
        count[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(parse(&count, &valid_frame).is_err());
    }
    #[test]
    fn cfb_and_compressed_document_report_stream_presence() {
        let inner = cfb::write(&[
            Item::stream("DocumentText", crate::decode::fixture(&[0x7532])),
            Item::storage("EmbedItems"),
            Item::stream("EmbedItems/EmbeddingInfo", info(&[(7, 0, 100, 200)])),
            Item::storage("EmbedItems/Embedding 7"),
            Item::stream(
                "EmbedItems/Embedding 7/\u{3}EmbeddedPress",
                b"not necessarily a valid WMF".to_vec(),
            ),
            Item::stream("Frame", frame(&[(0, 100, 200)])),
        ]);
        let links = inspect_frame_links(&inner).unwrap();
        assert_eq!(links.len(), 1);
        assert!(links[0].embedded_press_present);
        let compressed = cfb::write(&[Item::stream(
            "JSCompDocument",
            crate::compressed::fixture(&inner),
        )]);
        assert_eq!(inspect_frame_links(&compressed).unwrap(), links);
    }

    #[test]
    fn missing_streams_and_excessive_ambiguous_links_are_not_silently_accepted() {
        let body = crate::decode::fixture(&[0x7532]);
        let no_metadata = cfb::write(&[Item::stream("DocumentText", body.clone())]);
        assert!(inspect_frame_links(&no_metadata).unwrap().is_empty());
        let one_stream = cfb::write(&[
            Item::stream("DocumentText", body),
            Item::stream("Frame", frame(&[(0, 1, 2)])),
        ]);
        assert!(inspect_frame_links(&one_stream).is_err());
        let many_infos = vec![(1, 0, 1, 2); 129];
        let many_frames = vec![(0, 1, 2); 128];
        assert!(parse(&info(&many_infos), &frame(&many_frames)).is_err());
    }

    /// A `HyperLinkFrame` stream: the head, then a group's piece with its rows and a piece for each frame with its rules (top, left, bottom, right).
    fn looks_stream(group: u32, rows: &[(&[u32], u32)], frames: &[(u32, [(u8, u32); 4])]) -> Vec<u8> {
        let mut data = vec![0, 1, 0, 4, 0, 1, 0, 1];
        let mut piece = |kind: u8, body: Vec<u8>| {
            data.extend([8, kind]);
            data.extend((body.len() as u16).to_be_bytes());
            data.extend(body);
        };
        let mut body = group.to_be_bytes().to_vec();
        body.resize(70, 0);
        body.extend((rows.len() as u16).to_be_bytes());
        for (numbers, height) in rows {
            body.extend((numbers.len() as u16).to_be_bytes());
            numbers.iter().for_each(|n| body.extend(n.to_be_bytes()));
            body.extend(height.to_be_bytes());
            body.extend(2u32.to_be_bytes());
        }
        body.extend(1u32.to_be_bytes());
        piece(0x08, group.to_be_bytes().iter().copied().chain([0; 8]).collect());
        piece(0x0d, body);
        for (number, sides) in frames {
            let mut body = number.to_be_bytes().to_vec();
            body.resize(14, 0);
            for (kind, width) in sides.iter().chain(&[(0, 0)]) {
                body.push(*kind);
                body.extend(width.to_be_bytes());
                body.extend(if *kind == RULE_DOTTED { [0, 0xff, 0xff, 0, 0] } else { [0; 5] });
            }
            body.extend([0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0]);
            piece(0x0e, body);
        }
        data.extend([0xff, 0xff, 0, 0]);
        data
    }

    /// K0290 N6: `HyperLinkFrame` gives the rules of the sides of each frame and the rows of a group; a stream cut short gives nothing.
    #[test]
    fn k0290_n6_the_rules_and_rows_are_read() {
        let stream = looks_stream(0, &[(&[1, 2], 658), (&[3], 1564)], &[(1, [(1, 4), (0, 0), (1, 4), (1, 12)]), (2, [(1, 4), (1, 4), (3, 4), (1, 4)])]);
        let looks = read_frame_looks(&stream);
        assert_eq!(looks.rows[&0], vec![(vec![1, 2], 658), (vec![3], 1564)]);
        let rule = |kind, width| Rule { kind, width, rgb: [0; 3] };
        assert_eq!(looks.sides[&1], [rule(1, 4), rule(0, 0), rule(1, 4), rule(1, 12)]);
        assert_eq!(looks.sides[&2][2], rule(3, 4));
        let dotted = read_frame_looks(&looks_stream(0, &[], &[(5, [(7, 4), (0, 0), (0, 0), (0, 0)])]));
        assert_eq!(dotted.sides[&5][0], Rule { kind: 7, width: 4, rgb: [0, 0xff, 0xff] }, "the moj forms' cyan");
        assert_eq!((rule(3, 4).thickness(), rule(1, 12).thickness(), rule(0, 4).thickness()), (12, 12, 0));
        assert_eq!(read_frame_looks(&stream[..stream.len() - 7]), FrameLooks::default());
    }

    /// K0290 N1 / N3: a row grows by its top rule when its height is the frames' (akita shiteiishi_shinseisyo's first rows: 0.169 mm, a double rule
    /// 0.508 mm), not when its frames are taller than it (fukushima 458040: a row of 1.34 mm with frames of 7.57 mm); a frame starts at the lowest
    /// bottom of those that end where it starts, and the group's height has the bottom rule.
    #[test]
    fn k0290_n1_the_rows_grow_by_their_rules() {
        let single = Rule { kind: 1, width: 4, rgb: [0; 3] };
        let double = Rule { kind: 3, width: 4, rgb: [0; 3] };
        let mut group = FrameGroup { number: 0, x: 0, y: 0, width: 15939, height: 2222, children: vec![(1, 0, 0, 3691, 2222), (2, 3691, 0, 12248, 658), (3, 3691, 658, 12248, 1564)], sides: BTreeMap::new(), rows: vec![(vec![1, 2], 658), (vec![3], 1564)] };
        let (drawn, height) = drawn_rows(&group);
        assert_eq!((drawn[&3], height), ((658 * 360, 2222 * 360), 2222 * 360), "no rules, no growth");
        group.sides = BTreeMap::from([(1, [single; 4]), (2, [single, single, double, single]), (3, [double, single, single, single])]);
        let (drawn, height) = drawn_rows(&group);
        let (t, t3) = (4 * RULE_UNIT_EMU, 12 * RULE_UNIT_EMU);
        assert_eq!(drawn[&2], (0, 658 * 360 + t));
        assert_eq!(drawn[&3], (658 * 360 + t, 2222 * 360 + t + t3));
        assert_eq!(drawn[&1], (0, 2222 * 360 + t + t3), "frame 1 ends with the lowest of the frames ending there");
        assert_eq!(height, 2222 * 360 + t + t3 + t);
        // A row lower than its frames does not grow.
        let group = FrameGroup { number: 0, x: 0, y: 0, width: 2000, height: 1820, children: vec![(1, 0, 0, 1000, 757), (2, 0, 757, 1000, 1063)], sides: BTreeMap::from([(1, [single, single, Rule::default(), single]), (2, [Rule::default(), single, single, single])]), rows: vec![(vec![1], 134), (vec![2], 1063)] };
        let (drawn, height) = drawn_rows(&group);
        assert_eq!((drawn[&2], height), ((757 * 360, 1820 * 360), 1820 * 360 + t));
    }

    /// Build a synthetic `LayoutBox` stream with the 8-byte header and one `"fh"` block per TLV list.
    fn layout_box_stream(blocks: &[&[(u16, &[u8])]]) -> Vec<u8> {
        let mut out = vec![0x00, 0x01, 0x00, 0x04, 0x00, 0x01, 0x00, 0x01];
        for tlvs in blocks {
            out.extend([0x02, 0x01, 0x00, 0x08, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
            let mut sub = Vec::new();
            for &(tag, val) in *tlvs {
                sub.extend(tag.to_be_bytes());
                sub.extend((val.len() as u16).to_be_bytes());
                sub.extend_from_slice(val);
            }
            sub.extend([0xff, 0xff, 0x00, 0x00]);
            out.extend(b"fh");
            out.extend((sub.len() as u32).to_be_bytes());
            out.extend(sub);
            out.extend([0x04, 0x01, 0x00, 0x04, 0, 0, 0, 0]);
            out.extend([0x04, 0x03, 0x00, 0x04, 0, 0, 0, 0]);
        }
        out
    }

    /// K0290 B-3 L1: `LayoutBox` stream parses `0x6006` insets, `0x6005[16]` vertical anchor,
    /// `0x6004[5..7]` default size, skips unknown tags, and handles malformed/truncated inputs safely.
    #[test]
    fn k0290_b3_l1_layout_box_parse() {
        let mut rec6005_top = vec![0u8; 20];
        rec6005_top[16] = 0;
        let mut rec6005_mid = vec![0u8; 20];
        rec6005_mid[16] = 1;
        let mut rec6005_bot = vec![0u8; 20];
        rec6005_bot[16] = 2;
        let mut rec6005_unk = vec![0u8; 20];
        rec6005_unk[16] = 9;
        let rec6004_370 = [0x03, 0x01, 0xff, 0x00, 0x00, 0x01, 0x72, 0x00];
        let rec6004_oob = [0x03, 0x01, 0xff, 0x00, 0x00, 0x00, 0x0a, 0x00];
        let rec6006_all = [0x3c, 0x00, 0x7f, 0x00, 0x7f, 0x00, 0xfe, 0x00, 0xfe];
        let rec6006_lr = [0x30, 0x00, 0x56, 0x00, 0x56];
        let stream = layout_box_stream(&[
            &[(0x6006, &rec6006_all), (0x6004, &rec6004_370), (0x6005, &rec6005_mid)],
            &[(0x6099, &[1, 2, 3, 4]), (0x6006, &rec6006_lr), (0x6004, &rec6004_oob), (0x6005, &rec6005_bot)],
            &[(0x6004, &rec6004_370), (0x6005, &rec6005_unk)],
            &[(0x6005, &rec6005_top)],
        ]);
        let boxes = read_layout_boxes(&stream);
        assert_eq!(boxes.len(), 4);
        assert_eq!(boxes[0], LayoutBoxProps { inset_top: 127, inset_bottom: 127, inset_left: 254, inset_right: 254, valign: 1, default_size: Some(370), line_gap: None, fill_color: None });
        assert_eq!(boxes[0].vertical_anchor(), ibis_doc_model::VerticalAnchor::Middle);
        assert_eq!(boxes[0].default_size_half_pt(), Some(1049));
        assert_eq!(boxes[1], LayoutBoxProps { inset_top: 0, inset_bottom: 0, inset_left: 86, inset_right: 86, valign: 2, default_size: None, line_gap: None, fill_color: None });
        assert_eq!(boxes[1].vertical_anchor(), ibis_doc_model::VerticalAnchor::Bottom);
        assert_eq!(boxes[2], LayoutBoxProps { inset_top: 0, inset_bottom: 0, inset_left: 0, inset_right: 0, valign: 9, default_size: Some(370), line_gap: None, fill_color: None });
        assert_eq!(boxes[2].vertical_anchor(), ibis_doc_model::VerticalAnchor::Top);
        assert_eq!(boxes[3].vertical_anchor(), ibis_doc_model::VerticalAnchor::Top);
        // Empty, bad header, and truncated inputs must not panic.
        assert!(read_layout_boxes(&[]).is_empty());
        assert!(read_layout_boxes(&[0xff; 16]).is_empty());
        let truncated = &stream[..stream.len() - 17];
        let partial = read_layout_boxes(truncated);
        assert!(partial.len() <= 4);
    }

    #[test]
    fn k0290_r30c1_t1_figure_frames_and_compat() {
        let make_row = |num: u32, kind: u16, anc: u16, x: i16, y: i16, w: u16, h: u16| -> [u8; 60] {
            let mut r = [0u8; 60];
            r[4..8].copy_from_slice(&num.to_be_bytes());
            r[8..10].copy_from_slice(&kind.to_be_bytes());
            r[16..18].copy_from_slice(&anc.to_be_bytes());
            r[28..30].copy_from_slice(&x.to_be_bytes());
            r[32..34].copy_from_slice(&y.to_be_bytes());
            r[36..38].copy_from_slice(&w.to_be_bytes());
            r[40..42].copy_from_slice(&h.to_be_bytes());
            r
        };
        let pack = |rows: &[[u8; 60]]| -> Vec<u8> {
            let mut out = vec![0u8; 16];
            out[14..16].copy_from_slice(&(rows.len() as u16).to_be_bytes());
            for r in rows {
                out.extend_from_slice(r);
            }
            out
        };

        // 1 text frame + 2 figure frames (including width==0 vertical line & height==0 horizontal line) + 1 other kind.
        let bytes = pack(&[
            make_row(1, KIND_TEXT, ANCHOR_PAPER, 100, 200, 500, 300),
            make_row(10, KIND_FIGURE, ANCHOR_PARAGRAPH, -120, 417, 4200, 0),
            make_row(11, KIND_FIGURE, ANCHOR_PARAGRAPH, 50, 100, 0, 1000),
            make_row(12, 9, ANCHOR_PAPER, 0, 0, 100, 100),
        ]);
        let table = read_frame_table(&bytes);
        assert!(!table.broken);
        assert_eq!(table.text_frames.len(), 1);
        assert_eq!(table.other_kinds, 3); // k03 compatibility preserved
        assert_eq!(table.figure_frames.len(), 2);
        assert_eq!(table.figure_frames[0], FigureFrame { number: 10, figure_index: 0, x: -120, y: 417, width: 4200, height: 0, paper: false, paragraph: true });
        assert_eq!(table.figure_frames[1], FigureFrame { number: 11, figure_index: 1, x: 50, y: 100, width: 0, height: 1000, paper: false, paragraph: true });

        // Broken text frame (width == 0) must clear figure_frames too (k06 compatibility).
        let broken_bytes = pack(&[
            make_row(10, KIND_FIGURE, ANCHOR_PARAGRAPH, 0, 0, 100, 100),
            make_row(1, KIND_TEXT, ANCHOR_PAPER, 0, 0, 0, 100),
        ]);
        let broken = read_frame_table(&broken_bytes);
        assert!(broken.broken);
        assert!(broken.text_frames.is_empty());
        assert!(broken.figure_frames.is_empty());
    }

    #[test]
    fn k0290_r30c2_t1_layout_box_0x0403_fill() {
        let mut lb = vec![0x00, 0x01, 0x00, 0x04, 0x00, 0x01, 0x00, 0x01];
        // Box 0: empty "fh" block followed by 0x0403 fill_enabled=1, color=WHITE (0x00ffffff).
        lb.extend_from_slice(b"fh");
        lb.extend_from_slice(&0u32.to_be_bytes());
        lb.extend_from_slice(&0x0403u16.to_be_bytes());
        lb.extend_from_slice(&8u16.to_be_bytes());
        lb.extend_from_slice(&1u32.to_be_bytes());
        lb.extend_from_slice(&0x00ff_ffffu32.to_be_bytes());
        // Box 1: empty "fh" block followed by 0x0403 fill_enabled=0, color=0x00ff00ff -> must remain None.
        lb.extend_from_slice(b"fh");
        lb.extend_from_slice(&0u32.to_be_bytes());
        lb.extend_from_slice(&0x0403u16.to_be_bytes());
        lb.extend_from_slice(&8u16.to_be_bytes());
        lb.extend_from_slice(&0u32.to_be_bytes());
        lb.extend_from_slice(&0x00ff_00ffu32.to_be_bytes());
        let boxes = read_layout_boxes(&lb);
        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes[0].fill_color, Some(0x00ff_ffff));
        assert_eq!(boxes[1].fill_color, None);
    }
}
