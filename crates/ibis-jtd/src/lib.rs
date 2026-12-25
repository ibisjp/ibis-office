// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/80#issuecomment-6868471583)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Conservative, read-only JTD text import. No OpenJTD code is used.
//!
//! Format observations: OpenJTD RFC 0003 and 0009 at cfb44c9ac53126e00808c49709fb4dade8a4daae,
//! https://github.com/OpenJTD/rjtd/tree/cfb44c9ac53126e00808c49709fb4dade8a4daae/openjtd-spec/rfc
//! Table candidates also use local RFC 0009 observations at 28927abb6b103dc70453f6443a7da961acfccb92.
//! Rule data follows the independent observations documented in docs/jtd-format-notes.md.
//! These are incomplete research notes, not a complete specification.
use ibis_formats::{Error, Kind};
mod decode;
mod figure;
mod font;
mod compressed;
mod embedded;
mod frame;
mod page_style;
mod thumbnail;
mod unit_mark;
pub use embedded::{EmbeddedMetafile, EmbeddedMetafileInspection, inspect_embedded_metafiles};
pub use frame::{FrameCandidate, FrameLink, inspect_frame_links};
pub use thumbnail::{ThumbnailCandidate, decode_thumbnail_bmp, inspect_thumbnail};
pub use decode::{DecodedText, Diagnostic, Piece, Record, RecordKind, StyleSpan};
pub use font::FontRecord;
use ibis_doc_model::{
    Block, BorderStyle, CellDirection, FlowBorder, FlowCell, FlowRow, FlowRowLine, FlowRun,
    FlowRunKind, FlowRunStyle, FlowTable, Presentation, Rgb, RowHeight, RubyAlign,
};

const MAX_FILE: usize = 64 * 1024 * 1024;
const MAX_STREAM: usize = 32 * 1024 * 1024;
/// Where Ichitaro puts the baseline of a line, in thousandths of the size of its text below the line's top (K0290): 0.88 em. A measured constant
/// (2026-12-19 user decision, board d-k0290-baseline-088; docs/rule/measuredConstantsRule.md): Ichitaro 2026's PDFs of 28 copies of a corpus
/// document, ＭＳ 明朝 and ＭＳ ゴシック at 8 to 24 pt and 40 to 120 lines a page, all within 0.08 pt. It does not follow from the typefaces' files
/// (their ascent is 0.859 em). Only Ichitaro's documents are laid out so (`FlowDocument::exact_line_baseline_em`); Word's are not.
const LINE_BASELINE_EM: u32 = 880;
/// EMU in 1/100 mm, the unit Ichitaro keeps lengths in (sizes, margins, line feeds).
pub(crate) const HUNDREDTH_MM: i64 = 360;
/// The messages the shell turns into the language of the app (`jtd.error.*` in its i18n tables; a message that is not a key is shown as it is).
pub const NO_BODY: &str = "jtd.error.no-body";
pub const NOT_CONTAINER: &str = "jtd.error.not-container";
const NO_VISIBLE_CONTENT: &str = "表示できる一太郎本文を読み取れませんでした。画像・図形・埋め込みは現在未対応です";

/// A text preview, or unplaced image candidates when the decoded body has no visible content.
pub enum Preview {
    Document(Presentation),
    UnplacedImages(EmbeddedMetafileInspection),
}

/// Preserve ordinary import errors; only the specifically recognized empty-body
/// case can fall back to an explicitly unplaced image inspection.
pub fn read_preview(data: &[u8]) -> Result<Preview, Error> {
    match read(data) {
        Ok(document) => {
            // A truly empty text stream is accepted by the regular reader.
            // Only choose the gallery if it also contains known image candidates.
            let empty = document.flow.as_ref().is_some_and(|flow| flow.body.iter().all(|block| {
                matches!(block, Block::Paragraph(paragraph) if paragraph.runs.is_empty())
            }));
            if empty {
                if let Ok(candidates) = inspect_embedded_metafiles(data) {
                    if !candidates.metafiles.is_empty() { return Ok(Preview::UnplacedImages(candidates)); }
                }
            }
            Ok(Preview::Document(document))
        }
        Err(error) if error.to_string() == NO_VISIBLE_CONTENT => {
            let candidates = inspect_embedded_metafiles(data)?;
            if candidates.metafiles.is_empty() { Err(error) }
            else { Ok(Preview::UnplacedImages(candidates)) }
        }
        Err(error) => Err(error),
    }
}

/// Supported Ichitaro document or template extension (case-insensitive).
pub fn is_extension(extension: &str) -> bool {
    ibis_doc_model::document_types::is_ichitaro(extension)
}

/// Never label a DOCX conversion as a native Ichitaro format, even if this
/// importer does not currently offer that compressed variant in the picker.
pub fn is_native_extension(extension: &str) -> bool {
    is_extension(extension) || extension.eq_ignore_ascii_case("jtdc")
}

fn import_run(kind: FlowRunKind, style: FlowRunStyle) -> FlowRun {
    // Drawn style alone is transient: resolving paragraph styles or saving
    // DOCX uses direct RunFormat. Preserve every attribute decoded here.
    let format = ibis_doc_model::RunFormat {
        font: style.font.clone(),
        east_asian_font: style.east_asian_font.clone(),
        size: Some(style.size),
        bold: Some(style.bold),
        italic: Some(style.italic),
        underline: Some(style.underline),
        underline_style: Some(style.underline_style),
        color: Some(style.color),
        highlight: Some(style.highlight),
        spacing: Some(style.spacing),
        scale: Some(style.scale),
        ..Default::default()
    };
    FlowRun {
        format,
        ..FlowRun::new(kind, style)
    }
}

/// Identify a supported JTD by its container and named document stream.
pub fn is_jtd(data: &[u8]) -> bool {
    checked_stream(data).is_ok_and(|s| s.starts_with(b"SsmgV.01"))
        || (data.len() <= MAX_FILE && !has_root_text(data) && sheet_streams(data).iter().flatten().any(|s| s.starts_with(b"SsmgV.01")))
        || (data.len() <= MAX_FILE && ibis_ooxml::cfb::stream_path(data, "JSCompDocument").is_ok_and(|s| compressed::is_wrapper(&s)))
}

/// Whether the container has a `DocumentText` stream of its own (the body of the document; the sheets have theirs under `ObjectSheets`).
fn has_root_text(data: &[u8]) -> bool {
    ibis_ooxml::cfb::directory(data).is_ok_and(|entries| entries.iter().any(|entry| !entry.is_storage && entry.path == "DocumentText"))
}

/// The paths of the `DocumentText` streams of the document sheets (`ObjectSheets/DocSheet/DOCS_nnnn/DocumentText`), in the order of their names (the
/// order the sheets have in the document: DOCS_0000, DOCS_0001 ...).
fn sheet_stream_paths(data: &[u8]) -> Vec<String> {
    let Ok(entries) = ibis_ooxml::cfb::directory(data) else { return Vec::new() };
    let mut paths: Vec<String> = entries
        .iter()
        .filter(|entry| !entry.is_storage)
        .filter_map(|entry| {
            let path = entry.path.as_str();
            let sheet = path.strip_prefix("ObjectSheets/DocSheet/")?.strip_suffix("/DocumentText")?;
            (sheet.starts_with("DOCS_") && !sheet.contains('/')).then(|| path.to_string())
        })
        .collect();
    paths.sort();
    paths
}

/// The `DocumentText` streams of the document sheets in their order; `None` for one that cannot be read or is over the limit.
fn sheet_streams(data: &[u8]) -> Vec<Option<Vec<u8>>> {
    sheet_stream_paths(data)
        .iter()
        .map(|path| ibis_ooxml::cfb::stream_path(data, path).ok().filter(|stream| stream.len() <= MAX_STREAM))
        .collect()
}

/// The sheets that decode, in order, and how many did not (a sheet that cannot be read is left out and counted, #80: the rest of the document is read).
fn decoded_sheets(data: &[u8]) -> (Vec<DecodedText>, usize) {
    let (sheets, skipped) = decoded_sheets_at(data);
    (sheets.into_iter().map(|(_, decoded)| decoded).collect(), skipped)
}

/// `decoded_sheets` with the path of each sheet's `DocumentText`.
fn decoded_sheets_at(data: &[u8]) -> (Vec<(String, DecodedText)>, usize) {
    let mut sheets = Vec::new();
    let mut skipped = 0;
    for (path, stream) in sheet_stream_paths(data).into_iter().zip(sheet_streams(data)) {
        match stream.as_deref().map(decode::decode) {
            Some(Ok(decoded)) => sheets.push((path, decoded)),
            _ => skipped += 1,
        }
    }
    (sheets, skipped)
}

/// K0290 Z2: the storage of the sheet Ichitaro opens the document at (`ObjectSheets/DocSheet/DOCS_nnnn`), or `None` for the document's own text.
///
/// `ObjectSheets/SheetInfo`: a count n (u32), a u32, then n - 1 entries of 16 bytes for the sheets in their tab order, the u16 at 14 of each being
/// the sheet's number in `ObjectSheets/DocSheet/DocItemInfo`; after them, at 12 of the next 16 bytes, which of the document's own text (0) and the
/// tab entries (1 for the first) is in front. `DocItemInfo`: a count (u32), then per sheet a u32, the length of its name in characters (u32), the name
/// (UTF-16), the number of its `DOCS_nnnn` (u32) and 26 bytes. In all 31 public documents with sheets the text of Ichitaro 2026's PDF (it writes the
/// sheet in front only) is the text read so: 12 of them a sheet (police 2-1: the fourth DOCS, the first tab; sin-kei: DOCS_0001, the third tab;
/// sin-torisage, saitama 11761 and 11768 ...), 19 the document's own text. sin-torisage's own text and its view styles are those of an older sheet
/// (45 characters a line and no size, while the sheet in front has 41 at 11.1 pt, as Ichitaro's 文書スタイル shows them).
fn front_sheet(data: &[u8]) -> Option<String> {
    let info = ibis_ooxml::cfb::stream_path(data, "ObjectSheets/SheetInfo").ok()?;
    let u32_at = |bytes: &[u8], at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let count = u32_at(&info, 0).filter(|n| (2..=1000).contains(n))?;
    let front = u32_at(&info, 8 + 16 * (count - 1) + 12).filter(|front| (1..count).contains(front))?;
    let slot = 8 + 16 * (front - 1) + 14;
    let item = usize::from(u16::from_le_bytes(info.get(slot..slot + 2)?.try_into().unwrap()));
    let items = ibis_ooxml::cfb::stream_path(data, "ObjectSheets/DocSheet/DocItemInfo").ok()?;
    let mut at = 4;
    for index in 0..u32_at(&items, 0)? {
        let name = u32_at(&items, at + 4)?;
        at += 8 + 2 * name;
        let number = u32_at(&items, at)?;
        if index == item {
            return Some(format!("ObjectSheets/DocSheet/DOCS_{number:04}"));
        }
        at += 4 + 26;
    }
    None
}

/// The texts of the layout boxes (`LayoutBoxText`: a container of the same form as `DocumentText`, in which each box is a numbered stream with a text of its
/// own, #80), in the order of the boxes, and how many cannot be read (those are left out). `None` when the document has none. Boxes with the same text
/// are each returned (`read` adds a box with no place once); a stream over the limit is not read.
fn layout_box_texts(data: &[u8]) -> Option<(Vec<(u32, DecodedText)>, usize)> {
    let stream = ibis_ooxml::cfb::stream_path(data, "LayoutBoxText").ok()?;
    if stream.len() > MAX_STREAM {
        return Some((Vec::new(), 1));
    }
    let mut texts: Vec<(u32, DecodedText)> = Vec::new();
    let mut unreadable = 0;
    let mut indexes = decode::stream_indexes(&stream);
    indexes.sort_unstable();
    for index in indexes {
        match decode::decode_root(&stream, index) {
            Ok(text) => texts.push((index, text)),
            // A stream that is not a text (the container may hold other streams).
            Err(_) => unreadable += 1,
        }
    }
    Some((texts, unreadable))
}

/// Read the `Frame` stream once, returning an empty table on absence or size limit.
fn frame_table(data: &[u8]) -> frame::FrameTable {
    let Ok(stream) = ibis_ooxml::cfb::stream_path(data, "Frame") else {
        return frame::FrameTable::default();
    };
    if stream.len() > MAX_STREAM {
        return frame::FrameTable { broken: true, ..frame::FrameTable::default() };
    }
    let table = frame::read_frame_table(&stream);
    if table.broken {
        log::warn!("JTD: the frames could not be read");
    }
    table
}

/// The frames of text of the document (the `Frame` stream) that have a place on the paper, and whether the stream is damaged. A stream that is not there is no frame.
fn frame_boxes(data: &[u8]) -> (Vec<frame::TextFrame>, bool) {
    let table = frame_table(data);
    (table.text_frames, table.broken)
}

/// The groups of frames anchored to a paragraph (K0290, `frame::FrameTable::groups`), with the rules and rows `HyperLinkFrame` gives them; none when
/// the stream is not there or is damaged.
fn frame_groups(data: &[u8]) -> Vec<frame::FrameGroup> {
    let Ok(stream) = ibis_ooxml::cfb::stream_path(data, "Frame") else { return Vec::new() };
    if stream.len() > MAX_STREAM {
        return Vec::new();
    }
    let mut groups = frame::read_frame_table(&stream).groups;
    let looks = ibis_ooxml::cfb::stream_path(data, "HyperLinkFrame").ok().filter(|s| s.len() <= MAX_STREAM).map(|s| frame::read_frame_looks(&s)).unwrap_or_default();
    for group in &mut groups {
        group.sides = group.children.iter().filter_map(|c| looks.sides.get(&c.0).map(|s| (c.0, *s))).collect();
        group.rows = looks.rows.get(&group.number).cloned().unwrap_or_default();
    }
    groups
}

/// Box layout properties from the `LayoutBox` stream mapped to each `KIND_TEXT` frame number (K0290 B-3).
/// Returns an empty map when the stream is absent, damaged, or exceeds `MAX_STREAM`.
fn layout_box_props(data: &[u8], frames: &[frame::TextFrame]) -> std::collections::BTreeMap<u32, frame::LayoutBoxProps> {
    let Ok(stream) = ibis_ooxml::cfb::stream_path(data, "LayoutBox") else {
        return std::collections::BTreeMap::new();
    };
    if stream.len() > MAX_STREAM {
        return std::collections::BTreeMap::new();
    }
    frames.iter().map(|f| f.number).zip(frame::read_layout_boxes(&stream)).collect()
}

/// Shared context for converting `LayoutBoxText` streams into rich `TextBody` shapes (K0290 B-3).
struct BoxContext<'a> {
    defaults: &'a FlowRunStyle,
    fonts: &'a [FontRecord],
    template: &'a ibis_doc_model::FlowParagraph,
    grow_mode: ibis_doc_model::ExactLineGrowMode,
    lines_grow: bool,
    pitch: Option<i64>,
    doc_size_mm100: Option<u32>,
    vertical: bool,
    box_props: &'a std::collections::BTreeMap<u32, frame::LayoutBoxProps>,
}

/// Convert a character size in 1/100 mm to hundredths of a point (nearest rounding:
/// `(mm100 * 7200 + 1270) / 2540`, `K0290-size-rounding.md` R1) when within Ichitaro's valid range
/// (`35..=35_278`, ~1 pt..1000 pt); shared by `0x1006`, `run_style`, and `LayoutBox` `0x6004`.
pub(crate) fn hundredth_mm_to_size(mm100: u32) -> Option<u32> {
    (35..=35_278).contains(&mm100).then(|| ((u64::from(mm100) * 7200 + 1270) / 2540) as u32)
}

/// Assign the next paragraph id, attach any pending floating anchors, and push `paragraph` onto `body`.
fn commit_body_paragraph(
    body: &mut Vec<Block>,
    mut paragraph: ibis_doc_model::FlowParagraph,
    original_available: &mut bool,
    next_id: &mut u32,
    anchored: &mut Vec<FlowRun>,
) -> Result<(), Error> {
    paragraph.id = if std::mem::replace(original_available, false) {
        1
    } else {
        *next_id
    };
    *next_id = next_id
        .checked_add(1)
        .ok_or_else(|| Error::new("段落が多すぎます"))?;
    paragraph.runs.extend(anchored.drain(..));
    body.push(Block::Paragraph(paragraph));
    Ok(())
}

/// Push runs of one text line (splitting tabs) into `paragraph` (shared by body and `LayoutBoxText`).
fn push_line_runs(paragraph: &mut ibis_doc_model::FlowParagraph, line: &str, style: &FlowRunStyle) {
    for (index, part) in line.split('\t').enumerate() {
        if index > 0 {
            paragraph.runs.push(import_run(FlowRunKind::Tab, style.clone()));
        }
        if !part.is_empty() {
            paragraph.runs.push(import_run(FlowRunKind::Text(part.to_string()), style.clone()));
        }
    }
}

/// Build a ruby run from a `Segment::Ruby` (shared by body, table cells, and `LayoutBoxText`).
fn ruby_run(base: String, reading: String, style: FlowRunStyle, ruby_size: u32) -> FlowRun {
    import_run(
        FlowRunKind::Ruby {
            base,
            text: reading,
            size: ruby_size,
            raise: style.size * 9 / 10,
            align: RubyAlign::Center,
            font: None,
        },
        style,
    )
}

/// K0290 (`K0290-para-0002-columns.md` R1): encode a paragraph's `0x10` subrecord `0x0002`
/// character-count override into the unused `mark.snap_to_grid`/`mark.spacing` fields without
/// modifying `ibis-doc-model`.
fn apply_para_col_override(paragraph: &mut ibis_doc_model::FlowParagraph, half_cells: Option<u16>, text_width: i64) {
    if let Some(hc) = half_cells.filter(|hc| *hc > 0) {
        let base_emu = i64::from(paragraph.mark.size) * 127;
        let row_pitch = text_width * 2 / i64::from(hc);
        paragraph.mark.snap_to_grid = false;
        paragraph.mark.spacing = row_pitch - base_emu;
    }
}

/// K0290 (`K0290-rec30-cell-align.md` R1, `K0290-compat15-wrap-and-0x30.md` R3,
/// `K0290-prop12-shading-and-outline.md` R2): push a `Segment::CellStart` (and `Segment::CellShading`
/// when `left < right` and the `0x30` start position has `prop 12` shading) for a `0x30` or recovered
/// `0x8030` cell record.
fn push_cell_start(
    out: &mut Vec<Segment>,
    document: &DecodedText,
    record_start: usize,
    left: u16,
    right: u16,
    align: u16,
) {
    let cell_align = match align {
        0 => Some(ibis_doc_model::FlowAlign::Left),
        1 => Some(ibis_doc_model::FlowAlign::Center),
        2 => Some(ibis_doc_model::FlowAlign::Right),
        3 => Some(ibis_doc_model::FlowAlign::Distribute),
        _ => None,
    };
    out.push(Segment::CellStart(left, right, cell_align));
    if left < right
        && let Some(shading) = document.style(record_start).and_then(style_shading_rgb)
    {
        out.push(Segment::CellShading(shading));
    }
}

/// K0290 (`K0290-para-0002-columns.md` R2): coordinate denominator for a `0x8f` table row.
fn table_grid_denom(total: u16, half_cells: Option<u16>) -> u16 {
    half_cells
        .filter(|hc| *hc > 0)
        .map_or(total, |hc| (2 * u32::from(hc)).min(u32::from(u16::MAX)) as u16)
}

/// Append a `FlowTable` row block to `blocks`, merging with the previous table when grids/borders match
/// (shared by body and `LayoutBoxText`).
fn push_table_block(
    blocks: &mut Vec<Block>,
    table: FlowTable,
    can_merge: bool,
    table_key: Option<(u16, u16)>,
    last_table_key: Option<(u16, u16)>,
) {
    let mut combined = false;
    if can_merge
        && let Some(Block::Table(previous)) = blocks.last_mut()
    {
        let same_key = table_key == last_table_key;
        if same_key && previous.columns == table.columns && previous.borders == table.borders {
            previous.rows.extend(table.rows.clone());
            combined = true;
        } else if table_key.is_some()
            && same_key
            && previous.borders == table.borders
        {
            combined = merge_table_grids(previous, &table);
        }
    }
    if !combined {
        blocks.push(Block::Table(table));
    }
}

/// The text of a box, as plain paragraphs (the text of the cells of a table too, in order).
// limit-ok: walks a tree of XML parts that `check_nesting` limited
fn plain_text(segments: &[Segment], out: &mut String) {
    for segment in segments {
        match segment {
            Segment::Text(text) | Segment::StyledText(text, _) => out.push_str(&text.replace('\r', "\n")),
            Segment::Ruby { base, .. } => out.push_str(base),
            Segment::FootnoteRef { mark, .. } => out.push_str(mark),
            Segment::Table { cells, .. } => {
                for (_, _, _, cell) in cells {
                    plain_text(cell, out);
                    out.push('\n');
                }
            }
            _ => {}
        }
    }
}

/// K0290 (`K0290-footnote-stream.md` R2, copies `fn01..fn03`): push a body footnote reference
/// (`FlowRunKind::NoteRef`) and its half-size top-aligned superscript mark run when `note_id`
/// resolves to a parsed footnote; otherwise fall back to plain text so nothing is lost.
fn push_footnote_ref_runs(
    paragraph: &mut ibis_doc_model::FlowParagraph,
    note_id: u16,
    mark: &str,
    style: &FlowRunStyle,
    defaults: &FlowRunStyle,
    footnote_ids: &std::collections::BTreeSet<u32>,
    has_referenced_footnote: &mut bool,
) {
    let ooxml_id = u32::from(note_id) + 1;
    if footnote_ids.contains(&ooxml_id) {
        *has_referenced_footnote = true;
        paragraph.runs.push(import_run(
            FlowRunKind::NoteRef {
                endnote: false,
                id: ooxml_id,
            },
            defaults.clone(),
        ));
        if !mark.is_empty() {
            let mut mark_style = style.clone();
            let full = mark_style.size;
            let half = (full / 2).max(100);
            mark_style.size = half;
            // Top-align the half-size mark with the parent glyph using `LINE_BASELINE_EM` (no new constants).
            mark_style.raise = ((i64::from(full.saturating_sub(half)) * i64::from(LINE_BASELINE_EM) + 25_000) / 50_000) as i32;
            push_line_runs(paragraph, mark, &mark_style);
        }
    } else {
        push_line_runs(paragraph, mark, style);
    }
}

/// K0290 (`K0290-footnote-stream.md` R1, copies `fn01..fn03`): decode Ichitaro's `Footnote` stream
/// (`SsmgV.01` + `TextV.01`). Entries start at `REC 0x00 [0, 0x0f, 0, 0xd87, 0x30, note_id]`
/// (`note_id == 0xffff` is the trailing `"Note"` sentinel) and end at `CTL 0x0d`. Each real entry
/// becomes `Note { id: note_id + 1, custom_mark: true }` on the document's line grid pitch.
fn parse_footnotes(
    data: &[u8],
    view_path: &str,
    defaults: &FlowRunStyle,
    fonts: &[FontRecord],
    template: &ibis_doc_model::FlowParagraph,
    next_id: &mut u32,
) -> Vec<ibis_doc_model::Note> {
    use decode::RecordKind;
    let footnote_path = view_path.replace("DocumentViewStyles", "Footnote");
    let Ok(raw) = ibis_ooxml::cfb::stream_path(data, &footnote_path)
        .or_else(|_| ibis_ooxml::cfb::stream_path(data, "Footnote"))
    else {
        return Vec::new();
    };
    let Ok(decoded) = decode::decode(&raw) else {
        return Vec::new();
    };
    let mut notes: Vec<ibis_doc_model::Note> = Vec::new();
    let mut seen_ids: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    let mut current: Option<(u16, Vec<Segment>)> = None;
    let flush = |current: &mut Option<(u16, Vec<Segment>)>,
                 notes: &mut Vec<ibis_doc_model::Note>,
                 seen_ids: &mut std::collections::BTreeSet<u32>,
                 next_id: &mut u32| {
        let Some((note_id, segs)) = current.take() else { return };
        if segs.is_empty() {
            return;
        }
        let ooxml_id = u32::from(note_id) + 1;
        if !seen_ids.insert(ooxml_id) {
            return;
        }
        let mut p = template.clone();
        p.id = *next_id;
        *next_id += 1;
        p.runs.clear();
        p.align = ibis_doc_model::FlowAlign::Left;
        p.direct.align = Some(ibis_doc_model::FlowAlign::Left);
        p.snap_to_grid = false;
        p.direct.snap = Some(false);
        (p.left, p.right, p.first_line) = (0, 0, 0);
        (p.left_chars, p.right_chars, p.first_line_chars) = (None, None, None);
        (p.direct.left, p.direct.right, p.direct.first_line) = (None, None, None);
        (p.direct.left_chars, p.direct.right_chars, p.direct.first_line_chars) = (None, None, None);
        let direct = p.direct.clone();
        direct.apply_to(&mut p);
        for seg in segs {
            if matches!(seg, Segment::Text(_) | Segment::StyledText(..)) {
                let (text, style) = seg.into_text(defaults);
                push_line_runs(&mut p, &text, &style);
            }
        }
        if !p.runs.is_empty() {
            notes.push(ibis_doc_model::Note {
                id: ooxml_id,
                blocks: vec![Block::Paragraph(p)],
                custom_mark: true,
            });
        }
    };
    for record in &decoded.records {
        match &record.kind {
            RecordKind::Record { class: 0, payload }
                if let Some(id) = footnote_entry_id(&decoded.units[payload.clone()]) =>
            {
                flush(&mut current, &mut notes, &mut seen_ids, next_id);
                current = (id != u16::MAX).then_some((id, Vec::new()));
            }
            RecordKind::Control(13) => {
                flush(&mut current, &mut notes, &mut seen_ids, next_id);
            }
            RecordKind::Text => {
                if let Some((_, segs)) = &mut current {
                    let _ = append_text(&decoded, record.units.clone(), defaults, fonts, segs);
                }
            }
            RecordKind::Inline {
                selector: [0, 1 | 3],
                text,
            } => {
                if let Some((_, segs)) = &mut current {
                    let _ = append_field_text(&decoded, text.clone(), defaults, fonts, segs);
                }
            }
            RecordKind::Control(9) => {
                if let Some((_, segs)) = &mut current {
                    segs.push(Segment::Text("\t".into()));
                }
            }
            _ => {}
        }
    }
    flush(&mut current, &mut notes, &mut seen_ids, next_id);
    notes
}

/// Whether every run in `runs` is a floating shape anchor (including an empty slice):
/// floating anchors must not count as visible content when applying `0x10` paragraph formats,
/// empty-line font sizes, or table-row splits (`K0290-fdm-vector-basic.md` R3).
fn has_only_floating_shapes(runs: &[FlowRun]) -> bool {
    runs.iter()
        .all(|r| matches!(r.kind, FlowRunKind::Shape(ref s) if s.floating.is_some()))
}

/// Align the `style.size` of floating shape runs to `size` so an anchor placed before
/// smaller-font text or inside a small-font table cell never inflates the line height.
fn align_floating_shape_sizes(runs: &mut [FlowRun], size: u32) {
    for run in runs {
        if matches!(run.kind, FlowRunKind::Shape(ref s) if s.floating.is_some()) {
            run.style.size = size;
        }
    }
}

/// Build one `FlowTable` row from a `Segment::Table` (shared by body and `LayoutBoxText`, K0290 B-3).
#[allow(clippy::too_many_arguments)]
fn build_table_segment(
    cells: Vec<SourceCell>,
    total: u16,
    half_cells: Option<u16>,
    rules: Option<RuleLayout>,
    row_alignment: Option<ibis_doc_model::FlowAlign>,
    paragraph: &ibis_doc_model::FlowParagraph,
    defaults: &FlowRunStyle,
    width: i64,
    pitch: Option<i64>,
    grow_mode: ibis_doc_model::ExactLineGrowMode,
    clamp_to_grid: bool,
    vertical: bool,
    open_cell_indents: &mut std::collections::BTreeMap<(u16, u16), (i64, i64)>,
    footnote_ids: &std::collections::BTreeSet<u32>,
    has_referenced_footnote: &mut bool,
    next_id: &mut u32,
) -> FlowTable {
    let denom = table_grid_denom(total, half_cells);
    let denom_i64 = i64::from(denom);
    let source_cols: Vec<(u16, u16)> = cells.iter().map(|c| (c.0, c.1)).collect();
    let (boundaries, cells) = table_grid(cells, rules.as_ref(), total);
    let edge_x = |b: u16| (i64::from(b) * width / denom_i64).min(width);
    let line = FlowBorder {
        width: rule_base_width(defaults.size),
        color: Rgb::BLACK,
        style: BorderStyle::Single,
        space: 0,
        art: None,
        auto: false,
        theme: None,
    };
    let borders = [Some(None); 6];
    let mut table = FlowTable {
        id: *next_id,
        borders,
        columns: boundaries
            .windows(2)
            .map(|p| edge_x(p[1]) - edge_x(p[0]))
            .collect(),
        fit_to_page: true,
        ..FlowTable::default()
    };
    *next_id += 1;
    let mut row = FlowRow {
        id: *next_id,
        ..FlowRow::default()
    };
    let mut clamped = false;
    let mut bottom_anchor = false;
    if let Some(rules) = &rules {
        if let Some(pitch) = pitch {
            // K0290 R2: a row is one line, the line feed after it its height (the space after its paragraph, `ParaFormat::after`, being
            // what that is more than the feed of its lines).
            let raw = match paragraph.line {
                ibis_doc_model::LineHeight::Exact(feed) => feed + paragraph.space_after,
                _ => pitch,
            };
            // K0290 (`K0290-gridmultiple-table-rows.md` R1 / `K0290-prop130-a2-table-rows.md` R1):
            // in `GridMultiple` and `Proportional130`, a `0x8f` row with `c10` subrecord `0xa2 = [1, 1]`
            // and a positive fixed-mm `0x20` feed (`!exact_line_grows`) clamps up to the row's minimum pitch
            // (`pitch` in `GridMultiple`; `max(pitch, cell_max_size * 13 / 10)` in `Proportional130`, copy `c02`)
            // and marks its cells `CellAnchor::Bottom` (copies `t06..t22`, `c02`).
            let is_a2_fixed = matches!(
                grow_mode,
                ibis_doc_model::ExactLineGrowMode::GridMultiple
                    | ibis_doc_model::ExactLineGrowMode::Proportional130
            ) && clamp_to_grid
                && !paragraph.exact_line_grows
                && matches!(paragraph.line, ibis_doc_model::LineHeight::Exact(_))
                && raw > 0;
            bottom_anchor = is_a2_fixed;
            let min_height = if is_a2_fixed && grow_mode == ibis_doc_model::ExactLineGrowMode::Proportional130 {
                let max_size = cells
                    .iter()
                    .flat_map(|(_, _, _, _, _, contents)| contents.iter())
                    .fold(paragraph.mark.size, |acc, seg| match seg {
                        Segment::StyledText(t, s) if !t.is_empty() => acc.max(s.size),
                        Segment::Text(t) if !t.is_empty() => acc.max(defaults.size),
                        Segment::Ruby { style, .. } => acc.max(style.size),
                        _ => acc,
                    });
                pitch.max(i64::from(max_size) * 127 * 13 / 10)
            } else {
                pitch
            };
            let height = if is_a2_fixed && raw < min_height {
                clamped = true;
                min_height
            } else {
                raw
            };
            row.height = RowHeight::Exact(height);
        }
        row.lines = rule_row_lines(rules, denom, line, &cells, &boundaries);
        // Line segments are relative to one display row and
        // cannot yet be split across pages without clipping.
        row.cant_split = !row.lines.is_empty();
    }
    *next_id += 1;
    let mut next_open: std::collections::BTreeMap<(u16, u16), (i64, i64)> = std::collections::BTreeMap::new();
    for cell in cells {
        let outer = filler_edges(&cell, &boundaries);
        let (left, right, start, stop, cell_align, contents) = cell;
        // The row is one source paragraph: its cells take the records met before it.
        let mut cell_para = paragraph.clone();
        cell_para.id = *next_id;
        *next_id += 1;
        cell_para.runs.clear();
        // K0290 (`K0290-table-row-indent-ignore.md` R1, copy e03): Ichitaro ignores `0x26`
        // paragraph indents on `0x8f` ruled table rows (59/59 lines 0.00 pt unchanged in e03).
        if rules.is_some() {
            cell_para.left = 0;
            cell_para.right = 0;
            cell_para.first_line = 0;
            cell_para.left_chars = None;
            cell_para.right_chars = None;
            cell_para.first_line_chars = None;
            cell_para.direct.left = None;
            cell_para.direct.right = None;
            cell_para.direct.first_line = None;
            cell_para.direct.left_chars = None;
            cell_para.direct.right_chars = None;
            cell_para.direct.first_line_chars = None;
        }
        // K0290 (`K0290-0x20-grid-and-grow.md` R2): `cell_para` inherits `exact_line_grows`
        // directly from `paragraph` (`mark_grid_lines`), unified for body and ruled rows.
        // (The row's line is its height: K0290 R2 / `K0290-gridmultiple-table-rows.md` R1.)
        if let (Some(_), RowHeight::Exact(height)) = (&rules, row.height)
            && (cell_para.space_after != 0 || clamped)
            && matches!(cell_para.line, ibis_doc_model::LineHeight::Exact(_))
        {
            cell_para.line = ibis_doc_model::LineHeight::Exact(height);
            cell_para.space_after = 0;
        }
        // A ruled display row starts a new source paragraph. Its
        // alignment must not inherit a preceding paragraph's
        // right/centre alignment. Preserve a value explicitly
        // present in this row's own header.
        if vertical && rules.is_some() {
            let align = row_alignment.unwrap_or(ibis_doc_model::FlowAlign::Justify);
            cell_para.align = align;
            cell_para.direct.align = Some(align);
        }
        // K0290 (`K0290-rec30-cell-align.md` R2): an explicit REC 0x30 alignment (`v3` in 0..=3)
        // overrides the row's `0x24` / vertical default; `v3 = 255` (`None`) inherits it (copies `r01..r12`).
        if let Some(align) = cell_align {
            cell_para.align = align;
            cell_para.direct.align = Some(align);
        }
        // A JTD ruled display row is one source line. On a vertical
        // page its fixed row height becomes the column width. If
        // the paragraph keeps Word's automatic line height, the
        // font's ascent can put the glyph across the row border.
        // Match the paragraph's baseline to the source row, but
        // preserve an explicitly decoded line spacing.
        if vertical
            && rules.is_some()
            && !matches!(cell_para.line, ibis_doc_model::LineHeight::Exact(_))
        {
            if let RowHeight::Exact(pitch) = row.height {
                if pitch > 0 {
                    let spacing = ibis_doc_model::LineHeight::Exact(pitch);
                    cell_para.line = spacing;
                    cell_para.direct.line = Some(spacing);
                }
            }
        }
        let mut first_indent: Option<CellIndent> = None;
        let mut cell_shading: Option<Rgb> = None;
        for item in contents {
            match item {
                item @ (Segment::Text(_) | Segment::StyledText(..)) => {
                    let (text, style) = item.into_text(defaults);
                    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                    let mut pending = String::new();
                    for ch in normalized.chars() {
                        if matches!(ch, '\n' | '\t') {
                            if !pending.is_empty() {
                                cell_para.runs.push(import_run(
                                    FlowRunKind::Text(std::mem::take(&mut pending)),
                                    style.clone(),
                                ));
                            }
                            let kind = if ch == '\n' {
                                FlowRunKind::LineBreak
                            } else {
                                FlowRunKind::Tab
                            };
                            cell_para.runs.push(import_run(kind, style.clone()));
                        } else {
                            pending.push(ch);
                        }
                    }
                    if !pending.is_empty() {
                        cell_para.runs.push(import_run(
                            FlowRunKind::Text(pending),
                            style.clone(),
                        ));
                    }
                }
                Segment::Ruby {
                    base,
                    reading,
                    style,
                    ruby_size,
                } => cell_para.runs.push(ruby_run(base, reading, *style, ruby_size)),
                Segment::PageBreak => cell_para
                    .runs
                    .push(import_run(FlowRunKind::PageBreak, defaults.clone())),
                Segment::CellIndent(indent) => {
                    first_indent.get_or_insert(indent);
                }
                Segment::CellShading(rgb) => {
                    cell_shading.get_or_insert(rgb);
                }
                Segment::FootnoteRef { id, mark, style } => {
                    push_footnote_ref_runs(
                        &mut cell_para,
                        id,
                        &mark,
                        &style,
                        defaults,
                        footnote_ids,
                        has_referenced_footnote,
                    );
                }
                _ => {}
            }
        }
        // K0290 (`K0290-table-wrap-and-fw-digit-space.md` R1-3): a trailing `0x0a` at the end of a `0x30`
        // cell (or immediately before a trailing `PageBreak`, 14,271/14,271 cells across 133 corpus docs)
        // is Ichitaro's paragraph terminator mark, not an extra blank line.
        let ended_with_line_break = if matches!(cell_para.runs.last().map(|r| &r.kind), Some(FlowRunKind::LineBreak)) {
            cell_para.runs.pop();
            true
        } else if cell_para.runs.len() >= 2
            && matches!(cell_para.runs[cell_para.runs.len() - 1].kind, FlowRunKind::PageBreak)
            && matches!(cell_para.runs[cell_para.runs.len() - 2].kind, FlowRunKind::LineBreak)
        {
            cell_para.runs.remove(cell_para.runs.len() - 2);
            true
        } else {
            false
        };
        let own_borders = rules.as_ref().map_or([None; 4], |rules| {
            rule_cell_borders(rules, left, right, outer, line)
        });
        // K0290 (`K0290-inline-0x406-cell-indent.md` R2, copies `j01`/`r01..r03`): apply inline
        // `REC 0x00 0x406` indents (first-wins per logical paragraph, multi-row continuation per
        // `(left, right)` column until `<0a>` or bottom border `own_borders[2]`), after clearing
        // ignored `0x26` indents above.
        if rules.is_some() && source_cols.contains(&(left, right)) {
            let (applied, active_cont) = if let Some(&(la, ra)) = open_cell_indents.get(&(left, right)) {
                (Some((la, 0, ra)), Some((la, ra)))
            } else if let Some(indent) = first_indent {
                let cont = (indent.left_after != 0 || indent.right_after != 0)
                    .then_some((indent.left_after, indent.right_after));
                (
                    Some((indent.left_after, indent.left_first - indent.left_after, indent.right_after)),
                    cont,
                )
            } else {
                (None, None)
            };
            if let Some((l, fl, r)) = applied {
                cell_para.left = l;
                cell_para.first_line = fl;
                cell_para.right = r;
                cell_para.direct.left = (l != 0).then_some(l);
                cell_para.direct.first_line = (fl != 0).then_some(fl);
                cell_para.direct.right = (r != 0).then_some(r);
            }
            if !ended_with_line_break
                && !matches!(own_borders[2], Some(Some(_)))
                && let Some(cont) = active_cont
            {
                next_open.insert((left, right), cont);
            }
        }
        row.cells.push(FlowCell {
            id: *next_id,
            span: (stop - start) as u32,
            anchor: if bottom_anchor {
                ibis_doc_model::CellAnchor::Bottom
            } else {
                ibis_doc_model::CellAnchor::Top
            },
            margins: [
                0,
                (edge_x(boundaries[stop]) - edge_x(right)).max(0),
                0,
                (edge_x(left) - edge_x(boundaries[start])).max(0),
            ],
            own_borders,
            shading: cell_shading,
            blocks: vec![Block::Paragraph(cell_para)],
            ..FlowCell::default()
        });
        *next_id += 1;
    }
    *open_cell_indents = next_open;
    table.rows.push(row);
    table.resolve_borders();
    table
}

/// The floating box of a frame of text (#80 K07, K0290 `K0290-paragraph-anchor-frame.md` R2):
/// paper-anchored frames (`frame.paper`) use `("page", "page")`; standalone paragraph-anchored frames
/// (`frame.paragraph`) use `("margin", "paragraph")` with horizontal right-margin clamp (`a01`–`a03`).
/// `None` when the text is empty.
fn frame_shape(
    frame: &frame::TextFrame,
    decoded: &DecodedText,
    ctx: &BoxContext<'_>,
    text_width: i64,
    next_id: &mut u32,
    next_shape: &mut u64,
    order: u32,
    box_figures: Option<&mut std::collections::BTreeMap<u32, Vec<figure::VectorShape>>>,
) -> Option<ibis_doc_model::model::Shape> {
    let width = i64::from(frame.width) * 360;
    let height = i64::from(frame.height) * 360;
    let (x, relative) = if frame.paper {
        (i64::from(frame.x) * 360, ("page", "page"))
    } else {
        ((i64::from(frame.x) * 360).min((text_width - width).max(0)), ("margin", "paragraph"))
    };
    let place = BoxPlace { x, y: i64::from(frame.y) * 360, width, height, relative, wrap: "none" };
    let id = *next_shape;
    *next_shape += 1;
    let body = box_text_body(decoded, frame.number, &place, ctx, next_id, box_figures.map(|m| (m, next_shape)))?;
    let fill = ctx
        .box_props
        .get(&frame.number)
        .and_then(|p| p.fill_color)
        .map(|c| ibis_doc_model::drawing::Fill::Solid(figure::decode_colorref(c)))
        .unwrap_or(ibis_doc_model::drawing::Fill::None);
    Some(box_shape(&place, Some(body), fill, id, order))
}

/// Where a box is: x, y, width and height in EMU, from what (`relative_h`, `relative_v` of a floating anchor), and how the text goes round it.
struct BoxPlace {
    x: i64,
    y: i64,
    width: i64,
    height: i64,
    relative: (&'static str, &'static str),
    wrap: &'static str,
}

/// Build a `TextBody` for a `LayoutBoxText` stream, preserving paragraph/run formatting, `0x8f` tables,
/// and `LayoutBox` insets/valign/default size (`K0290-layoutbox-rich-text.md` R1/R2); `None` when empty.
fn box_text_body(
    decoded: &DecodedText,
    number: u32,
    place: &BoxPlace,
    ctx: &BoxContext<'_>,
    next_id: &mut u32,
    mut box_figures: Option<(&mut std::collections::BTreeMap<u32, Vec<figure::VectorShape>>, &mut u64)>,
) -> Option<ibis_doc_model::text::TextBody> {
    use ibis_doc_model::text;
    let props = ctx.box_props.get(&number).copied().unwrap_or_default();
    let insets = props.insets();
    let mut box_defaults = ctx.defaults.clone();
    if let Some(size) = props.default_size_half_pt() {
        box_defaults.size = size;
    }
    // K0290 (`K0290-line-gap-mode.md` R2): when LayoutBox `0x6009` sets line-gap mode (`b6 == 1 && b0 == 1`),
    // derive an independent box pitch `(box_size_mm100.or(doc_size_mm100) + b1) * 360` EMU for both box paragraphs
    // and box-internal `0x8f` table rows (copies `g06..g08`).
    let box_pitch = line_gap_pitch(props.default_size.map(u32::from).or(ctx.doc_size_mm100), props.line_gap).or(ctx.pitch);
    let raw_segments = extract_decoded(decoded, &box_defaults, ctx.fonts, box_pitch).ok()?;
    let mut plain = String::new();
    plain_text(&raw_segments, &mut plain);
    let plain = plain.trim_matches(|c: char| c == '\n' || c == '\r').to_string();
    let segments = table_candidates(raw_segments);
    let has_table = segments.iter().any(|s| matches!(s, Segment::Table { .. }));
    if plain.is_empty() && !has_table {
        return None;
    }
    let mut box_template = ctx.template.clone();
    box_template.mark = box_defaults.clone();
    if let Some(pitch) = box_pitch.filter(|pitch| *pitch > 0) {
        box_template.direct.line = Some(ibis_doc_model::LineHeight::Exact(pitch));
        box_template.line = ibis_doc_model::LineHeight::Exact(pitch);
    }
    // K0290 B-3 R2: text inside a layout box is unaffected by the page character grid (`char_space`);
    // explicit `prop 18` character spacing on runs still applies (copies l07/l08).
    box_template.snap_to_grid = false;
    box_template.direct.snap = Some(false);
    let inner_width = if ctx.vertical {
        (place.height - insets.top - insets.bottom).max(1)
    } else {
        (place.width - insets.left - insets.right).max(1)
    };
    let fresh = |pending: &mut ibis_doc_model::ParaFormat, pending_feed: &mut LineFeedKind, pending_clamp: &mut bool, pending_hc: &mut Option<u16>| {
        let mut p = box_template.clone();
        p.direct.overlay(&std::mem::take(pending));
        let feed_kind = std::mem::take(pending_feed);
        let clamp = std::mem::take(pending_clamp);
        let half_cells = pending_hc.take();
        let direct = p.direct.clone();
        direct.apply_to(&mut p);
        p.snap_to_grid = false;
        p.direct.snap = Some(false);
        mark_grid_lines(&mut p, ctx.lines_grow, feed_kind);
        (p, feed_kind, clamp, half_cells)
    };
    let mut blocks: Vec<Block> = Vec::new();
    let mut pending = ibis_doc_model::ParaFormat::default();
    let mut pending_feed = LineFeedKind::Standard;
    let mut pending_clamp = false;
    let mut pending_hc: Option<u16> = None;
    let (mut paragraph, mut feed_kind, mut clamp_to_grid, mut para_half_cells) = fresh(&mut pending, &mut pending_feed, &mut pending_clamp, &mut pending_hc);
    let mut last_table_key: Option<(u16, u16)> = None;
    let mut open_cell_indents: std::collections::BTreeMap<(u16, u16), (i64, i64)> = std::collections::BTreeMap::new();
    let empty_footnotes: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    let mut unused_fn_ref = false;
    for segment in segments {
        match segment {
            Segment::ParagraphFormat(format, kind, clamp, half_cells) => {
                if has_only_floating_shapes(&paragraph.runs) {
                    paragraph.direct.overlay(&format);
                    let direct = paragraph.direct.clone();
                    direct.apply_to(&mut paragraph);
                    paragraph.snap_to_grid = false;
                    paragraph.direct.snap = Some(false);
                    if format.line.is_some() {
                        feed_kind = kind;
                    }
                    clamp_to_grid |= clamp;
                    if half_cells.is_some() {
                        para_half_cells = half_cells;
                    }
                    mark_grid_lines(&mut paragraph, ctx.lines_grow, feed_kind);
                } else {
                    pending.overlay(&format);
                    if format.line.is_some() {
                        pending_feed = kind;
                    }
                    pending_clamp |= clamp;
                    if half_cells.is_some() {
                        pending_hc = half_cells;
                    }
                }
            }
            Segment::Table { cells, total, strips, rules, row_alignment } => {
                let mut pending_shapes: Vec<FlowRun> = Vec::new();
                if !paragraph.runs.is_empty() {
                    if has_only_floating_shapes(&paragraph.runs) {
                        pending_shapes = std::mem::take(&mut paragraph.runs);
                    } else {
                        open_cell_indents.clear();
                        paragraph.id = *next_id;
                        *next_id += 1;
                        blocks.push(Block::Paragraph(paragraph));
                        (paragraph, _, clamp_to_grid, para_half_cells) = fresh(&mut pending, &mut pending_feed, &mut pending_clamp, &mut pending_hc);
                    }
                }
                let denom = table_grid_denom(total, para_half_cells);
                let table_key = if strips { Some((total, denom)) } else { None };
                if table_key.is_none() || table_key != last_table_key {
                    open_cell_indents.clear();
                }
                let mut table = build_table_segment(
                    cells,
                    total,
                    para_half_cells,
                    rules,
                    row_alignment,
                    &paragraph,
                    &box_defaults,
                    inner_width,
                    box_pitch,
                    ctx.grow_mode,
                    clamp_to_grid,
                    ctx.vertical,
                    &mut open_cell_indents,
                    &empty_footnotes,
                    &mut unused_fn_ref,
                    next_id,
                );
                if !pending_shapes.is_empty() {
                    if let Some(Block::Paragraph(first_p)) = table
                        .rows
                        .first_mut()
                        .and_then(|r| r.cells.first_mut())
                        .and_then(|c| c.blocks.first_mut())
                    {
                        let anchor_size = first_p.runs.first().map_or(first_p.mark.size, |r| r.style.size);
                        align_floating_shape_sizes(&mut pending_shapes, anchor_size);
                        first_p.runs.splice(0..0, pending_shapes);
                    }
                }
                push_table_block(&mut blocks, table, paragraph.runs.is_empty(), table_key, last_table_key);
                last_table_key = table_key;
                (paragraph, feed_kind, clamp_to_grid, para_half_cells) = fresh(&mut pending, &mut pending_feed, &mut pending_clamp, &mut pending_hc);
            }
            Segment::RowStart(_)
            | Segment::RowAlignment(_)
            | Segment::RowRules(_)
            | Segment::CellStart(_, _, _)
            | Segment::RowEnd => {
                last_table_key = None;
                open_cell_indents.clear();
            }
            item @ (Segment::Text(_) | Segment::StyledText(..)) => {
                let (text, style) = item.into_text(&box_defaults);
                last_table_key = None;
                open_cell_indents.clear();
                let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                let mut lines = normalized.split('\n').peekable();
                while let Some(line) = lines.next() {
                    if !line.is_empty() && has_only_floating_shapes(&paragraph.runs) {
                        align_floating_shape_sizes(&mut paragraph.runs, style.size);
                    }
                    push_line_runs(&mut paragraph, line, &style);
                    if lines.peek().is_some() {
                        if has_only_floating_shapes(&paragraph.runs) && ctx.grow_mode != ibis_doc_model::ExactLineGrowMode::Continuous {
                            paragraph.mark.size = style.size;
                            align_floating_shape_sizes(&mut paragraph.runs, style.size);
                        }
                        paragraph.id = *next_id;
                        *next_id = next_id.saturating_add(1);
                        blocks.push(Block::Paragraph(paragraph));
                        (paragraph, feed_kind, clamp_to_grid, para_half_cells) = fresh(&mut pending, &mut pending_feed, &mut pending_clamp, &mut pending_hc);
                    }
                }
            }
            Segment::PageBreak => {
                last_table_key = None;
                open_cell_indents.clear();
                paragraph.runs.push(import_run(FlowRunKind::PageBreak, box_defaults.clone()));
            }
            Segment::Ruby { base, reading, style, ruby_size } => {
                last_table_key = None;
                open_cell_indents.clear();
                paragraph.runs.push(ruby_run(base, reading, *style, ruby_size));
            }
            Segment::FrameAnchor(anchor_num) => {
                if let Some((figs, next_shape)) = box_figures.as_mut()
                    && let Some(shapes) = figs.remove(&anchor_num)
                {
                    let mut shape_style = box_defaults.clone();
                    shape_style.size = paragraph.runs.first().map_or(paragraph.mark.size, |r| r.style.size);
                    let order_base = paragraph.runs.len() as u32;
                    for shape in figure::into_model_shapes(shapes, next_shape, order_base) {
                        let mut run = import_run(FlowRunKind::Shape(Box::new(shape)), shape_style.clone());
                        run.format = Default::default();
                        paragraph.runs.push(run);
                    }
                }
            }
            Segment::PageStyle(_) | Segment::CellIndent(_) | Segment::CellShading(_) => {}
            Segment::FootnoteRef { mark, style, .. } => {
                push_line_runs(&mut paragraph, &mark, &style);
            }
        }
    }
    paragraph.id = *next_id;
    *next_id += 1;
    blocks.push(Block::Paragraph(paragraph));
    while blocks.len() > 1 && blocks.last().is_some_and(shows_nothing) {
        blocks.pop();
    }
    let mut text_body = text::TextBody::plain(
        &plain,
        text::TextStyle {
            font_size: box_defaults.size.max(100),
            font: box_defaults.font.clone(),
            ..Default::default()
        },
    );
    text_body.insets = insets;
    text_body.anchor = props.vertical_anchor();
    text_body.vertical = ctx.vertical;
    let read_as = text_body.paragraphs.clone();
    text_body.flow = Some(std::sync::Arc::new(text::FlowText { blocks, read_as }));
    Some(text_body)
}

/// A floating box, with the text or none (a box that only takes its place: the group of frames, K0290), filled or not (a rule of a frame, K0290).
fn box_shape(place: &BoxPlace, text_body: Option<ibis_doc_model::text::TextBody>, fill: ibis_doc_model::drawing::Fill, id: u64, order: u32) -> ibis_doc_model::model::Shape {
    use ibis_doc_model::model;
    let (x, y, width, height) = (place.x, place.y, place.width, place.height);
    model::Shape {
        id: model::ShapeId(id),
        frame: ibis_doc_model::EmuRect::new(0, 0, width, height),
        rotation: 0,
        flip_h: false,
        flip_v: false,
        kind: model::ShapeKind::Auto(model::AutoShape {
            geometry: ibis_doc_model::drawing::Geometry::Rect,
            fill,
            stroke: None,
            text: text_body,
            tilt: None,
            shadow: None,
            glow: None,
            inner_shadow: None,
            soft_edge: None,
            reflection: None,
            bevel: None,
            text_box: false,
        }),
        floating: Some(model::FloatingAnchor {
            offset_x: x,
            offset_y: y,
            relative_h: place.relative.0.to_string(),
            relative_v: place.relative.1.to_string(),
            wrap: place.wrap.to_string(),
            wrap_text: None,
            dist_l: 0,
            dist_r: 0,
            // JTD frames are positioned relative to the paper or page margin, never a table cell's interior
            // (`K0290-paragraph-anchor-frame.md` R2: table-row-interstitial anchors live in the next row's first cell).
            layout_in_cell: false,
            relative_height: model::FloatingAnchor::DEFAULT_RELATIVE_HEIGHT + order,
            ..Default::default()
        }),
    }
}

/// The most dots a dotted rule of a frame is drawn as (K0290): a longer one is drawn whole.
const MAX_RULE_DOTS: i64 = 4096;

/// The boxes of a group of frames anchored to a paragraph (K0290): one that takes the group's place, the text going above and below it, the rules of
/// its frames, and one for each frame of it with text, over them. The group's y is from the top of the paragraph. Its x is not used: the group starts
/// at the left of the text area (the public forms with such groups, fukushima 458040 / 458057 and akita shiteiishi_shinseisyo, have their x at -0.86,
/// -0.91 and -3.76 mm and Ichitaro draws their rules from the left margin; copies of 458040 with the group's x made +10 mm and -10 mm draw the same
/// rules, and one with its y 10 mm more draws them 10 mm lower; the anchors of all four are at the start of their lines). The children are from the
/// group's corner, their tops and bottoms as `frame::drawn_rows` grows them with the rules, their text below their top rule.
fn group_shapes(group: &frame::FrameGroup, texts: Vec<(u32, DecodedText)>, ctx: &BoxContext<'_>, next_id: &mut u32, next_shape: &mut u64, order: u32) -> Vec<ibis_doc_model::model::Shape> {
    use ibis_doc_model::drawing::{Color, Fill};
    let (x, y) = (0, i64::from(group.y) * 360);
    let (drawn, height) = frame::drawn_rows(group);
    let mut shapes = vec![box_shape(&BoxPlace { x, y, width: i64::from(group.width) * 360, height, relative: ("margin", "paragraph"), wrap: "topAndBottom" }, None, Fill::None, *next_shape, order)];
    *next_shape += 1;
    let mut push = |shapes: &mut Vec<ibis_doc_model::model::Shape>, place: BoxPlace, body: Option<ibis_doc_model::text::TextBody>, fill: Fill| {
        let order = order + shapes.len() as u32;
        shapes.push(box_shape(&place, body, fill, *next_shape, order));
        *next_shape += 1;
    };
    for &(number, cx, _, width, _) in &group.children {
        let (Some(sides), Some(&(top, bottom))) = (group.sides.get(&number), drawn.get(&number)) else { continue };
        let (left, right) = (x + i64::from(cx) * 360, x + (i64::from(cx) + i64::from(width)) * 360);
        let thick = |side: usize| i64::from(sides[side].thickness()) * frame::RULE_UNIT_EMU;
        for side in 0..4 {
            let rule = sides[side];
            if rule.thickness() == 0 {
                continue;
            }
            // A double rule is its two lines, the gap between them as wide as each.
            let width_emu = i64::from(rule.width) * frame::RULE_UNIT_EMU;
            let lines: &[i64] = if rule.kind == frame::RULE_DOUBLE { &[0, 2] } else { &[0] };
            let fill = Fill::Solid(Color::opaque(ibis_doc_model::drawing::Rgb(u32::from_be_bytes([0, rule.rgb[0], rule.rgb[1], rule.rgb[2]]))));
            for &line in lines {
                // (x, y, width, height) of the whole line.
                let (lx, ly, lw, lh) = if side % 2 == 0 {
                    // Top and bottom: from the frame's top or bottom down, across the frame and half its side rules.
                    let at = if side == 0 { top } else { bottom } + line * width_emu;
                    (left - thick(1) / 2, y + at, right - left + (thick(1) + thick(3)) / 2, width_emu)
                } else {
                    // Left and right: on the frame's edge, its middle there.
                    let edge = if side == 1 { left } else { right } - thick(side) / 2 + line * width_emu;
                    (edge, y + top, width_emu, bottom - top)
                };
                // A dotted rule is dots twice as long as it is wide, as far apart.
                let (length, dot) = (if side % 2 == 0 { lw } else { lh }, 2 * width_emu);
                let pieces: Vec<(i64, i64)> = if rule.kind == frame::RULE_DOTTED && dot > 0 && length / (2 * dot) < MAX_RULE_DOTS {
                    (0..).map(|k| k * 2 * dot).take_while(|from| *from < length).map(|from| (from, dot.min(length - from))).collect()
                } else {
                    vec![(0, length)]
                };
                for (from, size) in pieces {
                    let place = if side % 2 == 0 {
                        BoxPlace { x: lx + from, y: ly, width: size, height: lh, relative: ("margin", "paragraph"), wrap: "none" }
                    } else {
                        BoxPlace { x: lx, y: ly + from, width: lw, height: size, relative: ("margin", "paragraph"), wrap: "none" }
                    };
                    push(&mut shapes, place, None, fill.clone());
                }
            }
        }
    }
    for (number, text) in texts {
        let Some(&(_, cx, cy, width, height)) = group.children.iter().find(|child| child.0 == number) else { continue };
        let rule = group.sides.get(&number).map_or(0, |s| i64::from(s[0].thickness()) * frame::RULE_UNIT_EMU);
        let (top, bottom) = drawn.get(&number).copied().unwrap_or((i64::from(cy) * 360, (i64::from(cy) + i64::from(height)) * 360));
        let place = BoxPlace { x: x + i64::from(cx) * 360, y: y + top + rule, width: i64::from(width) * 360, height: (bottom - top - rule).max(0), relative: ("margin", "paragraph"), wrap: "none" };
        let Some(body) = box_text_body(&text, number, &place, ctx, next_id, None) else { continue };
        push(&mut shapes, place, Some(body), Fill::None);
    }
    shapes
}

/// The frames of text whose text is put in a box (#80 paper-anchored, K0290 `K0290-paragraph-anchor-frame.md`
/// standalone paragraph-anchored): anchored in the text of the document. The others keep their text after the body.
fn placed_frame_numbers(frames: &[frame::TextFrame], anchors: &[u32]) -> Vec<u32> {
    frames.iter().filter(|f| (f.paper || f.paragraph) && anchors.contains(&f.number)).map(|f| f.number).collect()
}

/// Whether a block, the last of the body, shows nothing: an empty paragraph or control breaks only
/// (K0290 `K0290-trailing-whitespace-page.md` R1: spaces `0x20`/`U+3000` and tabs `0x09` are data in Ichitaro 2026
/// and keep their trailing page, copies `w02..w04`; pure empty lines are trimmed, copy `w01b`).
fn shows_nothing(block: &Block) -> bool {
    let Block::Paragraph(paragraph) = block else { return false };
    paragraph.runs.iter().all(|run| {
        let plain = match &run.kind {
            FlowRunKind::Text(text) => text.is_empty(),
            FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_) | FlowRunKind::PageBreak | FlowRunKind::ColumnBreak => true,
            _ => false,
        };
        plain && !run.style.underline && run.style.highlight.is_none() && run.style.shd_pattern.is_none()
    })
}

/// A page of nothing but blank lines at the end of the body is not made (Ichitaro does not count it: the page count it saves is one less, #80): the paragraphs
/// that show nothing are taken off the end while something shows before them.
///
/// K0290 G1: a page break left in the text starts a page (`makes_page`: something follows it other than the text's last mark), so the paragraph that
/// holds it and the one after it, the first of the new page, stay.
///
/// K0290 R3: a table at the end keeps the paragraph a document must have after it, with its own line (akita shiteiisi_rirekisyo: Ichitaro's PDF puts
/// it on a second page after the table that fills the first; it was a line of 1 EMU, off the grid).
fn trim_trailing_blank(body: &mut Vec<Block>) {
    let keep = body.iter().rposition(|block| matches!(block, Block::Paragraph(p) if p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::PageBreak)))).map_or(0, |at| {
        let ends = matches!(&body[at], Block::Paragraph(p) if p.runs.last().is_some_and(|r| matches!(r.kind, FlowRunKind::PageBreak)));
        at + 1 + usize::from(ends)
    });
    let mut last = None;
    while body.len() > 1 && body.len() > keep && body.last().is_some_and(shows_nothing) {
        last = body.pop();
    }
    if let (true, Some(Block::Paragraph(mut paragraph))) = (matches!(body.last(), Some(Block::Table(_))), last) {
        paragraph.runs.clear();
        body.push(Block::Paragraph(paragraph));
    }
    // A page break that ends the text (fukushima hanmani: a 0x0C and the style record of the paragraph after it) has that paragraph, empty, on the
    // page it starts.
    if let Some(Block::Paragraph(paragraph)) = body.last()
        && paragraph.runs.last().is_some_and(|run| matches!(run.kind, FlowRunKind::PageBreak))
    {
        let mut next = paragraph.clone();
        next.runs.clear();
        body.push(Block::Paragraph(next));
    }
}

fn source_document(data: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>, Error> {
    if data.len() > MAX_FILE { return Err(Error::new("一太郎ファイルが大きすぎます")); }
    let entries = ibis_ooxml::cfb::directory(data).map_err(|_| Error::new(NOT_CONTAINER))?;
    if entries.iter().any(|entry| !entry.is_storage && entry.path == "DocumentText") {
        // A malformed or over-limit root stream must not silently fall back
        // to a second, unrelated compressed document in the same container.
        checked_stream(data)?;
        return Ok(std::borrow::Cow::Borrowed(data));
    }
    let Ok(stream) = ibis_ooxml::cfb::stream_path(data, "JSCompDocument") else {
        // No body of its own and no compressed one: a document whose body is in its sheets is read from them.
        if sheet_streams(data).iter().any(Option::is_some) {
            return Ok(std::borrow::Cow::Borrowed(data));
        }
        return Err(Error::new(NO_BODY));
    };
    if stream.len() > MAX_STREAM { return Err(Error::new("圧縮一太郎文書が大きすぎます")); }
    let inner = compressed::decompress(&stream, MAX_FILE)?;
    checked_stream(&inner)?;
    Ok(std::borrow::Cow::Owned(inner))
}

/// Decode the font table without assuming that inline character selectors
/// use the same index namespace.
pub fn inspect_fonts(data: &[u8]) -> Result<Vec<FontRecord>, Error> {
    let data = source_document(data)?;
    checked_stream(&data)?;
    font_table(&data)
}

fn font_table(data: &[u8]) -> Result<Vec<FontRecord>, Error> {
    font_table_at(data, "Font")
}

/// The font table at that path (a sheet has its own: `ObjectSheets/DocSheet/DOCS_nnnn/Font`, whose numbers its view styles and text use).
fn font_table_at(data: &[u8], path: &str) -> Result<Vec<FontRecord>, Error> {
    let bytes = ibis_ooxml::cfb::stream_path(data, path)
        .map_err(|_| Error::new("JTDのフォント表がありません"))?;
    font::parse(&bytes)
}

/// K0290 (`K0290-overlap-cell-and-0x4006-font.md` R2, copy `ib03`): shared parser for the kana/kanji
/// font index in `DocumentViewStyles 0x1006` and `PageLayoutStyle 0x4006` (after the mask byte).
/// Bit 0 = 4-byte size, bit 1 = 2-byte `first`, bit 2 = 2-byte `second` (`second == first || second == 0xfffe`).
pub(crate) fn parse_0x1006_font_index(mask: u8, body: &[u8]) -> Option<u16> {
    if mask & 2 == 0 {
        return None;
    }
    let at = 4 * usize::from(mask & 1 != 0);
    let first = u16::from_be_bytes(body.get(at..at + 2)?.try_into().ok()?);
    if mask & 4 != 0 {
        let second = u16::from_be_bytes(body.get(at + 2..at + 4)?.try_into().ok()?);
        if second != first && second != 0xfffe {
            return None;
        }
    }
    Some(first)
}

/// Apply a resolved `FontRecord` to a `FlowRunStyle` (shared by opening `body_style` and mid-body
/// `Segment::PageStyle` switches; `K0290-overlap-cell-and-0x4006-font.md` R2).
fn apply_font_record(run: &mut FlowRunStyle, font: &FontRecord) {
    let face = font.drawn_face().to_string();
    run.font = Some(face.clone());
    run.east_asian_font = Some(face);
    run.bold = font.weight >= 700;
    run.italic = font.italic;
}

fn default_font<'a>(styles: &[u8], fonts: &'a [FontRecord]) -> Option<&'a FontRecord> {
    let records = view_records(styles)?;
    let mut settings = records.iter().filter(|(tag, _)| *tag == 0x1006);
    let record = settings.next()?.1;
    if settings.next().is_some() {
        return None;
    }
    let first = parse_0x1006_font_index(*record.first()?, record.get(1..)?)?;
    fonts.iter().find(|font| font.index == first)
}

/// K0290 (`K0290-footer-page-number.md` R1): Latin/ASCII font from `DocumentViewStyles 0x1006`
/// slot 3 (bit 3). When absent or `0xfffe`/`0xfffd` (inherit), falls back to slot 1 (`default_font`).
fn default_latin_font<'a>(styles: &[u8], fonts: &'a [FontRecord]) -> Option<&'a FontRecord> {
    let records = view_records(styles)?;
    let mut settings = records.iter().filter(|(tag, _)| *tag == 0x1006);
    let record = settings.next()?.1;
    if settings.next().is_none() {
        let mask = *record.first()?;
        if mask & 8 != 0 {
            let at = 1
                + 4 * usize::from(mask & 1 != 0)
                + 2 * usize::from(mask & 2 != 0)
                + 2 * usize::from(mask & 4 != 0);
            if let Some(bytes) = record.get(at..at + 2) {
                let third = u16::from_be_bytes([bytes[0], bytes[1]]);
                if third != 0xfffe && third != 0xfffd
                    && let Some(font) = fonts.iter().find(|f| f.index == third)
                {
                    return Some(font);
                }
            }
        }
    }
    default_font(styles, fonts)
}

/// K0290 (`K0290-footer-page-number.md` R1): parse `0x3106` (footer / page-number ON/OFF and distance
/// from paper bottom in 1/100 mm; copies `f01`–`f03`).
/// Returns `Some(None)` when explicitly OFF (`byte[2] & 1 == 0`), `Some(Some(dist_mm100))` when ON
/// (`byte[2] & 1 == 1 && byte[3] == 0x01`), or `None` when truncated/unrecognized.
pub(crate) fn parse_footer_3106(value: &[u8]) -> Option<Option<u16>> {
    let &flags = value.get(2)?;
    if flags & 1 == 0 {
        return Some(None);
    }
    if *value.get(3)? != 0x01 {
        return None;
    }
    let dist = u16::from_be_bytes(value.get(4..6)?.try_into().ok()?);
    (dist <= 20_000).then_some(Some(dist))
}

/// K0290 (`K0290-footer-page-number.md` R1): parse explicit footer font size (1/100 mm) from `0x3104`
/// (`byte[2] & 1 == 1` followed by `u32 BE`; copies `f07`). Returns `None` when inherited (`0x40`).
pub(crate) fn parse_footer_size_mm100(value: &[u8]) -> Option<u32> {
    let &mask = value.get(2)?;
    if mask & 1 == 0 {
        return None;
    }
    let size = u32::from_be_bytes(value.get(3..7)?.try_into().ok()?);
    (35..=35_278).contains(&size).then_some(size)
}

fn view_footer_3106(styles: &[u8]) -> Option<u16> {
    let records = view_records(styles)?;
    records
        .iter()
        .filter(|(tag, _)| *tag == 0x3106)
        .filter_map(|(_, value)| parse_footer_3106(value))
        .last()
        .flatten()
}

fn view_footer_size_mm100(styles: &[u8]) -> Option<u32> {
    let records = view_records(styles)?;
    records
        .iter()
        .filter(|(tag, _)| *tag == 0x3104)
        .filter_map(|(_, value)| parse_footer_size_mm100(value))
        .last()
}

fn view_start_page(styles: &[u8]) -> i32 {
    let Some(records) = view_records(styles) else { return 1 };
    for (tag, record) in records {
        if tag == 0x1002
            && let Some(Some((_, Some(start)))) = view_margins_and_start(record)
        {
            return start;
        }
    }
    1
}

/// K0290 (`K0290-footer-page-number.md` R1): read the first `"TextV.01"` slot from the `Header` stream
/// (`view_path`'s sibling `Header` with fallback to root `"Header"`). Copy `f08`: `'?'` (`U+003F`) is
/// the page-number placeholder.
fn header_footer_template(data: &[u8], view_path: &str) -> Option<String> {
    // Ichitaro's footer/page-number header template is a short single-line string (corpus: 5 UTF-16 units `"- ? -"`).
    const MAX_HEADER_TEMPLATE_UNITS: usize = 256;
    let header_path = view_path.replace("DocumentViewStyles", "Header");
    let stream = ibis_ooxml::cfb::stream_path(data, &header_path)
        .or_else(|_| ibis_ooxml::cfb::stream_path(data, "Header"))
        .ok()?;
    if !stream.starts_with(b"SsmgV.01") || stream.get(0x14..0x1c) != Some(b"TextV.01") {
        return None;
    }
    let unit_count = u32::from_be_bytes(stream.get(0x1c..0x20)?.try_into().ok()?) as usize;
    if unit_count == 0 || unit_count > MAX_HEADER_TEMPLATE_UNITS {
        return None;
    }
    let raw = stream.get(0x20..0x20 + 2 * unit_count)?;
    // limit-ok: `unit_count` is bounded above by `MAX_HEADER_TEMPLATE_UNITS` (256 UTF-16 units = 512 bytes)
    let mut units = Vec::with_capacity(unit_count);
    for chunk in raw.chunks_exact(2) {
        let u = u16::from_be_bytes([chunk[0], chunk[1]]);
        if u < 0x20 {
            return None;
        }
        units.push(u);
    }
    let text = String::from_utf16(&units).ok()?;
    (!text.is_empty()).then_some(text)
}

fn build_footer_blocks(
    tmpl: &str,
    size: u32,
    latin_font: Option<&str>,
    ea_font: Option<&str>,
    next_id: &mut u32,
) -> Vec<Block> {
    let style = FlowRunStyle {
        size,
        font: latin_font.map(str::to_string),
        h_ansi_font: latin_font.map(str::to_string),
        east_asian_font: ea_font.map(str::to_string),
        snap_to_grid: false,
        ..FlowRunStyle::default()
    };
    let mut runs = Vec::new();
    let mut literal = String::new();
    for ch in tmpl.chars() {
        if ch == '?' {
            if !literal.is_empty() {
                runs.push(import_run(FlowRunKind::Text(std::mem::take(&mut literal)), style.clone()));
            }
            runs.push(import_run(FlowRunKind::PageNumber, style.clone()));
        } else {
            literal.push(ch);
        }
    }
    if !literal.is_empty() {
        runs.push(import_run(FlowRunKind::Text(literal), style.clone()));
    }
    if runs.is_empty() {
        return Vec::new();
    }
    let id = *next_id;
    *next_id += 1;
    let line = ibis_doc_model::LineHeight::Exact(i64::from(size) * 127);
    let mut p = ibis_doc_model::FlowParagraph {
        id,
        runs,
        align: ibis_doc_model::FlowAlign::Center,
        line,
        snap_to_grid: false,
        exact_line_grows: false,
        mark: style,
        ..ibis_doc_model::FlowParagraph::default()
    };
    p.direct.align = Some(ibis_doc_model::FlowAlign::Center);
    p.direct.line = Some(line);
    p.direct.snap = Some(false);
    vec![Block::Paragraph(p)]
}

fn checked_stream(data: &[u8]) -> Result<Vec<u8>, Error> {
    if data.len() > MAX_FILE {
        return Err(Error::new("JTDファイルが大きすぎます"));
    }
    if data.len() < 512
        || !ibis_ooxml::cfb::is_cfb(data)
        || !matches!(u16::from_le_bytes([data[30], data[31]]), 9 | 12)
        || u16::from_le_bytes([data[32], data[33]]) != 6
    {
        return Err(Error::new("対応するJTDコンテナではありません"));
    }
    let stream = ibis_ooxml::cfb::stream_path(data, "DocumentText")
        .map_err(|_| Error::new(NO_BODY))?;
    if stream.len() > MAX_STREAM {
        return Err(Error::new("JTD本文が大きすぎます"));
    }
    Ok(stream)
}

/// Known content that the preview cannot currently import. Counts report
/// detected container entries, not all possible unsupported JTD constructs.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct OmittedContent {
    pub additional_sheets: usize,
    pub embedded_objects: usize,
    /// How many texts of the layout boxes (`LayoutBoxText`) are there and cannot be read (the ones that can are added to the body).
    pub layout_texts: usize,
    /// Frames of text with a text of their own whose places are not restored (the document does not say it has one page): the text follows the body.
    pub unplaced_frames: usize,
}

pub fn omitted_content(data: &[u8]) -> Result<OmittedContent, Error> {
    let data = source_document(data)?;
    let entries = ibis_ooxml::cfb::directory(&data).map_err(|e| Error::new(e.to_string()))?;
    let mut result = OmittedContent::default();
    // The sheets are read after the body (their text is added to it); a sheet that cannot be read is the one that is left out.
    result.additional_sheets = decoded_sheets(&data).1;
    result.layout_texts = layout_box_texts(&data).map_or(0, |(_, unreadable)| unreadable);
    // The frames of text whose places are not restored (those anchored to a paragraph): the text follows the body (#80 L06).
    {
        let frames = frame_boxes(&data).0;
        let anchors = if has_root_text(&data) && front_sheet(&data).is_none() { checked_stream(&data).ok().and_then(|stream| decode::decode(&stream).ok()).map(|text| decode::frame_anchors(&text)).unwrap_or_default() } else { Vec::new() };
        let placed = placed_frame_numbers(&frames, &anchors);
        // The frames of a group anchored in the text have their places (K0290); a box kept twice with the same text is one (as `read` adds it once).
        let grouped: Vec<u32> = frame_groups(&data).iter().filter(|group| anchors.contains(&group.number)).flat_map(|group| std::iter::once(group.number).chain(group.children.iter().map(|child| child.0))).collect();
        result.unplaced_frames = layout_box_texts(&data).map_or(0, |(texts, _)| {
            let mut seen: Vec<&[u16]> = Vec::new();
            texts.iter().filter(|(index, _)| frames.iter().any(|f| f.number == *index) && !placed.contains(index) && !grouped.contains(index)).filter(|(_, text)| !seen.contains(&text.units.as_slice()) && { seen.push(&text.units); true }).count()
        });
    }
    for entry in entries {
        let path = entry.path.as_str();
        if entry.is_storage {
            let name = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
            if name.starts_with("embedding") || name.starts_with("oleitem") || name == "figuredata" {
                result.embedded_objects += 1;
            }
        }
    }
    Ok(result)
}

/// Import only confirmed text into the existing document model. This is lossy
/// and must never be used as the source of a JTD save.
pub fn read(data: &[u8]) -> Result<Presentation, Error> {
    let data = source_document(data)?;
    let data = data.as_ref();
    // The body is the text of the sheet in front (`front_sheet`, K0290 Z2), else the document's own text; a document that has none takes its first
    // sheet's. The other texts follow it, the document's own first, then the sheets in their order.
    let (mut sheets, _) = decoded_sheets_at(data);
    let front = front_sheet(data).and_then(|storage| sheets.iter().position(|(path, _)| path.strip_suffix("/DocumentText") == Some(storage.as_str())));
    let (decoded, view_path) = if let Some(at) = front {
        // The sheet's view styles and font table (its font numbers are its own: fukushima 458082's sheet names its face 0, a number the
        // document's own table does not have).
        let (path, decoded) = sheets.remove(at);
        if let Some(own) = has_root_text(data).then(|| checked_stream(data).ok().and_then(|stream| decode::decode(&stream).ok())).flatten() {
            sheets.insert(0, (String::new(), own));
        }
        (decoded, path.replace("/DocumentText", "/DocumentViewStyles"))
    } else if has_root_text(data) {
        (decode::decode(&checked_stream(data)?)?, "DocumentViewStyles".to_string())
    } else if sheets.is_empty() {
        return Err(Error::new(NO_BODY));
    } else {
        // K0290 L1: the first sheet's text, with its view styles and font table (fukushima 458070: Ichitaro's PDF starts the text 25 mm from the
        // left and 20 mm from the top, the sheet's 0x1002; the root's says 30 mm all round).
        let (path, decoded) = sheets.remove(0);
        (decoded, path.replace("/DocumentText", "/DocumentViewStyles"))
    };
    let body_is_own_text = front.is_none() && has_root_text(data);
    let object_sheets: Vec<DecodedText> = sheets.into_iter().map(|(_, decoded)| decoded).collect();
    let view_styles = || ibis_ooxml::cfb::stream_path(data, &view_path).or_else(|_| ibis_ooxml::cfb::stream_path(data, "DocumentViewStyles"));
    let mut presentation = ibis_formats::read(&ibis_formats::blank_file(Kind::Document)?)?;
    let flow = std::sync::Arc::make_mut(
        presentation
            .flow
            .as_mut()
            .ok_or_else(|| Error::new("文書モデルを作成できません"))?,
    );
    // Missing view-style fields inherit Ichitaro's defaults, not the
    // unrelated margins/grid of the blank Word template.
    flow.page.top = 30 * 36_000;
    flow.page.bottom = 30 * 36_000;
    flow.page.left = 30 * 36_000;
    flow.page.right = 30 * 36_000;
    let mut page_lines = 40;
    // Page geometry must be installed before table widths are derived.
    if let Ok(styles) = view_styles() {
        apply_view_page(&styles, &mut flow.page);
        if observed_vertical(&styles) {
            flow.page.direction = CellDirection::TbRl;
        }
        page_lines = view_style_lines(&styles).unwrap_or(40);
    }
    // K0290: the page style the body opens with (page_style.rs) sets its pages over the document style. A sheet's text names a style of the
    // sheet's own PageLayoutStyle (K0290 G4: fukushima 458070's sheet opens with style 1, 44 lines, and Ichitaro's PDF has its lines 16.54 pt
    // apart, (297 − 40 mm) / 44). Not read for the document's own text when it has sheets (saitama 11759's): how Ichitaro picks that is not known.
    let body_is_sheet = view_path != "DocumentViewStyles";
    let body_style = (body_is_sheet || (body_is_own_text && object_sheets.is_empty()))
        .then(|| page_style::body_page_style(&decoded))
        .flatten()
        .and_then(|n| {
            page_style::page_style(&ibis_ooxml::cfb::stream_path(data, &view_path.replace("DocumentViewStyles", "PageLayoutStyle")).ok()?, n)
        });
    // K0290 T4: the document style's page, which a page style record of 0 in the text goes back to.
    let (document_page, document_lines) = (flow.page.clone(), page_lines);
    let typography = view_styles().unwrap_or_default();
    let doc_size_mm100 = view_default_size_mm100(&typography);
    let doc_line_gap = view_line_gap(&typography);
    // The page a page style sets (`None`: the document style's): paper, margins, the line grid of its lines and the character grid.
    let styled_page = |style: Option<&page_style::PageStyle>| {
        let mut page = document_page.clone();
        if let Some(style) = style {
            apply_page_style(style, &mut page);
        }
        let lines = style.and_then(|style| style.lines).unwrap_or(document_lines);
        let cross_axis = if page.direction.vertical() { page.size.width - page.left - page.right } else { page.size.height - page.top - page.bottom };
        // K0290 (`K0290-line-gap-mode.md` / `K0290-line-gap-permille.md` R2): when line-gap mode (`b6 == 1`) is active on
        // `0x100b` / `0x400a`, pitch uses `LineGap::Mm100` (`b0 == 1`, copies `g01..g10`) or `LineGap::Permille` (`b0 == 0` / absent,
        // copies `p01..p04`, floor division). Otherwise fall back to Ichitaro's equal division (`cross_axis / lines`, cut down to 1/100 mm).
        let effective_gap = match style.and_then(|s| s.line_gap) {
            Some(gap) => gap,
            None => doc_line_gap,
        };
        let base_size_mm100 = style.and_then(|s| s.size).or(doc_size_mm100);
        page.line_pitch = line_gap_pitch(base_size_mm100, effective_gap)
            .or_else(|| Some(cross_axis / i64::from(lines) / HUNDREDTH_MM * HUNDREDTH_MM));
        page.doc_grid_type = ibis_doc_model::DocGridType::Lines;
        let (defaults, columns_even_base) = view_typography(&typography, &mut page, style, effective_gap.is_some());
        (page, defaults, columns_even_base)
    };
    let page_layout_styles = ibis_ooxml::cfb::stream_path(data, &view_path.replace("DocumentViewStyles", "PageLayoutStyle")).ok();
    // The page style a record of the text names (0: none, the document style's).
    let style_of = |number: u16| (number > 0).then(|| page_layout_styles.as_deref().and_then(|d| page_style::page_style(d, usize::from(number)))).flatten();
    let (first_page, mut defaults, first_cs_size) = styled_page(body_style.as_ref());
    flow.page = first_page;
    // K0290 (`K0290-widow-tab-0x20.md` R3): default tab stop from DocumentViewStyles 0x100b tail
    // (None falls back to FlowLayout's unnamed default rather than keeping the blank Word template's value).
    flow.default_tab_stop = view_default_tab_stop(&typography, &flow.page, body_style.as_ref());
    let fonts = font_table_at(data, &view_path.replace("DocumentViewStyles", "Font")).or_else(|_| font_table(data)).unwrap_or_default();
    let doc_font = default_font(&typography, &fonts);
    let section_font = |style: Option<&page_style::PageStyle>| {
        style
            .and_then(|s| s.font)
            .and_then(|id| fonts.iter().find(|f| f.index == id))
            .or(doc_font)
    };
    if let Some(font) = section_font(body_style.as_ref()) {
        apply_font_record(&mut defaults, font);
    }
    defaults.kern = punct_kern_mode(&typography);
    {
        let styles = std::sync::Arc::make_mut(&mut flow.styles);
        styles.defaults_run.size = Some(defaults.size);
        styles.defaults_run.kern = defaults.kern;
        if defaults.font.is_some() {
            styles.defaults_run.font = defaults.font.clone();
            styles.defaults_run.east_asian_font = defaults.east_asian_font.clone();
            styles.defaults_run.bold = Some(defaults.bold);
            styles.defaults_run.italic = Some(defaults.italic);
        }
    }
    // The text of the layout boxes follows the body and the sheets, as paragraphs of its own, except that of a frame anchored to the paper and anchored in the text: that is
    // a box at the frame's place, in the paragraph of the anchor (so on its page).
    let mut placed_texts: Vec<(u32, frame::TextFrame, DecodedText)> = Vec::new();
    // The groups of frames anchored to a paragraph of the text, with the texts of their frames (K0290).
    let mut placed_groups: Vec<(frame::FrameGroup, Vec<(u32, DecodedText)>)> = Vec::new();
    let mut box_props = std::collections::BTreeMap::new();
    // The layout boxes and vector figures are anchored in the document's own text: with a sheet in front they follow the body.
    let anchors = if body_is_own_text { decode::frame_anchors(&decoded) } else { Vec::new() };
    let parsed_frames = frame_table(data);
    // Vector figures (`KIND_FIGURE = 4`, `Figure` + `FigureData/{main_data,layout_data <n>}/{FDMIndex,FDMVector}`, K0290 Round 30C-1/30C-2).
    let doc_figures = if body_is_own_text && !parsed_frames.broken {
        figure::read_figures(data, &parsed_frames.figure_frames)
    } else {
        figure::DocumentFigures::default()
    };
    let mut placed_figures = doc_figures.main;
    let mut layout_box_figures = doc_figures.layout_boxes;
    let mut unplaced_box_texts: Vec<DecodedText> = Vec::new();
    if let Some((texts, unreadable)) = layout_box_texts(data) {
        if unreadable > 0 {
            log::warn!("JTD: {unreadable} texts of the layout boxes could not be read");
        }
        let frames = parsed_frames.text_frames;
        box_props = layout_box_props(data, &frames);
        let placed_numbers = placed_frame_numbers(&frames, &anchors);
        placed_groups = frame_groups(data).into_iter().filter(|group| anchors.contains(&group.number)).map(|group| (group, Vec::new())).collect();
        // A box with no place follows the body; one whose text is the same as an earlier such box's (some documents keep a box twice, #80) is not
        // added again. The boxes of a group anchored to a paragraph are each drawn at their places, the same text or not (K0290: fukushima 458040
        // draws its form's group and its copy, one on each page).
        let mut unplaced: Vec<Vec<u16>> = Vec::new();
        for (index, text) in texts {
            if placed_groups.iter().any(|(group, _)| group.number == index) {
                // The group's own text: Ichitaro draws the text of its frames.
                continue;
            }
            if let Some((_, group_texts)) = placed_groups.iter_mut().find(|(group, _)| group.children.iter().any(|child| child.0 == index)) {
                group_texts.push((index, text));
                continue;
            }
            let on_paper = |f: &&frame::TextFrame| {
                let (x, y) = (i64::from(f.x) * 360, i64::from(f.y) * 360);
                x + i64::from(f.width) * 360 > 0 && y + i64::from(f.height) * 360 > 0 && x < flow.page.size.width && y < flow.page.size.height
            };
            match frames.iter().find(|f| f.number == index).filter(on_paper).filter(|f| placed_numbers.contains(&f.number)) {
                Some(frame) if !placed_texts.iter().any(|(n, _, _)| *n == index) => placed_texts.push((index, *frame, text)),
                _ if unplaced.contains(&text.units) => {}
                _ => {
                    unplaced.push(text.units.clone());
                    unplaced_box_texts.push(text);
                }
            }
        }
    }
    let vertical = flow.page.direction.vertical();
    let extract_extra = |texts: &[DecodedText]| -> Vec<Vec<Segment>> {
        texts
            .iter()
            .filter_map(|text| extract_decoded(text, &defaults, &fonts, flow.page.line_pitch).ok())
            .map(table_candidates)
            .filter(|more| !more.is_empty())
            .collect()
    };
    let extra_sheets = extract_extra(&object_sheets);
    let extra_boxes = extract_extra(&unplaced_box_texts);
    let has_extra = !extra_sheets.is_empty() || !extra_boxes.is_empty();
    // A body with nothing that shows is no reason to refuse a document whose sheets or boxes have the text.
    // K0290 S1 / R28B / R29C-1: the grid's pitch, run defaults (size + 0x4006 font), and char_space of the section a page style record starts.
    let section_of = |number: u16| {
        let ps = style_of(number);
        let (page, mut style, _) = styled_page(ps.as_ref());
        if let Some(font) = section_font(ps.as_ref()) {
            apply_font_record(&mut style, font);
        }
        style.kern = defaults.kern;
        (page.line_pitch, style, page.char_space)
    };
    let mut segments = match extract_decoded_with(&decoded, &defaults, &fonts, flow.page.line_pitch, flow.page.char_space, Some(&section_of)) {
        Ok(body) => table_candidates(body),
        Err(error) if error.to_string() == NO_VISIBLE_CONTENT && has_extra => Vec::new(),
        Err(error) => return Err(error),
    };
    for more in extra_sheets {
        if !segments.is_empty() {
            // K0290 (`K0290-object-sheets-pagebreak.md` R2): each Ichitaro ObjectSheet starts on
            // a new page rather than flowing onto the previous sheet's last page (copies `s01..s03`).
            segments.push(Segment::PageBreak);
        }
        segments.extend(more);
    }
    for more in extra_boxes {
        // A new paragraph for an unplaced layout box's text.
        segments.push(Segment::Text("\r".into()));
        segments.extend(more);
    }
    let mut template = match flow.body.first() {
        Some(Block::Paragraph(p)) => p.clone(),
        _ => return Err(Error::new("文書の段落を作成できません")),
    };
    template.mark = defaults.clone();
    template.mark.cs_size = first_cs_size;
    template.runs.clear();
    // K0290: Ichitaro puts every line of a paragraph with no line feed of its own one grid line after the one before, however tall its type: its own PDFs of
    // a document with 40 to 120 lines a page (ＭＳ 明朝 9.96 pt, ＭＳ ゴシック 10.8 pt; the lines down to 6.4 pt apart) have the baselines (text height) / lines apart,
    // never two lines. Word instead gives a line on a line grid as many grid lines as its natural height needs (`w:docGrid`), so the line feed of these
    // paragraphs is the grid's pitch exactly. A 0x20 record of a paragraph still sets its own.
    if let Some(pitch) = flow.page.line_pitch.filter(|pitch| *pitch > 0) {
        template.direct.line = Some(ibis_doc_model::LineHeight::Exact(pitch));
    }
    // K0290: no quarter em between a kana or kanji and a letter or digit where the document's 欧文体裁 gives none (`kanji_alphanumeric_room`).
    if !kanji_alphanumeric_room(&typography) {
        template.auto_space_letters = false;
        template.auto_space_digits = false;
        template.direct.auto_space_letters = Some(false);
        template.direct.auto_space_digits = Some(false);
    }
    // K0290 (`K0290-widow-tab-0x20.md` R1): Ichitaro does not apply widow/orphan control
    // (copies w01..w06 of 2- to 4-line paragraphs allow 1+1, 1+2, 2+1, 1+3 and 3+1 splits as they are).
    template.widow_control = false;
    template.direct.widow_control = Some(false);
    // K0290: Ichitaro sets the lines of a paragraph with no alignment of its own to both edges, the last line to the left (its PDF of mhlw y-5: every
    // line of the body but a paragraph's last reaches the right margin; `K0290-oikomi.md` O4). A 0x24 record still sets its own.
    template.align = ibis_doc_model::FlowAlign::Justify;
    template.direct.align = Some(ibis_doc_model::FlowAlign::Justify);
    // K0290 (`K0290-ichitaro-oikomi.md` R1 / `K0290-offgrid-straddle.md` R1): propagate Ichitaro's
    // `0x1007` 和文体裁 hanging (`overflow_punct`) and 追い込み (`compress_punctuation`) independently
    // without model changes (copies `o01..o06`, `r01..r04`).
    // Hanging takes priority over kinsoku 追い込み (`o03 == o04`), while `compress_punctuation` still
    // governs interior punctuation squeeze on off-grid straddling runs (`o05` vs `r04`, `alps_203`).
    let (hang_punct, squeeze_punct) = line_end_punct_flags(&typography);
    if !hang_punct {
        template.overflow_punct = false;
        template.direct.overflow_punct = Some(false);
    }
    flow.compress_punctuation = squeeze_punct;
    // The baseline of a line of the grid's exact pitch (and of a paragraph's own line feed) is 0.88 em below its top, not 0.8 of the line as Word's.
    flow.exact_line_baseline_em = Some(LINE_BASELINE_EM);
    flow.body.clear();
    // K0290: a 0x10 record of the body formats the one paragraph that follows it (up to its C10), as Ichitaro's own PDFs show: a paragraph
    // with no record of its own is set to both edges on the page's grid, it does not take the centring or the line feed of the paragraph before.
    // So every paragraph starts from `template` (the defaults) and takes only the records met since the paragraph before ended (`pending`).
    let template = template;
    let (grow_mode, lines_grow) = grid_line_grow_mode(&typography);
    flow.exact_line_grow_mode = grow_mode;
    let mut pending = ibis_doc_model::ParaFormat::default();
    // K0290 T4: the line pitch of the section the paragraphs are in (a page style record in the text starts a section of its own grid).
    let section_pitch = std::cell::Cell::new(flow.page.line_pitch.filter(|pitch| *pitch > 0));
    // K0290 S1: the type size of that section (the mark of its paragraphs; their text takes it in `extract_decoded_with`).
    let section_size = std::cell::Cell::new(template.mark.size);
    let section_cs_size = std::cell::Cell::new(template.mark.cs_size);
    let section_text_width = std::cell::Cell::new(text_axis_width(&flow.page));
    let mut section_vertical = flow.page.direction.vertical();
    // The page style numbers the text switches to, in order (`Segment::PageStyle`): the pages of the sections are set after the paragraphs.
    let mut switches: Vec<u16> = Vec::new();
    let fresh = |pending: &mut ibis_doc_model::ParaFormat, pending_feed: &mut LineFeedKind, pending_clamp: &mut bool, pending_hc: &mut Option<u16>| {
        // With no record, the paragraph is drawn from the template's direct format alone, as a paragraph with records always was: set to both edges
        // (by the template's own direct alignment, not the blank Word template's style) on the page's grid.
        let mut paragraph = template.clone();
        if let Some(pitch) = section_pitch.get() {
            paragraph.direct.line = Some(ibis_doc_model::LineHeight::Exact(pitch));
        }
        paragraph.mark.size = section_size.get();
        paragraph.mark.cs_size = section_cs_size.get();
        paragraph.direct.overlay(&std::mem::take(pending));
        let feed_kind = std::mem::take(pending_feed);
        let clamp = std::mem::take(pending_clamp);
        let half_cells = pending_hc.take();
        let direct = paragraph.direct.clone();
        direct.apply_to(&mut paragraph);
        apply_para_col_override(&mut paragraph, half_cells, section_text_width.get());
        mark_grid_lines(&mut paragraph, lines_grow, feed_kind);
        (paragraph, feed_kind, clamp, half_cells)
    };
    // K0290 (`K0290-0x20-grid-and-grow.md` R1): line-feed kind of `paragraph` and `pending`, decoupled from `ParaFormat::snap`
    // so a 0x20 paragraph keeps `snap_to_grid = true` (character grid active).
    let mut pending_feed = LineFeedKind::Standard;
    let mut pending_clamp = false;
    let mut pending_hc: Option<u16> = None;
    let (mut paragraph, mut feed_kind, mut clamp_to_grid, mut para_half_cells) = fresh(&mut pending, &mut pending_feed, &mut pending_clamp, &mut pending_hc);
    // The boxes of the frames whose anchor was not met in the paragraphs (in a cell, say): runs of the last paragraph.
    let mut anchored: Vec<FlowRun> = Vec::new();
    let mut next_shape = flow.new_shape_id();
    let pitch = flow.page.line_pitch;
    let box_ctx = BoxContext {
        defaults: &defaults,
        fonts: &fonts,
        template: &template,
        grow_mode,
        lines_grow,
        pitch,
        doc_size_mm100,
        vertical,
        box_props: &box_props,
    };
    // Retain the blank source's paragraph anchor on the first real body
    // paragraph (or the required trailing paragraph after tables).
    let mut original_paragraph_available = true;
    let mut next_id = 2u32;
    let parsed_footnotes = parse_footnotes(&data, &view_path, &defaults, &fonts, &template, &mut next_id);
    let footnote_ids: std::collections::BTreeSet<u32> = parsed_footnotes.iter().map(|n| n.id).collect();
    let mut has_referenced_footnote = false;
    let mut last_table_key: Option<(u16, u16)> = None;
    let mut open_cell_indents: std::collections::BTreeMap<(u16, u16), (i64, i64)> = std::collections::BTreeMap::new();
    let mut explicit_para_after_table = false;
    for segment in segments {
        match segment {
            Segment::ParagraphFormat(format, kind, clamp, half_cells) => {
                explicit_para_after_table = true;
                if has_only_floating_shapes(&paragraph.runs) {
                    paragraph.direct.overlay(&format);
                    let direct = paragraph.direct.clone();
                    direct.apply_to(&mut paragraph);
                    if format.line.is_some() {
                        feed_kind = kind;
                    }
                    clamp_to_grid |= clamp;
                    if half_cells.is_some() {
                        para_half_cells = half_cells;
                        apply_para_col_override(&mut paragraph, half_cells, section_text_width.get());
                    }
                    mark_grid_lines(&mut paragraph, lines_grow, feed_kind);
                } else {
                    // Met after the text of a paragraph: it is the next paragraph's.
                    pending.overlay(&format);
                    if format.line.is_some() {
                        pending_feed = kind;
                    }
                    pending_clamp |= clamp;
                    if half_cells.is_some() {
                        pending_hc = half_cells;
                    }
                }
            }
            Segment::Table {
                cells,
                total,
                strips,
                rules,
                row_alignment,
            } => {
                // K0290 (`K0290-paragraph-anchor-frame.md` R2): a frame anchor sitting between two `0x8f`
                // table rows (`iburimoderu` #4, `h20jinken_cyousa` #12/#14) leaves only floating shapes in
                // `paragraph.runs`. Attach them to the upcoming row's first cell instead of flushing a blank
                // paragraph that would split the table and shift following rows down.
                let mut pending_shapes: Vec<FlowRun> = Vec::new();
                if !paragraph.runs.is_empty() {
                    if has_only_floating_shapes(&paragraph.runs) {
                        pending_shapes = std::mem::take(&mut paragraph.runs);
                    } else {
                        open_cell_indents.clear();
                        commit_body_paragraph(&mut flow.body, paragraph, &mut original_paragraph_available, &mut next_id, &mut anchored)?;
                        (paragraph, _, clamp_to_grid, para_half_cells) = fresh(&mut pending, &mut pending_feed, &mut pending_clamp, &mut pending_hc);
                    }
                }
                let denom = table_grid_denom(total, para_half_cells);
                let table_key = if strips { Some((total, denom)) } else { None };
                if table_key.is_none() || table_key != last_table_key {
                    open_cell_indents.clear();
                }
                // K0290 (`K0290-section-table-geometry.md` R1): use the current section's width,
                // line pitch, vertical direction, and base text size instead of section 1 (`flow.page`).
                let mut section_defaults = defaults.clone();
                section_defaults.size = section_size.get();
                let mut table = build_table_segment(
                    cells,
                    total,
                    para_half_cells,
                    rules,
                    row_alignment,
                    &paragraph,
                    &section_defaults,
                    section_text_width.get(),
                    section_pitch.get(),
                    grow_mode,
                    clamp_to_grid,
                    section_vertical,
                    &mut open_cell_indents,
                    &footnote_ids,
                    &mut has_referenced_footnote,
                    &mut next_id,
                );
                if !pending_shapes.is_empty() {
                    if let Some(Block::Paragraph(first_p)) = table
                        .rows
                        .first_mut()
                        .and_then(|r| r.cells.first_mut())
                        .and_then(|c| c.blocks.first_mut())
                    {
                        let anchor_size = first_p.runs.first().map_or(first_p.mark.size, |r| r.style.size);
                        align_floating_shape_sizes(&mut pending_shapes, anchor_size);
                        first_p.runs.splice(0..0, pending_shapes);
                    } else {
                        anchored.extend(pending_shapes);
                    }
                }
                push_table_block(&mut flow.body, table, paragraph.runs.is_empty(), table_key, last_table_key);
                last_table_key = table_key;
                explicit_para_after_table = false;
                // The row has used the records before it; the paragraph after it starts from the defaults.
                (paragraph, feed_kind, clamp_to_grid, para_half_cells) = fresh(&mut pending, &mut pending_feed, &mut pending_clamp, &mut pending_hc);
            }
            Segment::RowStart(_)
            | Segment::RowAlignment(_)
            | Segment::RowRules(_)
            | Segment::CellStart(_, _, _)
            | Segment::RowEnd => {
                last_table_key = None;
                open_cell_indents.clear();
            }
            item @ (Segment::Text(_) | Segment::StyledText(..)) => {
                let (text, style) = item.into_text(&defaults);
                last_table_key = None;
                open_cell_indents.clear();
                let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
                let mut lines = normalized.split('\n').peekable();
                while let Some(line) = lines.next() {
                    if !line.is_empty() && has_only_floating_shapes(&paragraph.runs) {
                        align_floating_shape_sizes(&mut paragraph.runs, style.size);
                    }
                    push_line_runs(&mut paragraph, line, &style);
                    if lines.peek().is_some() {
                        if has_only_floating_shapes(&paragraph.runs) && grow_mode != ibis_doc_model::ExactLineGrowMode::Continuous {
                            paragraph.mark.size = style.size;
                            align_floating_shape_sizes(&mut paragraph.runs, style.size);
                        }
                        commit_body_paragraph(&mut flow.body, paragraph, &mut original_paragraph_available, &mut next_id, &mut anchored)?;
                        (paragraph, feed_kind, clamp_to_grid, para_half_cells) = fresh(&mut pending, &mut pending_feed, &mut pending_clamp, &mut pending_hc);
                    }
                }
            }
            Segment::FrameAnchor(number) => {
                if let Some(at) = placed_groups.iter().position(|(group, _)| group.number == number) {
                    let (group, texts) = placed_groups.remove(at);
                    for shape in group_shapes(&group, texts, &box_ctx, &mut next_id, &mut next_shape, anchored.len() as u32) {
                        let mut run = import_run(FlowRunKind::Shape(Box::new(shape)), defaults.clone());
                        run.format = Default::default();
                        paragraph.runs.push(run);
                    }
                } else if let Some(at) = placed_texts.iter().position(|(n, _, _)| *n == number) {
                    let (_, frame, text) = placed_texts.remove(at);
                    let box_figs = layout_box_figures.get_mut(&frame.number);
                    if let Some(shape) = frame_shape(&frame, &text, &box_ctx, section_text_width.get(), &mut next_id, &mut next_shape, anchored.len() as u32, box_figs) {
                        let mut run = import_run(FlowRunKind::Shape(Box::new(shape)), defaults.clone());
                        run.format = Default::default();
                        // At the place of the anchor in the paragraph: a page break after it in the same paragraph does not move the box to the next page.
                        paragraph.runs.push(run);
                    }
                } else if let Some(shapes) = placed_figures.remove(&number) {
                    let mut shape_style = defaults.clone();
                    shape_style.size = paragraph.runs.first().map_or(paragraph.mark.size, |r| r.style.size);
                    for shape in figure::into_model_shapes(shapes, &mut next_shape, anchored.len() as u32) {
                        let mut run = import_run(FlowRunKind::Shape(Box::new(shape)), shape_style.clone());
                        run.format = Default::default();
                        paragraph.runs.push(run);
                    }
                }
            }
            Segment::PageBreak => {
                last_table_key = None;
                open_cell_indents.clear();
                paragraph
                    .runs
                    .push(import_run(FlowRunKind::PageBreak, defaults.clone()));
                // K0290 (`K0290-pagebreak-para-reset.md` R1): in Ichitaro, body `0x0c` (page break)
                // commits the preceding paragraph and resets `0x10` paragraph formatting (`0x20`/`0x24`/
                // `0x26`/`0x0002`) so the top of the next page starts fresh (copies `r03`/`r04`), and
                // a following `0x0a` naturally becomes one blank paragraph (`K0290-pagebreak-blank-line.md`).
                commit_body_paragraph(&mut flow.body, paragraph, &mut original_paragraph_available, &mut next_id, &mut anchored)?;
                (paragraph, feed_kind, clamp_to_grid, para_half_cells) = fresh(&mut pending, &mut pending_feed, &mut pending_clamp, &mut pending_hc);
            }
            // K0290 T1: a page style record in the text ends the section with the paragraph it is in (its own, up to its line feed, which takes no line
            // at the end of the page: a paragraph that only ends a section stays on its page); the paragraphs after it are on the style's grid.
            Segment::PageStyle(number) => {
                last_table_key = None;
                open_cell_indents.clear();
                paragraph.section_break = ibis_doc_model::SectionBreak::NextPage;
                switches.push(number);
                let (page, style, next_cs_size) = styled_page(style_of(number).as_ref());
                section_pitch.set(page.line_pitch.filter(|pitch| *pitch > 0));
                section_size.set(style.size);
                section_cs_size.set(next_cs_size);
                section_text_width.set(text_axis_width(&page));
                section_vertical = page.direction.vertical();
            }
            Segment::Ruby {
                base,
                reading,
                style,
                ruby_size,
            } => {
                last_table_key = None;
                open_cell_indents.clear();
                // Typography is a Word default approximation; JTD's ruby
                // size and positioning have not yet been decoded.
                paragraph.runs.push(ruby_run(base, reading, *style, ruby_size));
            }
            Segment::CellIndent(_) | Segment::CellShading(_) => {}
            Segment::FootnoteRef { id, mark, style } => {
                last_table_key = None;
                open_cell_indents.clear();
                push_footnote_ref_runs(
                    &mut paragraph,
                    id,
                    &mark,
                    &style,
                    &defaults,
                    &footnote_ids,
                    &mut has_referenced_footnote,
                );
            }
        }
    }
    paragraph.id = if std::mem::replace(&mut original_paragraph_available, false) {
        1
    } else {
        next_id
    };
    // A box whose anchor was not met in the paragraphs (in a cell, say) is a run of the last paragraph.
    for (group, texts) in std::mem::take(&mut placed_groups) {
        for shape in group_shapes(&group, texts, &box_ctx, &mut next_id, &mut next_shape, anchored.len() as u32) {
            let mut run = import_run(FlowRunKind::Shape(Box::new(shape)), defaults.clone());
            run.format = Default::default();
            anchored.push(run);
        }
    }
    for (number, frame, text) in std::mem::take(&mut placed_texts) {
        let _ = number;
        let box_figs = layout_box_figures.get_mut(&frame.number);
        if let Some(shape) = frame_shape(&frame, &text, &box_ctx, section_text_width.get(), &mut next_id, &mut next_shape, anchored.len() as u32, box_figs) {
            let mut run = import_run(FlowRunKind::Shape(Box::new(shape)), defaults.clone());
            run.format = Default::default();
            anchored.push(run);
        }
    }
    paragraph.runs.extend(anchored.drain(..));
    let explicit_trailing_after_table = matches!(flow.body.last(), Some(Block::Table(_)))
        && explicit_para_after_table
        && has_only_floating_shapes(&paragraph.runs);
    flow.body.push(Block::Paragraph(paragraph));
    trim_trailing_blank(&mut flow.body);
    // K0290 (`K0290-trailing-table-empty-para.md` R1): distinguish a genuine explicit 0x10 empty
    // paragraph after a trailing table (e.g. shiteiisi_rirekisyo -> direct.line = Some(p.line))
    // from a synthetic dummy paragraph (<0x0e> direct end like mhlw y-1, or folded blank lines
    // after a table -> direct.line = None), keeping `p.line` intact.
    if flow.body.len() >= 2
        && matches!(flow.body[flow.body.len() - 2], Block::Table(_))
        && let Some(Block::Paragraph(last_p)) = flow.body.last_mut()
        && last_p.runs.is_empty()
    {
        last_p.direct.line = explicit_trailing_after_table.then_some(last_p.line);
    }
    // K0290 T4: each paragraph that ends a section has the page of the section it ends; the document's page is the last section's (as Word's last
    // `w:sectPr`). A page style of 0 is the document style's.
    // K0290 (`K0290-footer-page-number.md` R1): apply Ichitaro footer / page-number configuration per section
    // (Option A, zero model changes: `start_page >= 1` -> `first_page = n`, `start_page == 0` -> section 0
    // `first_page = 0, title_page = true, footer_first = []`, `start_page < 0` -> safe skip).
    let doc_footer = view_footer_3106(&typography);
    let doc_footer_size = view_footer_size_mm100(&typography);
    let start_page = view_start_page(&typography);
    let footer_tmpl = (start_page >= 0)
        .then(|| header_footer_template(&data, &view_path))
        .flatten();
    let footer_ea_font = defaults.east_asian_font.clone().or_else(|| defaults.font.clone());
    let footer_latin_font = default_latin_font(&typography, &fonts)
        .map(|f| f.drawn_face().to_string())
        .or_else(|| footer_ea_font.clone());
    let configure_section_footer = |page: &mut ibis_doc_model::PageSetup,
                                    style: Option<&page_style::PageStyle>,
                                    section_idx: usize,
                                    section_default_size: u32,
                                    next_id: &mut u32|
     -> (bool, Vec<Block>) {
        let Some(tmpl) = footer_tmpl.as_deref() else {
            return (false, Vec::new());
        };
        let eff_dist = match style.and_then(|s| s.footer) {
            Some(spec) => spec,
            None => doc_footer,
        };
        let Some(dist_mm100) = eff_dist else {
            return (false, Vec::new());
        };
        page.footer = i64::from(dist_mm100) * HUNDREDTH_MM;
        page.bottom_exact = true;
        if section_idx == 0 {
            page.first_page = start_page as u32;
        }
        let ftr_size = style
            .and_then(|s| s.footer_size)
            .or(doc_footer_size)
            .and_then(hundredth_mm_to_size)
            .unwrap_or(section_default_size);
        let title_page = section_idx == 0 && start_page == 0;
        let blocks = build_footer_blocks(
            tmpl,
            ftr_size,
            footer_latin_font.as_deref(),
            footer_ea_font.as_deref(),
            next_id,
        );
        (title_page, blocks)
    };

    let mut page = flow.page.clone();
    let mut section_idx = 0usize;
    let (mut cur_title_page, mut cur_footer) =
        configure_section_footer(&mut page, body_style.as_ref(), 0, defaults.size, &mut next_id);
    let mut switches = switches.into_iter();
    for block in flow.body.iter_mut() {
        if let Block::Paragraph(paragraph) = block
            && paragraph.section_break == ibis_doc_model::SectionBreak::NextPage
            && let Some(number) = switches.next()
        {
            let mut parts: [Option<Vec<Block>>; 6] = Default::default();
            parts[ibis_doc_model::PartKind::Footer.index()] = Some(cur_footer);
            if cur_title_page {
                parts[ibis_doc_model::PartKind::FooterFirst.index()] = Some(Vec::new());
            }
            paragraph.section = Some(std::sync::Arc::new(ibis_doc_model::SectionSetup {
                page: page.clone(),
                title_page: cur_title_page,
                parts,
                ..Default::default()
            }));
            section_idx += 1;
            let next_style = style_of(number);
            let (mut next_page, next_defaults, _) = styled_page(next_style.as_ref());
            let (next_title, next_footer) = configure_section_footer(
                &mut next_page,
                next_style.as_ref(),
                section_idx,
                next_defaults.size,
                &mut next_id,
            );
            page = next_page;
            cur_title_page = next_title;
            cur_footer = next_footer;
        }
    }
    flow.page = page;
    flow.title_page = cur_title_page;
    flow.footer = cur_footer;
    flow.footer_first = Vec::new();
    flow.linked[ibis_doc_model::PartKind::Footer.index()] = false;
    flow.linked[ibis_doc_model::PartKind::FooterFirst.index()] = false;
    if has_referenced_footnote {
        flow.footnotes = parsed_footnotes;
        flow.note_separators[0] = ibis_doc_model::NoteSeparator::Full;
    }
    flow.id_floor = next_id;
    resolve_spreads(flow);
    Ok(presentation)
}

/// The table grid is laid out along the text axis before the page is turned.
fn text_axis_width(page: &ibis_doc_model::PageSetup) -> i64 {
    if page.direction.vertical() {
        (page.size.height - page.top - page.bottom).max(1)
    } else {
        (page.size.width - page.left - page.right).max(1)
    }
}

fn view_records(data: &[u8]) -> Option<Vec<(u16, &[u8])>> {
    if data.get(..6)? != [0, 1, 0, 2, 0x10, 0] {
        return None;
    }
    let length = u32::from_be_bytes(data.get(6..10)?.try_into().ok()?) as usize;
    let end = 10usize.checked_add(length)?;
    let mut at = 10;
    let mut records = Vec::new();
    while at + 4 <= end {
        let tag = u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?);
        let size = u16::from_be_bytes(data.get(at + 2..at + 4)?.try_into().ok()?) as usize;
        at += 4;
        let stop = at.checked_add(size).filter(|n| *n <= end)?;
        records.push((tag, data.get(at..stop)?));
        at = stop;
    }
    (at == end).then_some(records)
}

/// K0290: the size of the text where the document records none (0x1006 without its size, or no view styles): 10.0 pt, what Ichitaro 2026's
/// 書式→文書スタイル shows for such a document (police 4-2: 10.0 pt, 42 characters, 字間 14 %), and the size its PDFs draw the 14 public documents
/// without a size in (police 4-2 and 5-2, aomori's 11, fukushima keibinahenkou2402: 9.96 pt, the PDF's sizes being in steps of 0.12 pt).
/// Not Word's 10.5 pt.
const ICHITARO_DEFAULT_SIZE: u32 = 1000;

/// K0290 (`K0290-line-gap-mode.md` / `K0290-line-gap-permille.md` R1): line-gap specification
/// shared across `DocumentViewStyles 0x100b`, `PageLayoutStyle 0x400a`, and `LayoutBox 0x6009`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineGap {
    /// `b0 == 1`: absolute line gap in 1/100 mm (`pitch = size_mm100 + b1`; copies `g01..g10`).
    Mm100(u16),
    /// `b0 == 0` or `b0` absent: relative line gap in 1/10 % (`pitch = size_mm100 + floor(size_mm100 * b1 / 1000)`; copies `p01..p04`).
    Permille(u16),
}

/// K0290 (`K0290-line-gap-mode.md` / `K0290-line-gap-permille.md` R1): shared parser for line-gap mode
/// across `DocumentViewStyles 0x100b`, `PageLayoutStyle 0x400a`, and `LayoutBox 0x6009`.
/// Leading bitmask layout is `[1, 2, 1, 2, 1, 2, 1, 2]` (bits 0..=7).
/// Returns `Some(LineGap)` only when `mask & 0x42 == 0x42` (`b1` and `b6` present), `b6 == 1`, and
/// `b0` is `1` (`Mm100`) or `0` / absent (`Permille`). Returns `None` on `b6 == 0`, missing `b6`,
/// unknown `b0 >= 2`, or truncated records (safe fallback to equal division).
pub(crate) fn parse_line_gap(value: &[u8]) -> Option<LineGap> {
    let &mask = value.first()?;
    if mask & 0x42 != 0x42 {
        return None;
    }
    const SIZES: [usize; 7] = [1, 2, 1, 2, 1, 2, 1];
    let mut at = 1usize;
    let mut b0 = 0u8;
    let mut b1 = 0u16;
    let mut b6 = 0u8;
    for (bit, &size) in SIZES.iter().enumerate() {
        if mask & (1 << bit) == 0 {
            continue;
        }
        let slice = value.get(at..at + size)?;
        match bit {
            0 => b0 = slice[0],
            1 => b1 = u16::from_be_bytes([slice[0], slice[1]]),
            6 => b6 = slice[0],
            _ => {}
        }
        at += size;
    }
    if b6 != 1 {
        return None;
    }
    match b0 {
        0 => Some(LineGap::Permille(b1)),
        1 => Some(LineGap::Mm100(b1)),
        _ => None,
    }
}

/// K0290 (`K0290-line-gap-mode.md` / `K0290-line-gap-permille.md` R1): line pitch in EMU from `base_size_mm100` and `LineGap`.
fn line_gap_pitch(base_size_mm100: Option<u32>, gap: Option<LineGap>) -> Option<i64> {
    let size = i64::from(base_size_mm100?);
    let total = match gap? {
        LineGap::Mm100(b1) => size + i64::from(b1),
        LineGap::Permille(b1) => size + size * i64::from(b1) / 1000,
    };
    (total > 0).then_some(total * HUNDREDTH_MM)
}

fn view_default_size_mm100(data: &[u8]) -> Option<u32> {
    let mut size = None;
    for (tag, value) in view_records(data)? {
        if tag == 0x1006
            && value.first().is_some_and(|mask| mask & 1 != 0)
            && let Some(bytes) = value.get(1..5)
        {
            let mm100 = u32::from_be_bytes(bytes.try_into().unwrap());
            if (35..=35_278).contains(&mm100) {
                size = Some(mm100);
            }
        }
    }
    size
}

fn view_line_gap(data: &[u8]) -> Option<LineGap> {
    let mut gap = None;
    for (tag, value) in view_records(data)? {
        if tag == 0x100b {
            gap = parse_line_gap(value);
        }
    }
    gap
}

/// Parse the leading `mask1` fields of a `DocumentViewStyles` `0x100b` record, returning
/// `(columns_if_present, remaining_tail)` without guessing when unknown mask bits are set or the record is truncated.
fn view_100b_columns_and_tail(value: &[u8]) -> Option<(Option<u16>, &[u8])> {
    let &mask = value.first()?;
    if mask & !0xd7 != 0 {
        return None;
    }
    let mut at = 1
        + usize::from(mask & 1 != 0)
        + 2 * usize::from(mask & 2 != 0)
        + [2, 4, 6].iter().filter(|bit| mask & (1 << **bit) != 0).count();
    let columns = if mask & 0x80 != 0 {
        let bytes = value.get(at..at + 2)?;
        at += 2;
        Some(u16::from_be_bytes([bytes[0], bytes[1]]))
    } else {
        None
    };
    Some((columns, value.get(at..)?))
}

/// K0290 (`K0290-widow-tab-0x20.md` R3): default tab stop from `DocumentViewStyles` `0x100b` tail.
/// After `mask1` and the second mask `mask2` (bits 6 and 7: 1 byte each), the tail encodes either:
/// - `04 <u32 half-width chars>` (`6` = 3 full cells, `8` = 4 full cells; 182 corpus docs: copy c08 vs c17)
/// - `06 01 <u32 1/100 mm>` (`1270` = 12.70 mm, `1481` = 14.81 mm; 37 corpus docs)
/// Returns `None` when `0x100b` is missing, truncated, or has unknown fields.
fn view_default_tab_stop(data: &[u8], page: &ibis_doc_model::PageSetup, style: Option<&page_style::PageStyle>) -> Option<i64> {
    let mut tab_record: Option<&[u8]> = None;
    for (tag, value) in view_records(data)? {
        if tag == 0x100b {
            tab_record = Some(value);
        }
    }
    let (rec_columns, tail) = view_100b_columns_and_tail(tab_record?)?;
    let columns = style.and_then(|s| s.columns).or(rec_columns).unwrap_or(80);
    let &mask2 = tail.first()?;
    if mask2 & !0xc0 != 0 {
        return None;
    }
    let at = 1 + usize::from(mask2 & 0x40 != 0) + usize::from(mask2 & 0x80 != 0);
    match tail.get(at..)? {
        [0x04, b0, b1, b2, b3] => {
            let half_chars = u32::from_be_bytes([*b0, *b1, *b2, *b3]);
            if !(1..=200).contains(&half_chars) || !(2..=2000).contains(&columns) {
                return None;
            }
            let stop = text_axis_width(page) * i64::from(half_chars) / i64::from(columns);
            (stop > 0).then_some(stop)
        }
        [0x06, 0x01, b0, b1, b2, b3] => {
            let mm100 = u32::from_be_bytes([*b0, *b1, *b2, *b3]);
            if !(100..=20_000).contains(&mm100) {
                return None;
            }
            Some(i64::from(mm100) * HUNDREDTH_MM)
        }
        _ => None,
    }
}

/// K0290 (`K0290-char-gap-mode.md` R1): parse the absolute character-gap value from the 8-byte
/// tail of a `DocumentViewStyles 0x1006` record (`[_, _, 0x03, 0x01, hi, lo, 0x00, 0x00]`).
/// The unit is 1/100 mm per half-width cell (= `2 * HUNDREDTH_MM = 720 EMU` per full-width cell;
/// Ichitaro 2026 copies `c07`, `s06`, `s07`). Returns `None` on relative (`03 00 02`), truncated,
/// out-of-range, or unrecognized tails.
fn parse_char_gap_abs(value: &[u8]) -> Option<i16> {
    let &mask = value.first()?;
    if mask & !0x1f != 0 {
        return None;
    }
    let at = 1 + 4 * usize::from(mask & 1 != 0) + 2 * (1..=4).filter(|bit| mask & (1 << bit) != 0).count();
    if let Some([_, _, 0x03, 0x01, hi, lo, 0x00, 0x00]) = value.get(at..) {
        let val = i16::from_be_bytes([*hi, *lo]);
        (-2000..=2000).contains(&val).then_some(val)
    } else {
        None
    }
}

fn view_typography(data: &[u8], page: &mut ibis_doc_model::PageSetup, style: Option<&page_style::PageStyle>, gap_mode: bool) -> (FlowRunStyle, Option<u32>) {
    let mut result = FlowRunStyle { size: ICHITARO_DEFAULT_SIZE, ..FlowRunStyle::default() };
    let mut base_mm: Option<u32> = None;
    let mut columns = Some(80);
    let mut char_gap_abs = None;
    let records = view_records(data);
    for (tag, value) in records.unwrap_or_default() {
        match tag {
            0x1006 => {
                if value.first().is_some_and(|mask| mask & 1 != 0)
                    && let Some(bytes) = value.get(1..5)
                {
                    let raw = u32::from_be_bytes(bytes.try_into().unwrap());
                    if let Some(sz) = hundredth_mm_to_size(raw) {
                        result.size = sz;
                        base_mm = Some(raw);
                    }
                }
                char_gap_abs = parse_char_gap_abs(value);
            }
            0x100b => {
                if let Some((Some(n), _)) = view_100b_columns_and_tail(value) {
                    columns = Some(n);
                }
            }
            _ => {}
        }
    }
    // K0290: the body's page style's size and characters a line, where it has them.
    if let Some(raw) = style.and_then(|style| style.size)
        && let Some(size) = hundredth_mm_to_size(raw)
    {
        result.size = size;
        base_mm = Some(raw);
    }
    if let Some(n) = style.and_then(|style| style.columns) {
        columns = Some(n);
    }
    // K0290 (`K0290-char-gap-mode.md` R2): when line/char-gap mode (`0x100b b6 == 1`, not
    // overridden back to equal division by `0x400a` or `style.columns`) is active and `0x1006`
    // specifies an absolute char gap (`03 01 <val>`), set `char_space = val * 2 * HUNDREDTH_MM`
    // (`val * 720 EMU` per full-width cell; copies `c07`, `s06`, `s07`, `g01` vs `g04`, `g11..g14`).
    let mut columns_even_base = None;
    if gap_mode
        && style.and_then(|s| s.columns).is_none()
        && let Some(val) = char_gap_abs
    {
        page.char_space = Some(i64::from(val) * 2 * HUNDREDTH_MM);
        page.doc_grid_type = ibis_doc_model::DocGridType::LinesAndChars;
    } else if let Some(columns) = columns.filter(|n| (2..=2000).contains(n)) {
        let pitch = text_axis_width(page) * 2 / i64::from(columns);
        page.char_space = Some(pitch - i64::from(result.size) * 127);
        page.doc_grid_type = ibis_doc_model::DocGridType::LinesAndChars;
        // K0290 (`K0290-odd-base-cell-pitch.md` R1): in `columns` mode (`!gap_mode`, or a page
        // style overriding `columns`), record `hundredth_mm_to_size(base_mm & !1)` for body
        // `mark.cs_size` so non-base-size runs use Ichitaro's half-width integer base truncation
        // (`c01..c18`, `mext_1242587_005..023`). Kept off `result` so runs/LayoutBox stay `None`.
        if !gap_mode || style.and_then(|s| s.columns).is_some() {
            columns_even_base = base_mm.and_then(|mm| hundredth_mm_to_size(mm & !1));
        }
    }
    (result, columns_even_base)
}

/// K0290: whether Ichitaro puts a quarter em between a kana or kanji and a half-width letter or digit drawn in the Japanese face, from
/// 書式→文書スタイル→体裁→欧文体裁. ibisOffice draws a JTD's letters and digits in the Japanese face (the Western face of the document is
/// not read), so this decides the room of every such place.
///
/// The 0x1007 record: a mask (bit 2: one byte, then two bytes always; only 0x84 and 0x80 are met), then a second mask whose bits 0 to 2 are
/// one byte each, in that order. Ichitaro 2026, turning the items one by one on a copy of police 4-2 and saving it:
/// - the byte of bit 1 holds the Western items, 0x0f all on when it is absent: 0x08 「和欧文間スペース」, 0x02 「欧文密着」;
/// - bit 0 of the byte of bit 2 is 「和文フォントの半角英数字を欧文扱いにする」: off, a letter in the Japanese face is not Western and gets no room.
///
/// With no byte of bit 2 the item is on where the 0x1011 record starts 00 00 10 (police 1-2, its screen showing it on, and 7 more documents,
/// all with the room in Ichitaro's PDFs) and off otherwise (mhlw y-7, its screen showing it off, starts 00 00 18; 4 more documents, none with
/// the room). What 0x1011 says is not known. A record not read so keeps the room (as before).
fn kanji_alphanumeric_room(data: &[u8]) -> bool {
    let Some(records) = view_records(data) else { return true };
    let Some(&(_, value)) = records.iter().find(|(tag, _)| *tag == 0x1007) else { return true };
    let Some(&first) = value.first().filter(|&&mask| mask == 0x80 || mask == 0x84) else { return true };
    let at = 1 + usize::from(first & 4 != 0) + 2;
    let Some(&second) = value.get(at) else { return true };
    // The byte of bit `bit` (0 to 2) of the second mask, after those of the lower bits that are set.
    let field = |bit: u8| {
        if second & (1 << bit) == 0 {
            return None;
        }
        let before = (0..bit).filter(|lower| second & (1 << lower) != 0).count();
        value.get(at + 1 + before).copied()
    };
    let western_space = field(1).is_none_or(|flags| flags & 0x08 != 0);
    let latin_as_western = match field(2) {
        Some(flags) => flags & 1 != 0,
        None => records.iter().any(|(tag, value)| *tag == 0x1011 && value.get(..3) == Some(&[0, 0, 0x10])),
    };
    western_space && latin_as_western
}

/// K0290: whether Ichitaro keeps a line-end 。 or 、 that the kinsoku rule keeps off the next line on its line (rather than taking the character
/// before it down with it, 追い出し), from 書式→文書スタイル→体裁→和文体裁.
///
/// The 0x1007 record (see `kanji_alphanumeric_room` for its first two masks): after the second mask's bytes (one for each bit set; the bytes of
/// bits 5, 6 and 7 are met, e.g. `67 00 02 00 02 02` and `e3 00 0a 02 02 07` of the corpus, the third mask always following them where it is
/// read so) a third mask, one byte for each bit set as well. Ichitaro 2026, turning the items one by one on copies of mhlw y-5 and saving them
/// (`tasks/doc/test-design/K0290-oikomi.md` O2):
/// - the second mask's bit 7 (its byte 07) is there only with 「追い込み」 on;
/// - the byte of the third mask's bit 0 is 01 with 「ぶら下げ」 off and 00 with 「禁則処理」 off; with no byte, ぶら下げ is on;
/// - 「括弧類の重なり処理」 off sets the third mask's bits 1, 4, 5 and 6 (03 02 02 02).
///
/// The line keeps its 。 with ぶら下げ on (it hangs past the edge), and with 追い込み on where the brackets and stops may be set closer: the copy with
/// 追い込み on and 括弧類の重なり処理 off is two pages in Ichitaro's PDF, as the copies with 追い込み off. Ichitaro squeezes the line's 。 by 0.84 pt (in its
/// 0.12 pt steps, by a rule not known); ibisOffice hangs the 。 past the edge (`ParaFormat::overflow_punct`) in both cases. A record not read so keeps the
/// 。 on the line (Ichitaro's default, ぶら下げ on).
/// K0290 (`K0290-oikomi.md` / `K0290-punct-pair-kerning.md` R1 / `K0290-ichitaro-oikomi.md` R1 /
/// `K0290-halfwidth-brackets.md` R1): parse the second and third bitmask field arrays of
/// `DocumentViewStyles 0x1007` (和文体裁). Shared by `line_end_punct_mode` and `punct_kern_mode`;
/// returns `None` if absent or unknown.
fn view_1007_masks(data: &[u8]) -> Option<([Option<u8>; 8], [Option<u8>; 8])> {
    let records = view_records(data)?;
    let &(_, value) = records.iter().find(|(tag, _)| *tag == 0x1007)?;
    let first = *value.first().filter(|&&mask| mask == 0x80 || mask == 0x84)?;
    // The bytes of a mask at `at` (`None` for a bit not set) and where the next mask starts; `None` for a bit whose bytes are not known.
    let fields = |at: usize, known: u8| -> Option<([Option<u8>; 8], usize)> {
        let mask = *value.get(at)?;
        if mask & !known != 0 {
            return None;
        }
        let mut out = [None; 8];
        let mut next = at + 1;
        for (bit, field) in out.iter_mut().enumerate() {
            if mask & (1 << bit) != 0 {
                *field = Some(*value.get(next)?);
                next += 1;
            }
        }
        Some((out, next))
    };
    let (second, next) = fields(1 + usize::from(first & 4 != 0) + 2, 0b1110_0111)?;
    let (third, _) = fields(next, 0b0111_0111)?;
    Some((second, third))
}

/// K0290 (`K0290-punct-pair-kerning.md` R1 / `K0290-halfwidth-brackets.md` R1): map `0x1007`
/// third mask bit 1 (`m3[1]`) to `FlowRunStyle::kern` without model changes:
/// - `Some(3)` -> `None` (括弧類の重なり処理 OFF; copies `k02`, `k05`)
/// - `Some(1)` -> `Some(1)` (括弧類を半角にする + consecutive pairs; copies `k03`, `o07`)
/// - absent / other / unrecognized -> `Some(2)` (default: consecutive punctuation pair kerning only; copies `k01`, `k04`, `k06`).
fn punct_kern_mode(data: &[u8]) -> Option<u32> {
    match view_1007_masks(data).and_then(|(_, third)| third[1]) {
        Some(3) => None,
        Some(1) => Some(1),
        _ => Some(2),
    }
}

/// K0290 (`K0290-ichitaro-oikomi.md` R1 / `K0290-offgrid-straddle.md` R1): independent
/// `(overflow_punct, compress_punctuation)` flags from `0x1007` 和文体裁:
/// - `overflow_punct` (ぶら下げ ON): `m3[0]` absent, or absent/unknown record (default `true`).
/// - `compress_punctuation` (追い込み ON): `m3[0] != Some(0)` (禁則 ON), `m2[7]` present (追い込み ON),
///   `m3[1] != Some(3)` (重なり処理 ON, including `Some(1)` halfwidth brackets), and `m3[4,5,6]` absent.
fn line_end_punct_flags(data: &[u8]) -> (bool, bool) {
    let Some((second, third)) = view_1007_masks(data) else {
        return (true, false);
    };
    let hang = third[0].is_none();
    let squeeze = third[0] != Some(0)
        && second[7].is_some()
        && third[1] != Some(3)
        && [4, 5, 6].iter().all(|&bit| third[bit].is_none());
    (hang, squeeze)
}

/// K0290: the paper and margins of the body's page style, over the document style's; none of them where the text would have no room.
fn apply_page_style(style: &page_style::PageStyle, page: &mut ibis_doc_model::PageSetup) {
    const EMU_PER_HUNDREDTH_MM: i64 = 360;
    let mut candidate = page.clone();
    if let Some((width, height)) = style.paper {
        candidate.size.width = i64::from(width) * EMU_PER_HUNDREDTH_MM;
        candidate.size.height = i64::from(height) * EMU_PER_HUNDREDTH_MM;
    }
    let [top, bottom, left, right] = style.margins.map(|side| side.map(|v| i64::from(v) * EMU_PER_HUNDREDTH_MM));
    candidate.top = top.unwrap_or(candidate.top);
    candidate.bottom = bottom.unwrap_or(candidate.bottom);
    candidate.left = left.unwrap_or(candidate.left);
    candidate.right = right.unwrap_or(candidate.right);
    if candidate.size.width > candidate.left + candidate.right + 360_000 && candidate.size.height > candidate.top + candidate.bottom + 360_000 {
        *page = candidate;
    }
}

/// Apply the documented paper and margin fields only when their enclosing
/// records and preceding mask fields can be read without guessing.
/// K0290 W2: Ichitaro's right margin where the document style's 0x1002 record has none, in EMU (25 mm).
const ICHITARO_RIGHT_MARGIN: i64 = 25 * 36_000;

fn apply_view_page(data: &[u8], page: &mut ibis_doc_model::PageSetup) {
    const EMU_PER_HUNDREDTH_MM: i64 = 360;
    if data.get(..6) != Some(&[0, 1, 0, 2, 0x10, 0]) {
        return;
    }
    let Some(length_bytes) = data.get(6..10) else {
        return;
    };
    let length = u32::from_be_bytes(length_bytes.try_into().unwrap()) as usize;
    let Some(end) = 10usize.checked_add(length).filter(|end| *end <= data.len()) else {
        return;
    };
    let mut candidate = page.clone();
    let mut cursor = 10;
    while cursor + 4 <= end {
        let tag = u16::from_be_bytes([data[cursor], data[cursor + 1]]);
        let len = u16::from_be_bytes([data[cursor + 2], data[cursor + 3]]) as usize;
        cursor += 4;
        let Some(record_end) = cursor
            .checked_add(len)
            .filter(|end_record| *end_record <= end)
        else {
            return;
        };
        let record = &data[cursor..record_end];
        if tag == 0x1001 {
            if let Some(&mask) = record.first().filter(|&&mask| mask & 1 == 0) {
                let mut at = 1;
                for bit in [1, 2] {
                    if mask & (1 << bit) != 0 {
                        let Some(raw) = record.get(at..at + 4) else {
                            return;
                        };
                        let value = u32::from_be_bytes(raw.try_into().unwrap());
                        if !(1_000..=200_000).contains(&value) {
                            return;
                        }
                        if bit == 1 {
                            candidate.size.width = i64::from(value) * EMU_PER_HUNDREDTH_MM;
                        } else {
                            candidate.size.height = i64::from(value) * EMU_PER_HUNDREDTH_MM;
                        }
                        at += 4;
                    }
                }
            }
        } else if tag == 0x1002 {
            match view_margins(record) {
                Some(Some(sides)) => {
                    let [top, bottom, left, right] = sides.map(|side| side.map(|v| i64::from(v) * EMU_PER_HUNDREDTH_MM));
                    candidate.top = top.unwrap_or(candidate.top);
                    candidate.bottom = bottom.unwrap_or(candidate.bottom);
                    candidate.left = left.unwrap_or(candidate.left);
                    // K0290 W2: with no right margin in the record, Ichitaro's is 25 mm, whatever the left (copies of tokushima 510969 with
                    // the left set to 20, 25 and 30 mm and no right: the text ends 524.4 pt from the left edge in all three of Ichitaro's PDFs).
                    candidate.right = right.unwrap_or(ICHITARO_RIGHT_MARGIN);
                }
                // A mask not read: the record is left (the margins stay Ichitaro's default).
                Some(None) => {}
                // A record cut short: the page is left as it is.
                None => return,
            }
        }
        cursor = record_end;
    }
    if cursor != end
        || candidate.size.width <= candidate.left + candidate.right + 360_000
        || candidate.size.height <= candidate.top + candidate.bottom + 360_000
    {
        return;
    }
    *page = candidate;
}

/// The margins of the document style's 0x1002 record (top, bottom, left, right, in 1/100 mm; `None` for a field not there, which keeps
/// Ichitaro's default: 30 mm, and 25 mm on the right, `ICHITARO_RIGHT_MARGIN`). `Some(None)` where a mask has a bit whose field's size is not known, `None` where the record ends first.
///
/// A first mask (bits 4 and 7: two bytes each, the others not met), then a second mask with a field for each bit set, in the order of the
/// bits: bit 0 one byte, bit 2 a u16 (its meaning not known: 5.00 mm or 20.00 mm where met), bits 3 to 7 a u16 each: top, bottom, left, right
/// and a value not read (K0290, `tasks/doc/test-design/K0290-margin-mask.md` M2). Bit 1 is not met in the corpus: a mask with it is not read.
///
/// Bit 2's two bytes: with them read so, the left margin is the left edge of the text in Ichitaro's PDF in 23 of the 24 public documents
/// with bit 2 (fd: 法務局 001320191 `00 fd 01 01f4 0834 07d0 07d0 07d0 0000`, left 20 mm; fc: police sin-kei `00 fc 07d0 07d0 07d0 06a4
/// 05dc 0af0`, left 17 mm; bc: akita shiteiisi henkou `00 bc 07d0 09c4 09c4 09c4 0af0`, left 25 mm), where bit 0 is there or not. The one
/// not (police sin-torisage, 25 mm against 20 mm) is not explained. With bit 5 absent (dd: fukushima 458057), the left is Ichitaro's 30 mm.
fn view_margins(record: &[u8]) -> Option<Option<[Option<u16>; 4]>> {
    view_margins_and_start(record).map(|opt| opt.map(|(sides, _)| sides))
}

/// Parse `0x1002` margins and the post-margin start-page flag (`0x40`/`0x60` -> default 1,
/// `0x41` + `i32 BE` -> explicit signed start page; copies `f04`, `f05`).
fn view_margins_and_start(record: &[u8]) -> Option<Option<([Option<u16>; 4], Option<i32>)>> {
    let &first = record.first()?;
    if first & !0x90 != 0 {
        return Some(None);
    }
    let mut at = 1 + 2 * (usize::from(first & 0x10 != 0) + usize::from(first & 0x80 != 0));
    let &mask = record.get(at)?;
    if mask & 0x02 != 0 {
        return Some(None);
    }
    at += 1;
    let mut sides = [None; 4];
    for bit in [0, 2, 3, 4, 5, 6, 7] {
        if mask & (1 << bit) == 0 {
            continue;
        }
        let size = if bit == 0 { 1 } else { 2 };
        let raw = record.get(at..at + size)?;
        if (3..=6).contains(&bit) {
            sides[bit - 3] = Some(u16::from_be_bytes([raw[0], raw[1]]));
        }
        at += size;
    }
    let start = match record.get(at) {
        Some(&flag) if flag & 1 == 0 => Some(1),
        Some(_) => record.get(at + 1..at + 5).and_then(|b| b.try_into().ok()).map(i32::from_be_bytes),
        None => None,
    };
    Some(Some((sides, start)))
}

/// Read the explicitly stored lines-per-page field, without assuming a
/// default for unsupported record variants.
fn view_style_lines(data: &[u8]) -> Option<u16> {
    if data.get(..6)? != [0, 1, 0, 2, 0x10, 0] {
        return None;
    }
    let length = u32::from_be_bytes(data.get(6..10)?.try_into().ok()?) as usize;
    let end = 10usize.checked_add(length)?;
    if end > data.len() {
        return None;
    }
    let mut at = 10;
    let mut found = None;
    while at + 4 <= end {
        let tag = u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?);
        let len = u16::from_be_bytes(data.get(at + 2..at + 4)?.try_into().ok()?) as usize;
        at += 4;
        let stop = at.checked_add(len)?;
        if stop > end {
            return None;
        }
        if tag == 0x100d {
            let record = data.get(at..stop)?;
            let mask = *record.first()?;
            if mask & 0x02 == 0 || mask & !0x2b != 0 || mask & 0x28 == 0x28 || found.is_some() {
                return None;
            }
            let offset = 1 + usize::from(mask & 1 != 0);
            let bytes = record.get(offset..offset + 2)?;
            // Observed 0x08 follows the line count as a four-byte field;
            // its meaning is still unknown, but it does not shift the count.
            // Do not accept a truncated or otherwise unrecognized record.
            if mask & 0x08 != 0 && record.len() != offset + 2 + 4 {
                return None;
            }
            // K0290: 0x20 follows the line count with a byte n and n
            // big-endian four-byte values (seen: n = 8 or 12, in 62 public
            // documents with 0x22). What those values mean is not known;
            // they do not shift the count, which Ichitaro's own PDFs confirm
            // (the baselines are (page height - margins) / count apart).
            // Only the count is read. Never seen together with 0x08.
            if mask & 0x20 != 0 {
                let n = usize::from(*record.get(offset + 2)?);
                if record.len() != offset + 2 + 1 + 4 * n {
                    return None;
                }
            }
            let lines = u16::from_be_bytes([bytes[0], bytes[1]]);
            if !(2..=500).contains(&lines) {
                return None;
            }
            found = Some(lines);
        }
        at = stop;
    }
    (at == end).then_some(found).flatten()
}

/// Align two adjacent observed display-line grids using spans. This retains
/// every original cell boundary; it does not infer logical JTD merges.
fn merge_table_grids(previous: &mut FlowTable, next: &FlowTable) -> bool {
    fn edges(columns: &[i64]) -> Option<Vec<i64>> {
        let mut out = vec![0i64];
        for &width in columns {
            out.push(out.last()?.checked_add(width)?);
        }
        Some(out)
    }
    let Some(a) = edges(&previous.columns) else {
        return false;
    };
    let Some(b) = edges(&next.columns) else {
        return false;
    };
    if a.last() != b.last() {
        return false;
    }
    let mut grid = a.clone();
    grid.extend_from_slice(&b);
    grid.sort_unstable();
    grid.dedup();
    if grid.len() > 1025 {
        return false;
    }
    fn remap(rows: &mut [FlowRow], old: &[i64], grid: &[i64]) -> bool {
        for row in rows {
            let mut at = 0usize;
            for cell in &mut row.cells {
                let end = at + cell.span.max(1) as usize;
                if end >= old.len() {
                    return false;
                }
                let (Ok(start), Ok(stop)) =
                    (grid.binary_search(&old[at]), grid.binary_search(&old[end]))
                else {
                    return false;
                };
                cell.span = (stop - start) as u32;
                at = end;
            }
            if at != old.len() - 1 {
                return false;
            }
        }
        true
    }
    let mut merged = previous.clone();
    let mut incoming = next.rows.clone();
    if !remap(&mut merged.rows, &a, &grid) || !remap(&mut incoming, &b, &grid) {
        return false;
    }
    merged.columns = grid.windows(2).map(|pair| pair[1] - pair[0]).collect();
    merged.rows.extend(incoming);
    merged.resolve_borders();
    *previous = merged;
    true
}

/// Export the currently recognized model as DOCX. Unsupported JTD features
/// cannot be represented and the resulting file is not a lossless conversion.
pub fn export_docx(presentation: &Presentation) -> Result<Vec<u8>, Error> {
    let blank = ibis_formats::open(ibis_formats::blank_file(Kind::Document)?)?;
    let mut exported = presentation.clone();
    if let Some(flow) = exported.flow.as_mut() {
        let flow = std::sync::Arc::make_mut(flow);
        if let (Some(space), Some(size)) = (flow.page.char_space, flow.styles.defaults_run.size) {
            // Word stores the default size in half-points. Preserve the
            // source's full-width grid pitch after that unavoidable rounding.
            let rounded = (size + 25) / 50 * 50;
            flow.page.char_space = Some(space + (i64::from(size) - i64::from(rounded)) * 127);
        }
    }
    blank.source.save(&exported, ibis_formats::SaveOptions::default())
}

/// Export the currently recognized model as standalone UTF-8 HTML.
/// Unsupported JTD features are omitted, as with [`export_docx`].
pub fn export_html(presentation: &Presentation) -> Result<Vec<u8>, Error> {
    ibis_formats::docx_convert::export_docx_to_html(presentation)
}

/// Prefer the documented direction flag; the initial record remains an
/// imperfect compatibility heuristic for variants that cannot be decoded.
fn observed_vertical(data: &[u8]) -> bool {
    view_style_direction(data).unwrap_or(false)
}

/// Decode only the documented subset of the 1002 field masks. An unknown
/// preceding field makes the direction ambiguous instead of guessing its size.
fn view_style_direction(data: &[u8]) -> Option<bool> {
    if data.get(..6)? != [0, 1, 0, 2, 0x10, 0] {
        return None;
    }
    let length = u32::from_be_bytes(data.get(6..10)?.try_into().ok()?) as usize;
    let end = 10usize.checked_add(length)?;
    if end > data.len() {
        return None;
    }
    let mut cursor = 10;
    while cursor + 4 <= end {
        let tag = u16::from_be_bytes(data.get(cursor..cursor + 2)?.try_into().ok()?);
        let len = u16::from_be_bytes(data.get(cursor + 2..cursor + 4)?.try_into().ok()?) as usize;
        cursor += 4;
        let record_end = cursor.checked_add(len)?;
        if record_end > end {
            return None;
        }
        if tag == 0x1002 {
            let record = data.get(cursor..record_end)?;
            let mut at = 0usize;
            let m1 = *record.get(at)?;
            at += 1;
            if m1 & !0x90 != 0 {
                return None;
            }
            at += 2 * ((m1 & 0x10 != 0) as usize + (m1 & 0x80 != 0) as usize);
            let m2 = *record.get(at)?;
            at += 1;
            if m2 & !0xf9 != 0 {
                return None;
            }
            at += (m2 & 1 != 0) as usize
                + 2 * [3, 4, 5, 6, 7]
                    .iter()
                    .filter(|&&bit| m2 & (1 << bit) != 0)
                    .count();
            let m3 = *record.get(at)?;
            at += 1;
            if m3 & !0x51 != 0 {
                return None;
            }
            if m3 & 1 != 0 {
                // Six paired/local documents carry a signed 32-bit field
                // before the direction byte. Its meaning remains unknown.
                let value = i32::from_be_bytes(record.get(at..at + 4)?.try_into().ok()?);
                if !matches!(value, -3 | -1 | 0) {
                    return None;
                }
                at += 4;
            }
            let vertical = if m3 & 0x10 != 0 {
                let value = *record.get(at)?;
                at += 1;
                match value {
                    0 => false,
                    1 => true,
                    _ => return None,
                }
            } else {
                false
            };
            if m3 & 0x40 != 0 && record.get(at..at.checked_add(20)?).is_none() {
                return None;
            }
            return Some(vertical);
        }
        cursor = record_end;
    }
    None
}

/// K0290 (`K0290-0x20-grid-and-grow.md` R1): how a paragraph's line feed relates to the page's line grid,
/// tracked separately from `ParaFormat::snap` because Ichitaro 0x20 line-feed changes never disable the character grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LineFeedKind {
    #[default]
    Standard,
    Ratio,
    Fixed,
}

/// K0290 (`K0290-inline-0x406-cell-indent.md` R1): decoded inline `REC 0x00 0x406` table-cell indents in EMU.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CellIndent {
    left_after: i64,
    right_after: i64,
    left_first: i64,
}

/// K0290 (`K0290-0x26-halfcell-indent.md` R1 / `K0290-inline-0x406-cell-indent.md` R1): current section's
/// half-cell width in EMU, shared by `0x26 unit == 0` and inline `REC 0x00 0x406 unit == 0`.
fn half_cell_emu(size: u32, char_space: Option<i64>) -> i64 {
    (i64::from(size) * 127 + char_space.unwrap_or(0)).max(0) / 2
}

/// K0290 (`K0290-inline-0x406-cell-indent.md` R1, copies `j01`/`r01..r03`): decode a 14-unit inline
/// `REC 0x00 0x406` indent record (`unit == 0`: section half-cell; `unit == 1`: 1/100 mm).
fn cell_indent_record(payload: &[u16], size: u32, char_space: Option<i64>) -> Option<CellIndent> {
    let &[0, 0x56, 0, 0x406, 16, unit, la_lo, la_hi, ra_lo, ra_hi, lf_lo, lf_hi, _rf_lo, _rf_hi] = payload else {
        return None;
    };
    let scale = match unit {
        0 => half_cell_emu(size, char_space),
        1 => HUNDREDTH_MM,
        _ => return None,
    };
    let value = |lo: u16, hi: u16| i64::from((u32::from(lo) | (u32::from(hi) << 16)) as i32).max(0);
    Some(CellIndent {
        left_after: value(la_lo, la_hi).checked_mul(scale)?,
        right_after: value(ra_lo, ra_hi).checked_mul(scale)?,
        left_first: value(lf_lo, lf_hi).checked_mul(scale)?,
    })
}

/// K0290 (`K0290-footnote-stream.md` R2, copies `fn01..fn03`): body footnote reference
/// `REC 0x00 [0, 0x0e, 0, 0x187, 0x10, note_id]`.
fn footnote_ref_id(payload: &[u16]) -> Option<u16> {
    match payload {
        &[0, 0x0e, 0, 0x187, 0x10, id] if id != u16::MAX => Some(id),
        _ => None,
    }
}

/// K0290 (`K0290-footnote-stream.md` R1, copies `fn01..fn03`): `Footnote` stream entry header
/// `REC 0x00 [0, 0x0f, 0, 0xd87, 0x30, note_id]` (`0xffff` is the trailing `"Note"` sentinel).
fn footnote_entry_id(payload: &[u16]) -> Option<u16> {
    match payload {
        &[0, 0x0f, 0, 0xd87, 0x30, id] => Some(id),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Segment {
    /// K0290: a page style record in the text: a new section, on a new page, with the page style of this number (0: the document style's).
    PageStyle(u16),
    Text(String),
    StyledText(String, Box<FlowRunStyle>),
    /// A paragraph's format, its `0x20` line-feed kind (`LineFeedKind`), whether `c10` subrecord `0xa2 = [1, 1]` clamps a `GridMultiple` `0x8f` row up to the grid pitch, and any `0x0002` half-cell column count override.
    ParagraphFormat(ibis_doc_model::ParaFormat, LineFeedKind, bool, Option<u16>),
    /// K0290 (`K0290-inline-0x406-cell-indent.md` R1): inline `REC 0x00 0x406` cell indent in EMU.
    CellIndent(CellIndent),
    /// K0290 (`K0290-prop12-shading-and-outline.md` R2): halftone shading RGB from a `0x30` cell's `StyleSpan`.
    CellShading(Rgb),
    /// K0290 (`K0290-footnote-stream.md` R2): body footnote reference (`REC 0x00 0x187`) paired with its inline display mark.
    FootnoteRef {
        id: u16,
        mark: String,
        style: Box<FlowRunStyle>,
    },
    Ruby {
        base: String,
        reading: String,
        style: Box<FlowRunStyle>,
        ruby_size: u32,
    },
    PageBreak,
    /// The place in the text where the frame of this number is anchored (#80): the box of a frame placed on the paper goes on the page of this paragraph.
    FrameAnchor(u32),
    RowStart(u16),
    RowAlignment(ibis_doc_model::FlowAlign),
    RowRules(RuleLayout),
    CellStart(u16, u16, Option<ibis_doc_model::FlowAlign>),
    RowEnd,
    Table {
        cells: Vec<SourceCell>,
        total: u16,
        strips: bool,
        rules: Option<RuleLayout>,
        row_alignment: Option<ibis_doc_model::FlowAlign>,
    },
}

impl Segment {
    fn into_text(self, defaults: &FlowRunStyle) -> (String, FlowRunStyle) {
        match self {
            Self::Text(text) => (text, defaults.clone()),
            Self::StyledText(text, style) => (text, *style),
            _ => unreachable!("text segment"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RuleLayout {
    points: Vec<RulePoint>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct RulePoint {
    position: u16,
    flags: u16,
    partial: u16,
    link: u16,
    types: [u16; 4],
    linked_types: [u16; 4],
    colors: [Rgb; 4],
    linked_colors: [Rgb; 4],
}

type SourceCell = (u16, u16, Option<ibis_doc_model::FlowAlign>, Vec<Segment>);
type GridCell = (u16, u16, usize, usize, Option<ibis_doc_model::FlowAlign>, Vec<Segment>);

/// Adapt source spans to a rectangular Word grid without deleting narrow
/// spans or changing their text. Empty gap cells are representation padding,
/// not inferred source cells. Original declarations remain in inspect().
fn table_grid(
    cells: Vec<SourceCell>,
    rules: Option<&RuleLayout>,
    width: u16,
) -> (Vec<u16>, Vec<GridCell>) {
    let centers: Vec<u16> = rules
        .map(|r| r.points.iter().map(|p| p.position).collect())
        .unwrap_or_default();
    let mut grid = vec![0, width];
    let mut mapped = Vec::new();
    for (left, right, align, contents) in cells {
        let a = centers
            .iter()
            .copied()
            .filter(|c| *c <= left && left - c <= 2)
            .max()
            .unwrap_or(left);
        let b = centers
            .iter()
            .copied()
            .filter(|c| *c >= right && c - right <= 2)
            .min()
            .unwrap_or(right);
        grid.extend([a, b]);
        mapped.push((left, right, a, b, align, contents));
    }
    for i in 1..mapped.len() {
        if mapped[i - 1].3 > mapped[i].2 {
            mapped[i - 1].3 = mapped[i - 1].1;
            mapped[i].2 = mapped[i].0;
        }
    }
    grid.extend(mapped.iter().flat_map(|(_, _, a, b, _, _)| [*a, *b]));
    grid.extend(centers.into_iter().filter(|c| *c <= width));
    grid.sort_unstable();
    grid.dedup();
    let mut result = Vec::new();
    let mut cursor = 0;
    for (left, right, a, b, align, contents) in mapped {
        let start = grid.binary_search(&a).unwrap();
        let stop = grid.binary_search(&b).unwrap();
        if start > cursor {
            result.push((grid[cursor], grid[start], cursor, start, None, Vec::new()));
        }
        result.push((left, right, start, stop, align, contents));
        cursor = stop;
    }
    if cursor < grid.len() - 1 {
        result.push((grid[cursor], width, cursor, grid.len() - 1, None, Vec::new()));
    }
    (grid, result)
}

/// Parse the documented 008f form only when all lengths and the final width
/// agree. Unknown variants are left to the existing conservative preview.
fn parse_rules(payload: &[u16]) -> Option<RuleLayout> {
    if payload.len() < 7 || payload[0] == 0 || payload[1] != 0 || !payload.ends_with(&[0xffff, 0]) {
        return None;
    }
    let width = payload[0] as u32;
    let mut position = u32::from(payload[2]).checked_add(1)?;
    let values = &payload[3..payload.len() - 2];
    if values.is_empty() || values.len() % 4 != 0 && values.len() % 4 != 2 {
        return None;
    }
    let mut points = Vec::new();
    let mut i = 0;
    while i < values.len() {
        if position > width || points.len() >= 64 {
            return None;
        }
        let (flags, partial, link, advance, step) = if values.len() - i == 2 {
            (values[i], 0, 0, u32::from(values[i + 1]) + 1, 2)
        } else {
            (
                values[i],
                values[i + 1],
                values[i + 2],
                u32::from(values[i + 1]) + u32::from(values[i + 3]) + 2,
                4,
            )
        };
        points.push(RulePoint {
            position: position.try_into().ok()?,
            flags,
            partial,
            link,
            types: [1; 4],
            linked_types: [1; 4],
            colors: [Rgb::BLACK; 4],
            linked_colors: [Rgb::BLACK; 4],
        });
        position = position.checked_add(advance)?;
        i += step;
    }
    (position == width).then_some(RuleLayout { points })
}

/// K0290 V4: which edges of a grid cell are the table's own edge (left, right) of a padding cell: an empty cell `table_grid` puts between the
/// table's edge and the first or last source cell, whose edges are the grid's. Such an edge has a rule only where a rule point is on it.
fn filler_edges(cell: &GridCell, grid: &[u16]) -> [bool; 2] {
    let (left, right, start, stop, _, contents) = cell;
    let filler = contents.is_empty() && grid.get(*start) == Some(left) && grid.get(*stop) == Some(right);
    [filler && *start == 0, filler && *stop + 1 == grid.len()]
}

/// Map only whole-height and whole-cell lines. Mid-line, partial and
/// half-height rules need a different representation and are not invented.
///
/// K0290 V4: a rule point is one line. An edge takes the nearest point within 2 units; where both edges of a narrow cell take the same point, only
/// the nearer edge draws it (police 08: the padding cell of one unit between the table's edge and its box drew the box's rule again one unit
/// outside, which Ichitaro's PDF does not have). An edge of `outer` (`filler_edges`) takes only a point on it.
fn rule_cell_borders(
    layout: &RuleLayout,
    left: u16,
    right: u16,
    outer: [bool; 2],
    line: FlowBorder,
) -> [Option<Option<FlowBorder>>; 4] {
    let nearest = |edge: u16, exact: bool| {
        layout
            .points
            .iter()
            .enumerate()
            .filter(|(_, p)| p.position.abs_diff(edge) <= if exact { 0 } else { 2 })
            .min_by_key(|(_, p)| p.position.abs_diff(edge))
    };
    let (l, r) = match (nearest(left, outer[0]), nearest(right, outer[1])) {
        (Some((li, lp)), Some((ri, rp))) if li == ri => {
            let (from_left, from_right) = (lp.position.abs_diff(left), rp.position.abs_diff(right));
            (
                (from_left <= from_right).then_some((li, lp)),
                (from_right <= from_left).then_some((ri, rp)),
            )
        }
        found => found,
    };
    let full = |point: &RulePoint| point.flags & 0x30 != 0 && point.flags & 0x03 == 0x03;
    let bottom = match (l, r) {
        (Some((li, _)), Some((ri, _))) if ri > li => {
            let kind = layout.points[li].linked_types[3];
            let color = layout.points[li].linked_colors[3];
            layout.points[li..ri]
                .iter()
                .all(|point| {
                    point.partial == 0
                        && point.link & 0x08 != 0
                        && point.linked_types[3] == kind
                        && point.linked_colors[3] == color
                })
                .then(|| typed_border(line, kind, color))
        }
        _ => None,
    };
    [
        Some(None),
        Some(r.and_then(|(_, p)| {
            (full(p) && p.types[0] == p.types[1] && p.colors[0] == p.colors[1])
                .then(|| typed_border(line, p.types[0], p.colors[0]))
        })),
        Some(bottom),
        Some(l.and_then(|(_, p)| {
            (full(p) && p.types[0] == p.types[1] && p.colors[0] == p.colors[1])
                .then(|| typed_border(line, p.types[0], p.colors[0]))
        })),
    ]
}

fn rule_types(document: &DecodedText, position: usize) -> [u16; 4] {
    [1, 2, 3, 8].map(|id| {
        document
            .style(position)
            .and_then(|properties| properties.get(&id))
            .filter(|value| value.len() == 2)
            .map(|v| u16::from_be_bytes([v[0], v[1]]))
            .filter(|value| (1..=16).contains(value))
            .unwrap_or(1)
    })
}

/// K0290 (`K0290-table-rule-colors.md` R1): per-edge rule colors paired 1-to-1 with `rule_types`
/// (`[15, 16, 17, 20]` -> `[top-half vert, bottom-half vert, middle horiz, bottom horiz]`,
/// Windows COLORREF `0x00BBGGRR`; copies `b01..b04`). `0xffffffff` is unset default black on
/// `15..=17` and explicit white (`#ffffff`) on `20`.
fn rule_colors(document: &DecodedText, position: usize) -> [Rgb; 4] {
    [15, 16, 17, 20].map(|id| {
        document
            .style(position)
            .and_then(|properties| properties.get(&id))
            .and_then(|bytes| <[u8; 4]>::try_from(bytes.as_slice()).ok())
            .map(u32::from_be_bytes)
            .filter(|&v| id == 20 || v != u32::MAX)
            .map(|c| Rgb::from_rgb(c as u8, (c >> 8) as u8, (c >> 16) as u8))
            .unwrap_or(Rgb::BLACK)
    })
}

/// Base width (`kind == 1` thin rule) of an Ichitaro `0x8f` table rule in EMU (K0290
/// `K0290-table-rule-width-em16.md` R1): `em / 16` of the section base font size
/// (`1 hundredth-pt = 127 EMU`), falling back to `7_620 EMU` (`0.60 pt`) when `size == 0`.
fn rule_base_width(size: u32) -> i64 {
    if size > 0 {
        (i64::from(size) * 127 / 16).max(1)
    } else {
        7_620
    }
}

fn typed_border(mut line: FlowBorder, kind: u16, color: Rgb) -> FlowBorder {
    // Names are decoded; widths beyond the default are preview approximations.
    line.color = color;
    line.style = match kind {
        4..=6 | 9 => BorderStyle::Dashed,
        7 => BorderStyle::Double,
        8 => BorderStyle::Dotted,
        10 | 11 => BorderStyle::DotDash,
        12 | 13 => BorderStyle::Wave,
        14 => BorderStyle::DoubleWave,
        _ => BorderStyle::Single,
    };
    line.width *= match kind {
        2 | 5 => 2,
        3 | 6 => 3,
        _ => 1,
    };
    if kind == 16 {
        line.width = (line.width / 3).max(1);
    }
    line
}

/// Keep source-supported line fragments that cannot be represented as a
/// DOCX cell edge. Coordinates are relative to the entire display row.
fn rule_extra_lines(layout: &RuleLayout, width: u16, line: FlowBorder) -> Vec<FlowRowLine> {
    if width == 0 {
        return Vec::new();
    }
    let scale = |position: u32| -> u16 {
        ((position.min(u32::from(width)) * 10_000) / u32::from(width)) as u16
    };
    let mut result = Vec::new();
    for (index, point) in layout.points.iter().enumerate() {
        let x = scale(u32::from(point.position));
        if point.flags & 0x30 != 0 {
            let vertical = match point.flags & 3 {
                1 => Some((0, 5_000)),
                2 => Some((5_000, 10_000)),
                3 if point.types[0] != point.types[1] || point.colors[0] != point.colors[1] => Some((0, 5_000)),
                _ => None,
            };
            if let Some((y1, y2)) = vertical {
                let slot = if y1 == 0 { 0 } else { 1 };
                result.push(FlowRowLine {
                    x1: x,
                    y1,
                    x2: x,
                    y2,
                    border: typed_border(line, point.types[slot], point.colors[slot]),
                });
                if point.flags & 3 == 3 {
                    result.push(FlowRowLine {
                        x1: x,
                        y1: 5_000,
                        x2: x,
                        y2: 10_000,
                        border: typed_border(line, point.types[1], point.colors[1]),
                    });
                }
            }
        }
        let attached_rule = point.link & 0x30 != 0 && point.link & 3 != 0;
        if let Some(next) = layout.points.get(index + 1) {
            let end = scale(u32::from(next.position));
            if !attached_rule && point.link & 0x04 != 0 && end > x {
                result.push(FlowRowLine {
                    x1: x,
                    y1: 5_000,
                    x2: end,
                    y2: 5_000,
                    border: typed_border(line, point.linked_types[2], point.linked_colors[2]),
                });
            }
            // Whole bottom edges are already represented on cells. When a
            // partial span prevents that mapping, keep the linked segment.
            if !attached_rule && point.partial != 0 && point.link & 0x08 != 0 && end > x {
                result.push(FlowRowLine {
                    x1: x,
                    y1: 10_000,
                    x2: end,
                    y2: 10_000,
                    border: typed_border(line, point.linked_types[3], point.linked_colors[3]),
                });
            }
        }
        if point.partial != 0 {
            let own_end = scale(u32::from(point.position) + u32::from(point.partial) + 1);
            // K0290 A5: a part rule that ends at a vertical rule of its own (`attached_rule`) and is linked on (bit 0x04 for the middle, 0x08 for the
            // bottom) goes on to the next point, over the unit between that vertical rule and the point (tokushima 510969: the middle rule of the row
            // under 「生年月日」 is one line in Ichitaro's PDF; it stopped at the cell's right rule, 124, one unit short of the next point, 125).
            let end = |bit: u16| match layout.points.get(index + 1) {
                Some(next) if attached_rule && point.link & bit != 0 => scale(u32::from(next.position)).max(own_end),
                _ => own_end,
            };
            if point.flags & 0x04 != 0 && (attached_rule || point.link & 0x04 == 0) && end(0x04) > x {
                result.push(FlowRowLine {
                    x1: x,
                    y1: 5_000,
                    x2: end(0x04),
                    y2: 5_000,
                    border: typed_border(line, point.types[2], point.colors[2]),
                });
            }
            if point.flags & 0x08 != 0 && (attached_rule || point.link & 0x08 == 0) && end(0x08) > x {
                result.push(FlowRowLine {
                    x1: x,
                    y1: 10_000,
                    x2: end(0x08),
                    y2: 10_000,
                    border: typed_border(line, point.types[3], point.colors[3]),
                });
            }
        }
        // `b` can carry a vertical-rule class at the end of an item's own
        // line, independently of the next rule item.
        if point.link & 0x30 != 0 {
            let attached = scale(u32::from(point.position) + u32::from(point.partial) + 1);
            for (bit, y1, y2, kind, color) in [
                (1, 0, 5_000, point.linked_types[0], point.linked_colors[0]),
                (2, 5_000, 10_000, point.linked_types[1], point.linked_colors[1]),
            ] {
                if point.link & bit != 0 {
                    result.push(FlowRowLine {
                        x1: attached,
                        y1,
                        x2: attached,
                        y2,
                        border: typed_border(line, kind, color),
                    });
                }
            }
        }
    }
    result
}

/// Every source rule must be represented either by a cell edge or a row
/// segment. A full rule can sit inside a declared cell, and a cell's bottom
/// can consist of multiple line types; neither is a single cell border.
fn rule_row_lines(
    layout: &RuleLayout,
    width: u16,
    line: FlowBorder,
    cells: &[GridCell],
    grid: &[u16],
) -> Vec<FlowRowLine> {
    let mut lines = rule_extra_lines(layout, width, line);
    if width == 0 {
        return lines;
    }
    let scale = |p: u16| (u32::from(p.min(width)) * 10_000 / u32::from(width)) as u16;
    let edges: Vec<_> = cells
        .iter()
        .map(|cell @ (left, right, start, stop, _, _)| {
            (
                grid[*start],
                grid[*stop],
                rule_cell_borders(layout, *left, *right, filler_edges(cell, grid), line),
            )
        })
        .collect();
    for (i, point) in layout.points.iter().enumerate() {
        let x = scale(point.position);
        if point.flags & 0x30 != 0
            && point.flags & 3 == 3
            && point.types[0] == point.types[1]
            && point.colors[0] == point.colors[1]
        {
            let border = typed_border(line, point.types[0], point.colors[0]);
            let covered = edges.iter().any(|(left, right, borders)| {
                *left == point.position && borders[3] == Some(Some(border))
                    || *right == point.position && borders[1] == Some(Some(border))
            });
            if !covered {
                lines.push(FlowRowLine {
                    x1: x,
                    y1: 0,
                    x2: x,
                    y2: 10_000,
                    border,
                });
            }
        }
        let attached = point.link & 0x30 != 0 && point.link & 3 != 0;
        if point.partial == 0 && point.link & 8 != 0 && !attached {
            if let Some(next) = layout.points.get(i + 1) {
                let border = typed_border(line, point.linked_types[3], point.linked_colors[3]);
                let covered = edges.iter().any(|(left, right, borders)| {
                    *left <= point.position
                        && *right >= next.position
                        && borders[2] == Some(Some(border))
                });
                if !covered {
                    lines.push(FlowRowLine {
                        x1: x,
                        y1: 10_000,
                        x2: scale(next.position),
                        y2: 10_000,
                        border,
                    });
                }
            }
        }
    }
    lines
}

/// Decode the logical store before interpreting any text or record.
#[cfg(test)]
fn extract(bytes: &[u8]) -> Result<Vec<Segment>, Error> {
    extract_decoded(&decode::decode(bytes)?, &FlowRunStyle::default(), &[], None)
}

/// Inspect original logical units and record ranges without applying table
/// inference. Unknown properties and undecoded style tails remain available.
pub fn inspect(data: &[u8]) -> Result<DecodedText, Error> {
    let data = source_document(data)?;
    if !has_root_text(&data) {
        return decoded_sheets(&data).0.into_iter().next().ok_or_else(|| Error::new(NO_BODY));
    }
    decode::decode(&checked_stream(&data)?)
}

/// K0290 (`K0290-0x20-grid-and-grow.md` R1・R2): whether the lines of `paragraph` grow by their larger text (`FlowParagraph::exact_line_grows`)
/// in a document whose grid lines grow (`grow`, `grid_lines_grow`), unified for body paragraphs and table rows. Standard (`0`/`255`) and ratio
/// (`2..=6`/`9`) 0x20 feeds grow; fixed mm (`8`) and zero feed (`1`) do not. Decided from `feed_kind` without turning `ParaFormat::snap` off.
fn mark_grid_lines(paragraph: &mut ibis_doc_model::FlowParagraph, grow: bool, feed_kind: LineFeedKind) {
    paragraph.exact_line_grows = grow
        && matches!(paragraph.direct.line, Some(ibis_doc_model::LineHeight::Exact(feed)) if feed > 0)
        && matches!(feed_kind, LineFeedKind::Standard | LineFeedKind::Ratio);
}

/// K0290 (`K0290-tall-line-modes.md` R2・R3): how exact lines size for larger text from `0x1012` / `0x1013`.
/// Returns `(mode, lines_grow)`:
/// - `0x1012` absent/off or `0x1013` absent/off/`[_, 0xff, 0xff]` -> `(Continuous, true)`
/// - `0x1012 = [mask, 0, 1 | 2]` (`mask & 1 != 0`) with active `0x1013` -> `(GridMultiple, true)`
/// - `0x1012 = [mask, 0, 0]` (`mask & 1 != 0`) with active `0x1013` -> `(Proportional130, true)`
/// - Other active `0x1012` values -> `(Continuous, false)` (safe non-growing fallback).
fn grid_line_grow_mode(data: &[u8]) -> (ibis_doc_model::ExactLineGrowMode, bool) {
    use ibis_doc_model::ExactLineGrowMode;
    let records = view_records(data).unwrap_or_default();
    let find = |tag| records.iter().find(|(t, _)| *t == tag).map(|(_, value)| *value);
    let active_1013 = matches!(
        find(0x1013),
        Some(&[m, a, b, ..]) if m & 1 != 0 && !(a == 0xff && b == 0xff)
    );
    match find(0x1012) {
        Some(&[mask, 0, mode]) if mask & 1 != 0 => {
            if !active_1013 {
                (ExactLineGrowMode::Continuous, true)
            } else {
                match mode {
                    1 | 2 => (ExactLineGrowMode::GridMultiple, true),
                    0 => (ExactLineGrowMode::Proportional130, true),
                    _ => (ExactLineGrowMode::Continuous, false),
                }
            }
        }
        Some(&[mask, ..]) if mask & 1 != 0 => (ExactLineGrowMode::Continuous, false),
        _ => (ExactLineGrowMode::Continuous, true),
    }
}

/// K0290 (`K0290-prop12-shading-and-outline.md` R1, copy `ib02`): compute Ichitaro halftone
/// shading RGB from `StyleSpan prop 12` (1-byte density `1..=100`%) and `prop 16` (4-byte Windows
/// COLORREF `0x00BBGGRR`, absent or `0xffffffff` = default black), blended over white using
/// integer floor `((255 * (100 - d) + c * d) / 100) as u8`.
fn style_shading_rgb(properties: &std::collections::BTreeMap<u8, Vec<u8>>) -> Option<Rgb> {
    let flags = properties
        .get(&20)
        .and_then(|b| <[u8; 4]>::try_from(b.as_slice()).ok())
        .map(u32::from_be_bytes)
        .unwrap_or(0);
    if flags & 0x8000_0000 == 0 {
        return None;
    }
    let density = match properties.get(&12).map(Vec::as_slice) {
        Some(&[d]) if (1..=100).contains(&d) => u32::from(d),
        _ => return None,
    };
    let base = properties
        .get(&16)
        .and_then(|b| <[u8; 4]>::try_from(b.as_slice()).ok())
        .map(u32::from_be_bytes)
        .filter(|&v| v != u32::MAX)
        .map(|c| Rgb::from_rgb(c as u8, (c >> 8) as u8, (c >> 16) as u8))
        .unwrap_or(Rgb::BLACK);
    let blend = |c: u8| ((255 * (100 - density) + u32::from(c) * density) / 100) as u8;
    Some(Rgb::from_rgb(blend(base.r()), blend(base.g()), blend(base.b())))
}

fn run_style(document: &DecodedText, position: usize, defaults: &FlowRunStyle, fonts: &[FontRecord]) -> FlowRunStyle {
    let mut result = defaults.clone();
    let Some(properties) = document.style(position) else {
        return result;
    };
    let value = |id| {
        properties
            .get(&id)
            .and_then(|bytes| match bytes.as_slice() {
                [a, b] => Some(u16::from_be_bytes([*a, *b]) as u32),
                [a, b, c, d] => Some(u32::from_be_bytes([*a, *b, *c, *d])),
                _ => None,
            })
    };
    let flags = value(20).unwrap_or(0);
    if flags & 0x8000_0000 == 0 {
        return result;
    }
    if let Some(size) = value(2).and_then(hundredth_mm_to_size) {
        result.size = size;
    }
    // K0290: property 3 is the number in the font table of the kana and kanji face (0xffff: none, the default face stays). Ichitaro
    // 2026's PDFs: mhlw y-1 and y-6, whose default (0x1006) is ＭＳ ゴシック, draw their text of `3=0002` in ＭＳ 明朝, the font table's 2.
    if let Some(font) = value(3).filter(|n| *n != 0xffff).and_then(|n| fonts.iter().find(|font| u32::from(font.index) == n)) {
        result.east_asian_font = Some(font.drawn_face().to_string());
    }
    // K0290: properties 4 and 5 are the width and the height of the characters in percent of their size (0: 100). Ichitaro's PDFs:
    // seizo2yo draws the text of `4=32 5=64` at 10.8 pt in boxes 5.28 pt wide; aomori R3_sikin_seidou the text of `4=42 5=42` as
    // characters 66 % of the body's size. Word has a width (`w:w`) and a size, so the height is the size and the width is a share of it.
    let percent = |id| match properties.get(&id).map(Vec::as_slice) {
        Some(&[n]) if n != 0 => u32::from(n),
        _ => 100,
    };
    let (width, height) = (percent(4), percent(5));
    if (width, height) != (100, 100) {
        result.size = result.size * height / 100;
        result.scale = width * 100 / height;
    }
    // K0290 (`K0290-0x400a-and-prop18.md` R2, `K0290-prop20-bit23-and-rel-spacing.md` R1):
    // bits 8..9 (`flags & 0x300`) select character-spacing mode and bit 23 (`0x0080_0000`) turns grid spacing off (copy m04):
    // 0x000 = on the character grid (unless bit 23 is set);
    // 0x100 = off the grid + prop 18 as signed 1/1000 em of `result.size` (1/100 pt = 127 EMU; copy m05);
    // 0x200 = off the grid + prop 18 (signed i16 in 1/100 mm = HUNDREDTH_MM EMU; copies c01..c11 of alps_102 and c16..c18
    // of R3_sikin_seidou: 0x000 -> 11.04 pt, 0x200 + 0 -> 10.08 pt, 0x200 - 17 -> 9.60 pt);
    // 0x300 = off the grid (prop 18 ignored).
    result.snap_to_grid = (flags & 0x300 == 0) && (flags & 0x0080_0000 == 0);
    if let Some(raw) = value(18) {
        let val = i64::from(raw as u16 as i16);
        match flags & 0x300 {
            0x100 => result.spacing = i64::from(result.size) * 127 * val / 1000,
            0x200 => result.spacing = val * HUNDREDTH_MM,
            _ => {}
        }
    }
    // K0290 (`K0290-prop19-vertical-shift.md` R1, copies v01..v03):
    // prop 20 bit 12 (`0x1000`) enables prop 19 (signed i16 percent of `result.size`;
    // positive = lower, negative = raise), mapped to `FlowRunStyle::raise` (half-pt; positive = raise).
    if flags & 0x1000 != 0
        && let Some(raw) = value(19)
    {
        let val = i64::from(raw as u16 as i16);
        let num = -i64::from(result.size) * val * 2;
        result.raise = ((num + 5_000 * num.signum()) / 10_000) as i32;
    }
    result.bold = matches!((flags >> 26) & 3, 1 | 2);
    result.italic = matches!((flags >> 28) & 3, 1 | 2);
    // K0290 (`K0290-prop13-underline-styles.md` R1, copies `u01`/`u02`): map StyleSpan prop 13
    // underline kinds (`flags & 0x10 != 0`) to `UnderlineStyle`.
    if flags & 0x10 != 0
        && let Some(style) = value(13).and_then(|n| match n {
            1 => Some(ibis_doc_model::UnderlineStyle::Single),
            2 | 3 => Some(ibis_doc_model::UnderlineStyle::Thick),
            4 => Some(ibis_doc_model::UnderlineStyle::Dash),
            5 | 6 => Some(ibis_doc_model::UnderlineStyle::DashedHeavy),
            7 => Some(ibis_doc_model::UnderlineStyle::Double),
            8 => Some(ibis_doc_model::UnderlineStyle::DotDash),
            9 => Some(ibis_doc_model::UnderlineStyle::DashDotHeavy),
            10 => Some(ibis_doc_model::UnderlineStyle::DotDotDash),
            12 => Some(ibis_doc_model::UnderlineStyle::Wave),
            14 => Some(ibis_doc_model::UnderlineStyle::WavyHeavy),
            _ => None,
        })
    {
        result.underline = true;
        result.underline_style = style;
    } else {
        result.underline = false;
    }
    if let Some(color) = value(15).filter(|v| *v != u32::MAX) {
        result.color = Rgb::from_rgb(color as u8, (color >> 8) as u8, (color >> 16) as u8);
    }
    if let Some(shading) = style_shading_rgb(properties) {
        result.highlight = Some(shading);
    }
    // K0290 (`K0290-prop12-shading-and-outline.md` R1, copy `ib02`): `prop 10` and `prop 11`
    // (both 1-byte non-zero and `!= 0xff`, e.g. `0x14`/`0x10`; `0` and `0xff` are off, cf. `mext_1242588_006`)
    // enable Ichitaro whiteout/outline text.
    let has_outline_prop = |id| matches!(properties.get(&id).map(Vec::as_slice), Some(&[v]) if v != 0 && v != 0xff);
    if has_outline_prop(10) && has_outline_prop(11) {
        result.color = Rgb::WHITE;
    }
    if flags & 8 != 0 {
        result.color = Rgb::WHITE;
        result.highlight = Some(Rgb::BLACK);
    }
    result
}

fn append_text(
    document: &DecodedText,
    range: std::ops::Range<usize>,
    defaults: &FlowRunStyle,
    fonts: &[FontRecord],
    out: &mut Vec<Segment>,
) -> Result<(), Error> {
    if document.units[range.clone()]
        .iter()
        .any(|n| *n < 0x20 && !matches!(n, 9 | 10 | 13))
    {
        return Ok(());
    }
    let mut at = range.start;
    while at < range.end {
        let style = run_style(document, at, defaults, fonts);
        let index = document.styles.partition_point(|span| span.units.end <= at);
        let mut end = document.styles.get(index).map_or(range.end, |span| {
            if span.units.contains(&at) {
                span.units.end.min(range.end)
            } else {
                span.units.start.min(range.end)
            }
        });
        // A style boundary cannot divide a UTF-16 surrogate pair.
        if end < range.end
            && (0xd800..=0xdbff).contains(&document.units[end - 1])
            && (0xdc00..=0xdfff).contains(&document.units[end])
        {
            end += 1;
        }
        let text = document.text(at..end)?;
        if style.east_asian_font.as_deref().is_some_and(unit_mark::is_unit_mark_face) {
            push_unit_marks(&text, style, defaults, out);
        } else if !text.is_empty() {
            if style == FlowRunStyle::default() {
                out.push(Segment::Text(text));
            } else {
                out.push(Segment::StyledText(text, Box::new(style)));
            }
        }
        at = end;
    }
    Ok(())
}

/// K0290 A11, A12: the text of a run set in JustUnitMark, Ichitaro's symbol typeface (`unit_mark`): each character the table has is its Unicode
/// symbol, set in the face the run would have without the symbol typeface (`defaults`); the others stay in the typeface, as they were read.
fn push_unit_marks(text: &str, style: FlowRunStyle, defaults: &FlowRunStyle, out: &mut Vec<Segment>) {
    let mut plain = style.clone();
    plain.east_asian_font = defaults.east_asian_font.clone();
    let mut piece = String::new();
    let mut mapped = None;
    let mut flush = |piece: &mut String, mapped: Option<bool>| {
        if !piece.is_empty() {
            let style = if mapped == Some(true) { plain.clone() } else { style.clone() };
            out.push(Segment::StyledText(std::mem::take(piece), Box::new(style)));
        }
    };
    for c in text.chars() {
        let symbol = unit_mark::unit_mark(c);
        if mapped.is_some() && mapped != Some(symbol.is_some()) {
            flush(&mut piece, mapped);
        }
        mapped = Some(symbol.is_some());
        piece.push(symbol.unwrap_or(c));
    }
    flush(&mut piece, mapped);
}

/// The pieces of text of an inline (`I[0,1]`, `I[0,3]`), as ranges of the units. The text of a field (`I[0,3]` after the record
/// `R0x0 [0, 7, width, kind, 0]`, K0290) may hold a format record of its own (`0x1c class count … count 0 class 0x1f`, the form of the records
/// of the text, `decode::records`) and the opening of a field in it (`0x1c 1 7 0 selector 0x1d`; the two fields share the end): Ichitaro draws
/// the characters around them (法務局 001188799: 「建物の名称」 after a paragraph record of class 0x10; mext 1242587_001 and _010: a field after
/// a record of class 0, with its reading). They are left out and the rest is text. `None` when there is another control unit (the whole is
/// then left as `append_text` leaves it) or nothing is left out.
fn field_pieces(document: &DecodedText, range: std::ops::Range<usize>) -> Option<Vec<std::ops::Range<usize>>> {
    let units = &document.units[range.clone()];
    let mut at = 0;
    let mut pieces = Vec::new();
    let mut start = 0;
    while at < units.len() {
        if units[at] == 0x1c {
            let (class, count) = (units.get(at + 1).copied(), units.get(at + 2).map(|n| usize::from(*n)));
            let end = count.filter(|count| *count >= 7).and_then(|count| at.checked_add(count)).filter(|end| *end <= units.len());
            let end = match (class, end) {
                (Some(1), _) if count == Some(7) && units.get(at + 6) == Some(&0x1d) => at + 7,
                (Some(class), Some(end)) if class != 1 && units[end - 4..end] == [units[at + 2], 0, class, 0x1f] => end,
                _ => return None,
            };
            pieces.push(range.start + start..range.start + at);
            at = end;
            start = at;
            continue;
        }
        if units[at] < 0x20 && !matches!(units[at], 9 | 10 | 13) {
            return None;
        }
        at += 1;
    }
    if pieces.is_empty() {
        return None;
    }
    pieces.push(range.start + start..range.end);
    pieces.retain(|piece| !piece.is_empty());
    Some(pieces)
}

/// The text of an inline: its pieces (`field_pieces`), or the whole as `append_text` reads it.
fn append_field_text(
    document: &DecodedText,
    range: std::ops::Range<usize>,
    defaults: &FlowRunStyle,
    fonts: &[FontRecord],
    out: &mut Vec<Segment>,
) -> Result<(), Error> {
    match field_pieces(document, range.clone()) {
        Some(pieces) => pieces.into_iter().try_for_each(|piece| append_text(document, piece, defaults, fonts, out)),
        None => append_text(document, range, defaults, fonts, out),
    }
}

/// K0290 A7, A8: the width of a field of spread text (均等割付, the record `R0x0 [0, 7, width, kind, 0]` before an `I[0,3]`), with its unit in the top
/// bits (`SPREAD_CHARS`, `SPREAD_MM`), resolved to twips by `resolve_spreads` once the document's character pitch is known. The unit is the kind's:
/// 0x20d in twentieths of a character (tokushima 510969: 0x64, 「住所」 over five characters of its 11.34 pt pitch, 所 at 127.6 pt, 住 at 82.2 pt, in
/// Ichitaro's PDF: 4 pitches apart, the span ending a pitch past 所's start), 0x21d in hundredths of a millimetre (houmukyoku 001320161: 0x856,
/// 21.34 mm or 60.5 pt, 「存続期間」 from 56.6 to 105.0 pt, the last a pitch of 11.9 pt short of the end). `None` for another record.
fn spread_field(payload: &[u16]) -> Option<u32> {
    match payload {
        [0, 7, width, 0x20d, 0] if *width > 0 => Some(SPREAD_CHARS | u32::from(*width)),
        [0, 7, width, 0x21d, 0] if *width > 0 => Some(SPREAD_MM | u32::from(*width)),
        _ => None,
    }
}

/// The unit bits of a spread field's width before `resolve_spreads`: twentieths of a character, hundredths of a millimetre.
const SPREAD_CHARS: u32 = 1 << 30;
const SPREAD_MM: u32 = 1 << 29;

/// K0290 A7: the widths of the spread fields (`spread_field`) in twips (`w:fitText`): a character is the pitch of the character grid of the page the
/// paragraph is on (the size of the document's text and the grid's added pitch), or the run's size where the page has no character grid; a hundredth
/// of a millimetre is 1440 / 2540 twips. The layout spreads the characters so that the first starts at the field's start and the span is the width
/// (each character takes its pitch, so the last starts a pitch before the end, as Ichitaro's).
fn resolve_spreads(flow: &mut ibis_doc_model::FlowDocument) {
    let size = flow.styles.defaults_run.size;
    let pitch_of = |page: &ibis_doc_model::PageSetup| match (page.char_space, size, page.doc_grid_type) {
        (Some(space), Some(size), ibis_doc_model::DocGridType::LinesAndChars) => Some(space + i64::from(size) * 127),
        _ => None,
    };
    fn runs(blocks: &mut [Block], pitch: Option<i64>, depth: usize) {
        if depth > ibis_doc_model::MAX_TABLE_NESTING {
            return;
        }
        for block in blocks {
            match block {
                Block::Paragraph(paragraph) => {
                    for run in &mut paragraph.runs {
                        if let Some((width, id)) = run.style.fit_text {
                            let pitch = pitch.unwrap_or(i64::from(run.style.size) * 127);
                            let twips = if width & SPREAD_CHARS != 0 {
                                i64::from(width & !SPREAD_CHARS) * pitch / 12_700
                            } else if width & SPREAD_MM != 0 {
                                i64::from(width & !SPREAD_MM) * 1440 / 2540
                            } else {
                                continue;
                            };
                            run.style.fit_text = Some((twips.clamp(1, i64::from(u32::MAX >> 3)) as u32, id));
                        }
                        if let FlowRunKind::Shape(shape) = &mut run.kind
                            && let Some(body) = shape.text_body_mut()
                            && let Some(flow) = body.flow.as_mut()
                        {
                            runs(&mut std::sync::Arc::make_mut(flow).blocks, None, depth + 1);
                        }
                    }
                }
                Block::Table(table) => {
                    table.rows.iter_mut().for_each(|row| row.cells.iter_mut().for_each(|cell| runs(&mut cell.blocks, pitch, depth + 1)))
                }
            }
        }
    }
    // A paragraph is on the page of the first section break at or after it (`SectionSetup` of the paragraph that ends its section), else the
    // document's.
    let mut page = pitch_of(&flow.page);
    for at in (0..flow.body.len()).rev() {
        if let Block::Paragraph(paragraph) = &flow.body[at]
            && let Some(section) = &paragraph.section
        {
            page = pitch_of(&section.page);
        }
        runs(&mut flow.body[at..=at], page, 0);
    }
}

/// Whether the page break at `at` starts a page in Ichitaro (K0290 G1): something follows it other than the paragraph mark the text ends with, a
/// character, a space too (mext 1242587_003: a 0x0C and 33 spaces), a second mark (aomori seseturituR7), or the style record of the paragraph after
/// it (fukushima hanmani and syomani end with a 0x0C and a style record: their PDFs have a page with only the page number on it). A page style record
/// right after a 0x0C is the same break (hokkaido police 3-2 ends with a 0x0C, a page style record and a mark: two pages in Ichitaro's PDF).
fn makes_page(document: &DecodedText, at: usize) -> bool {
    use decode::{Record, RecordKind};
    let mut rest = &document.records[at + 1..];
    while let [Record { kind: RecordKind::Record { class: 0x20, payload }, .. }, after @ ..] = rest
        && matches!(&document.units[payload.clone()], [0, 16, _, 0, 1])
    {
        rest = after;
    }
    !matches!(rest, [] | [Record { kind: RecordKind::Control(10), .. }])
}

/// Whether the page style record at `at` is one past the first with nothing after it but paragraph marks, page breaks and page style records, and no
/// 0x0C next to it (K0290 G1).
fn trailing_page_style(document: &DecodedText, at: usize) -> bool {
    use decode::RecordKind;
    let records = &document.records;
    let page_style = |kind: &RecordKind| matches!(kind, RecordKind::Record { class: 0x20, payload } if matches!(&document.units[payload.clone()], [0, 16, _, 0, 1]));
    let form_feed = |i: Option<usize>| i.and_then(|i| records.get(i)).is_some_and(|r| matches!(r.kind, RecordKind::Control(12)));
    at > 0
        && !form_feed(at.checked_sub(1))
        && !form_feed(Some(at + 1))
        && records[at + 1..].iter().all(|r| matches!(r.kind, RecordKind::Control(10 | 12)) || page_style(&r.kind))
}

fn extract_decoded(
    document: &DecodedText,
    defaults: &FlowRunStyle,
    fonts: &[FontRecord],
    normal_pitch: Option<i64>,
) -> Result<Vec<Segment>, Error> {
    extract_decoded_with(document, defaults, fonts, normal_pitch, None, None)
}

/// Whether the record at `at` is a page style record `[0, 16, N, 0, 1]`.
fn is_page_style(document: &DecodedText, at: usize) -> bool {
    matches!(document.records.get(at).map(|r| &r.kind), Some(decode::RecordKind::Record { class: 0x20, payload }) if matches!(&document.units[payload.clone()], [0, 16, _, 0, 1]))
}

/// K0290 T1: whether the page style record at `at` is in the middle of the text (not the first record, and something other than paragraph marks, page
/// breaks and page style records follows it): it starts a section of its own.
fn switches_page_style(document: &DecodedText, at: usize) -> bool {
    use decode::RecordKind;
    at > 0
        && is_page_style(document, at)
        && !document.records[at + 1..].iter().enumerate().all(|(i, r)| matches!(r.kind, RecordKind::Control(10 | 12)) || is_page_style(document, at + 1 + i))
}

/// `extract_decoded`; with `sections` (the line pitch of each page style's grid, its type size, and its char_space), a page style record in the middle of the text is a
/// `Segment::PageStyle`, and the line feeds after it are of its grid's pitch and the text after it of its size where no record of the text sets one
/// (the document's own text: the sheets' records name the styles of their own `PageLayoutStyle`, which are not read).
fn extract_decoded_with(
    document: &DecodedText,
    defaults: &FlowRunStyle,
    fonts: &[FontRecord],
    mut normal_pitch: Option<i64>,
    mut char_space: Option<i64>,
    sections: Option<&dyn Fn(u16) -> (Option<i64>, FlowRunStyle, Option<i64>)>,
) -> Result<Vec<Segment>, Error> {
    use decode::RecordKind;
    // K0290 S1: the run style of the section the text is in (its size is the page style's: houmukyoku 1365861's p4 in 12 pt after a 10.5 pt page).
    let mut defaults = defaults.clone();
    let defaults = &mut defaults;
    let section_of = sections;
    let sections = section_of.is_some();
    let mut out = Vec::new();
    let mut records = document.records.iter().enumerate().peekable();
    // K0290: the paragraph that holds only the page style record the text opens with takes no line in Ichitaro: its PDFs draw what follows
    // on the first line of the page (法務局 001188799: the top rule of its first table 5.1 pt below the 10 mm margin, inside the first of its
    // 16.59 pt lines). It is not made.
    if page_style::body_page_style(document).is_some()
        && matches!(document.records.get(1).map(|record| &record.kind), Some(RecordKind::Control(10)))
    {
        records.next();
        records.next();
    }
    // K0290 A7: the width a field of spread text (均等割付, `R0x0 [0, 7, width, kind, 0]`) gives the inline after it (`I[0,3]`).
    let mut spread: Option<(u32, u32)> = None;
    // K0290 (`K0290-footnote-stream.md` R2): footnote reference id from `R0x0 [0, 0x0e, 0, 0x187, 0x10, id]` paired with the following `I[0,1]` mark.
    let mut pending_footnote: Option<u16> = None;
    while let Some((at, record)) = records.next() {
        let spread_here = spread.take();
        let footnote_here = pending_footnote.take();
        match &record.kind {
            RecordKind::Text => append_text(document, record.units.clone(), defaults, fonts, &mut out)?,
            RecordKind::Inline {
                selector: [0, 1 | 3],
                text,
            } => {
                if let Some(note_id) = footnote_here {
                    let style = run_style(document, text.start, defaults, fonts);
                    let mark = document.text(text.clone()).unwrap_or_default();
                    out.push(Segment::FootnoteRef {
                        id: note_id,
                        mark,
                        style: Box::new(style),
                    });
                    continue;
                }
                if let Some((_, next)) = records.peek() {
                    if let RecordKind::Inline {
                        selector: [1, 0x82],
                        text: reading,
                    } = &next.kind
                    {
                        // The base may be a field whose text holds a record (K0290, `field_pieces`): its characters are the base.
                        let base = field_pieces(document, text.clone()).unwrap_or_else(|| vec![text.clone()]);
                        let base_style = run_style(document, base.first().map_or(text.start, |piece| piece.start), defaults, fonts);
                        let reading_style = run_style(document, reading.start, defaults, fonts);
                        let valid = base
                            .iter()
                            .cloned()
                            .flatten()
                            .chain(reading.clone())
                            .all(|i| document.units[i] >= 0x20);
                        if valid {
                            let explicit_reading_size =
                                document.style(reading.start).is_some_and(|p| {
                                    p.get(&2)
                                        .is_some_and(|v| v.len() == 2 && v.as_slice() != [0, 0])
                                        && p.get(&20)
                                            .is_some_and(|v| v.len() == 4 && v[0] & 0x80 != 0)
                                });
                            let ruby_size = if explicit_reading_size {
                                reading_style.size
                            } else {
                                base_style.size / 2
                            };
                            out.push(Segment::Ruby {
                                base: base.iter().map(|piece| document.text(piece.clone())).collect::<Result<String, _>>()?,
                                reading: document.text(reading.clone())?,
                                style: Box::new(base_style),
                                ruby_size,
                            });
                        } else {
                            append_field_text(document, text.clone(), defaults, fonts, &mut out)?;
                        }
                        records.next();
                        continue;
                    }
                }
                let from = out.len();
                append_field_text(document, text.clone(), defaults, fonts, &mut out)?;
                if let Some(fit) = spread_here {
                    // The field's characters are spread over its width, as one span (`w:fitText`, its id the record's place).
                    for segment in &mut out[from..] {
                        if let Segment::Text(text) = segment {
                            *segment = Segment::StyledText(std::mem::take(text), Box::new(defaults.clone()));
                        }
                        if let Segment::StyledText(_, style) = segment {
                            style.fit_text = Some(fit);
                        }
                    }
                }
            }
            RecordKind::Record { class: 0, payload } => {
                let units = &document.units[payload.clone()];
                if let Some(number) = decode::frame_anchor(units) {
                    out.push(Segment::FrameAnchor(number));
                }
                if let Some(indent) = cell_indent_record(units, defaults.size, char_space) {
                    out.push(Segment::CellIndent(indent));
                }
                pending_footnote = footnote_ref_id(units);
                spread = spread_field(units).map(|width| (width, at as u32 + 1));
            }
            RecordKind::Record {
                class: 0x10,
                payload,
            } => {
                // Some old documents have empty ordinary headers. Keep their
                // source ranges; only complete TLV lists supply layout fields.
                if let Ok(items) = document.tlv(payload.clone()) {
                    let mut format = ibis_doc_model::ParaFormat::default();
                    // K0290 (`K0290-0x20-grid-and-grow.md` R1): 0x20 line-feed kind (`Standard`, `Ratio`, or `Fixed`).
                    let mut feed_kind = LineFeedKind::Standard;
                    // K0290 (`K0290-gridmultiple-table-rows.md` R1): `0xa2 = [1, 1]` clamps fixed-mm `0x8f` rows up to the grid pitch in `GridMultiple`.
                    let mut clamp_to_grid = false;
                    // K0290 (`K0290-para-0002-columns.md` R1): `0x0002 = [0, half_cells, 0]` overrides paragraph/row columns.
                    let mut col_half_cells: Option<u16> = None;
                    for (tag, range) in &items {
                        let values = &document.units[range.clone()];
                        match (*tag, values) {
                            (0x0002, [0, half_cells, 0]) if *half_cells > 0 => {
                                col_half_cells = Some(*half_cells);
                            }
                            (0x24, [value]) => {
                                format.align = match value {
                                    0 => Some(ibis_doc_model::FlowAlign::Left),
                                    1 => Some(ibis_doc_model::FlowAlign::Center),
                                    2 => Some(ibis_doc_model::FlowAlign::Right),
                                    _ => None,
                                }
                            }
                            (0x26, [unit, left, right, first, _]) => {
                                // K0290 L2: the indents are signed (fukushima 509546's first line is 65043, −4.93 mm); Ichitaro starts that line at
                                // the text's left edge (its PDF: 77.6 pt, the 27.4 mm margin), so the first line starts no further left than it.
                                let signed = |v: &u16| i32::from(*v as i16);
                                let (left, right, first) = (signed(left), signed(right), signed(first).max(0));
                                match unit {
                                    0 => {
                                        format.left_chars = Some(left * 50);
                                        format.right_chars = Some(right * 50);
                                        format.first_line_chars = Some((first - left) * 50);
                                        // K0290 (`K0290-0x26-halfcell-indent.md` R1, copies `i01..i03`): Ichitaro's
                                        // `0x26 unit == 0` uses the current section's half-cell width
                                        // `(section_size * 127 + section_char_space) / 2` for left/right/first_line.
                                        let half = half_cell_emu(defaults.size, char_space);
                                        format.left = Some(i64::from(left) * half);
                                        format.right = Some(i64::from(right) * half);
                                        format.first_line = Some(i64::from(first - left) * half);
                                    }
                                    1 => {
                                        format.left = Some(i64::from(left) * 360);
                                        format.right = Some(i64::from(right) * 360);
                                        format.first_line = Some(i64::from(first - left) * 360);
                                    }
                                    _ => {}
                                }
                            }
                            // K0290 R2: the record has two pairs (kind, value). Ichitaro sets the lines of the paragraph the first apart and the line
                            // after its last the second below it; a second of kind 0 or 255 is the page's own line feed, and then the paragraph's
                            // lines are still the page's grid lines, which grow by their larger text (`mark_grid_lines`). Its PDFs of copies of mext
                            // 1242587_023, whose last row (one line) is [5, 0, 0, 0]: the first pair at 2, 3 or 6 leaves every line where it was; the
                            // second at 2 (half of the 12.64 pt pitch) or 6 (three quarters) raises the text after the table 6.24 or 3.12 pt. Of
                            // pref_aomori kokkaiminasitodoke's [2, 0, 2, 0] row the second at 6 lowers what follows 4.68 pt (14.10 − 9.40), the first
                            // at 6 nothing; its paragraph [6, 0, 0, 0] of two lines has them 14.0 pt apart and the next line 18.9 pt below (the grid
                            // 18.81); fukushima seizo1reiyo6's [5, 0, 0, 0] has its three lines 8.1 and 7.9 pt apart (two thirds of 11.9).
                            (0x20, [first, first_value, second, second_value]) => {
                                let pitch = normal_pitch.unwrap_or(i64::from(defaults.size) * 127);
                                let feed = |kind: u16, value: u16| match kind {
                                    1 => Some(0),
                                    2 => Some(pitch / 2 / HUNDREDTH_MM * HUNDREDTH_MM),
                                    3 => Some(pitch / 3 / HUNDREDTH_MM * HUNDREDTH_MM),
                                    4 => Some(pitch / 4 / HUNDREDTH_MM * HUNDREDTH_MM),
                                    5 => Some(pitch * 2 / 3 / HUNDREDTH_MM * HUNDREDTH_MM),
                                    6 => Some(pitch * 3 / 4 / HUNDREDTH_MM * HUNDREDTH_MM),
                                    8 => Some(i64::from(value) * 360),
                                    9 => Some(pitch * i64::from(value) / 1000 / HUNDREDTH_MM * HUNDREDTH_MM),
                                    _ => None,
                                };
                                let (inner, last) = (feed(*first, *first_value), feed(*second, *second_value));
                                feed_kind = if last.is_none() {
                                    LineFeedKind::Standard
                                } else if matches!(second, 2..=6 | 9) && !matches!(first, 1 | 8) {
                                    LineFeedKind::Ratio
                                } else {
                                    LineFeedKind::Fixed
                                };
                                if let Some(line) = inner.or(last) {
                                    format.line = Some(ibis_doc_model::LineHeight::Exact(line));
                                    let after = last.unwrap_or(pitch) - line;
                                    if after != 0 {
                                        format.after = Some(after);
                                    }
                                }
                            }
                            (0xa2, [1, 1]) => {
                                clamp_to_grid = true;
                            }
                            _ => {}
                        }
                    }
                    let row_alignment = format.align;
                    let has_8f = items.iter().any(|(tag, _)| *tag == 0x8f);
                    if format != ibis_doc_model::ParaFormat::default() || clamp_to_grid || col_half_cells.is_some() || !has_8f {
                        out.push(Segment::ParagraphFormat(format, feed_kind, clamp_to_grid, col_half_cells));
                    }
                    for (tag, range) in items {
                        if tag == 0x8f {
                            let values = &document.units[range.clone()];
                            if let Some(width) = values.first().filter(|n| **n > 0) {
                                out.push(Segment::RowStart(*width));
                                if let Some(align) = row_alignment {
                                    out.push(Segment::RowAlignment(align));
                                }
                                // The TLV terminator belongs to the list, not
                                // the rule value. Legacy rule helper expects it.
                                let mut rules = values.to_vec();
                                rules.extend([0xffff, 0]);
                                if let Some(mut layout) = parse_rules(&rules) {
                                    let mut at = range.start + 3;
                                    for point in &mut layout.points {
                                        point.types = rule_types(document, at);
                                        point.colors = rule_colors(document, at);
                                        if at + 3 < range.end {
                                            point.linked_types = rule_types(document, at + 2);
                                            point.linked_colors = rule_colors(document, at + 2);
                                        }
                                        at += if range.end - at == 2 { 2 } else { 4 };
                                    }
                                    out.push(Segment::RowRules(layout));
                                }
                            }
                        }
                    }
                }
            }
            RecordKind::Record {
                class: 0x30,
                payload,
            } => {
                let values = &document.units[payload.clone()];
                // Flags describe continuation/closure, not whether a source
                // span exists. Retain all declared coordinates. The exact
                // flags remain available in the inspected source record.
                if let [0, left, right, align, _] = values {
                    push_cell_start(&mut out, document, record.units.start, *left, *right, *align);
                }
            }
            // K0290 (`K0290-compat15-wrap-and-0x30.md` R3): a 12-unit `0x30` cell record whose 12th
            // end-mark unit was overwritten by a non-`0x1f` unit (`pref_tokushima_lg_jp_598375`
            // @16540/@16590/@16618/@16726) is kept by `decode.rs` as `class: 0x8030` with diagnostic
            // (`#80 A05`). Recover its `CellStart` here when the 11-unit payload has valid
            // `[0x30, 12, 0, left, right, align, _, 12, 0, 0x30, _]` with `left <= right`.
            RecordKind::Record {
                class: 0x8030,
                payload,
            } => {
                if let [0x30, 12, 0, left, right, align, _, 12, 0, 0x30, _] = &document.units[payload.clone()]
                    && left <= right
                {
                    push_cell_start(&mut out, document, record.units.start, *left, *right, *align);
                }
            }
            RecordKind::Control(14) => out.push(Segment::RowEnd),
            // K0290 G1: a page break with nothing after it, or only the paragraph mark the text ends with, makes no page (houmukyoku 001188742,
            // mhlw y-10, akita noin1-2: their PDFs have no page for it).
            RecordKind::Control(12) if !makes_page(document, at) => {}
            // K0290 T6: a 0x0C right before a page style record that starts a section is the same break (houmukyoku 1189433: three of them, seven pages
            // in Ichitaro's PDF as without them).
            RecordKind::Control(12) if sections && switches_page_style(document, at + 1) => {}
            RecordKind::Control(12) => out.push(Segment::PageBreak),
            // K0290 G1: a page style record past the one the text opens with, with only paragraph marks and page breaks after it, is a page break
            // (aomori seseturituR7 ends with a record, two marks, a record and a mark: Ichitaro's PDF has a page after the first). One next to a 0x0C
            // is the same break as the 0x0C (houmukyoku 001189433). One in the middle of the text also changes the page's setup, which is not
            // read yet: it is left as it was.
            RecordKind::Record { class: 0x20, payload }
                if matches!(&document.units[payload.clone()], [0, 16, _, 0, 1]) && trailing_page_style(document, at) && makes_page(document, at) =>
            {
                out.push(Segment::PageBreak)
            }
            // K0290 T1: a page style record in the middle of the text starts a new page with its style (Ichitaro's PDFs: houmukyoku 1365861, saitama
            // 11800, police 01). The records 0, a line feed and N are one switch, to N (saitama 11800's four of them each start one page): the 0 and
            // its line feed are not made.
            RecordKind::Record { class: 0x20, payload } if sections && switches_page_style(document, at) => {
                if document.units[payload.clone()][2] == 0
                    && matches!(document.records.get(at + 1).map(|r| &r.kind), Some(RecordKind::Control(10)))
                    && switches_page_style(document, at + 2)
                {
                    records.next();
                } else {
                    let number = document.units[payload.clone()][2];
                    // K0290 T4: a line feed of a part of the line (0x20) is of the new grid's pitch (houmukyoku 1365883's style 6 pages: 13.7 pt
                    // apart in Ichitaro's PDF, the 11.0 pt of the first page's grid before).
                    if let Some((pitch, next_defaults, next_char_space)) = section_of.map(|section| section(number)) {
                        normal_pitch = pitch.or(normal_pitch);
                        *defaults = next_defaults;
                        char_space = next_char_space;
                    }
                    out.push(Segment::PageStyle(number));
                }
            }
            RecordKind::Control(10) => {
                let style = run_style(document, record.units.start, defaults, fonts);
                if style != *defaults {
                    out.push(Segment::StyledText("\n".into(), Box::new(style)));
                } else {
                    out.push(Segment::Text("\n".into()));
                }
            }
            RecordKind::Control(9 | 13) => out.push(Segment::Text(
                char::from_u32(u32::from(document.units[record.units.start]))
                    .unwrap()
                    .to_string(),
            )),
            _ => {}
        }
    }
    if !document.units.is_empty()
        && !out.iter().any(|segment| match segment {
            Segment::Text(text) | Segment::StyledText(text, _) => !text.trim().is_empty(),
            Segment::Ruby { base, .. } => !base.trim().is_empty(),
            Segment::RowRules(_) => true,
            _ => false,
        })
    {
        return Err(Error::new(NO_VISIBLE_CONTENT));
    }
    Ok(out)
}

/// Reconstruct only complete, ordered cell runs. Borders and physical widths
/// are preview approximations; source stroke styles and units remain unknown.
fn table_candidates(segments: Vec<Segment>) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut iter = segments.into_iter().peekable();
    while let Some(segment) = iter.next() {
        let Segment::RowStart(total) = segment else {
            out.push(segment);
            continue;
        };
        let mut original = vec![Segment::RowStart(total)];
        while let Some(next) = iter.peek() {
            if matches!(next, Segment::RowStart(_)) {
                break;
            }
            let end = matches!(next, Segment::RowEnd);
            original.push(iter.next().unwrap());
            if end {
                break;
            }
        }
        // A frame's anchor inside a row does not make the row something else: it goes before the table.
        out.extend(original.iter().filter(|part| matches!(part, Segment::FrameAnchor(_))).cloned());
        original.retain(|part| !matches!(part, Segment::FrameAnchor(_)));
        let mut cells: Vec<SourceCell> = Vec::new();
        let mut rules = None;
        let mut row_alignment = None;
        let mut valid = matches!(original.last(), Some(Segment::RowEnd));
        for part in &original[1..] {
            match part {
                Segment::CellStart(a, b, align) => {
                    if a > b || *b > total || cells.len() >= 64 {
                        valid = false;
                    } else if let Some(prev) = cells.last_mut()
                        && prev.1 > *a
                    {
                        // K0290 (`K0290-overlap-cell-and-0x4006-font.md` R1, copy `ib01`): Ichitaro keeps a
                        // `0x8f` row whose cell right edge overlaps the next cell's left edge (`prev.0 <= a < prev.1`)
                        // by clamping the preceding cell's right edge to `a`; out-of-order starts (`prev.0 > a`) stay invalid.
                        if rules.is_some() && prev.0 <= *a {
                            prev.1 = *a;
                        } else {
                            valid = false;
                        }
                    }
                    cells.push((*a, *b, *align, Vec::new()));
                }
                Segment::RowRules(value) if cells.is_empty() && rules.is_none() => {
                    rules = Some(value.clone());
                }
                Segment::RowAlignment(value) if cells.is_empty() && row_alignment.is_none() => {
                    row_alignment = Some(*value);
                }
                Segment::RowEnd => {}
                Segment::Text(_)
                | Segment::StyledText(..)
                | Segment::Ruby { .. }
                | Segment::PageBreak
                | Segment::CellIndent(_)
                | Segment::CellShading(_)
                | Segment::FootnoteRef { .. } => {
                    if let Some(cell) = cells.last_mut() {
                        cell.3.push(part.clone());
                    } else {
                        valid = false;
                    }
                }
                _ => valid = false,
            }
        }
        let visible = cells.iter().any(|c| {
            c.3.iter().any(|s| {
                matches!(s, Segment::Text(t) | Segment::StyledText(t, _) if !t.trim().is_empty())
                    || matches!(s, Segment::Ruby { .. })
            })
        });
        // Zero-width empty declarations are cursor/blank-line markers. They
        // do not define a zero-width Word cell, but the display row remains.
        cells.retain(|(left, right, _, content)| {
            if left != right { return true; }
            if content.iter().any(|s| {
                !matches!(s, Segment::CellIndent(_) | Segment::CellShading(_))
                    && !matches!(s, Segment::Text(t) | Segment::StyledText(t, _) if t.trim().is_empty())
            }) {
                valid = false;
            }
            false
        });
        if valid && rules.is_some() {
            if cells.is_empty() {
                cells.push((0, total, None, Vec::new()));
            }
            out.push(Segment::Table {
                cells,
                total,
                strips: true,
                rules,
                row_alignment,
            });
            continue;
        }
        if valid && cells.len() >= 2 && visible {
            out.push(Segment::Table {
                cells,
                total,
                strips: false,
                rules,
                row_alignment,
            });
        } else {
            out.extend(original);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K0290 A5/A10 (`tasks/doc/test-design/K0290-table-look.md`): a part rule that ends at a vertical rule of its own and is linked on reaches the next
    /// point (tokushima 510969's row under 「生年月日」: the point at 116 of a row 160 wide, a part of 7 with its vertical rule at 124, the next point
    /// at 125); one not linked on stops at its vertical rule.
    #[test]
    fn k0290_a5_a_linked_part_rule_reaches_the_next_point() {
        let point = |position, flags, partial, link| RulePoint {
            position,
            flags,
            partial,
            link,
            types: [1; 4],
            linked_types: [1; 4],
            colors: [Rgb::BLACK; 4],
            linked_colors: [Rgb::BLACK; 4],
        };
        let line = FlowBorder { width: 7620, color: Rgb::BLACK, style: BorderStyle::Single, space: 0, art: None, auto: false, theme: None };
        let middle = |layout: &RuleLayout| -> Vec<(u16, u16)> {
            rule_extra_lines(layout, 160, line).iter().filter(|l| l.y1 == 5_000 && l.y2 == 5_000).map(|l| (l.x1, l.x2)).collect()
        };
        let scale = |p: u32| (p * 10_000 / 160) as u16;
        let linked = RuleLayout { points: vec![point(116, 0x14, 7, 0x15), point(125, 0x14, 0, 0x24), point(128, 0x23, 0, 0)] };
        assert!(middle(&linked).contains(&(scale(116), scale(125))), "{:?}", middle(&linked));
        let unlinked = RuleLayout { points: vec![point(116, 0x14, 7, 0x11), point(125, 0x14, 0, 0x24), point(128, 0x23, 0, 0)] };
        assert!(middle(&unlinked).contains(&(scale(116), scale(124))), "{:?}", middle(&unlinked));
    }

    #[test]
    fn full_and_mixed_rules_are_drawn_once_even_inside_a_cell() {
        let point = |position, link, bottom| RulePoint {
            position,
            flags: 0x13,
            partial: 0,
            link,
            types: [1; 4],
            linked_types: [1, 1, 1, bottom],
            colors: [Rgb::BLACK; 4],
            linked_colors: [Rgb::BLACK; 4],
        };
        let mut layout = RuleLayout {
            points: vec![point(10, 8, 1), point(30, 8, 2), point(50, 0, 1)],
        };
        let line = FlowBorder {
            width: 7620,
            color: Rgb::BLACK,
            style: BorderStyle::Single,
            space: 0,
            art: None, auto: false, theme: None
        };
        let cells = vec![(12, 48, 0, 2, None, Vec::new())];
        let grid = [10, 30, 50];
        let lines = rule_row_lines(&layout, 100, line, &cells, &grid);
        assert_eq!(lines.len(), 3);
        assert!(
            lines
                .iter()
                .any(|l| (l.x1, l.y1, l.x2, l.y2) == (3000, 0, 3000, 10000))
        );
        let bottoms: Vec<_> = lines
            .iter()
            .filter(|l| l.y1 == 10000 && l.y2 == 10000)
            .collect();
        assert_eq!(bottoms.len(), 2);
        assert_ne!(bottoms[0].border.width, bottoms[1].border.width);
        layout.points[1].linked_types[3] = 1;
        let lines = rule_row_lines(&layout, 100, line, &cells, &grid);
        assert_eq!(
            lines.len(),
            1,
            "the uniform bottom is already a cell border"
        );
    }

    /// A DocumentViewStyles stream of these records.
    fn view_stream(records: &[(u16, &[u8])]) -> Vec<u8> {
        let mut body = Vec::new();
        for (tag, value) in records {
            body.extend(tag.to_be_bytes());
            body.extend((value.len() as u16).to_be_bytes());
            body.extend(*value);
        }
        let mut styles = vec![0, 1, 0, 2, 0x10, 0];
        styles.extend((body.len() as u32).to_be_bytes());
        styles.extend(body);
        styles
    }

    /// K0290 A5: the 0x1007 records Ichitaro 2026 saved for the items of 書式→文書スタイル→体裁→欧文体裁 (a copy of police 4-2, one item
    /// turned at a time; police 1-2 and mhlw y-7 as they are), read as the screen shows them.
    #[test]
    fn western_layout_items_decide_the_room_between_kanji_and_letters() {
        let new_version: &[u8] = &[0, 0, 0x10, 0, 0x33];
        let room = |record: &[u8], version: Option<&[u8]>| {
            let mut records = vec![(0x1007, record)];
            records.extend(version.map(|v| (0x1011, v)));
            kanji_alphanumeric_room(&view_stream(&records))
        };
        // police 4-2: 欧文扱い off (byte of bit 2 = 0a), 和欧文間スペース on (no byte of bit 1).
        assert!(!room(&[0x84, 7, 0, 0, 0x84, 0x0a, 7, 5, 1, 1, 0], Some(new_version)));
        // 欧文扱い turned on: 0a -> 0b.
        assert!(room(&[0x84, 7, 0, 0, 0x84, 0x0b, 7, 5, 1, 1, 0], Some(new_version)));
        // Then 和欧文間スペース turned off: bit 1 with 07 (0x08 cleared).
        assert!(!room(&[0x84, 7, 0, 0, 0x86, 7, 0x0b, 7, 5, 1, 1, 0], Some(new_version)));
        // 欧文密着 off instead (0d, 0x02 cleared) keeps the room.
        assert!(room(&[0x84, 7, 0, 0, 0x86, 0x0d, 0x0b, 7, 5, 1, 1, 0], Some(new_version)));
        // police 1-2: neither byte; its 0x1011 starts 00 00 10 and its screen has both on.
        assert!(room(&[0x84, 7, 0, 0, 0x80, 7, 5, 1, 1, 0], Some(new_version)));
        // mhlw y-7: neither byte; its 0x1011 starts 00 00 18 and its screen has 欧文扱い off. No 0x1011: off as well.
        assert!(!room(&[0x84, 7, 0, 0, 0x80, 7, 5, 1, 1, 0], Some(&[0, 0, 0x18, 0, 0, 0, 0])));
        assert!(!room(&[0x84, 7, 0, 0, 0x80, 7, 5, 1, 1, 0], None));
        // y-7 saved again with 欧文扱い off and then on: 08 and 09.
        assert!(!room(&[0x84, 7, 0, 0, 0x84, 8, 7, 5, 1, 1, 0], Some(&[0, 0, 0x18, 0, 0, 0, 0])));
        assert!(room(&[0x84, 7, 0, 0, 0x84, 9, 7, 5, 1, 1, 0], Some(&[0, 0, 0x18, 0, 0, 0, 0])));
        // The first mask 0x80 has no byte before the two (city_akita noin1-2: bit 1 = 09, bit 2 = 8a).
        assert!(!room(&[0x80, 0, 0, 0x86, 9, 0x8a, 7, 4, 1, 8, 2], Some(new_version)));
        // sin-torisage: bits 0 to 2 (00, 04, 08): 和欧文間スペース off.
        assert!(!room(&[0x84, 1, 0, 0, 7, 0, 4, 8, 0x72, 3, 2, 2, 2, 8, 0], None));
        // Not read: an unknown first mask, a cut record, no record. The room stays.
        assert!(room(&[0x85, 7, 0, 0, 0x84, 0x0a], Some(new_version)));
        assert!(room(&[0x84, 7, 0, 0], Some(new_version)));
        assert!(kanji_alphanumeric_room(&view_stream(&[(0x1011, new_version)])));
    }

    /// K0290 O2 / R17-T1 (`tasks/doc/test-design/K0290-oikomi.md`, `K0290-ichitaro-oikomi.md` R1):
    /// the 和文体裁 items of the 0x1007 record map cleanly to 3 states without model changes:
    /// - ぶら下げ ON (`m3[0]` absent, or absent/unrecognized record; takes precedence over 追い込み, `o03 == o04`):
    ///   `overflow_punct = true`, `direct.overflow_punct != Some(false)`, `compress_punctuation = false`.
    /// - 追い込み ON (`m3[0] == Some(1)`, `m2[7]` present, `[1, 4, 5, 6]` absent; `o01`, `o01b`):
    ///   `overflow_punct = false`, `direct.overflow_punct = Some(false)`, `compress_punctuation = true`.
    /// - 追い出し (`y5-noi`, `y5-nok`, `y5-nor`; `o02`):
    ///   `overflow_punct = false`, `direct.overflow_punct = Some(false)`, `compress_punctuation = false`.
    #[test]
    fn japanese_layout_items_decide_whether_a_line_end_stop_stays_on_the_line() {
        let read_with = |records: &[(u16, &[u8])]| {
            let units: Vec<u16> = "あいう。".encode_utf16().collect();
            let input = ibis_ooxml::cfb::write(&[
                ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units)),
                ibis_ooxml::cfb::Item::stream("DocumentViewStyles", view_stream(records)),
            ]);
            let flow = read(&input).unwrap().flow.unwrap();
            let Some(Block::Paragraph(p)) = flow.body.first() else { panic!("paragraph") };
            (p.overflow_punct, p.direct.overflow_punct, flow.compress_punctuation)
        };
        let read_1007 = |record: &[u8]| read_with(&[(0x1007, record)]);
        // y5-base / o01: 追い込み on (m2[7]=7), ぶら下げ off (m3[0]=1) -> squeeze mode.
        assert_eq!(read_1007(&[0x84, 7, 0, 0, 0x84, 0, 7, 5, 1, 1, 0]), (false, Some(false), true));
        // o03 / o05: 追い込み on (m2[7]=7), ぶら下げ on (m3[0] absent) -> both flags independent (hanging still takes precedence for stops, `o03 == o04`, while off-grid straddle can squeeze, `o05`).
        assert_eq!(read_1007(&[0x84, 7, 0, 0, 0x84, 0, 7, 4, 1, 0]), (true, None, true));
        // alps_203: 追い込み on (m2[7]=7), ぶら下げ on (m3[0] absent), 括弧半角 (m3[1]=1) -> both flags on.
        assert_eq!(read_1007(&[0x84, 7, 0, 0, 0x84, 0, 7, 6, 1, 1, 0]), (true, None, true));
        // y5-bura / o04 / r04: 追い込み off, ぶら下げ on (m3[0] absent) -> hanging only, squeeze off.
        let o04 = read_1007(&[0x84, 7, 0, 0, 4, 8, 4, 1, 0]);
        assert!(o04.0 && o04.1 != Some(false) && !o04.2, "o04 hanging: {o04:?}");
        // y5-noi / o02: 追い込み off, ぶら下げ off -> push-out (追い出し).
        assert_eq!(read_1007(&[0x84, 7, 0, 0, 4, 8, 5, 1, 1, 0]), (false, Some(false), false));
        // y5-nok: 禁則処理 off (m3[0]=0) -> push-out.
        assert_eq!(read_1007(&[0x84, 7, 0, 0, 4, 8, 0x77, 0, 3, 1, 2, 2, 2, 0]), (false, Some(false), false));
        // y5-nor: 追い込み on, 括弧類の重なり処理 off (m3[1,4,5,6] = 3,2,2,2) -> push-out.
        assert_eq!(read_1007(&[0x84, 7, 0, 0, 0x84, 8, 7, 0x77, 1, 3, 1, 2, 2, 2, 0]), (false, Some(false), false));
        // Second mask bits 5,6 set: m3[0] absent -> hanging; m3[0]=1 -> push-out.
        let m56_hang = read_1007(&[0x84, 0, 0, 0, 0x67, 0, 2, 0, 2, 2, 0x76, 3, 1, 2, 2, 2, 0]);
        assert!(m56_hang.0 && m56_hang.1 != Some(false) && !m56_hang.2, "m56_hang: {m56_hang:?}");
        assert_eq!(
            read_1007(&[0x84, 0, 0, 0, 0x67, 0, 2, 0, 2, 2, 0x77, 1, 3, 1, 2, 2, 2, 0]),
            (false, Some(false), false)
        );
        // Absent 0x1007 or unknown/truncated mask -> default hanging.
        for rec in [
            vec![(0x1011u16, &[0u8, 0, 0x10][..])],
            vec![(0x1007, &[0x84, 7, 0, 0, 0x0c, 0, 0, 5, 1, 1, 0])],
            vec![(0x1007, &[0x84, 7, 0, 0, 4, 8, 5, 1])],
            vec![(0x1007, &[0x85, 7, 0, 0, 4, 8, 5, 1, 1, 0])],
        ] {
            let r = read_with(&rec);
            assert!(r.0 && r.1 != Some(false) && !r.2, "fallback hanging: {r:?}");
        }
    }

    fn font_styles(primary: u16, secondary: u16) -> Vec<u8> {
        let mut value = vec![7];
        value.extend(393u32.to_be_bytes());
        value.extend(primary.to_be_bytes());
        value.extend(secondary.to_be_bytes());
        let mut record = vec![0x10, 6];
        record.extend((value.len() as u16).to_be_bytes());
        record.extend(value);
        let mut styles = vec![0, 1, 0, 2, 0x10, 0];
        styles.extend((record.len() as u32).to_be_bytes());
        styles.extend(record);
        styles
    }

    #[test]
    fn root_text_and_omitted_sheets_and_objects_are_identified_separately() {
        use ibis_ooxml::cfb::Item;
        let data = ibis_ooxml::cfb::write(&[
            Item::storage("ObjectSheets"),
            Item::storage("ObjectSheets/DocSheet"),
            Item::storage("ObjectSheets/DocSheet/DOCS_0001"),
            Item::stream("ObjectSheets/DocSheet/DOCS_0001/DocumentText", decode::fixture(&[0x4e59])),
            Item::stream("DocumentText", decode::fixture(&[0x7532])),
            Item::storage("Embedding 1"),
        ]);
        // The sheet's text is read after the body's (#80); only a sheet that cannot be read is left out.
        let omission = omitted_content(&data).unwrap();
        assert_eq!(omission, OmittedContent { additional_sheets: 0, embedded_objects: 1, layout_texts: 0, unplaced_frames: 0 });
        let decoded = inspect(&data).unwrap();
        assert!(decoded.units.contains(&0x7532));
        assert!(!decoded.units.contains(&0x4e59));
    }


    fn html_of(data: &[u8]) -> String {
        String::from_utf8(export_html(&read(data).unwrap()).unwrap()).unwrap()
    }

    fn sheet_container(root: Option<&[u16]>, sheets: &[(&str, &[u16])]) -> Vec<u8> {
        use ibis_ooxml::cfb::Item;
        let mut items = Vec::new();
        if !sheets.is_empty() {
            items.push(Item::storage("ObjectSheets"));
            items.push(Item::storage("ObjectSheets/DocSheet"));
        }
        let paths: Vec<(String, String)> = sheets.iter().map(|(name, _)| (format!("ObjectSheets/DocSheet/{name}"), format!("ObjectSheets/DocSheet/{name}/DocumentText"))).collect();
        for ((storage, stream), (_, units)) in paths.iter().zip(sheets) {
            items.push(Item::storage(storage));
            items.push(Item::stream(stream, decode::fixture(units)));
        }
        if let Some(units) = root {
            items.push(Item::stream("DocumentText", decode::fixture(units)));
        }
        ibis_ooxml::cfb::write(&items)
    }

    /// #80 A01 / A03 (1): a document whose body is in a document sheet only (the root has no `DocumentText`) is read from the sheet.
    #[test]
    fn a_document_whose_body_is_in_a_sheet_is_read() {
        let data = sheet_container(None, &[("DOCS_0000", &[0x7532, 0x4e59])]);
        assert!(is_jtd(&data));
        assert_eq!(inspect(&data).unwrap().units, vec![0x7532, 0x4e59]);
        assert!(html_of(&data).contains("甲乙"));
        assert_eq!(omitted_content(&data).unwrap().additional_sheets, 0);
    }

    /// K0290 L3 (`tasks/doc/test-design/K0290-left-edge.md`, R1): a document with no text of its own and no sheet in front shows its first sheet's
    /// text, laid out with that sheet's view styles (paper, margins) and font table, not the root's (fukushima 458070).
    #[test]
    fn k0290_l3_the_first_sheet_shown_brings_its_page_and_fonts() {
        use ibis_ooxml::cfb::Item;
        let styles = |top: u16, left: u16, face: u16| {
            let mut margins = vec![0, 0x78];
            for side in [top, 3000, left, 3000] {
                margins.extend(side.to_be_bytes());
            }
            margins.push(0);
            let mut text = vec![7];
            text.extend(393u32.to_be_bytes());
            text.extend(face.to_be_bytes());
            text.extend(face.to_be_bytes());
            let mut records = Vec::new();
            for (tag, value) in [(0x1002u16, margins), (0x1006, text)] {
                records.extend(tag.to_be_bytes());
                records.extend((value.len() as u16).to_be_bytes());
                records.extend(value);
            }
            let mut out = vec![0, 1, 0, 2, 0x10, 0];
            out.extend((records.len() as u32).to_be_bytes());
            out.extend(records);
            out
        };
        let data = ibis_ooxml::cfb::write(&[
            Item::stream("DocumentViewStyles", styles(3000, 3000, 9)),
            Item::stream("Font", font::fixture(&[(9, "ＭＳ ゴシック", 400, false)])),
            Item::storage("ObjectSheets"),
            Item::storage("ObjectSheets/DocSheet"),
            Item::storage("ObjectSheets/DocSheet/DOCS_0000"),
            Item::stream("ObjectSheets/DocSheet/DOCS_0000/DocumentText", decode::fixture(&[0x7532])),
            Item::stream("ObjectSheets/DocSheet/DOCS_0000/DocumentViewStyles", styles(2000, 2500, 9)),
            Item::stream("ObjectSheets/DocSheet/DOCS_0000/Font", font::fixture(&[(9, "ＭＳ 明朝", 400, false)])),
        ]);
        let model = read(&data).unwrap();
        let flow = model.flow.as_ref().unwrap();
        assert_eq!((flow.page.top, flow.page.left), (2000 * 360, 2500 * 360));
        assert_eq!(flow.styles.defaults_run.east_asian_font.as_deref(), Some("ＭＳ 明朝"));
        // A sheet without view styles of its own keeps the root's.
        let data = ibis_ooxml::cfb::write(&[
            Item::stream("DocumentViewStyles", styles(3000, 3000, 9)),
            Item::storage("ObjectSheets"),
            Item::storage("ObjectSheets/DocSheet"),
            Item::storage("ObjectSheets/DocSheet/DOCS_0000"),
            Item::stream("ObjectSheets/DocSheet/DOCS_0000/DocumentText", decode::fixture(&[0x7532])),
        ]);
        let flow = read(&data).unwrap().flow.unwrap();
        assert_eq!((flow.page.top, flow.page.left), (3000 * 360, 3000 * 360));
    }

    /// K0290 L3 (R2): the indents of a paragraph format (0x26) are signed 16-bit values, and the first line starts no further left than the text's
    /// left edge (fukushima 509546: a first line of 65043, −4.93 mm, starts at the margin in Ichitaro's PDF).
    #[test]
    fn k0290_l3_indents_are_signed_and_the_first_line_stays_inside() {
        let paragraph = |indents: [u16; 5]| {
            let mut payload = vec![0, 0x26, 5];
            payload.extend(indents);
            payload.extend([0xffff, 0]);
            let length = (payload.len() + 7) as u16;
            let mut units = vec![0x1c, 0x10, length];
            units.extend(payload);
            units.extend([length, 0, 0x10, 0x1f, 0x7532]);
            let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units))]);
            let model = read(&data).unwrap();
            let Block::Paragraph(p) = &model.flow.as_ref().unwrap().body[0] else { panic!("paragraph") };
            (p.left, p.first_line, p.left_chars, p.first_line_chars)
        };
        // 1/100 mm: the first line of −4.93 mm starts at the edge.
        assert_eq!(paragraph([1, 0, 0, 65043, 0]), (0, 0, None, None));
        // Left 10 mm, first line −4.93 mm: a hanging first line back to the edge.
        assert_eq!(paragraph([1, 1000, 0, 65043, 0]), (1000 * 360, -1000 * 360, None, None));
        // Half characters: left 4, first line −2 (0xfffe) starts at the edge too.
        let (left, first, left_chars, first_chars) = paragraph([0, 4, 0, 0xfffe, 0]);
        assert_eq!((left_chars, first_chars), (Some(200), Some(-200)));
        assert!(left > 0 && first == -left, "{left} {first}");
        // A first line inside the text is kept as it is.
        assert_eq!(paragraph([1, 0, 0, 500, 0]), (0, 500 * 360, None, None));
    }

    /// #80 A03 (2)(3): the sheets' text follows the body of the document, in the order of the sheets' names (not the order they are stored in).
    #[test]
    fn the_text_of_the_sheets_follows_the_body_in_the_order_of_the_sheets() {
        let data = sheet_container(Some(&[0x4e19]), &[("DOCS_0001", &[0x4e59]), ("DOCS_0000", &[0x7532])]);
        let html = html_of(&data);
        let at = |c: &str| html.find(c).unwrap_or_else(|| panic!("{c} is missing"));
        assert!(at("丙") < at("甲") && at("甲") < at("乙"), "{html}");
        // Without a body of its own the first sheet is the body, the next follows.
        let data = sheet_container(None, &[("DOCS_0001", &[0x4e59]), ("DOCS_0000", &[0x7532])]);
        let html = html_of(&data);
        assert!(html.find('甲').unwrap() < html.find('乙').unwrap());
        assert_eq!(inspect(&data).unwrap().units, vec![0x7532]);
    }

    /// #80 A03 (5): a sheet that cannot be read is left out and counted; the body and the other sheets are read.
    #[test]
    fn a_sheet_that_cannot_be_read_is_left_out_and_counted() {
        use ibis_ooxml::cfb::Item;
        let data = ibis_ooxml::cfb::write(&[
            Item::storage("ObjectSheets"),
            Item::storage("ObjectSheets/DocSheet"),
            Item::storage("ObjectSheets/DocSheet/DOCS_0000"),
            Item::stream("ObjectSheets/DocSheet/DOCS_0000/DocumentText", vec![1, 2, 3]),
            Item::storage("ObjectSheets/DocSheet/DOCS_0001"),
            Item::stream("ObjectSheets/DocSheet/DOCS_0001/DocumentText", decode::fixture(&[0x4e59])),
            Item::stream("DocumentText", decode::fixture(&[0x7532])),
        ]);
        let html = html_of(&data);
        assert!(html.contains('甲') && html.contains('乙'));
        assert_eq!(omitted_content(&data).unwrap().additional_sheets, 1);
    }

    /// #80 A02: the message says what is true. No body anywhere is not "encrypted"; a file that is not a container is said not to be one.
    #[test]
    fn the_message_of_a_document_without_a_body_is_not_about_encryption() {
        use ibis_ooxml::cfb::Item;
        let data = ibis_ooxml::cfb::write(&[Item::stream("Font", vec![0; 16]), Item::stream("LineMark", vec![0; 16])]);
        let message = read(&data).err().expect("no body").to_string();
        assert_eq!(message, NO_BODY);
        let message = read(b"not a container").err().expect("no container").to_string();
        assert_eq!(message, NOT_CONTAINER);
    }

    /// The units of a record of class 0x30 the way the format notes give it: `0x1c class count`, the payload, then `count class 0x1f` (here 5 units of payload,
    /// count 12).
    fn cell_record(end: u16) -> Vec<u16> {
        vec![0x1c, 0x30, 12, 0, 0x2256, 0x00ff, 0, 0, 12, 0, 0x30, end]
    }

    /// #80 A05: a variant of the record (seen in a public document: the type 0x30 record ends with 0x20 where 0x1f is expected, spaces follow) does not fail the
    /// document; the text before and after is read, the record is kept as a diagnostic. The class does not matter.
    #[test]
    fn a_variant_record_is_kept_and_the_text_around_it_is_read() {
        for class in [0x00u16, 0x10, 0x20, 0x30, 0x40] {
            let mut units = vec![0x7532];
            let mut record = cell_record(0x20);
            record[1] = class;
            record[10] = class;
            units.extend(record);
            units.extend([0x20, 0x3000, 0x3000, 0x1f, 0x4e59]);
            let data = sheet_container(Some(&units), &[]);
            let decoded = inspect(&data).unwrap();
            assert_eq!(decoded.units, units, "class {class:#x}: every unit is kept");
            assert!(!decoded.diagnostics.is_empty(), "class {class:#x}: the record is a diagnostic");
            let html = html_of(&data);
            assert!(html.contains('甲') && html.contains('乙'), "class {class:#x}: {html}");
        }
        // The record as the notes give it is still read as one: no diagnostic.
        let mut units = vec![0x7532];
        units.extend(cell_record(0x1f));
        units.push(0x4e59);
        assert!(inspect(&sheet_container(Some(&units), &[])).unwrap().diagnostics.is_empty());
    }

    /// K0290 E3 (`tasks/doc/test-design/K0290-empty-style-paragraph.md`): the paragraph of only the page style record the text opens with is
    /// not made; an empty paragraph with another record, and the same record after text, are.
    #[test]
    fn the_paragraph_of_only_the_opening_page_style_record_is_not_made() {
        let record = |payload: [u16; 5]| {
            let mut units = vec![0x1c, 0x20, 12];
            units.extend(payload);
            units.extend([12, 0, 0x20, 0x1f]);
            units
        };
        let lines = |units: &[u16]| {
            let decoded = inspect(&sheet_container(Some(units), &[])).unwrap();
            extract_decoded(&decoded, &FlowRunStyle::default(), &[], None)
                .unwrap()
                .into_iter()
                .filter_map(|segment| match segment {
                    Segment::Text(text) | Segment::StyledText(text, _) => Some(text),
                    _ => None,
                })
                .collect::<String>()
        };
        // 法務局 001188748: R0x20 [0, 16, 3, 0, 1], C10, then the text.
        let mut units = record([0, 16, 3, 0, 1]);
        units.extend([10, 0x7532, 10]);
        assert_eq!(lines(&units), "甲\n");
        // [0, 16, 0, 0, 1] (no page style) keeps its paragraph.
        let mut units = record([0, 16, 0, 0, 1]);
        units.extend([10, 0x7532, 10]);
        assert_eq!(lines(&units), "\n甲\n");
        // The record after text (police 09) keeps the paragraph.
        let mut units = vec![0x7532, 10];
        units.extend(record([0, 16, 11, 0, 1]));
        units.extend([10, 0x4e59, 10]);
        assert_eq!(lines(&units), "甲\n\n乙\n");
        // The record with text in its paragraph: only the record is passed over.
        let mut units = record([0, 16, 3, 0, 1]);
        units.extend([0x7532, 10]);
        assert_eq!(lines(&units), "甲\n");
    }

    /// #80 A06: a length that is 0 or under 7, one that reaches past the text, and an end mark that is not there each leave only that record undecoded;
    /// nothing panics, the text around is read, and a record count over the limit is still an error.
    #[test]
    fn records_with_a_wrong_length_do_not_fail_the_document() {
        for record in [vec![0x1c, 0x30, 0, 0, 0, 0, 0], vec![0x1c, 0x30, 6, 0, 0, 0x30, 0x1f], vec![0x1c, 0x30, 500, 0, 0x30, 0x1f], vec![0x1c, 0x30, 7, 0, 0, 0, 0], vec![0x1c, 0x30]] {
            let mut units = vec![0x7532];
            units.extend(&record);
            units.extend([0x4e59]);
            let data = sheet_container(Some(&units), &[]);
            let decoded = inspect(&data).unwrap();
            assert_eq!(decoded.units, units);
            assert!(!decoded.diagnostics.is_empty(), "{record:?}");
            let html = html_of(&data);
            assert!(html.contains('甲'), "{record:?}: {html}");
        }
        // A record count over the limit is an error, not a loop.
        let units = vec![10u16; 1_000_001];
        assert!(inspect(&sheet_container(Some(&units), &[])).is_err());
    }


    fn body_of(data: &[u8]) -> Vec<Block> {
        read(data).unwrap().flow.unwrap().body.clone()
    }

    fn last_text(body: &[Block]) -> String {
        match body.last() {
            Some(Block::Paragraph(p)) => p.text(),
            _ => String::from("<table>"),
        }
    }

    /// #80 I02: a body that ends in blank lines does not end in empty paragraphs (they would make a page of nothing at the end; Ichitaro saves one page
    /// less). A character that shows (even one) keeps the paragraph, and what is before the end is as it was.
    #[test]
    fn blank_lines_at_the_end_make_no_page_but_a_character_does() {
        for lines in [1usize, 2, 3, 10] {
            let mut units = vec![0x7532];
            units.extend(std::iter::repeat_n(10u16, lines));
            let body = body_of(&sheet_container(Some(&units), &[]));
            assert_eq!(last_text(&body), "甲", "{lines} lines");
            assert_eq!(body.len(), 1, "{lines} lines");
        }
        // K0290 (`K0290-trailing-whitespace-page.md` R2): spaces and tabs are data in Ichitaro 2026 (copies `w02..w04`),
        // so the paragraph containing them is kept while the trailing line feed after it is trimmed.
        let body = body_of(&sheet_container(Some(&[0x7532, 10, 0x20, 0x3000, 9, 10]), &[]));
        assert_eq!(body.len(), 2);
        assert_eq!(last_text(&body), " \u{3000}\t");
        // One character that shows (a full stop) after the blank lines: the lines stay.
        let body = body_of(&sheet_container(Some(&[0x7532, 10, 10, 0x3002]), &[]));
        assert_eq!(last_text(&body), "。");
        assert_eq!(body.len(), 3);
    }

    /// #80 I03: a page break at the end makes no page; one with text after it does, and one in the middle is as it was.
    #[test]
    fn a_page_break_at_the_end_makes_no_page_but_one_with_text_after_it_does() {
        let has_break = |body: &[Block]| body.iter().any(|b| matches!(b, Block::Paragraph(p) if p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::PageBreak))));
        assert!(!has_break(&body_of(&sheet_container(Some(&[0x7532, 10, 12]), &[]))));
        assert!(!has_break(&body_of(&sheet_container(Some(&[0x7532, 12]), &[]))));
        // A page break and then only spaces, in the same paragraph: a page of spaces (K0290 G1: mext 1242587_003 in Ichitaro's PDF).
        assert!(has_break(&body_of(&sheet_container(Some(&[0x7532, 12, 0x20, 0x3000, 0x20]), &[]))));
        assert!(has_break(&body_of(&sheet_container(Some(&[0x7532, 12, 0x20, 0x4e59]), &[]))));
        assert!(has_break(&body_of(&sheet_container(Some(&[0x7532, 12, 0x4e59]), &[]))));
        assert!(has_break(&body_of(&sheet_container(Some(&[0x7532, 10, 12, 10, 0x4e59]), &[]))));
    }

    /// K0290 G5 (`tasks/doc/test-design/K0290-page-breaks.md`): what follows the last page break decides whether it starts a page.
    #[test]
    fn k0290_g5_a_page_break_starts_a_page_when_more_than_the_last_mark_follows_it() {
        let has_break = |body: &[Block]| body.iter().any(|b| matches!(b, Block::Paragraph(p) if p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::PageBreak))));
        let style = |n: u16| [0x1c, 0x20, 12, 0, 16, n, 0, 1, 12, 0, 0x20, 0x1f];
        let text = |parts: &[&[u16]]| parts.concat();
        // Only the mark the text ends with after it (houmukyoku 001188742, mhlw y-10): no page.
        assert!(!has_break(&body_of(&sheet_container(Some(&[0x7532, 10, 12, 10]), &[]))));
        assert!(!has_break(&body_of(&sheet_container(Some(&text(&[&[0x7532, 10], &style(0), &[10]])), &[]))));
        // Nothing after it: no page.
        assert!(!has_break(&body_of(&sheet_container(Some(&text(&[&[0x7532, 10], &style(0)])), &[]))));
        assert!(!has_break(&body_of(&sheet_container(Some(&[0x7532, 10, 0x4e59, 12]), &[]))));
        // A page style record right after it is the same break (hokkaido police 3-2): no page.
        assert!(!has_break(&body_of(&sheet_container(Some(&text(&[&[0x7532, 10, 0x4e59, 12], &style(0), &[10]])), &[]))));
        // The style record of the paragraph after it (fukushima hanmani, syomani): a page.
        let body = body_of(&sheet_container(Some(&[0x7532, 10, 0x4e59, 12, 0x1c, 0x10, 10, 0, 0xffff, 0, 10, 0, 0x10, 0x1f]), &[]));
        assert!(has_break(&body));
        assert!(matches!(body.last(), Some(Block::Paragraph(p)) if p.runs.is_empty()), "the paragraph on the page the break starts");
        // Spaces after it (mext 1242587_003): a page.
        assert!(has_break(&body_of(&sheet_container(Some(&[0x7532, 10, 12, 0x20, 0x20]), &[]))));
        // Two marks after it (aomori seseturituR7: a record, two marks, a record and a mark): the first starts a page, the second does not.
        let body = body_of(&sheet_container(Some(&text(&[&[0x7532, 10], &style(0), &[10, 10], &style(0), &[10]])), &[]));
        let breaks: usize = body.iter().map(|b| match b { Block::Paragraph(p) => p.runs.iter().filter(|r| matches!(r.kind, FlowRunKind::PageBreak)).count(), _ => 0 }).sum();
        assert_eq!(breaks, 1);
        assert!(has_break(&body_of(&sheet_container(Some(&[0x7532, 12, 10, 10]), &[]))));
        // The page style record the text opens with is not a page break.
        assert!(!has_break(&body_of(&sheet_container(Some(&text(&[&style(1), &[10, 0x7532, 10, 0x4e59]])), &[]))));
    }

    /// K0290 G5 (R3): the paragraph after a table at the end of the text keeps a line of its own (akita shiteiisi_rirekisyo).
    #[test]
    fn k0290_g5_the_paragraph_after_a_table_at_the_end_is_a_line() {
        let mut body = vec![
            Block::Table(ibis_doc_model::FlowTable::default()),
            paragraph_of(Vec::new()),
            paragraph_of(Vec::new()),
        ];
        let line = ibis_doc_model::LineHeight::Exact(230_000);
        for block in &mut body[1..] {
            if let Block::Paragraph(p) = block {
                p.line = line;
            }
        }
        trim_trailing_blank(&mut body);
        assert_eq!(body.len(), 2);
        let Block::Paragraph(p) = &body[1] else { panic!("paragraph") };
        assert!(p.runs.is_empty());
        assert_eq!(p.line, line, "the paragraph keeps its line");
    }

    /// K0290 G5 (R4): a sheet's text opening with a page style record is set with that style of the sheet's own PageLayoutStyle.
    #[test]
    fn k0290_g5_a_sheet_takes_its_own_page_style() {
        use ibis_ooxml::cfb::Item;
        let styles = |lines: u8| {
            let name: Vec<u8> = [1u16, 0x31].iter().flat_map(|u| u.to_be_bytes()).collect();
            let mut body = name;
            body.extend([0x40, 0x08, 0, 4, 3, 1, 0, lines, 0xff, 0xff]);
            let mut data = b"SsmgV.01".to_vec();
            data.resize(0x114, 0);
            data.extend([0x44, 0x44]);
            data.extend((body.len() as u16).to_be_bytes());
            data.extend(body);
            data.resize(0x300, 0);
            data
        };
        let text = [0x1c, 0x20, 12, 0, 16, 1, 0, 1, 12, 0, 0x20, 0x1f, 10, 0x7532];
        let data = ibis_ooxml::cfb::write(&[
            Item::stream("PageLayoutStyle", styles(30)),
            Item::storage("ObjectSheets"),
            Item::storage("ObjectSheets/DocSheet"),
            Item::storage("ObjectSheets/DocSheet/DOCS_0000"),
            Item::stream("ObjectSheets/DocSheet/DOCS_0000/DocumentText", decode::fixture(&text)),
            Item::stream("ObjectSheets/DocSheet/DOCS_0000/PageLayoutStyle", styles(44)),
        ]);
        let flow = read(&data).unwrap().flow.unwrap();
        let cross = flow.page.size.height - flow.page.top - flow.page.bottom;
        // The line feed is cut down to 1/100 mm (here the page's 44th is not a whole number of them).
        assert_ne!(cross / 44 % HUNDREDTH_MM, 0);
        assert_eq!(flow.page.line_pitch, Some(cross / 44 / HUNDREDTH_MM * HUNDREDTH_MM));
    }

    /// A document whose own text is `text`, with page styles of (paper width, height in 1/100 mm, lines a page, the size of the text in 1/100 mm
    /// where it has one) (K0290 T6, S3).
    fn styled_container(text: &[u16], styles: &[(u32, u32, u16, Option<u32>)]) -> Vec<u8> {
        use ibis_ooxml::cfb::Item;
        let mut data = b"SsmgV.01".to_vec();
        for (k, (width, height, lines, size)) in styles.iter().enumerate() {
            data.resize(0x114 + 0x100 * k, 0);
            let mut body: Vec<u8> = [1u16, 0x31].iter().flat_map(|u| u.to_be_bytes()).collect();
            body.extend([0x40, 0x01, 0, 9, 0x06]);
            body.extend(width.to_be_bytes());
            body.extend(height.to_be_bytes());
            body.extend([0x40, 0x08, 0, 3, 0x02]);
            body.extend(lines.to_be_bytes());
            if let Some(size) = size {
                body.extend([0x40, 0x06, 0, 7, 0, 0, 0x01]);
                body.extend(size.to_be_bytes());
            }
            body.extend([0xff, 0xff]);
            data.extend([0x44, 0x44]);
            data.extend((body.len() as u16).to_be_bytes());
            data.extend(body);
        }
        data.resize(data.len() + 0x100, 0);
        ibis_ooxml::cfb::write(&[Item::stream("DocumentText", decode::fixture(text)), Item::stream("PageLayoutStyle", data)])
    }

    /// K0290 T6 (`tasks/doc/test-design/K0290-page-style-switch.md`): a page style record in the middle of the text ends a section with the page before it.
    #[test]
    fn k0290_t6_a_page_style_record_in_the_text_starts_a_section() {
        let style = |n: u16| vec![0x1c, 0x20, 12, 0, 16, n, 0, 1, 12, 0, 0x20, 0x1f];
        let text = |parts: &[&[u16]]| parts.concat();
        let styles = [(21000, 29700, 40, None), (29700, 21000, 30, None)];
        let ends = |body: &[Block]| -> Vec<ibis_doc_model::PageSetup> {
            body.iter()
                .filter_map(|b| match b {
                    Block::Paragraph(p) if p.section_break == ibis_doc_model::SectionBreak::NextPage => Some(p.section.as_ref().expect("the section's setup").page.clone()),
                    _ => None,
                })
                .collect()
        };
        let page_breaks = |body: &[Block]| body.iter().map(|b| match b { Block::Paragraph(p) => p.runs.iter().filter(|r| matches!(r.kind, FlowRunKind::PageBreak)).count(), _ => 0 }).sum::<usize>();
        // The text opens with style 1 (portrait, 40 lines) and switches to style 2 (landscape, 30 lines) in its middle: one section ends, with the
        // portrait page; the document's page (the last section's) is landscape, its grid of 30 lines.
        let flow = read(&styled_container(&text(&[&style(1), &[10, 0x7532, 10], &style(2), &[10, 0x4e59, 10]]), &styles)).unwrap().flow.unwrap();
        let sections = ends(&flow.body);
        assert_eq!(sections.len(), 1);
        assert!(sections[0].size.width < sections[0].size.height, "the first section is portrait");
        assert!(flow.page.size.width > flow.page.size.height, "the last section is landscape");
        let cross = flow.page.size.height - flow.page.top - flow.page.bottom;
        assert_eq!(flow.page.line_pitch, Some(cross / 30 / HUNDREDTH_MM * HUNDREDTH_MM));
        // The paragraph after the switch is on the new grid.
        let after = flow.body.iter().rev().find_map(|b| match b { Block::Paragraph(p) if !p.runs.is_empty() => Some(p.line), _ => None }).unwrap();
        assert_eq!(after, ibis_doc_model::LineHeight::Exact(cross / 30 / HUNDREDTH_MM * HUNDREDTH_MM));
        // A line feed of half a line (the item 0x20 of kind 2 of a paragraph's 0x10 record) after the switch is half the new grid's pitch.
        let half = [0x1c, 0x10, 16, 0, 0x20, 4, 2, 0, 2, 0, 0xffff, 0, 16, 0, 0x10, 0x1f];
        let flow = read(&styled_container(&text(&[&style(1), &[10, 0x7532, 10], &style(2), &[10], &half, &[0x4e59, 10]]), &styles)).unwrap().flow.unwrap();
        let cross = flow.page.size.height - flow.page.top - flow.page.bottom;
        let last = flow.body.iter().rev().find_map(|b| match b { Block::Paragraph(p) if !p.runs.is_empty() => Some(p.line), _ => None }).unwrap();
        assert_eq!(last, ibis_doc_model::LineHeight::Exact(cross / 30 / 2));
        // A 0x0C right before the record: one section break, no page break.
        let flow = read(&styled_container(&text(&[&style(1), &[10, 0x7532, 12], &style(2), &[10, 0x4e59, 10]]), &styles)).unwrap().flow.unwrap();
        assert_eq!((ends(&flow.body).len(), page_breaks(&flow.body)), (1, 0));
        // The records 0, a line feed and 2: one switch, to 2.
        let flow = read(&styled_container(&text(&[&style(1), &[10, 0x7532, 10], &style(0), &[10], &style(2), &[10, 0x4e59, 10]]), &styles)).unwrap().flow.unwrap();
        assert_eq!(ends(&flow.body).len(), 1);
        assert!(flow.page.size.width > flow.page.size.height);
        // A record of 0 goes back to the document style's page (no paper of its own: the A4 portrait the document style gives).
        let flow = read(&styled_container(&text(&[&style(2), &[10, 0x7532, 10], &style(0), &[10, 0x4e59, 10]]), &styles)).unwrap().flow.unwrap();
        let sections = ends(&flow.body);
        assert_eq!(sections.len(), 1);
        assert!(sections[0].size.width > sections[0].size.height, "style 2's section is landscape");
        assert!(flow.page.size.width < flow.page.size.height, "back to the document style");
    }

    /// K0290 S3 (`tasks/doc/test-design/K0290-right-margin.md`): the text after a page style record is in its style's size; after a record of 0, in
    /// the document style's.
    #[test]
    fn k0290_s3_the_text_after_a_page_style_record_is_in_its_size() {
        let style = |n: u16| vec![0x1c, 0x20, 12, 0, 16, n, 0, 1, 12, 0, 0x20, 0x1f];
        // Style 1: 12 pt (4.23 mm); style 2: 10 pt (3.53 mm). The document style has no size: `ICHITARO_DEFAULT_SIZE` (10 pt).
        let styles = [(21000, 29700, 40, Some(423)), (21000, 29700, 40, Some(353))];
        let text = [style(1), vec![10, 0x7532, 10], style(2), vec![10, 0x4e59, 10], style(0), vec![10, 0x4e19, 10]].concat();
        let flow = read(&styled_container(&text, &styles)).unwrap().flow.unwrap();
        let size_of = |c: &str| {
            flow.body
                .iter()
                .find_map(|b| match b {
                    Block::Paragraph(p) => p.runs.iter().find(|r| matches!(&r.kind, FlowRunKind::Text(t) if t.contains(c))).map(|r| (r.style.size, p.mark.size)),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{c} is read"))
        };
        assert_eq!(size_of("甲"), (1199, 1199), "the style the text opens with");
        assert_eq!(size_of("乙"), (1001, 1001), "after the switch to style 2");
        assert_eq!(size_of("丙"), (ICHITARO_DEFAULT_SIZE, ICHITARO_DEFAULT_SIZE), "back to the document style");
    }

    fn paragraph_of(runs: Vec<FlowRun>) -> Block {
        Block::Paragraph(ibis_doc_model::FlowParagraph { runs, ..Default::default() })
    }

    fn text_run(text: &str, underline: bool) -> FlowRun {
        let style = FlowRunStyle { underline, ..FlowRunStyle::default() };
        import_run(FlowRunKind::Text(text.into()), style)
    }

    /// #80 I04 / I05: what is not taken off the end: a table (even one with empty cells), a paragraph with an underlined or shaded space, a picture or a field.
    /// A table at the end keeps the paragraph a document must have after it (a line of its own, K0290 G3).
    #[test]
    fn what_shows_at_the_end_is_kept_and_a_table_keeps_one_paragraph() {
        let table = || Block::Table(ibis_doc_model::FlowTable::default());
        // A table, then the paragraph after it that shows nothing: one paragraph stays, a line of its own (K0290 G3).
        let mut body = vec![paragraph_of(vec![text_run("甲", false)]), table(), paragraph_of(vec![])];
        trim_trailing_blank(&mut body);
        assert_eq!(body.len(), 3);
        let Some(Block::Paragraph(last)) = body.last() else { panic!("a paragraph after the table") };
        assert!(last.runs.is_empty() && !matches!(last.line, ibis_doc_model::LineHeight::Exact(1)));
        // Pure blank paragraphs after the table are collapsed to one (spaces are kept as data, K0290-trailing-whitespace-page.md).
        let mut body = vec![table(), paragraph_of(vec![]), paragraph_of(vec![]), paragraph_of(vec![])];
        trim_trailing_blank(&mut body);
        assert_eq!(body.len(), 2);
        // A table after text is kept, with the paragraph after it (the table is a thing that shows).
        let mut body = vec![paragraph_of(vec![text_run("甲", false)]), table(), paragraph_of(vec![text_run("乙", false)])];
        trim_trailing_blank(&mut body);
        assert_eq!(body.len(), 3);
        // An underlined space shows; so does a space with a background.
        let mut body = vec![paragraph_of(vec![text_run("甲", false)]), paragraph_of(vec![text_run("   ", true)])];
        trim_trailing_blank(&mut body);
        assert_eq!(body.len(), 2);
        let mut shaded = text_run("   ", false);
        shaded.style.highlight = Some(Rgb::BLACK);
        let mut body = vec![paragraph_of(vec![text_run("甲", false)]), paragraph_of(vec![shaded])];
        trim_trailing_blank(&mut body);
        assert_eq!(body.len(), 2);
        // A field (a page number) shows.
        let mut body = vec![paragraph_of(vec![text_run("甲", false)]), paragraph_of(vec![import_run(FlowRunKind::PageNumber, FlowRunStyle::default())])];
        trim_trailing_blank(&mut body);
        assert_eq!(body.len(), 2);
    }

    fn layout_container(root: &[u16], boxes: &[(u32, &[u16])]) -> Vec<u8> {
        use ibis_ooxml::cfb::Item;
        ibis_ooxml::cfb::write(&[Item::stream("DocumentText", decode::fixture(root)), Item::stream("LayoutBoxText", decode::fixture_streams(boxes))])
    }

    /// #80 J01 / J04: the text of the layout boxes follows the body, box after box in the order of the boxes (stream numbers, not stored order), each as a
    /// paragraph of its own; a document whose body is empty and whose text is in its boxes shows them.
    #[test]
    fn the_text_of_the_layout_boxes_follows_the_body_in_the_order_of_the_boxes() {
        let data = layout_container(&[0x7532], &[(7, &[0x4e19]), (5, &[0x4e59]), (0, &[0x4e01])]);
        let html = html_of(&data);
        let at = |c: char| html.find(c).unwrap_or_else(|| panic!("{c} is missing"));
        assert!(at('甲') < at('丁') && at('丁') < at('乙') && at('乙') < at('丙'), "{html}");
        // The body is empty (control records only), the boxes have the text (noin1-2 is of this form).
        let data = layout_container(&[10], &[(0, &[0x7532]), (3, &[0x4e59])]);
        let html = html_of(&data);
        assert!(html.contains('甲') && html.contains('乙'));
        // No box, an empty box and a box of line breaks only change nothing.
        for boxes in [vec![], vec![(0u32, &[][..])], vec![(0, &[10u16, 10][..])]] {
            let data = layout_container(&[0x7532], &boxes);
            assert_eq!(body_of(&data).len(), 1, "{boxes:?}");
        }
        // Two boxes with the same text (a box kept twice) are added once.
        let data = layout_container(&[0x7532], &[(12, &[0x4e59]), (14, &[0x4e59])]);
        assert_eq!(html_of(&data).matches('乙').count(), 1);
    }

    /// K0290 A7, A10: a field of spread text (`R0x0 [0, 7, width, kind, 0]` and `I[0,3]`) is a span fitted to its width (`w:fitText`): 0x20d in
    /// twentieths of a character (the pitch of the page's character grid), 0x21d in hundredths of a millimetre; text outside it is not.
    #[test]
    fn k0290_a7_a_spread_field_is_fitted_to_its_width() {
        let open = [0x1c, 1, 7, 0, 0, 3, 0x1d];
        let close = [0x1e, 5, 0, 1, 0x1f];
        let fits = |kind: u16, width: u16| -> Vec<(String, Option<(u32, u32)>)> {
            let field = [0x1c, 0, 12, 0, 7, width, kind, 0, 12, 0, 0, 0x1f];
            let units: Vec<u16> = [&[0x4e01][..], &field, &open, &[0x4f4f, 0x6240], &close, &[0x4e01]].concat();
            body_of(&layout_container(&units, &[]))
                .iter()
                .flat_map(|block| match block {
                    Block::Paragraph(p) => p.runs.iter().filter_map(|run| match &run.kind {
                        FlowRunKind::Text(text) => Some((text.clone(), run.style.fit_text.map(|(w, _)| (w, run.style.size)))),
                        _ => None,
                    }).collect::<Vec<_>>(),
                    _ => Vec::new(),
                })
                .collect()
        };
        let chars = fits(0x20d, 100);
        let spread = chars.iter().find(|(text, _)| text == "住所").expect("the field's text");
        let (twips, _) = spread.1.expect("fitted");
        // Five characters of the pitch of the page's character grid (its added pitch and the document's size).
        let flow = read(&layout_container(&[0x4e01], &[])).unwrap().flow.unwrap();
        let pitch = flow.page.char_space.unwrap_or(0) + i64::from(flow.styles.defaults_run.size.unwrap_or(1050)) * 127;
        assert_eq!(i64::from(twips), 100 * pitch / 12_700, "five characters: {chars:?}");
        assert!(chars.iter().filter(|(text, _)| text.contains('丁')).all(|(_, fit)| fit.is_none()), "{chars:?}");
        let mm = fits(0x21d, 2134);
        assert_eq!(mm.iter().find(|(text, _)| text == "住所").and_then(|(_, fit)| *fit).map(|(w, _)| w), Some(2134 * 1440 / 2540), "{mm:?}");
    }

    /// K0290 F3: the characters of a field (`R0x0 [0, 7, width, kind, 0]` and `I[0,3]`) whose text holds a format record, or a record and the
    /// opening of a field in it, are read with the record and the opening left out; with a reading after it, they are the base of the ruby. A
    /// field whose text has another control unit is left out as before.
    #[test]
    fn the_characters_of_a_field_around_its_records_are_read() {
        let field = [0x1c, 0, 12, 0, 7, 120, 0x20d, 0, 12, 0, 0, 0x1f];
        let open = [0x1c, 1, 7, 0, 0, 3, 0x1d];
        let close = [0x1e, 5, 0, 1, 0x1f];
        let record = [0x1c, 0x10, 8, 0xabcd, 8, 0, 0x10, 0x1f];
        let units: Vec<u16> = [&field[..], &open, &record, &[0x7532, 0x4e59], &close].concat();
        let html = html_of(&layout_container(&units, &[]));
        assert!(html.contains("甲乙"), "{html}");
        // A record of class 0 and the opening of a field in the field, with a reading.
        let inner = [0x1c, 0, 12, 0, 5, 0, 0x205, 0x200, 12, 0, 0, 0x1f];
        let reading = [0x1c, 1, 7, 0, 1, 0x82, 0x1d, 0x4e19];
        let units: Vec<u16> = [&field[..], &open, &inner, &open, &[0x7532, 0x20, 0x4e59], &close, &reading, &close].concat();
        let body = body_of(&layout_container(&units, &[]));
        let ruby = body.iter().flat_map(|block| match block {
            Block::Paragraph(p) => p.runs.iter().filter_map(|run| match &run.kind {
                FlowRunKind::Ruby { base, text, .. } => Some((base.clone(), text.clone())),
                _ => None,
            }).collect::<Vec<_>>(),
            _ => Vec::new(),
        }).collect::<Vec<_>>();
        assert_eq!(ruby, vec![("甲 乙".to_string(), "丙".to_string())], "{body:?}");
        // Another control unit in the text: nothing of it is read (as before).
        let units: Vec<u16> = [&[0x4e01][..], &field, &open, &record, &[0x7532, 2, 0x4e59], &close].concat();
        let html = html_of(&layout_container(&units, &[]));
        assert!(html.contains('丁') && !html.contains('甲') && !html.contains('乙'), "{html}");
    }

    /// #80 J06: a box that cannot be read is left out and counted (the body and the other boxes are read); a damaged `LayoutBoxText` is not a reason to refuse
    /// the document.
    #[test]
    fn a_layout_box_that_cannot_be_read_does_not_fail_the_document() {
        use ibis_ooxml::cfb::Item;
        let mut boxes = decode::fixture_streams(&[(0, &[0x4e59]), (1, &[0x4e19])]);
        // Damage the second box's entry: the container ends too early for it.
        let cut = boxes.len() - 12;
        boxes.truncate(cut);
        boxes.extend([0u8; 4]);
        let data = ibis_ooxml::cfb::write(&[Item::stream("DocumentText", decode::fixture(&[0x7532])), Item::stream("LayoutBoxText", boxes)]);
        assert!(html_of(&data).contains('甲'));
        assert!(omitted_content(&data).is_ok());
        // Not a container at all: nothing is added, the body is read, the box is counted as left out.
        let data = ibis_ooxml::cfb::write(&[Item::stream("DocumentText", decode::fixture(&[0x7532])), Item::stream("LayoutBoxText", vec![1, 2, 3, 4])]);
        assert!(html_of(&data).contains('甲'));
        // A stream over the limit is counted, not read.
        let data = ibis_ooxml::cfb::write(&[Item::stream("DocumentText", decode::fixture(&[0x7532])), Item::stream("LayoutBoxText", vec![0; MAX_STREAM + 1])]);
        assert_eq!(omitted_content(&data).unwrap().layout_texts, 1);
    }

    // ---- #80 K / L: the frames (Frame) of a document, placed as floating text boxes on the one page of a document that says it has one page.

    /// A `Frame` stream: (number, kind, x, y, width, height), each anchored to the paper.
    fn frame_stream(frames: &[(u32, u16, i16, i16, u16, u16)]) -> Vec<u8> {
        let mut data = vec![0u8; 16];
        data[14..16].copy_from_slice(&(frames.len() as u16).to_be_bytes());
        for &(number, kind, x, y, width, height) in frames {
            let mut r = [0u8; 60];
            r[0..4].copy_from_slice(&0x0102_0038u32.to_be_bytes());
            r[4..8].copy_from_slice(&number.to_be_bytes());
            r[8..10].copy_from_slice(&kind.to_be_bytes());
            r[16..18].copy_from_slice(&2u16.to_be_bytes());
            r[28..30].copy_from_slice(&x.to_be_bytes());
            r[32..34].copy_from_slice(&y.to_be_bytes());
            r[36..38].copy_from_slice(&width.to_be_bytes());
            r[40..42].copy_from_slice(&height.to_be_bytes());
            data.extend(r);
        }
        data
    }

    /// A document with the boxes (`LayoutBoxText`) and the frames, and the frames of the numbers `anchors` anchored in its text.
    fn frame_container_with(frames: Option<Vec<u8>>, boxes: &[(u32, &[u16])], anchors: &[u32]) -> Vec<u8> {
        use ibis_ooxml::cfb::Item;
        let mut units = vec![0x7532u16];
        for number in anchors {
            units.extend([0x1c, 0, 0xe, 0, 0x30, 0xffff, 0x507, 0x12, *number as u16, 0, 0xe, 0, 0, 0x1f]);
        }
        let mut items = vec![Item::stream("DocumentText", decode::fixture(&units)), Item::stream("LayoutBoxText", decode::fixture_streams(boxes))];
        if let Some(frames) = frames {
            items.push(Item::stream("Frame", frames));
        }
        ibis_ooxml::cfb::write(&items)
    }

    /// `frame_container_with`, every box anchored (the pages the document says it has are of no matter: the page is the anchor's).
    fn frame_container(_pages: Option<u32>, frames: Option<Vec<u8>>, boxes: &[(u32, &[u16])]) -> Vec<u8> {
        let anchors: Vec<u32> = boxes.iter().map(|(n, _)| *n).collect();
        frame_container_with(frames, boxes, &anchors)
    }

    /// The floating text boxes of the body: (the text, x and y in EMU, width and height in EMU).
    fn placed_boxes(presentation: &Presentation) -> Vec<(String, i64, i64, i64, i64)> {
        let flow = presentation.flow.as_ref().unwrap();
        let mut found = Vec::new();
        for block in &flow.body {
            if let Block::Paragraph(p) = block {
                for run in &p.runs {
                    if let FlowRunKind::Shape(shape) = &run.kind {
                        if let (Some(f), ibis_doc_model::ShapeKind::Auto(auto)) = (&shape.floating, &shape.kind) {
                            let text = auto.text.as_ref().map(|t| t.text()).unwrap_or_default();
                            found.push((text, f.offset_x, f.offset_y, shape.frame.width, shape.frame.height));
                        }
                    }
                }
            }
        }
        found
    }

    /// `frame_stream` with the anchor (the u16 at 16: 1 a paragraph, 2 the paper) and the role (the u16 at 46: 5 a group) of each frame.
    fn group_stream(frames: &[(u32, u16, i16, i16, u16, u16, u16, u16)]) -> Vec<u8> {
        let mut data = frame_stream(&frames.iter().map(|f| (f.0, f.1, f.2, f.3, f.4, f.5)).collect::<Vec<_>>());
        for (row, f) in frames.iter().enumerate() {
            let r = 16 + row * 60;
            data[r + 16..r + 18].copy_from_slice(&f.6.to_be_bytes());
            data[r + 46..r + 48].copy_from_slice(&f.7.to_be_bytes());
        }
        data
    }

    /// K0290 N6: a frame of text anchored to a paragraph with the role 5 is a group of the frames after it (role 1 or 4) that lie inside it, up to
    /// the next group; a frame that sticks out ends it; one anchored to the paper or of another role makes no group.
    #[test]
    fn k0290_n6_the_groups_of_frames_are_read() {
        let table = frame::read_frame_table(&group_stream(&[
            (0, 2, -86, 529, 1000, 500, 1, 5),
            (1, 2, 0, 0, 300, 500, 1, 1),
            (2, 2, 300, 0, 700, 250, 1, 4),
            (3, 2, 0, 0, 500, 200, 1, 5),
            (4, 2, 100, 0, 400, 200, 1, 1),
            (5, 2, 0, 300, 400, 200, 1, 1),
            (6, 2, 0, 0, 100, 100, 2, 5),
            (7, 2, 0, 0, 50, 50, 1, 1),
        ]));
        let groups: Vec<(u32, i32, i32, Vec<u32>)> = table.groups.iter().map(|g| (g.number, g.x, g.y, g.children.iter().map(|c| c.0).collect())).collect();
        assert_eq!(groups, vec![(0, -86, 529, vec![1, 2]), (3, 0, 0, vec![4])]);
        assert_eq!(table.groups[0].children[1], (2, 300, 0, 700, 250));
        // A frame of another kind in a group is not one of its frames of text.
        let table = frame::read_frame_table(&group_stream(&[(0, 2, 0, 0, 1000, 500, 1, 5), (1, 4, 0, 0, 300, 500, 1, 1), (2, 2, 300, 0, 300, 500, 1, 1)]));
        assert_eq!(table.groups[0].children.iter().map(|c| c.0).collect::<Vec<_>>(), vec![2]);
    }

    /// K0290 N6: a group anchored in the text is a box that takes its place (the text going above and below it) at the paragraph of the anchor, at
    /// the left of the text area whatever its x, and a box at its place for each of its frames with text, the same text or not;
    /// the group's own text is not drawn. A group not anchored in the text leaves its boxes' text after the body (once for the same text).
    #[test]
    fn k0290_n6_a_group_is_placed_at_the_paragraph_of_its_anchor() {
        let frames = group_stream(&[(0, 2, -86, 529, 1000, 500, 1, 5), (1, 2, 0, 0, 300, 500, 1, 1), (2, 2, 300, 100, 700, 250, 1, 1), (3, 2, 0, 0, 1000, 500, 1, 5), (4, 2, 300, 100, 700, 250, 1, 1)]);
        let boxes: &[(u32, &[u16])] = &[(0, &[0x4e01]), (1, &[0x4e59]), (2, &[0x4e19]), (4, &[0x4e19])];
        let presentation = read(&frame_container_with(Some(frames.clone()), boxes, &[0])).unwrap();
        let flow = presentation.flow.as_ref().unwrap();
        let shapes: Vec<(String, String, String, i64, i64, i64, i64)> = flow.body.iter().flat_map(|block| match block {
            Block::Paragraph(p) => p.runs.iter().filter_map(|run| match &run.kind {
                FlowRunKind::Shape(shape) => {
                    let f = shape.floating.as_ref().unwrap();
                    let text = match &shape.kind { ibis_doc_model::ShapeKind::Auto(auto) => auto.text.as_ref().map(|t| t.text()).unwrap_or_default(), _ => String::new() };
                    Some((text, format!("{}/{}", f.relative_h, f.relative_v), f.wrap.clone(), f.offset_x, f.offset_y, shape.frame.width, shape.frame.height))
                }
                _ => None,
            }).collect::<Vec<_>>(),
            _ => Vec::new(),
        }).collect();
        assert_eq!(shapes, vec![
            (String::new(), "margin/paragraph".into(), "topAndBottom".into(), 0, 529 * 360, 1000 * 360, 500 * 360),
            ("乙".into(), "margin/paragraph".into(), "none".into(), 0, 529 * 360, 300 * 360, 500 * 360),
            ("丙".into(), "margin/paragraph".into(), "none".into(), 300 * 360, 629 * 360, 700 * 360, 250 * 360),
        ]);
        // A group whose x is more than 0 starts at the left of the text area too.
        let moved = group_stream(&[(0, 2, 1000, 529, 1000, 500, 1, 5), (1, 2, 0, 0, 300, 500, 1, 1)]);
        let presentation = read(&frame_container_with(Some(moved), &[(1, &[0x4e59])], &[0])).unwrap();
        assert_eq!(placed_boxes(&presentation).iter().map(|b| b.1).collect::<Vec<_>>(), vec![0, 0]);
        // Group 3 is not anchored: its frame's text, the same as one drawn in group 0, follows the body (the HTML has the body's text, not the
        // boxes': the one 丙 is group 3's), and the group's own text (丁) is nowhere.
        let html = html_of(&frame_container_with(Some(frames), boxes, &[0]));
        assert!(!html.contains('丁'), "{html}");
        let shown = html.matches('丙').count();
        assert_eq!(shown, 1, "{html}");
    }

    /// K01: every field of a record is read from its place (no field is taken for another), x and y are signed.
    #[test]
    fn k01_a_frame_record_is_read_field_by_field() {
        let table = frame::read_frame_table(&frame_stream(&[(7, 2, -91, 515, 15091, 12420), (8, 2, 1, 2, 3, 4)]));
        assert!(!table.broken);
        assert_eq!(table.text_frames[0], frame::TextFrame { number: 7, x: -91, y: 515, width: 15091, height: 12420, paper: true, paragraph: false });
        assert_eq!(table.text_frames[1], frame::TextFrame { number: 8, x: 1, y: 2, width: 3, height: 4, paper: true, paragraph: false });
    }

    /// K01 with bytes of a real document (the records of a public form: the first is a frame that starts left of the paper's edge, the second a cell of its table).
    #[test]
    fn k01_real_records_are_read() {
        let mut data = vec![0u8; 16];
        data[14..16].copy_from_slice(&2u16.to_be_bytes());
        for words in [
            [0x0102_0038u32, 0, 0x0002_0000, 0, 0x0001_0000, 0, 0x0000_ffff, 0xfe88_0000, 0x027b_0000, 0x3e43_0000, 0x30e2_0000, 5, 0, 0x1b80, 0],
            [0x0102_0038, 1, 0x0002_0000, 0x0002_0000, 0x0001_0000, 0, 0, 0, 0, 0x0e6b_0000, 0x08ae_0000, 1, 0, 0x2b80, 0],
        ] {
            for w in words {
                data.extend(w.to_be_bytes());
            }
        }
        let table = frame::read_frame_table(&data);
        assert_eq!(table.text_frames, vec![frame::TextFrame { number: 0, x: -376, y: 635, width: 15939, height: 12514, paper: false, paragraph: true }, frame::TextFrame { number: 1, x: -376, y: 635, width: 3691, height: 2222, paper: false, paragraph: true }]);
    }

    /// K01 / K07: frame 0 is a container when the others lie inside it; their places are then from its corner. A frame that sticks out of it makes no container.
    #[test]
    fn k01_frame_zero_is_a_container_when_the_others_lie_inside_it() {
        let table = frame::read_frame_table(&frame_stream(&[(0, 2, -376, 635, 15939, 12514), (1, 2, 0, 0, 3691, 2222), (2, 2, 3691, 100, 12248, 500)]));
        assert!(table.contained);
        assert_eq!(table.text_frames[1], frame::TextFrame { number: 1, x: -376, y: 635, width: 3691, height: 2222, paper: true, paragraph: false });
        assert_eq!(table.text_frames[2], frame::TextFrame { number: 2, x: 3315, y: 735, width: 12248, height: 500, paper: true, paragraph: false });
        let table = frame::read_frame_table(&frame_stream(&[(0, 2, 1500, 2077, 17366, 25918), (1, 2, 0, 0, 18693, 18160)]));
        assert!(!table.contained);
        assert_eq!(table.text_frames[1].x, 0);
        // Alone: no container.
        assert!(!frame::read_frame_table(&frame_stream(&[(0, 2, 5, 5, 100, 100)])).contained);
    }

    /// K03: a frame of another kind (0, 1, 3, 4, 65535) is left out and counted; nothing panics.
    #[test]
    fn k03_only_the_frames_of_text_are_taken() {
        let table = frame::read_frame_table(&frame_stream(&[(0, 4, 1, 1, 10, 10), (1, 2, 5, 6, 7, 8), (2, 0, 1, 1, 1, 1), (3, 1, 1, 1, 1, 1), (4, 3, 1, 1, 1, 1), (5, 65535, 1, 1, 1, 1)]));
        assert_eq!(table.text_frames.len(), 1);
        assert_eq!(table.other_kinds, 5);
        assert!(!table.broken);
    }

    /// K06: a stream that is not 16 + 60 n long, a wrong count and a frame with no size are "broken": no frame is taken; the body is kept.
    #[test]
    fn k06_a_damaged_frame_stream_gives_no_frame() {
        let good = frame_stream(&[(0, 2, 1, 1, 10, 10)]);
        let mut wrong_count = good.clone();
        wrong_count[15] = 9;
        for data in [good[..good.len() - 1].to_vec(), vec![], vec![0; 15], vec![0; 16 + 59], wrong_count, frame_stream(&[(0, 2, 1, 1, 0, 10)]), frame_stream(&[(0, 2, 1, 1, 10, 0)])] {
            let table = frame::read_frame_table(&data);
            assert!(table.text_frames.is_empty(), "{data:?}");
        }
        let data = frame_container(Some(1), Some(good[..40].to_vec()), &[(0, &[0x4e59])]);
        let html = html_of(&data);
        assert!(html.contains('甲') && html.contains('乙'));
    }

    /// L01: a frame of text is placed when it is anchored to the paper (the u16 at 16 of its record is 2) and anchored in the text of the document; a paragraph's (1) or one with no anchor in the text is not.
    #[test]
    fn l01_the_paper_and_the_anchor_place_the_frames() {
        let frames = |anchor: u16| {
            let mut data = frame_stream(&[(0, 2, 1000, 2000, 5000, 1000)]);
            data[16 + 16..16 + 18].copy_from_slice(&anchor.to_be_bytes());
            data
        };
        let boxes: &[(u32, &[u16])] = &[(0, &[0x4e59])];
        assert_eq!(placed_boxes(&read(&frame_container_with(Some(frames(2)), boxes, &[0])).unwrap()).len(), 1);
        // K0290 (`K0290-paragraph-anchor-frame.md`): standalone paragraph-anchored frames (anchor=1) are also placed; unknown anchors (e.g. 3) stay unplaced.
        assert_eq!(placed_boxes(&read(&frame_container_with(Some(frames(1)), boxes, &[0])).unwrap()).len(), 1, "a paragraph's");
        assert!(placed_boxes(&read(&frame_container_with(Some(frames(3)), boxes, &[0])).unwrap()).is_empty(), "unknown anchor");
        assert!(placed_boxes(&read(&frame_container_with(Some(frames(2)), boxes, &[])).unwrap()).is_empty(), "no anchor in the text");
        assert!(placed_boxes(&read(&frame_container_with(Some(frames(2)), boxes, &[7])).unwrap()).is_empty(), "the anchor of another frame");
        for pages in [Some(1), Some(2), None] {
            assert_eq!(placed_boxes(&read(&frame_container(pages, Some(frames(2)), boxes)).unwrap()).len(), 1, "{pages:?}");
        }
    }

    /// K04 / K05 / K07 / S17: with one saved page a frame of text becomes a floating text box on the page (1/100 mm is 360 EMU, the origin is the paper), the text of the
    /// box with the same number is in it and not after the body; a box with no frame follows the body as before.
    #[test]
    fn k07_a_frame_of_text_is_a_floating_box_on_the_page() {
        let frames = frame_stream(&[(0, 2, 1000, 2000, 5000, 1000), (3, 2, -5, 10, 7, 9)]);
        let data = frame_container(Some(1), Some(frames), &[(0, &[0x4e59]), (3, &[0x4e19]), (9, &[0x4e01])]);
        let boxes = placed_boxes(&read(&data).unwrap());
        assert_eq!(boxes.len(), 2, "{boxes:?}");
        assert_eq!(boxes[0], ("乙".to_string(), 360_000, 720_000, 1_800_000, 360_000));
        assert_eq!(boxes[1], ("丙".to_string(), -1_800, 3_600, 2_520, 3_240));
        let html = String::from_utf8(export_html(&read(&data).unwrap()).unwrap()).unwrap();
        assert_eq!(html.matches('乙').count(), 0, "{html}");
        assert_eq!(html.matches('丙').count(), 0, "{html}");
        assert_eq!(html.matches('丁').count(), 1, "{html}");
        assert!(html.contains('甲'));
    }

    /// L02 / S18: a frame with no anchor in the text is not placed and its text follows the body as before (nothing is lost, nothing is on the page).
    #[test]
    fn l02_frames_with_no_anchor_are_as_they_were() {
        let frames = frame_stream(&[(0, 2, 1000, 2000, 5000, 1000)]);
        let data = frame_container_with(Some(frames), &[(0, &[0x4e59])], &[]);
        assert!(placed_boxes(&read(&data).unwrap()).is_empty());
        assert_eq!(String::from_utf8(export_html(&read(&data).unwrap()).unwrap()).unwrap().matches('乙').count(), 1);
    }

    /// K04: frames with no text, a text with no frame, a document with no `Frame` stream, a repeated number: no loss, no repeat.
    #[test]
    fn k04_frames_and_texts_that_do_not_meet() {
        let data = frame_container(Some(1), Some(frame_stream(&[(4, 2, 1, 1, 100, 100)])), &[(0, &[0x4e59])]);
        assert!(placed_boxes(&read(&data).unwrap()).is_empty());
        assert_eq!(String::from_utf8(export_html(&read(&data).unwrap()).unwrap()).unwrap().matches('乙').count(), 1);
        let data = frame_container(Some(1), None, &[(0, &[0x4e59])]);
        assert!(placed_boxes(&read(&data).unwrap()).is_empty());
        assert_eq!(String::from_utf8(export_html(&read(&data).unwrap()).unwrap()).unwrap().matches('乙').count(), 1);
        let data = frame_container(Some(1), Some(frame_stream(&[(0, 2, 1, 1, 100, 100), (0, 2, 9, 9, 100, 100)])), &[(0, &[0x4e59])]);
        assert_eq!(placed_boxes(&read(&data).unwrap()).len(), 1);
    }

    /// K06: a frame wholly outside the paper is not placed (and its text follows the body).
    #[test]
    fn k06_a_frame_outside_the_paper_is_not_placed() {
        let frames = frame_stream(&[(0, 2, 30000, 100, 100, 100), (1, 2, 100, -32000, 100, 100)]);
        let data = frame_container(Some(1), Some(frames), &[(0, &[0x4e59]), (1, &[0x4e19])]);
        assert!(placed_boxes(&read(&data).unwrap()).is_empty());
        let html = String::from_utf8(export_html(&read(&data).unwrap()).unwrap()).unwrap();
        assert!(html.contains('乙') && html.contains('丙'));
    }

    /// Q8 / L06: the frames that are not placed (not anchored to the paper or in the text; frames of text with a text) are counted for the notice.
    #[test]
    fn l06_unplaced_frames_are_counted_for_the_notice() {
        let frames = frame_stream(&[(0, 2, 1000, 2000, 5000, 1000), (1, 2, 1, 1, 1, 1), (2, 4, 1, 1, 1, 1)]);
        // No anchor in the text: the text follows the body, and the notice counts it.
        let data = frame_container_with(Some(frames.clone()), &[(0, &[0x4e59])], &[]);
        assert_eq!(omitted_content(&data).unwrap().unplaced_frames, 1);
        assert!(placed_boxes(&read(&data).unwrap()).is_empty());
        // Anchored to the paper and in the text: placed, nothing to say.
        let data = frame_container(Some(1), Some(frames), &[(0, &[0x4e59])]);
        assert_eq!(omitted_content(&data).unwrap().unplaced_frames, 0);
        assert_eq!(placed_boxes(&read(&data).unwrap()).len(), 1);
    }

    /// K07: the box is kept when the document is written as DOCX and read again.
    #[test]
    fn k07_the_box_survives_docx() {
        let data = frame_container(Some(1), Some(frame_stream(&[(0, 2, 1000, 2000, 5000, 1000)])), &[(0, &[0x4e59])]);
        let presentation = read(&data).unwrap();
        let docx = export_docx(&presentation).unwrap();
        let again = ibis_formats::read(&docx).unwrap();
        let boxes = placed_boxes(&again);
        assert_eq!(boxes.len(), 1, "{boxes:?}");
        assert_eq!(boxes[0].0, "乙");
        assert!((boxes[0].1 - 360_000).abs() <= 1 && (boxes[0].2 - 720_000).abs() <= 1);
        assert!((boxes[0].3 - 1_800_000).abs() <= 1 && (boxes[0].4 - 360_000).abs() <= 1);
    }

    #[test]
    fn compressed_template_imports_text_and_preserves_omission_diagnostics() {
        use ibis_ooxml::cfb::Item;
        let inner = ibis_ooxml::cfb::write(&[
            Item::stream("DocumentText", decode::fixture(&[0x7532, 0x4e59])),
            Item::storage("Embedding 1"),
        ]);
        let wrapper = compressed::fixture(&inner);
        let outer = ibis_ooxml::cfb::write(&[Item::stream("JSCompDocument", wrapper)]);
        assert!(is_extension("JTTC"));
        assert!(is_jtd(&outer));
        assert_eq!(inspect(&outer).unwrap().units, vec![0x7532, 0x4e59]);
        assert_eq!(omitted_content(&outer).unwrap().embedded_objects, 1);
        let doc = read(&outer).unwrap();
        let docx = export_docx(&doc).unwrap();
        let reopened = ibis_formats::read(&docx).unwrap();
        assert!(reopened.flow.unwrap().body.iter().any(|block| matches!(block, Block::Paragraph(p) if p.text().contains("甲乙"))));
    }

    #[test]
    fn image_only_document_reports_that_embedded_content_is_unsupported() {
        use ibis_ooxml::cfb::Item;
        let inner = ibis_ooxml::cfb::write(&[
            Item::stream("DocumentText", decode::fixture(&[10, 10])),
            Item::storage("Embedding 1"),
        ]);
        let outer = ibis_ooxml::cfb::write(&[Item::stream("JSCompDocument", compressed::fixture(&inner))]);
        let error = match read(&outer) { Ok(_) => panic!("must not present a blank preview as a successful import"), Err(error) => error };
        assert!(error.to_string().contains("埋め込み"));
    }

    #[test]
    fn oversized_root_text_does_not_fall_back_to_compressed_content() {
        use ibis_ooxml::cfb::Item;
        let inner = ibis_ooxml::cfb::write(&[Item::stream("DocumentText", decode::fixture(&[0x7532]))]);
        let data = ibis_ooxml::cfb::write(&[
            Item::stream("DocumentText", vec![0; MAX_STREAM + 1]),
            Item::stream("JSCompDocument", compressed::fixture(&inner)),
        ]);
        assert!(source_document(&data).is_err());
    }

    #[test]
    fn explicitly_agreeing_font_references_survive_word_export() {
        let data = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&[0x7532])),
            ibis_ooxml::cfb::Item::stream(
                "Font",
                font::fixture(&[
                    (0, "ＭＳ ゴシック", 400, false),
                    (9, "ＭＳ 明朝", 400, false),
                ]),
            ),
            ibis_ooxml::cfb::Item::stream("DocumentViewStyles", font_styles(9, 9)),
        ]);
        let model = read(&data).unwrap();
        let saved = ibis_formats::read(&export_docx(&model).unwrap()).unwrap();
        for doc in [&model, &saved] {
            let flow = doc.flow.as_ref().unwrap();
            assert_eq!(
                flow.styles.defaults_run.east_asian_font.as_deref(),
                Some("ＭＳ 明朝")
            );
            let Block::Paragraph(p) = &flow.body[0] else {
                panic!("paragraph")
            };
            assert_eq!(
                p.runs[0].style.east_asian_font.as_deref(),
                Some("ＭＳ 明朝")
            );
        }
        let fonts = inspect_fonts(&data).unwrap();
        assert!(default_font(&font_styles(0, 9), &fonts).is_none());
        // K0290: 0xfffe in the second number leaves the first in force (Ichitaro's PDFs).
        assert_eq!(default_font(&font_styles(9, 0xfffe), &fonts).map(|f| f.face.as_str()), Some("ＭＳ 明朝"));
        assert_eq!(default_font(&font_styles(0, 0xfffe), &fonts).map(|f| f.face.as_str()), Some("ＭＳ ゴシック"));
    }

    #[test]
    fn word_size_rounding_does_not_change_character_grid_pitch_or_accumulate() {
        let mut model = read(&fixture("甲")).unwrap();
        let flow = std::sync::Arc::make_mut(model.flow.as_mut().unwrap());
        std::sync::Arc::make_mut(&mut flow.styles).defaults_run.size = Some(1114);
        flow.page.char_space = Some(910);
        let expected = 1114 * 127 + 910;
        let first = ibis_formats::read(&export_docx(&model).unwrap()).unwrap();
        let second = ibis_formats::read(&export_docx(&first).unwrap()).unwrap();
        for doc in [&first, &second] {
            let flow = doc.flow.as_ref().unwrap();
            let pitch = i64::from(flow.styles.defaults_run.size.unwrap()) * 127
                + flow.page.char_space.unwrap();
            assert!(
                (pitch - expected).abs() <= 4,
                "full-width pitch changed: {pitch}"
            );
        }
        assert_eq!(model.flow.as_ref().unwrap().page.char_space, Some(910));
    }

    #[test]
    fn body_ruby_keeps_its_base_attributes_and_colour() {
        let units = [
            0x1c, 1, 7, 0, 0, 3, 0x1d, 0x6f22, 0x1e, 5, 0, 1, 0x1f, 0x1c, 1, 7, 0, 1, 0x82, 0x1d,
            0x304b, 0x3093, 0x1e, 5, 0, 1, 0x1f,
        ];
        let mut styles = vec![0];
        styles.extend(7u32.to_be_bytes());
        styles.extend([0xfe, 20, 4, 0x84, 0, 0, 0, 15, 4, 0, 0, 0, 0xff, 0xff, 0]);
        styles.push(0);
        styles.extend(((units.len() - 8) as u32).to_be_bytes());
        let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream(
            "DocumentText",
            decode::fixture_with_styles(&units, &styles),
        )]);
        let model = read(&data).unwrap();
        let saved = ibis_formats::read(&export_docx(&model).unwrap()).unwrap();
        for doc in [&model, &saved] {
            let Block::Paragraph(p) = &doc.flow.as_ref().unwrap().body[0] else {
                panic!("paragraph")
            };
            assert!(
                matches!(&p.runs[0].kind, FlowRunKind::Ruby { base, text, .. } if base == "漢" && text == "かん")
            );
            assert!(p.runs[0].style.bold);
            assert_eq!(p.runs[0].style.color, Rgb::from_rgb(255, 0, 0));
        }
    }

    #[test]
    fn observed_direction_field_with_signed_prefix_is_decoded_without_guessing_from_paper() {
        for signed in [-3i32, -1, 0] {
            let mut value = vec![0, 0, 0x51];
            value.extend(signed.to_be_bytes());
            value.push(1);
            for _ in 0..10 {
                value.extend(700u16.to_be_bytes());
            }
            let mut records = vec![0x10, 2];
            records.extend((value.len() as u16).to_be_bytes());
            records.extend(value);
            let mut styles = vec![0, 1, 0, 2, 0x10, 0];
            styles.extend((records.len() as u32).to_be_bytes());
            styles.extend(records);
            assert_eq!(view_style_direction(&styles), Some(true));
        }
    }

    #[test]
    fn paragraph_alignment_hanging_indent_and_fixed_feed_survive_docx() {
        let payload = [
            0, 0x24, 1, 1, 0x26, 5, 0, 4, 0, 2, 0, 0x20, 4, 8, 500, 8, 500, 0xffff, 0,
        ];
        let length = (payload.len() + 7) as u16;
        let mut units = vec![0x1c, 0x10, length];
        units.extend(payload);
        units.extend([length, 0, 0x10, 0x1f, 0x7532]);
        let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream(
            "DocumentText",
            decode::fixture(&units),
        )]);
        let model = read(&data).unwrap();
        let saved = ibis_formats::read(&export_docx(&model).unwrap()).unwrap();
        for (is_saved, doc) in [(false, &model), (true, &saved)] {
            let Block::Paragraph(p) = &doc.flow.as_ref().unwrap().body[0] else {
                panic!("paragraph")
            };
            assert_eq!(p.align, ibis_doc_model::FlowAlign::Center);
            assert_eq!(p.left_chars, Some(200));
            assert_eq!(p.first_line_chars, Some(-100));
            // K0290: the layout reads the indents in EMU; 4 and 2 half-cells (67_500 EMU = 106.299 twips).
            // Direct JTD read is exact; DOCX roundtrip quantizes `w:left`/`w:hanging` to integer twips (635 EMU).
            let tol = if is_saved { 635 } else { 0 };
            assert!(
                p.left > 0 && (p.left + 2 * p.first_line).abs() <= tol,
                "saved={is_saved} left={} first_line={}",
                p.left,
                p.first_line
            );
            assert!(
                matches!(p.line, ibis_doc_model::LineHeight::Exact(feed) if (feed - 180_000).abs() < 635)
            );
        }
    }

    #[test]
    fn blank_document_and_zero_width_blank_ruled_line_are_kept() {
        let empty = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream(
            "DocumentText",
            decode::fixture(&[]),
        )]);
        let blank = read(&empty).unwrap();
        assert_eq!(blank.flow.as_ref().unwrap().page.top, 30 * 36_000);
        assert_eq!(
            blank.flow.as_ref().unwrap().page.doc_grid_type,
            ibis_doc_model::DocGridType::LinesAndChars
        );
        let layout = parse_rules(&[100, 0, 0, 8, 0, 0, 97, 0xffff, 0]).unwrap();
        let rows = table_candidates(vec![
            Segment::RowStart(100),
            Segment::RowRules(layout),
            Segment::CellStart(0, 0, None),
            Segment::RowEnd,
        ]);
        assert!(
            matches!(&rows[..], [Segment::Table { cells, .. }] if cells.len() == 1 && cells[0].0 == 0 && cells[0].1 == 100)
        );
    }

    #[test]
    fn tlv_rule_item_after_another_item_is_not_lost() {
        let values = [100, 0, 3, 0x23, 0, 0, 90, 0x23, 3];
        let mut payload = vec![0, 0x2a, 2, 0x1234, 0, 0x8f, values.len() as u16];
        payload.extend(values);
        payload.extend([0xffff, 0]);
        let length = (payload.len() + 7) as u16;
        let mut units = vec![0x1c, 0x10, length];
        units.extend(payload);
        units.extend([length, 0, 0x10, 0x1f, 0x7532]);
        let segments = extract(&decode::fixture(&units)).unwrap();
        assert!(segments.iter().any(|s| matches!(s, Segment::RowStart(100))));
        assert!(segments.iter().any(|s| matches!(s, Segment::RowRules(_))));
    }

    #[test]
    fn character_attributes_require_the_enable_flag() {
        use std::{collections::BTreeMap, sync::Arc};
        let mut document = decode::decode(&decode::fixture(&[0x7532])).unwrap();
        let mut properties = BTreeMap::from([
            (2, vec![1, 0xa7]),
            (13, vec![0, 2]),
            (15, vec![0, 0x33, 0x22, 0x11]),
            (20, vec![0x94, 0, 0, 0x10]),
        ]);
        document.styles = vec![StyleSpan {
            units: 0..1,
            properties: Arc::new(properties.clone()),
        }];
        let style = run_style(&document, 0, &FlowRunStyle::default(), &[]);
        assert_eq!(style.size, 1199);
        assert!(style.bold && style.italic && style.underline);
        assert_eq!(style.underline_style, ibis_doc_model::UnderlineStyle::Thick);
        assert_eq!(style.color, Rgb::from_rgb(0x11, 0x22, 0x33));
        let mut model = read(&fixture("甲")).unwrap();
        let flow = std::sync::Arc::make_mut(model.flow.as_mut().unwrap());
        let Block::Paragraph(p) = &mut flow.body[0] else {
            panic!("paragraph")
        };
        p.runs[0] = import_run(FlowRunKind::Text("甲".into()), style.clone());
        let reopened = ibis_formats::read(&export_docx(&model).unwrap()).unwrap();
        let Block::Paragraph(p) = &reopened.flow.as_ref().unwrap().body[0] else {
            panic!("paragraph")
        };
        assert!(p.runs[0].style.bold && p.runs[0].style.italic && p.runs[0].style.underline);
        assert_eq!(p.runs[0].style.color, style.color);
        assert_eq!(p.runs[0].style.size, 1200);

        properties.insert(20, vec![0x3c, 0, 0, 0]);
        document.styles[0].properties = Arc::new(properties);
        assert_eq!(
            run_style(&document, 0, &FlowRunStyle::default(), &[]),
            FlowRunStyle::default()
        );
    }

    #[test]
    fn character_attributes_name_the_east_asian_face_and_the_width() {
        // K0290 T3: property 3 is a number in the font table (0xffff: none), property 4 the width in percent (0: none).
        use std::{collections::BTreeMap, sync::Arc};
        let fonts = font::parse(&font::fixture(&[(0, "ＭＳ ゴシック", 400, false), (2, "ＭＳ 明朝", 400, false), (3, "ｼｽﾃﾑ明朝", 400, false)])).unwrap();
        let defaults = FlowRunStyle { east_asian_font: Some("ＭＳ ゴシック".into()), ..FlowRunStyle::default() };
        let mut document = decode::decode(&decode::fixture(&[0x7532, 0x4e59, 0x4e19, 0x4e01])).unwrap();
        let span = |units: std::ops::Range<usize>, face: u16, width: u8| StyleSpan {
            units,
            properties: Arc::new(BTreeMap::from([
                (3, face.to_be_bytes().to_vec()),
                (4, vec![width]),
                (20, vec![0x80, 0, 0, 0]),
            ])),
        };
        document.styles = vec![span(0..1, 2, 0), span(1..2, 0xffff, 50), span(2..3, 3, 0), span(3..4, 9, 0)];
        let style = |at| run_style(&document, at, &defaults, &fonts);
        assert_eq!(style(0).east_asian_font.as_deref(), Some("ＭＳ 明朝"));
        assert_eq!(style(0).scale, 100);
        assert_eq!(style(1).east_asian_font.as_deref(), Some("ＭＳ ゴシック"));
        assert_eq!(style(1).scale, 50);
        assert_eq!(style(2).east_asian_font.as_deref(), Some("ＭＳ 明朝"));
        // A number the font table does not have keeps the default face.
        assert_eq!(style(3).east_asian_font.as_deref(), Some("ＭＳ ゴシック"));
        // K0290 S4: the height (property 5) is the size; the width (property 4) a share of the height.
        let scaled = |width: u8, height: u8| {
            let mut document = decode::decode(&decode::fixture(&[0x7532])).unwrap();
            document.styles = vec![StyleSpan {
                units: 0..1,
                properties: Arc::new(BTreeMap::from([(4, vec![width]), (5, vec![height]), (20, vec![0x80, 0, 0, 0])])),
            }];
            let style = run_style(&document, 0, &FlowRunStyle { size: 1000, ..FlowRunStyle::default() }, &[]);
            (style.size, style.scale)
        };
        assert_eq!(scaled(0x42, 0x42), (660, 100));
        assert_eq!(scaled(0x64, 0xc8), (2000, 50));
        assert_eq!(scaled(0xc8, 0x64), (1000, 200));
        assert_eq!(scaled(0x32, 0x64), (1000, 50));
        assert_eq!(scaled(0x32, 0), (1000, 50));
        assert_eq!(scaled(0, 0), (1000, 100));
    }

    #[test]
    fn a_character_of_bit_8_is_off_the_character_grid() {
        // K0290 B7: property 0x14 with bit 8 (its third byte's bit 0, alps 111's `80 00 01 00`) sets the characters off the character grid; without it
        // (`80 00 00 00`, the copy alps111-off) they are on it.
        use std::{collections::BTreeMap, sync::Arc};
        let mut document = decode::decode(&decode::fixture(&[0x7532, 0x4e59, 0x4e19])).unwrap();
        let span = |units: std::ops::Range<usize>, flags: [u8; 4]| StyleSpan { units, properties: Arc::new(BTreeMap::from([(20, flags.to_vec())])) };
        document.styles = vec![span(0..1, [0x80, 0, 1, 0]), span(1..2, [0x80, 0, 0, 0]), span(2..3, [0xbc, 0, 0x41, 0])];
        let on_grid = |at| run_style(&document, at, &FlowRunStyle::default(), &[]).snap_to_grid;
        assert!(!on_grid(0), "bit 8 sets the character off the grid");
        assert!(on_grid(1), "without it the character is on the grid");
        assert!(!on_grid(2), "aomori's `bc 00 41 00` has the bit");
        assert!(FlowRunStyle::default().snap_to_grid, "a run is on the grid unless its reader says not");
    }

    #[test]
    fn k0290_s2_prop18_character_spacing_and_grid_flags() {
        // K0290-0x400a-and-prop18.md S2 (R2) + K0290-prop20-bit23-and-rel-spacing.md R1:
        // flags & 0x300 selects the character-spacing mode:
        // 0x000 = on grid (prop 18 ignored), 0x100 = off grid + prop 18 as signed 1/1000 em of result.size (1/100 pt = 127 EMU),
        // 0x200 = off grid + prop 18 (signed i16 in 1/100 mm = 360 EMU), 0x300 = off grid (prop 18 ignored).
        use std::{collections::BTreeMap, sync::Arc};
        let mut document = decode::decode(&decode::fixture(&[0x7532; 7])).unwrap();
        let mk = |i: usize, flags: u32, p18: i16| StyleSpan {
            units: i..i + 1,
            properties: Arc::new(BTreeMap::from([(18, p18.to_be_bytes().to_vec()), (20, flags.to_be_bytes().to_vec())])),
        };
        document.styles = vec![
            mk(0, 0x8000_0000, 42),
            mk(1, 0x8000_0100, 42),
            mk(2, 0x8000_0200, 42),
            mk(3, 0x8000_0200, -17),
            mk(4, 0x8000_0200, 0),
            mk(5, 0x8000_0300, 42),
            mk(6, 0x8000_0100, 0),
        ];
        let defaults = FlowRunStyle::default();
        let at = |i| {
            let s = run_style(&document, i, &defaults, &[]);
            (s.snap_to_grid, s.spacing)
        };
        assert_eq!(at(0), (true, 0), "0x000 keeps grid and ignores prop 18");
        assert_eq!(at(1), (false, i64::from(defaults.size) * 127 * 42 / 1000), "0x100 turns grid off and applies relative 1/1000 em prop 18");
        assert_eq!(at(2), (false, 42 * 360), "0x200 turns grid off and applies positive prop 18");
        assert_eq!(at(3), (false, -17 * 360), "0x200 turns grid off and applies negative prop 18");
        assert_eq!(at(4), (false, 0), "0x200 with prop 18 = 0 turns grid off");
        assert_eq!(at(5), (false, 0), "0x300 turns grid off and ignores prop 18");
        assert_eq!(at(6), (false, 0), "0x100 with prop 18 = 0 turns grid off with zero spacing");
    }

    #[test]
    fn document_default_size_is_saved_in_styles_not_just_individual_runs() {
        let mut model = read(&fixture("甲")).unwrap();
        let flow = std::sync::Arc::make_mut(model.flow.as_mut().unwrap());
        std::sync::Arc::make_mut(&mut flow.styles).defaults_run.size = Some(1400);
        let reopened = ibis_formats::read(&export_docx(&model).unwrap()).unwrap();
        assert_eq!(reopened.flow.unwrap().styles.defaults_run.size, Some(1400));
    }

    #[test]
    fn numeric_inline_fields_are_preserved_but_not_serialized_as_xml_controls() {
        let bytes = decode::fixture(&[0x1c, 1, 7, 0, 0, 1, 0x1d, 5, 0x1e, 5, 0, 1, 0x1f, 0x7532]);
        let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", bytes)]);
        let decoded = inspect(&data).unwrap();
        assert_eq!(decoded.units[7], 5);
        assert_eq!(decoded.diagnostics.len(), 1);
        let reopened = ibis_formats::read(&export_docx(&read(&data).unwrap()).unwrap()).unwrap();
        assert!(matches!(&reopened.flow.unwrap().body[0], Block::Paragraph(p) if p.text() == "甲"));
    }

    #[test]
    fn attached_rule_is_at_its_partial_endpoint_not_at_the_next_item() {
        let layout = parse_rules(&[100, 0, 0, 0x14, 1, 0x16, 96, 0xffff, 0]).unwrap();
        let line = FlowBorder {
            width: 6350,
            color: Rgb::BLACK,
            style: BorderStyle::Single,
            space: 0,
            art: None, auto: false, theme: None
        };
        let lines = rule_extra_lines(&layout, 100, line);
        assert!(
            lines
                .iter()
                .any(|l| (l.x1, l.y1, l.x2, l.y2) == (100, 5000, 300, 5000))
        );
        assert!(
            lines
                .iter()
                .any(|l| (l.x1, l.y1, l.x2, l.y2) == (300, 5000, 300, 10000))
        );
    }

    #[test]
    fn rule_header_maps_only_complete_cell_edges_and_survives_docx() {
        let mut units: Vec<u16> = vec![
            0x1c, 0x10, 27, 0, 0x8f, 15, 100, 0, 3, 0x2b, 0, 8, 42, 0x23, 0, 0, 42, 0x23, 0, 0, 6,
            0xffff, 0, 27, 0, 0x10, 0x1f,
        ];
        units.extend([0x1c, 0x30, 12, 0, 0, 2, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend([0x1c, 0x30, 12, 0, 6, 46, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("甲".encode_utf16());
        units.extend([0x1c, 0x30, 12, 0, 50, 90, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("乙".encode_utf16());
        units.extend([0x1c, 0x30, 12, 0, 94, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend([0x0e, 0, 0, 0, 0, 0, 0, 0]);
        let mut stream = b"SsmgV.01".to_vec();
        for unit in units {
            stream.extend_from_slice(&unit.to_be_bytes());
        }
        let units: Vec<u16> = stream[8..]
            .chunks_exact(2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .collect();
        let input = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream(
            "DocumentText",
            decode::fixture(&units),
        )]);
        let imported = read(&input).unwrap();
        let saved = ibis_formats::read(&export_docx(&imported).unwrap()).unwrap();
        for doc in [&imported, &saved] {
            let table = doc
                .flow
                .as_ref()
                .unwrap()
                .body
                .iter()
                .find_map(|b| match b {
                    Block::Table(t) => Some(t),
                    _ => None,
                })
                .unwrap();
            assert_eq!(table.rows[0].cells.len(), 4);
            let a = &table.rows[0].cells[1];
            let b = &table.rows[0].cells[2];
            assert!(a.borders[3].is_some() && a.borders[1].is_some());
            assert!(a.borders[2].is_some());
            assert!(b.borders[2].is_none());
            assert!(b.borders[1].is_some());
        }
    }

    #[test]
    fn malformed_rule_records_are_not_promoted() {
        let good = [
            100, 0, 3, 0x2b, 0, 8, 42, 0x23, 0, 0, 42, 0x23, 0, 0, 6, 0xffff, 0,
        ];
        let layout = parse_rules(&good).unwrap();
        assert_eq!(
            layout.points.iter().map(|p| p.position).collect::<Vec<_>>(),
            [4, 48, 92]
        );
        let short_last = [21, 0, 0, 0x13, 0, 0, 8, 0x13, 9, 0xffff, 0];
        assert_eq!(
            parse_rules(&short_last)
                .unwrap()
                .points
                .iter()
                .map(|p| p.position)
                .collect::<Vec<_>>(),
            [1, 11]
        );
        let mut bad = good;
        bad[0] = 99;
        assert!(parse_rules(&bad).is_none());
        bad = good;
        bad[15] = 0;
        assert!(parse_rules(&bad).is_none());
        assert!(parse_rules(&good[..10]).is_none());
    }

    /// K0290 V4 (`tasks/doc/test-design/K0290-vertical-rules.md`): a rule point is one line. The padding cell of one unit between the table's edge
    /// and a box (police 08) draws the box's rule only on its inner edge; a point on the table's edge itself is drawn there too.
    #[test]
    fn k0290_v4_a_rule_point_is_drawn_once() {
        let point = |position| RulePoint {
            position,
            flags: 0x33,
            partial: 0,
            link: 0,
            types: [1; 4],
            linked_types: [1; 4],
            colors: [Rgb::BLACK; 4],
            linked_colors: [Rgb::BLACK; 4],
        };
        let line = FlowBorder { width: 7_620, color: Rgb::BLACK, style: BorderStyle::Single, space: 0, art: None, auto: false, theme: None };
        let drawn = |borders: [Option<Option<FlowBorder>>; 4]| (borders[3] == Some(Some(line)), borders[1] == Some(Some(line)));
        let boxed = RuleLayout { points: vec![point(1), point(75)] };
        // The table's left padding [0, 1] and right padding [75, 76], with and without knowing they are padding.
        assert_eq!(drawn(rule_cell_borders(&boxed, 0, 1, [true, false], line)), (false, true));
        assert_eq!(drawn(rule_cell_borders(&boxed, 0, 1, [false; 2], line)), (false, true));
        assert_eq!(drawn(rule_cell_borders(&boxed, 75, 76, [false, true], line)), (true, false));
        assert_eq!(drawn(rule_cell_borders(&boxed, 75, 76, [false; 2], line)), (true, false));
        // The box between them keeps both its rules.
        assert_eq!(drawn(rule_cell_borders(&boxed, 1, 75, [false; 2], line)), (true, true));
        // A padding cell of two units: the point in its middle is not drawn on its outer edge.
        assert_eq!(drawn(rule_cell_borders(&RuleLayout { points: vec![point(1)] }, 0, 2, [true, false], line)), (false, true));
        // A rule on the table's edge itself is drawn there.
        let edged = RuleLayout { points: vec![point(0), point(1)] };
        assert_eq!(drawn(rule_cell_borders(&edged, 0, 1, [true, false], line)), (true, true));
        // Which edges are padding: an empty cell at the table's left or right end.
        let grid = [0, 1, 75, 76];
        assert_eq!(filler_edges(&(0, 1, 0, 1, None, Vec::new()), &grid), [true, false]);
        assert_eq!(filler_edges(&(75, 76, 2, 3, None, Vec::new()), &grid), [false, true]);
        assert_eq!(filler_edges(&(0, 76, 0, 3, None, vec![Segment::PageBreak]), &grid), [false, false]);
        // A source cell whose edges are not the grid's is not padding, empty or not.
        assert_eq!(filler_edges(&(2, 74, 0, 3, None, Vec::new()), &grid), [false, false]);
    }

    #[test]
    fn empty_rule_line_keeps_its_interior_and_bottom_edge() {
        let layout = RuleLayout {
            points: vec![
                RulePoint {
                    position: 4,
                    flags: 0x2b,
                    partial: 0,
                    link: 8,
                    types: [1; 4],
                    linked_types: [1; 4],
                    colors: [Rgb::BLACK; 4],
                    linked_colors: [Rgb::BLACK; 4],
                },
                RulePoint {
                    position: 96,
                    flags: 0x23,
                    partial: 0,
                    link: 0,
                    types: [1; 4],
                    linked_types: [1; 4],
                    colors: [Rgb::BLACK; 4],
                    linked_colors: [Rgb::BLACK; 4],
                },
            ],
        };
        let segments = table_candidates(vec![
            Segment::RowStart(100),
            Segment::RowRules(layout.clone()),
            Segment::CellStart(0, 2, None),
            Segment::CellStart(98, 100, None),
            Segment::RowEnd,
        ]);
        let [
            Segment::Table {
                cells,
                rules: Some(parsed),
                ..
            },
        ] = segments.as_slice()
        else {
            panic!("expected empty ruled table")
        };
        assert_eq!(cells.len(), 2);
        assert_eq!((cells[0].0, cells[0].1), (0, 2));
        let (grid, mapped) = table_grid(cells.clone(), Some(parsed), 100);
        assert_eq!(grid, [0, 4, 96, 100]);
        assert_eq!((mapped[1].0, mapped[1].1), (4, 96));
        let line = FlowBorder {
            width: 6350,
            color: Rgb::BLACK,
            style: BorderStyle::Single,
            space: 0,
            art: None, auto: false, theme: None
        };
        assert!(
            rule_cell_borders(parsed, mapped[1].0, mapped[1].1, [false; 2], line)[2]
                .unwrap()
                .is_some()
        );
        let mut partial = layout;
        partial.points[0].partial = 1;
        assert!(
            rule_cell_borders(&partial, 6, 94, [false; 2], line)[2]
                .unwrap()
                .is_none()
        );
        partial.points[0].flags = 0x21;
        partial.points[0].link = 0x24;
        let borders = rule_cell_borders(&partial, 6, 94, [false; 2], line);
        assert!(
            borders[3].unwrap().is_none(),
            "half-height is not a full cell edge"
        );
        assert!(
            borders[2].unwrap().is_none(),
            "a middle line is not a bottom edge"
        );
    }

    #[test]
    fn half_and_middle_rules_become_bounded_row_lines() {
        let layout = RuleLayout {
            points: vec![
                RulePoint {
                    position: 4,
                    flags: 0x16,
                    partial: 0,
                    link: 0x14,
                    types: [1; 4],
                    linked_types: [1; 4],
                    colors: [Rgb::BLACK; 4],
                    linked_colors: [Rgb::BLACK; 4],
                },
                RulePoint {
                    position: 96,
                    flags: 0x11,
                    partial: 0,
                    link: 0,
                    types: [1; 4],
                    linked_types: [1; 4],
                    colors: [Rgb::BLACK; 4],
                    linked_colors: [Rgb::BLACK; 4],
                },
            ],
        };
        let line = FlowBorder {
            width: 6350,
            color: Rgb::BLACK,
            style: BorderStyle::Single,
            space: 0,
            art: None, auto: false, theme: None
        };
        let lines = rule_extra_lines(&layout, 100, line);
        let coordinates: Vec<_> = lines
            .iter()
            .map(|line| (line.x1, line.y1, line.x2, line.y2))
            .collect();
        assert_eq!(
            coordinates,
            [
                (400, 5000, 400, 10000),
                (400, 5000, 9600, 5000),
                (9600, 0, 9600, 5000)
            ]
        );
        assert_eq!(lines[1].points(200.0, 40.0), ((8.0, 20.0), (192.0, 20.0)));
        assert_eq!(lines[1].points(100.0, 20.0), ((4.0, 10.0), (96.0, 10.0)));
        assert!(rule_extra_lines(&layout, 0, line).is_empty());
    }
    fn fixture(text: &str) -> Vec<u8> {
        let mut s = b"SsmgV.01".to_vec();
        for n in [0x001c_u16, 0x0010, 7, 7, 0, 0x0010, 0x001f]
            .into_iter()
            .chain(text.encode_utf16())
            .chain([0u16])
        {
            s.extend_from_slice(&n.to_be_bytes());
        }
        let units: Vec<u16> = s[8..]
            .chunks_exact(2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .collect();
        ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream(
            "DocumentText",
            decode::fixture(&units),
        )])
    }
    #[test]
    fn reads_text_and_is_recognized_before_xls() {
        let bytes = fixture("日本語\nsecond");
        assert!(is_jtd(&bytes));
        let result = read(&bytes).unwrap();
        let flow = result.flow.unwrap();
        assert_eq!(flow.body.len(), 2);
        assert!(matches!(&flow.body[0], Block::Paragraph(p) if p.text() == "日本語"));
        assert!(matches!(&flow.body[1], Block::Paragraph(p) if p.text() == "second"));
    }
    #[test]
    fn a_paragraph_without_a_line_feed_of_its_own_is_one_grid_line() {
        // K0290: Ichitaro's lines are the grid's pitch apart however tall the type (Word would give a tall line two grid lines).
        let flow = read(&fixture("日本語\nsecond")).unwrap().flow.unwrap();
        let pitch = flow.page.line_pitch.unwrap();
        for block in &flow.body {
            let Block::Paragraph(p) = block else { panic!("paragraph") };
            assert_eq!(p.line, ibis_doc_model::LineHeight::Exact(pitch));
            assert_eq!(p.direct.line, Some(ibis_doc_model::LineHeight::Exact(pitch)));
            // K0290 H5: its lines are the grid's, which Ichitaro makes taller by its larger text (`mark_grid_lines`).
            assert!(p.exact_line_grows);
        }
    }
    #[test]
    fn k0290_the_grid_lines_grow_unless_the_view_styles_set_them_to_whole_lines() {
        let styles = |records: &[(u16, &[u8])]| {
            let mut body = Vec::new();
            for (tag, value) in records {
                body.extend(tag.to_be_bytes());
                body.extend((value.len() as u16).to_be_bytes());
                body.extend(*value);
            }
            let mut data = vec![0, 1, 0, 2, 0x10, 0];
            data.extend((body.len() as u32).to_be_bytes());
            data.extend(body);
            data
        };
        // 解散届, hanyo: no 0x1012 -> Continuous. aomori/fukushima: 01 00 01|02 and active 0x1013 -> GridMultiple;
        // 0x1013 = 01 ff ff or 0x1012 mask 00 -> Continuous.
        use ibis_doc_model::ExactLineGrowMode;
        assert_eq!(grid_line_grow_mode(&styles(&[(0x1013, &[1, 0xff, 0xff])])), (ExactLineGrowMode::Continuous, true));
        assert_eq!(grid_line_grow_mode(&styles(&[(0x1013, &[1, 0x15, 0x10])])), (ExactLineGrowMode::Continuous, true));
        assert_eq!(grid_line_grow_mode(&styles(&[(0x1012, &[1, 0, 1]), (0x1013, &[1, 0x15, 0x10])])), (ExactLineGrowMode::GridMultiple, true));
        assert_eq!(grid_line_grow_mode(&styles(&[(0x1012, &[1, 0, 2]), (0x1013, &[1, 0x15, 0x10])])), (ExactLineGrowMode::GridMultiple, true));
        assert_eq!(grid_line_grow_mode(&styles(&[(0x1012, &[1, 0, 1]), (0x1013, &[1, 0xff, 0xff])])), (ExactLineGrowMode::Continuous, true));
        assert_eq!(grid_line_grow_mode(&styles(&[(0x1012, &[0, 0, 1]), (0x1013, &[1, 0x15, 0x10])])), (ExactLineGrowMode::Continuous, true));
        assert_eq!(grid_line_grow_mode(&[]), (ExactLineGrowMode::Continuous, true));
    }
    #[test]
    fn k0290_h5_a_paragraph_with_a_line_feed_of_its_own_does_not_grow() {
        // A 0x20 record (8: 5 mm) gives the paragraph its own line feed: Ichitaro does not make its lines taller by their larger text (its PDFs of 458045).
        let payload = [0, 0x20, 4, 8, 500, 8, 500, 0xffff, 0];
        let length = (payload.len() + 7) as u16;
        let mut units = vec![0x1c, 0x10, length];
        units.extend(payload);
        units.extend([length, 0, 0x10, 0x1f, 0x7532]);
        let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units))]);
        let flow = read(&data).unwrap().flow.unwrap();
        let Block::Paragraph(p) = &flow.body[0] else { panic!("paragraph") };
        assert!(matches!(p.line, ibis_doc_model::LineHeight::Exact(feed) if (feed - 180_000).abs() < 635), "{:?}", p.line);
        assert!(!p.exact_line_grows);
    }
    #[test]
    fn k0290_r2_the_line_after_the_paragraph_is_the_second_pair_of_the_record() {
        // The record 0x20 has two pairs (kind, value): the paragraph's lines are the first apart, the line after it the second below its last; a second of
        // kind 0 or 255 is the page's own line feed, and the lines are then the grid's, which grow (Ichitaro's PDFs of copies of mext 1242587_023 and
        // pref_aomori kokkaiminasitodoke, `K0290-row-grow-spacing.md` F7). The page's line feed is that of a paragraph with no record.
        let read_one = |payload: &[u16]| {
            let length = (payload.len() + 7) as u16;
            let mut units = vec![0x1c, 0x10, length];
            units.extend(payload);
            units.extend([length, 0, 0x10, 0x1f, 0x7532]);
            let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units))]);
            let flow = read(&data).unwrap().flow.unwrap();
            let Block::Paragraph(p) = &flow.body[0] else { panic!("paragraph") };
            (p.line, p.space_after, p.exact_line_grows)
        };
        let exact = ibis_doc_model::LineHeight::Exact;
        let five_mm = 180_000;
        let ibis_doc_model::LineHeight::Exact(pitch) = read_one(&[0, 0x24, 1, 1, 0xffff, 0]).0 else { panic!("a paragraph with no record is on the grid") };
        assert_ne!(pitch, five_mm);
        assert_eq!(read_one(&[0, 0x20, 4, 8, 500, 8, 500, 0xffff, 0]), (exact(five_mm), 0, false));
        assert_eq!(read_one(&[0, 0x20, 4, 2, 0, 8, 500, 0xffff, 0]), (exact(pitch / 2), five_mm - pitch / 2, false));
        assert_eq!(read_one(&[0, 0x20, 4, 8, 500, 0, 0, 0xffff, 0]), (exact(five_mm), pitch - five_mm, true));
        assert_eq!(read_one(&[0, 0x20, 4, 8, 500, 255, 0, 0xffff, 0]), (exact(five_mm), pitch - five_mm, true));
    }
    #[test]
    fn k0290_r1_a_row_whose_line_feed_is_a_part_of_the_grid_grows() {
        // A ruled row (0x8f) whose record 0x20 sets its line feed to a part of the page's (kind 2: half) grows by its larger text as the grid's
        // lines do; one of a length (kind 8: 5 mm) does not (mext 1242588_001's rows of 90 %, city_akita kyousaisinseisyo's of 10 mm,
        // `K0290-row-grow-spacing.md` F7).
        let grows = |feed: [u16; 4]| {
            let mut items = vec![0x20, 4];
            items.extend(feed);
            items.extend([0x8f, 15, 100, 0, 3, 0x23, 0, 0, 45, 0x23, 0, 0, 45, 0x23, 0, 0, 0]);
            let length = (items.len() + 10) as u16;
            let mut units = vec![0x1c, 0x10, length, 0];
            units.extend(&items);
            units.extend([0xffff, 0, length, 0, 0x10, 0x1f]);
            units.extend([0x1c, 0x30, 12, 0, 0, 48, 0xff, 0, 12, 0, 0x30, 0x1f]);
            units.extend("甲".encode_utf16());
            units.extend([0x1c, 0x30, 12, 0, 52, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
            units.extend("乙".encode_utf16());
            units.push(0x0e);
            let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units))]);
            let flow = read(&data).unwrap().flow.unwrap();
            let table = flow.body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("a table");
            let Block::Paragraph(p) = &table.rows[0].cells[0].blocks[0] else { panic!("cell paragraph") };
            p.exact_line_grows
        };
        assert!(grows([2, 0, 2, 0]));
        assert!(grows([9, 900, 9, 900]));
        assert!(!grows([8, 500, 8, 500]));
    }

    #[test]
    fn exports_recognized_text_as_utf8_html() {
        let model = read(&fixture("日本語 <>&\nsecond")).unwrap();
        let html = String::from_utf8(export_html(&model).unwrap()).unwrap();
        assert!(html.starts_with("<!DOCTYPE html>\n"));
        assert!(html.contains("<meta charset=\"UTF-8\">"));
        // K0290: a paragraph with no record of its own is set to both edges, as Ichitaro sets it (`K0290-oikomi.md` O4).
        assert!(html.contains("<p style=\"text-align:justify\">日本語 &lt;&gt;&amp;</p>"), "{html}");
        assert!(html.contains("<p style=\"text-align:justify\">second</p>"), "{html}");
        let mut without_flow = model;
        without_flow.flow = None;
        assert!(export_html(&without_flow).is_err());
    }

    #[test]
    fn html_preserves_combined_table_spans() {
        use ibis_doc_model::VerticalMerge::{Continue, None, Start};
        let cell = |span, merge| FlowCell { span, merge, ..FlowCell::default() };
        let row = |cells| FlowRow { cells, ..FlowRow::default() };
        let table = FlowTable {
            columns: vec![50, 50, 50, 50],
            rows: vec![
                row(vec![cell(2, Start), cell(1, None), cell(1, None)]),
                row(vec![cell(2, Continue), cell(1, None), cell(1, None)]),
                row(vec![cell(2, Continue), cell(1, None), cell(1, None)]),
                row(vec![cell(2, None), cell(1, Start), cell(1, None)]),
                // The merge starts at grid column 2, but its cell index changes.
                row(vec![cell(0, None), cell(1, None), cell(1, Continue), cell(1, None)]),
                row(vec![cell(2, None), cell(1, None), cell(1, None)]),
                row(vec![cell(2, None), cell(1, Continue), cell(1, None)]),
            ],
            ..FlowTable::default()
        };
        let mut model = read(&fixture("table")).unwrap();
        std::sync::Arc::make_mut(model.flow.as_mut().unwrap()).body = vec![Block::Table(table)];
        let html = String::from_utf8(export_html(&model).unwrap()).unwrap();
        assert!(html.contains("<tr><td colspan=\"2\" rowspan=\"3\"></td><td></td><td></td></tr>"));
        assert_eq!(html.matches("<tr><td></td><td></td></tr>").count(), 2);
        assert!(html.contains("<tr><td colspan=\"2\"></td><td rowspan=\"2\"></td><td></td></tr>"));
        assert_eq!(html.matches("rowspan=").count(), 2, "a merge stops at the first unmerged row");
        assert!(!html.contains("colspan=\"0\""));
    }

    #[test]
    fn html_escapes_ruby_and_keeps_its_style_and_link() {
        let mut model = read(&fixture("ruby")).unwrap();
        let flow = std::sync::Arc::make_mut(model.flow.as_mut().unwrap());
        let Block::Paragraph(paragraph) = &mut flow.body[0] else { panic!("paragraph") };
        let run = &mut paragraph.runs[0];
        run.kind = FlowRunKind::Ruby {
            base: "<&".into(), text: ">&".into(), size: 500, raise: 1000,
            align: RubyAlign::Center, font: None,
        };
        run.style.bold = true;
        run.link = Some(ibis_doc_model::Link::Url("https://example.com/?a=1&b=2".into()));
        let html = String::from_utf8(export_html(&model).unwrap()).unwrap();
        assert!(html.contains("<a href=\"https://example.com/?a=1&amp;b=2\"><strong><ruby>&lt;&amp;<rt>&gt;&amp;</rt></ruby></strong></a>"));
    }

    #[test]
    fn exports_recognized_text_and_page_direction_as_docx() {
        let mut presentation = read(&fixture("日本語\nsecond")).unwrap();
        std::sync::Arc::make_mut(presentation.flow.as_mut().unwrap())
            .page
            .direction = CellDirection::TbRl;
        let data = export_docx(&presentation).unwrap();
        let reopened = ibis_formats::read(&data).unwrap();
        let flow = reopened.flow.unwrap();
        assert!(flow.page.direction.vertical());
        assert!(matches!(&flow.body[0], Block::Paragraph(p) if p.text() == "日本語"));
        assert!(matches!(&flow.body[1], Block::Paragraph(p) if p.text() == "second"));
    }

    #[test]
    fn observed_table_cells_export_with_approximate_grid() {
        let mut units: Vec<u16> = vec![
            0x1c, 0x10, 27, 0, 0x8f, 15, 100, 0, 3, 0x23, 0, 0, 48, 0x23, 0, 0, 48, 0x23, 0, 0, 2,
            0xffff, 0, 27, 0, 0x10, 0x1f,
        ];
        units.extend([0x1c, 0x30, 12, 0, 0, 48, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("甲".encode_utf16());
        units.extend([0x1c, 0x30, 12, 0, 52, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("乙".encode_utf16());
        units.extend([0x0e, 0, 0, 0, 0, 0, 0, 0]);
        let mut stream = b"SsmgV.01".to_vec();
        for u in units {
            stream.extend_from_slice(&u.to_be_bytes());
        }
        let units: Vec<u16> = stream[8..]
            .chunks_exact(2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .collect();
        let input = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream(
            "DocumentText",
            decode::fixture(&units),
        )]);
        let doc = read(&input).unwrap();
        let flow = doc.flow.as_ref().unwrap();
        let table = flow
            .body
            .iter()
            .find_map(|b| match b {
                Block::Table(t) => Some(t),
                _ => None,
            })
            .expect("table");
        assert_eq!(table.rows[0].cells.len(), 3);
        assert!(table.borders.iter().all(|b| *b == Some(None)));
        let reopened = ibis_formats::read(&export_docx(&doc).unwrap()).unwrap();
        let saved = reopened.flow.unwrap();
        let table = saved
            .body
            .iter()
            .find_map(|b| match b {
                Block::Table(t) => Some(t),
                _ => None,
            })
            .expect("saved table");
        assert_eq!(table.rows[0].cells.len(), 3);
        assert!(
            matches!(&table.rows[0].cells[0].blocks[0], Block::Paragraph(p) if p.text() == "甲")
        );
        assert!(
            matches!(&table.rows[0].cells[2].blocks[0], Block::Paragraph(p) if p.text() == "乙")
        );
        assert!(table.borders.iter().all(|b| *b == Some(None)));
    }

    #[test]
    fn vertical_ruled_row_uses_its_pitch_for_cell_baselines_and_word_export() {
        let mut units: Vec<u16> = vec![
            0x1c, 0x10, 27, 0, 0x8f, 15, 100, 0, 3, 0x23, 0, 0, 45, 0x23, 0, 0, 45, 0x23, 0, 0, 0,
            0xffff, 0, 27, 0, 0x10, 0x1f,
        ];
        units.extend([0x1c, 0x30, 12, 0, 0, 48, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("甲乙".encode_utf16());
        units.extend([0x1c, 0x30, 12, 0, 52, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("丙".encode_utf16());
        units.push(0x0e);
        let mut view = vec![0, 1, 0, 2, 0x10, 0];
        let record = [0x10, 2, 0, 4, 0, 0, 0x10, 1];
        view.extend((record.len() as u32).to_be_bytes());
        view.extend(record);
        let input = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units)),
            ibis_ooxml::cfb::Item::stream("DocumentViewStyles", view.clone()),
        ]);
        let doc = read(&input).unwrap();
        let flow = doc.flow.as_ref().unwrap();
        assert_eq!(flow.page.direction, CellDirection::TbRl);
        let pitch = flow.page.line_pitch.unwrap();
        let table = flow.body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).unwrap();
        assert_eq!(table.rows[0].height, RowHeight::Exact(pitch));
        for cell in &table.rows[0].cells {
            let Block::Paragraph(p) = &cell.blocks[0] else { panic!("cell paragraph") };
            assert_eq!(p.line, ibis_doc_model::LineHeight::Exact(pitch));
            assert_eq!(p.direct.line, Some(ibis_doc_model::LineHeight::Exact(pitch)));
        }
        let reopened = ibis_formats::read(&export_docx(&doc).unwrap()).unwrap();
        let table = reopened.flow.as_ref().unwrap().body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).unwrap();
        for cell in &table.rows[0].cells {
            let Block::Paragraph(p) = &cell.blocks[0] else { panic!("saved cell paragraph") };
            assert!(matches!(p.line, ibis_doc_model::LineHeight::Exact(value) if (value - pitch).abs() < 635));
        }

        // An explicit source line feed still controls both row and paragraph.
        let payload = [0, 0x20, 4, 8, 500, 8, 500, 0xffff, 0];
        let length = (payload.len() + 7) as u16;
        let mut explicit = vec![0x1c, 0x10, length];
        explicit.extend(payload);
        explicit.extend([length, 0, 0x10, 0x1f]);
        explicit.extend(&units);
        let input = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&explicit)),
            ibis_ooxml::cfb::Item::stream("DocumentViewStyles", view),
        ]);
        let explicit_doc = read(&input).unwrap();
        let table = explicit_doc.flow.as_ref().unwrap().body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).unwrap();
        assert_eq!(table.rows[0].height, RowHeight::Exact(180_000));
        let Block::Paragraph(p) = &table.rows[0].cells[0].blocks[0] else { panic!("explicit cell paragraph") };
        assert_eq!(p.line, ibis_doc_model::LineHeight::Exact(180_000));
    }

    #[test]
    fn vertical_ruled_rows_do_not_inherit_a_previous_paragraph_alignment() {
        use ibis_doc_model::FlowAlign;

        // An ordinary right-aligned paragraph is followed by ruled rows.
        // The first has no alignment of its own; the others explicitly set it.
        fn header(items: &[u16]) -> Vec<u16> {
            let length = (items.len() + 10) as u16;
            let mut out = vec![0x1c, 0x10, length, 0];
            out.extend_from_slice(items);
            out.extend([0xffff, 0, length, 0, 0x10, 0x1f]);
            out
        }
        fn row(alignment: Option<u16>) -> Vec<u16> {
            let mut items = Vec::new();
            if let Some(value) = alignment { items.extend([0x24, 1, value]); }
            items.extend([0x8f, 15, 100, 0, 3, 0x23, 0, 0, 45, 0x23, 0, 0, 45, 0x23, 0, 0, 0]);
            let mut out = header(&items);
            out.extend([0x1c, 0x30, 12, 0, 0, 48, 0xff, 0, 12, 0, 0x30, 0x1f]);
            out.extend("甲".encode_utf16());
            out.extend([0x1c, 0x30, 12, 0, 52, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
            out.extend("乙".encode_utf16());
            out.push(0x0e);
            out
        }
        let mut units = header(&[0x24, 1, 2]);
        units.extend("見出し\n".encode_utf16());
        units.extend(row(None));
        units.extend(row(Some(1)));
        units.extend(row(Some(2)));
        let mut view = vec![0, 1, 0, 2, 0x10, 0];
        let record = [0x10, 2, 0, 4, 0, 0, 0x10, 1];
        view.extend((record.len() as u32).to_be_bytes());
        view.extend(record);
        let input = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units)),
            ibis_ooxml::cfb::Item::stream("DocumentViewStyles", view),
        ]);
        let model = read(&input).unwrap();
        let reopened = ibis_formats::read(&export_docx(&model).unwrap()).unwrap();
        for doc in [&model, &reopened] {
            let flow = doc.flow.as_ref().unwrap();
            assert!(matches!(&flow.body[0], Block::Paragraph(p) if p.align == FlowAlign::Right));
            let rows: Vec<_> = flow.body.iter().filter_map(|b| if let Block::Table(t) = b { Some(t.rows.iter()) } else { None }).flatten().collect();
            assert_eq!(rows.len(), 3);
            for (row, expected) in rows.iter().zip([FlowAlign::Justify, FlowAlign::Center, FlowAlign::Right]) {
                let Block::Paragraph(p) = &row.cells[0].blocks[0] else { panic!("cell paragraph") };
                assert_eq!(p.align, expected);
            }
        }
        // K0290: on a horizontal page too, a row with no alignment of its own does not take the right alignment of the paragraph before
        // (a 0x10 record formats only the one paragraph after it, as Ichitaro's own PDFs show). It was inherited before K0290.
        let horizontal = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units)),
        ]);
        let horizontal = read(&horizontal).unwrap();
        let table = horizontal.flow.as_ref().unwrap().body.iter().find_map(|b| {
            if let Block::Table(t) = b { Some(t) } else { None }
        }).unwrap();
        let Block::Paragraph(first) = &table.rows[0].cells[0].blocks[0] else { panic!("cell paragraph") };
        assert_eq!(first.align, FlowAlign::Justify);
    }

    #[test]
    fn incomplete_or_overlapping_rows_remain_text() {
        let original = vec![
            Segment::RowStart(100),
            Segment::CellStart(0, 70, None),
            Segment::Text("a".into()),
            Segment::CellStart(60, 100, None),
            Segment::Text("b".into()),
            Segment::RowEnd,
        ];
        assert_eq!(table_candidates(original.clone()), original);
        assert_eq!(
            table_candidates(vec![
                Segment::RowStart(100),
                Segment::CellStart(0, 100, None),
                Segment::Text("a".into())
            ])
            .iter()
            .filter(|s| matches!(s, Segment::Table { .. }))
            .count(),
            0
        );
    }

    #[test]
    fn empty_edge_declarations_are_preserved() {
        let row = vec![
            Segment::RowStart(100),
            Segment::CellStart(0, 2, None),
            Segment::CellStart(6, 48, None),
            Segment::Text("left".into()),
            Segment::CellStart(52, 90, None),
            Segment::Text("right".into()),
            Segment::CellStart(94, 100, None),
            Segment::RowEnd,
        ];
        let result = table_candidates(row.clone());
        assert!(
            matches!(&result[..], [Segment::Table { cells, total: 100, strips: false, .. }] if cells.len() == 4)
        );
        let mut with_edge_text = row;
        with_edge_text.insert(2, Segment::Text("edge".into()));
        let result = table_candidates(with_edge_text);
        assert!(
            matches!(&result[..], [Segment::Table { cells, strips: false, .. }] if cells.len() == 4)
        );
    }

    #[test]
    fn narrow_inner_declarations_are_preserved() {
        let row = vec![
            Segment::RowStart(100),
            Segment::CellStart(0, 2, None),
            Segment::CellStart(6, 30, None),
            Segment::Text("A".into()),
            Segment::CellStart(34, 36, None),
            Segment::CellStart(40, 42, None),
            Segment::Text("※".into()),
            Segment::CellStart(46, 90, None),
            Segment::Text("B".into()),
            Segment::CellStart(94, 100, None),
            Segment::RowEnd,
        ];
        let result = table_candidates(row);
        assert!(
            matches!(&result[..], [Segment::Table { cells, strips: false, .. }]
            if cells.len() == 6 && cells[3].0 == 40 && matches!(&cells[3].3[..], [Segment::Text(t)] if t == "※"))
        );
    }

    #[test]
    fn adjacent_grids_preserve_cell_boundaries_as_spans() {
        fn table(columns: &[i64]) -> FlowTable {
            FlowTable {
                columns: columns.to_vec(),
                rows: vec![FlowRow {
                    cells: columns
                        .iter()
                        .map(|_| FlowCell {
                            span: 1,
                            ..FlowCell::default()
                        })
                        .collect(),
                    ..FlowRow::default()
                }],
                ..FlowTable::default()
            }
        }
        let mut first = table(&[50, 50]);
        assert!(merge_table_grids(&mut first, &table(&[25, 25, 50])));
        assert_eq!(first.columns, [25, 25, 50]);
        assert_eq!(
            first.rows[0]
                .cells
                .iter()
                .map(|c| c.span)
                .collect::<Vec<_>>(),
            [2, 1]
        );
        assert_eq!(
            first.rows[1]
                .cells
                .iter()
                .map(|c| c.span)
                .collect::<Vec<_>>(),
            [1, 1, 1]
        );
        let before = first.clone();
        assert!(!merge_table_grids(&mut first, &table(&[40, 40])));
        assert_eq!(first, before);
    }

    #[test]
    fn view_direction_needs_valid_evidence() {
        let mut record = vec![0, 1, 0, 2, 0x10, 0, 0, 0, 0, 6, 0x10, 1, 0, 2, 0, 0];
        assert!(!observed_vertical(&record));
        record[11] = 2;
        assert!(!observed_vertical(&record));
        record[11] = 1;
        record[13] = 3;
        assert!(!observed_vertical(&record));
        assert!(!observed_vertical(&record[..12]));
    }

    #[test]
    fn direction_flag_overrides_the_first_record_heuristic() {
        fn styles(vertical: bool) -> Vec<u8> {
            let mut records = vec![0x10, 0x01, 0, 2, 0, 0];
            let value = if vertical {
                vec![0, 0, 0x10, 1]
            } else {
                vec![0, 0, 0]
            };
            records.extend([0x10, 0x02, 0, value.len() as u8]);
            records.extend(value);
            let mut out = vec![0, 1, 0, 2, 0x10, 0];
            out.extend_from_slice(&(records.len() as u32).to_be_bytes());
            out.extend(records);
            out
        }
        assert_eq!(view_style_direction(&styles(false)), Some(false));
        assert!(!observed_vertical(&styles(false)));
        assert_eq!(view_style_direction(&styles(true)), Some(true));
        assert!(observed_vertical(&styles(true)));
        let mut broken = styles(true);
        broken.pop();
        assert_eq!(view_style_direction(&broken), None);
        let mut missing_fields = styles(false);
        *missing_fields.last_mut().unwrap() = 0x40;
        assert_eq!(view_style_direction(&missing_fields), None);
    }

    #[test]
    fn page_geometry_is_bounded_and_uses_the_vertical_text_axis() {
        let mut paper = vec![0x06];
        paper.extend_from_slice(&14_800u32.to_be_bytes());
        paper.extend_from_slice(&21_000u32.to_be_bytes());
        let margins = [0, 0x78, 0x06, 0x40, 0x06, 0x40, 0x07, 0xd0, 0x07, 0xd0, 0];
        let mut records = Vec::new();
        for (tag, payload) in [
            (0x1001u16, paper.as_slice()),
            (0x1002u16, margins.as_slice()),
            (0x100du16, [0x02, 0, 26].as_slice()),
        ] {
            records.extend_from_slice(&tag.to_be_bytes());
            records.extend_from_slice(&(payload.len() as u16).to_be_bytes());
            records.extend_from_slice(payload);
        }
        let mut styles = vec![0, 1, 0, 2, 0x10, 0];
        styles.extend_from_slice(&(records.len() as u32).to_be_bytes());
        styles.extend(records);
        assert_eq!(view_style_lines(&styles), Some(26));
        let mut page = ibis_doc_model::PageSetup::default();
        apply_view_page(&styles, &mut page);
        assert_eq!(
            (page.size.width, page.size.height),
            (14_800 * 360, 21_000 * 360)
        );
        assert_eq!(
            (page.top, page.bottom, page.left, page.right),
            (1600 * 360, 1600 * 360, 2000 * 360, 2000 * 360)
        );
        assert_eq!(text_axis_width(&page), (14_800 - 4000) * 360);
        page.direction = CellDirection::TbRl;
        assert_eq!(text_axis_width(&page), (21_000 - 3200) * 360);
        let original = page.clone();
        styles.pop();
        apply_view_page(&styles, &mut page);
        assert_eq!(
            page, original,
            "a truncated group cannot partially change the page"
        );
        assert_eq!(view_style_lines(&styles), None);
    }

    #[test]
    fn the_margins_are_read_by_their_masks() {
        let hex = |s: &str| s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect::<Vec<u8>>();
        let read = |s: &str| view_margins(&hex(s));
        // fd (法務局 001320191): bit 0 one byte, bit 2 two bytes, then top, bottom, left, right and bit 7.
        assert_eq!(read("00 fd 01 01 f4 08 34 07 d0 07 d0 07 d0 00 00 40 04 f5"), Some(Some([Some(2100), Some(2000), Some(2000), Some(2000)])));
        // fc (police sin-kei): no bit 0.
        assert_eq!(read("00 fc 07 d0 07 d0 07 d0 06 a4 05 dc 0a f0 60 01"), Some(Some([Some(2000), Some(2000), Some(1700), Some(1500)])));
        // dd (fukushima 458057): no left, which stays the default.
        assert_eq!(read("00 dd 01 01 f4 0d ac 0b b8 0b b8 00 00"), Some(Some([Some(3500), Some(3000), None, Some(3000)])));
        // bc (akita shiteiisi henkou): no right.
        assert_eq!(read("00 bc 07 d0 09 c4 09 c4 09 c4 0a f0 60 01"), Some(Some([Some(2500), Some(2500), Some(2500), None])));
        // 7c (saitama 11782): no bit 7.
        assert_eq!(read("00 7c 01 f4 06 40 04 b0 05 dc 05 dc 00"), Some(Some([Some(1600), Some(1200), Some(1500), Some(1500)])));
        // What was read before: f8 (all four), b8 (法務局 001188748, no right), 78, 28 (top and left only, saitama 11758).
        assert_eq!(read("00 f8 07 d0 07 d0 09 c4 09 c4 0b b8"), Some(Some([Some(2000), Some(2000), Some(2500), Some(2500)])));
        assert_eq!(read("00 b8 08 34 05 dc 09 c4 0b b8 40"), Some(Some([Some(2100), Some(1500), Some(2500), None])));
        assert_eq!(read("00 78 07 d0 07 d0 09 c4 09 c4"), Some(Some([Some(2000), Some(2000), Some(2500), Some(2500)])));
        assert_eq!(read("00 28 0a 8c 09 c4 41"), Some(Some([Some(2700), None, Some(2500), None])));
        // A first mask with bit 7 has two bytes before the second.
        assert_eq!(read("80 00 01 08 03 e8"), Some(Some([Some(1000), None, None, None])));
        // Bit 1 (not met) and other first masks are not read; a record cut short is not used.
        assert_eq!(read("00 fa 01 01 f4"), Some(None));
        assert_eq!(read("01 f8 07 d0"), Some(None));
        assert_eq!(read("00 fd 01 01 f4 08 34 07"), None);
        // In a view style, the fd record sets the page (it was left at Ichitaro's 30 mm).
        let margins = hex("00 fd 01 01 f4 08 34 07 d0 07 d0 07 d0 00 00");
        let mut records = vec![0x10, 0x02, 0, margins.len() as u8];
        records.extend(&margins);
        let mut styles = vec![0, 1, 0, 2, 0x10, 0];
        styles.extend_from_slice(&(records.len() as u32).to_be_bytes());
        styles.extend(records);
        let mut page = ibis_doc_model::PageSetup::default();
        page.size.width = 21_000 * 360;
        page.size.height = 29_700 * 360;
        apply_view_page(&styles, &mut page);
        assert_eq!((page.top, page.bottom, page.left, page.right), (2100 * 360, 2000 * 360, 2000 * 360, 2000 * 360));
        // K0290 S3: a record with no right margin (b8: top, bottom, left and bit 7) gives Ichitaro's 25 mm on the right, the left 30 mm or not; one
        // with no left (dd) keeps the left it had (Ichitaro's 30 mm, set before).
        let page_of = |margins: &str| {
            let margins = hex(margins);
            let mut records = vec![0x10, 0x02, 0, margins.len() as u8];
            records.extend(&margins);
            let mut styles = vec![0, 1, 0, 2, 0x10, 0];
            styles.extend_from_slice(&(records.len() as u32).to_be_bytes());
            styles.extend(records);
            let mut page = ibis_doc_model::PageSetup::default();
            (page.size.width, page.size.height) = (21_000 * 360, 29_700 * 360);
            (page.top, page.bottom, page.left, page.right) = (3000 * 360, 3000 * 360, 3000 * 360, 3000 * 360);
            apply_view_page(&styles, &mut page);
            (page.top, page.bottom, page.left, page.right)
        };
        assert_eq!(page_of("00 b8 0b b8 0b b8 0b b8 0b b8"), (3000 * 360, 3000 * 360, 3000 * 360, 2500 * 360));
        assert_eq!(page_of("00 b8 0b b8 0b b8 07 d0 0b b8"), (3000 * 360, 3000 * 360, 2000 * 360, 2500 * 360));
        assert_eq!(page_of("00 dd 01 01 f4 0d ac 0b b8 0b b8 00 00"), (3500 * 360, 3000 * 360, 3000 * 360, 3000 * 360));
    }

    #[test]
    fn page_line_count_requires_complete_known_fields() {
        fn styles(payload: &[u8]) -> Vec<u8> {
            let mut records = vec![0x10, 0x0d, 0, payload.len() as u8];
            records.extend_from_slice(payload);
            let mut result = vec![0, 1, 0, 2, 0x10, 0];
            result.extend_from_slice(&(records.len() as u32).to_be_bytes());
            result.extend(records);
            result
        }
        assert_eq!(view_style_lines(&styles(&[0x02, 0, 26])), Some(26));
        assert_eq!(view_style_lines(&styles(&[0x03, 7, 0, 45])), Some(45));
        assert_eq!(view_style_lines(&styles(&[0x0a, 0, 25, 0, 0, 0, 2])), Some(25));
        assert_eq!(view_style_lines(&styles(&[0x0b, 7, 0, 25, 0, 0, 0, 2])), Some(25));
        assert_eq!(view_style_lines(&styles(&[0x0a, 0, 25, 0, 0, 0])), None);
        assert_eq!(view_style_lines(&styles(&[0x0a, 0, 25, 0, 0, 0, 2, 0])), None);
        assert_eq!(view_style_lines(&styles(&[0x02, 0, 0])), None);
        assert_eq!(view_style_lines(&styles(&[0x06, 0, 26])), None);
        assert_eq!(view_style_lines(&styles(&[0x03, 7, 0])), None);
        // K0290: 0x20 adds a byte n and n four-byte values after the count (their meaning is unknown); only the count is read.
        let mut list = vec![0x22, 0, 61, 2];
        list.extend([0, 0, 0, 9, 0, 0, 0, 0x11]);
        assert_eq!(view_style_lines(&styles(&list)), Some(61));
        assert_eq!(view_style_lines(&styles(&list[..list.len() - 1])), None);
        assert_eq!(view_style_lines(&styles(&[0x22, 0, 61])), None);
        let mut both = list.clone();
        both[0] = 0x2a;
        assert_eq!(view_style_lines(&styles(&both)), None);
    }

    #[test]
    fn observed_page_break_is_preserved_in_docx() {
        let mut s = b"SsmgV.01".to_vec();
        for unit in [
            0x1c_u16, 0x10, 7, 7, 0, 0x10, 0x1f, 0x7532, 0x000c, 0x1c, 0x10, 7, 7, 0, 0x10, 0x1f,
            0x4e59,
        ] {
            s.extend_from_slice(&unit.to_be_bytes());
        }
        let units: Vec<u16> = s[8..]
            .chunks_exact(2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .collect();
        let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream(
            "DocumentText",
            decode::fixture(&units),
        )]);
        let model = read(&data).unwrap();
        assert!(
            matches!(&model.flow.as_ref().unwrap().body[0], Block::Paragraph(p) if p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::PageBreak)))
        );
        let reopened = ibis_formats::read(&export_docx(&model).unwrap()).unwrap();
        assert!(
            matches!(&reopened.flow.unwrap().body[0], Block::Paragraph(p) if p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::PageBreak)))
        );
    }

    #[test]
    fn observed_ruby_pair_is_kept_in_word_model_docx_and_html() {
        let mut s = b"SsmgV.01".to_vec();
        for unit in [
            0x1c_u16, 1, 7, 0, 0, 3, 0x1d, 0x6f22, 0x1e, 5, 0, 1, 0x1f, 0x1c, 1, 7, 0, 1, 0x82,
            0x1d, 0x304b, 0x3093, 0x1e, 5, 0, 1, 0x1f,
        ] {
            s.extend_from_slice(&unit.to_be_bytes());
        }
        let units: Vec<u16> = s[8..]
            .chunks_exact(2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .collect();
        let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream(
            "DocumentText",
            decode::fixture(&units),
        )]);
        let model = read(&data).unwrap();
        let flow = model.flow.as_ref().unwrap();
        assert!(
            matches!(&flow.body[0], Block::Paragraph(p) if matches!(&p.runs[0].kind, FlowRunKind::Ruby {base, text, ..} if base == "漢" && text == "かん"))
        );
        let html = String::from_utf8(export_html(&model).unwrap()).unwrap();
        assert!(html.contains("<ruby>漢<rt>かん</rt></ruby>"));
        let docx = export_docx(&model).unwrap();
        let reopened = ibis_formats::read(&docx).unwrap();
        assert!(
            matches!(&reopened.flow.unwrap().body[0], Block::Paragraph(p) if p.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Ruby {base, text, ..} if base == "漢" && text == "かん")))
        );
    }

    #[test]
    fn inline_footer_resumes_plain_text_without_a_new_record() {
        let data = decode::fixture(&[
            0x1c, 1, 7, 0, 0, 3, 0x1d, 0x7532, 0x1e, 5, 0, 1, 0x1f, 0x4e59, 0x4e19,
        ]);
        let plain: String = extract(&data)
            .unwrap()
            .into_iter()
            .filter_map(|s| match s {
                Segment::Text(t) => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(plain, "甲乙丙");
        assert_eq!(
            extract(&decode::fixture(&"文章".encode_utf16().collect::<Vec<_>>())).unwrap(),
            vec![Segment::Text("文章".into())]
        );
        let broken = decode::fixture(&[0x1c, 1, 7, 0, 0, 3, 0x1d, 0x7532, 0x1e]);
        assert!(extract(&broken).is_err());
    }

    #[test]
    #[ignore = "requires a locally authorized JTD sample"]
    fn local_sample_can_be_read() {
        let path = std::env::var_os("IBIS_JTD_SAMPLE").expect("IBIS_JTD_SAMPLE");
        let bytes = std::fs::read(path).unwrap();
        if std::env::var_os("IBIS_JTD_TABLE_STATS").is_some() {
            let mut stats = std::collections::BTreeMap::new();
            for segment in table_candidates(extract(&checked_stream(&bytes).unwrap()).unwrap()) {
                if let Segment::Table { cells, .. } = segment {
                    for (left, right, _, content) in cells {
                        let visible = content.iter().any(|s| match s {
                            Segment::Text(t) | Segment::StyledText(t, _) => !t.trim().is_empty(),
                            Segment::Ruby { .. } => true,
                            _ => false,
                        });
                        *stats
                            .entry((right - left, visible, content.is_empty()))
                            .or_insert(0usize) += 1;
                    }
                }
            }
            eprintln!("cell width, visible: {stats:?}");
        }
        let result = read(&bytes).unwrap();
        let word = export_docx(&result).unwrap();
        if let Some(path) = std::env::var_os("IBIS_JTD_DOCX_OUT") {
            std::fs::write(path, &word).unwrap();
        }
        let reopened = ibis_formats::read(&word).unwrap();
        let flow = result.flow.unwrap();
        let saved = reopened.flow.unwrap();
        assert_eq!(flow.page.direction, saved.page.direction);
        if let Ok(expected) = std::env::var("IBIS_JTD_PAGE_MM") {
            let values: Vec<i64> = expected
                .split(',')
                .map(|s| s.parse::<i64>().unwrap() * 36_000)
                .collect();
            assert_eq!(values.len(), 6);
            for page in [&flow.page, &saved.page] {
                for (actual, expected) in [
                    page.size.width,
                    page.size.height,
                    page.top,
                    page.bottom,
                    page.left,
                    page.right,
                ]
                .into_iter()
                .zip(&values)
                {
                    assert!(
                        (actual - expected).abs() <= 635,
                        "page value differs by more than one twip"
                    );
                }
            }
            if let Some(table) = flow.body.iter().find_map(|block| match block {
                Block::Table(t) => Some(t),
                _ => None,
            }) {
                let width: i64 = table.columns.iter().sum();
                assert!(
                    (width - text_axis_width(&flow.page)).abs() < 5_000,
                    "table width must follow the text axis"
                );
            }
        }
        if let Ok(expected) = std::env::var("IBIS_JTD_PAGE_LINES") {
            let count: i64 = expected.parse().unwrap();
            let cross_axis = if flow.page.direction.vertical() {
                flow.page.size.width - flow.page.left - flow.page.right
            } else {
                flow.page.size.height - flow.page.top - flow.page.bottom
            };
            let pitch = cross_axis / count;
            assert_eq!(flow.page.line_pitch, Some(pitch));
            assert!(
                saved
                    .page
                    .line_pitch
                    .is_some_and(|saved_pitch| (saved_pitch - pitch).abs() <= 635)
            );
            for row in flow
                .body
                .iter()
                .filter_map(|block| match block {
                    Block::Table(t) => Some(t.rows.as_slice()),
                    _ => None,
                })
                .flatten()
                .filter(|row| !row.lines.is_empty())
            {
                assert_eq!(row.height, RowHeight::Exact(pitch));
            }
            let original_tables = flow.body.iter().filter_map(|block| match block {
                Block::Table(t) => Some(t),
                _ => None,
            });
            let saved_tables = saved.body.iter().filter_map(|block| match block {
                Block::Table(t) => Some(t),
                _ => None,
            });
            for (original, saved_table) in original_tables.zip(saved_tables) {
                assert_eq!(original.rows.len(), saved_table.rows.len());
                for (before, after) in original.rows.iter().zip(&saved_table.rows) {
                    if !before.lines.is_empty() {
                        assert!(
                            matches!(after.height, RowHeight::Exact(h) if (h - pitch).abs() <= 635)
                        );
                    }
                }
            }
        }
        fn visit(
            blocks: &[Block],
            texts: &mut Vec<String>,
            rubies: &mut usize,
            tables: &mut usize,
        ) {
            for block in blocks {
                match block {
                    Block::Paragraph(p) => {
                        let mut plain = String::new();
                        for run in &p.runs {
                            match &run.kind {
                                FlowRunKind::Text(t) => plain.push_str(t),
                                FlowRunKind::Ruby { base, .. } => plain.push_str(base),
                                FlowRunKind::Tab => plain.push('\t'),
                                FlowRunKind::LineBreak | FlowRunKind::ClearBreak(_) => plain.push('\n'),
                                _ => {}
                            }
                        }
                        texts.push(plain);
                        *rubies += p
                            .runs
                            .iter()
                            .filter(|run| matches!(run.kind, FlowRunKind::Ruby { .. }))
                            .count();
                    }
                    Block::Table(t) => {
                        *tables += 1;
                        for row in &t.rows {
                            for cell in &row.cells {
                                visit(&cell.blocks, texts, rubies, tables);
                            }
                        }
                    }
                }
            }
        }
        let (mut texts, mut rubies, mut tables) = (Vec::new(), 0, 0);
        let (mut saved_texts, mut saved_rubies, mut saved_tables) = (Vec::new(), 0, 0);
        visit(&flow.body, &mut texts, &mut rubies, &mut tables);
        visit(
            &saved.body,
            &mut saved_texts,
            &mut saved_rubies,
            &mut saved_tables,
        );
        assert_eq!(rubies, saved_rubies);
        assert_eq!(tables, saved_tables);
        if let Ok(minimum) = std::env::var("IBIS_JTD_MIN_RUBY") {
            assert!(rubies >= minimum.parse().unwrap());
        }
        if let Ok(minimum) = std::env::var("IBIS_JTD_MIN_TABLES") {
            assert!(tables >= minimum.parse().unwrap(), "tables: {tables}");
        }
        if let Ok(minimum) = std::env::var("IBIS_JTD_MIN_ROW_LINES") {
            let count: usize = flow
                .body
                .iter()
                .filter_map(|b| match b {
                    Block::Table(t) => Some(t.rows.iter().map(|r| r.lines.len()).sum::<usize>()),
                    _ => None,
                })
                .sum();
            assert!(count >= minimum.parse().unwrap(), "row segments: {count}");
            assert!(
                saved
                    .body
                    .iter()
                    .filter_map(|b| match b {
                        Block::Table(t) =>
                            Some(t.rows.iter().map(|r| r.lines.len()).sum::<usize>()),
                        _ => None,
                    })
                    .all(|count| count == 0),
                "DOCX must not imply these display-only lines survived"
            );
            eprintln!("row segments: {count}");
        }
        let text = texts.join("\n");
        assert!(!text.trim().is_empty());
        assert_eq!(text, saved_texts.join("\n"));
        // Grouping cells must not silently drop or duplicate imported text.
        let source_text: String = extract(&checked_stream(&bytes).unwrap())
            .unwrap()
            .into_iter()
            .filter_map(|s| match s {
                Segment::Text(t) | Segment::StyledText(t, _) => Some(t),
                Segment::Ruby { base, .. } => Some(base),
                _ => None,
            })
            .collect();
        assert_eq!(
            source_text
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>(),
            text.chars()
                .filter(|c| !c.is_whitespace())
                .collect::<String>()
        );
        if let Ok(expected) = std::env::var("IBIS_JTD_EXPECT") {
            assert!(text.contains(&expected));
        }
        if let Ok(direction) = std::env::var("IBIS_JTD_DIRECTION") {
            assert_eq!(flow.page.direction.vertical(), direction == "vertical");
        }
    }
    #[test]
    fn k0290_w2_ichitaro_paragraphs_disable_widow_control() {
        // K0290-widow-tab-0x20.md W2: every paragraph read from a JTD file (body and table cells)
        // must have widow_control = false (Ichitaro 2026 copies w01..w06 allow 1+1/1+2/2+1/1+3/3+1).
        let doc = read(&fixture("test")).expect("fixture test.jtd");
        let flow = doc.flow.as_ref().expect("flow document");
        let mut count = 0usize;
        fn check_blocks(blocks: &[Block], count: &mut usize) {
            for block in blocks {
                match block {
                    Block::Paragraph(p) => {
                        *count += 1;
                        assert!(!p.widow_control, "body/cell paragraph id={} had widow_control=true", p.id);
                        assert_eq!(p.direct.widow_control, Some(false), "paragraph id={} direct.widow_control", p.id);
                    }
                    Block::Table(t) => {
                        for cell in t.rows.iter().flat_map(|r| &r.cells) {
                            check_blocks(&cell.blocks, count);
                        }
                    }
                }
            }
        }
        check_blocks(&flow.body, &mut count);
        assert!(count > 0);
    }

    #[test]
    fn k0290_t1_default_tab_stop_from_0x100b() {
        // K0290-widow-tab-0x20.md T1: DocumentViewStyles 0x100b tail encodes the default tab stop in two forms:
        // (a) `00 04 <u32 half-width chars>` (with optional mask2 0x40/0x80) and (b) `00 06 01 <u32 1/100 mm>`.
        // Missing or malformed 0x100b must safely fall back to None.
        let base = fixture("test");
        let text = ibis_ooxml::cfb::stream_path(&base, "DocumentText").expect("DocumentText");
        let make_jtd = |payload_0x100b: Option<&[u8]>| -> Vec<u8> {
            // A4 (210x297mm), margins 20mm all around -> text axis width = 170mm = 6_120_000 EMU.
            let mut paper = vec![0x06];
            paper.extend_from_slice(&21_000u32.to_be_bytes());
            paper.extend_from_slice(&29_700u32.to_be_bytes());
            let margins = [0x00, 0x78, 0x07, 0xd0, 0x07, 0xd0, 0x07, 0xd0, 0x07, 0xd0];
            let mut records = Vec::new();
            for (tag, payload) in [(0x1001u16, paper.as_slice()), (0x1002u16, margins.as_slice())] {
                records.extend_from_slice(&tag.to_be_bytes());
                records.extend_from_slice(&(payload.len() as u16).to_be_bytes());
                records.extend_from_slice(payload);
            }
            if let Some(p) = payload_0x100b {
                records.extend_from_slice(&0x100bu16.to_be_bytes());
                records.extend_from_slice(&(p.len() as u16).to_be_bytes());
                records.extend_from_slice(p);
            }
            let mut styles = vec![0, 1, 0, 2, 0x10, 0];
            styles.extend_from_slice(&(records.len() as u32).to_be_bytes());
            styles.extend(records);
            ibis_ooxml::cfb::write(&[
                ibis_ooxml::cfb::Item::stream("DocumentText", text.clone()),
                ibis_ooxml::cfb::Item::stream("DocumentViewStyles", styles),
            ])
        };
        let hex = |s: &str| s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect::<Vec<u8>>();
        let tab_of = |p: Option<&[u8]>| read(&make_jtd(p)).expect("read synthetic jtd").flow.expect("flow").default_tab_stop;
        let axis: i64 = (21_000 - 4_000) * 360; // 6_120_000 EMU, default columns = 80 half-width cells
        // (a1) syoyo form: mask1=0x02 (2B), mask2=0x40 (1B), 04 <u32=6> -> 6 half-width = 3 full cells.
        assert_eq!(tab_of(Some(&hex("02 01 46 40 00 04 00 00 00 06"))), Some(axis * 6 / 80));
        // (a2) 8 half-width = 4 full cells, mask2=0x00, with explicit columns=86 (0x0056) in mask1=0x82.
        assert_eq!(tab_of(Some(&hex("82 02 32 00 56 00 04 00 00 00 08"))), Some(axis * 8 / 86));
        // (a3) tokushima form: mask2=0x80 (1B), 04 <u32=8>, columns=86.
        assert_eq!(tab_of(Some(&hex("82 04 6f 00 56 80 01 04 00 00 00 08"))), Some(axis * 8 / 86));
        // (b) mm form: 06 01 <u32=1270> -> 12.70 mm = 1270 * HUNDREDTH_MM EMU.
        assert_eq!(tab_of(Some(&hex("43 01 00 de 01 40 00 06 01 00 00 04 f6"))), Some(1270 * HUNDREDTH_MM));
        // Missing 0x100b, truncated, or unknown tag -> None (safe fallback).
        assert_eq!(tab_of(None), None);
        assert_eq!(tab_of(Some(&hex("02 01 46 40 00 04 00 00"))), None);
        assert_eq!(tab_of(Some(&hex("02 01 46 40 00 09 00 00 00 06"))), None);
        // Zero-width page area (margins >= width) must not produce Some(0) (avoids division by zero in tab layout).
        let mut collapsed_page = ibis_doc_model::PageSetup::default();
        collapsed_page.size.width = 1_000;
        collapsed_page.left = 600;
        collapsed_page.right = 600;
        let payload = hex("02 01 46 40 00 04 00 00 00 06");
        let mut collapsed_rec = Vec::new();
        collapsed_rec.extend_from_slice(&0x100bu16.to_be_bytes());
        collapsed_rec.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        collapsed_rec.extend_from_slice(&payload);
        let mut collapsed_styles = vec![0, 1, 0, 2, 0x10, 0];
        collapsed_styles.extend_from_slice(&(collapsed_rec.len() as u32).to_be_bytes());
        collapsed_styles.extend(collapsed_rec);
        assert_eq!(view_default_tab_stop(&collapsed_styles, &collapsed_page, None), None);
    }

    #[test]
    fn k0290_g2_0x20_paragraph_keeps_snap_to_grid() {
        // K0290-0x20-grid-and-grow.md G2 (R1): a 0x20 paragraph line-feed record (ratio, fixed mm, or zero feed)
        // must keep `snap_to_grid == true` so the character grid (`char_space`) stays active, both in body and
        // in table cells; only the run style bit `flags & 0x100` turns the character grid off.
        let read_body_snap = |feed: [u16; 4]| {
            let payload = [0, 0x20, 4, feed[0], feed[1], feed[2], feed[3], 0xffff, 0];
            let length = (payload.len() + 7) as u16;
            let mut units = vec![0x1c, 0x10, length];
            units.extend(payload);
            units.extend([length, 0, 0x10, 0x1f, 0x7532]);
            let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units))]);
            let flow = read(&data).unwrap().flow.unwrap();
            let Block::Paragraph(p) = &flow.body[0] else { panic!("paragraph") };
            (p.snap_to_grid, p.direct.snap)
        };
        for feed in [[1, 0, 1, 0], [2, 0, 2, 0], [5, 0, 5, 0], [6, 0, 6, 0], [8, 500, 8, 500], [9, 900, 9, 900]] {
            let (snap, direct_snap) = read_body_snap(feed);
            assert!(snap, "0x20 {feed:?} must keep snap_to_grid=true");
            assert_ne!(direct_snap, Some(false), "0x20 {feed:?} must not set direct.snap=Some(false)");
        }
        // Table cell with 0x20 fixed mm and ratio must also keep snap_to_grid=true.
        for feed in [[2, 0, 2, 0], [8, 500, 8, 500]] {
            let mut items = vec![0x20, 4];
            items.extend(feed);
            items.extend([0x8f, 15, 100, 0, 3, 0x23, 0, 0, 45, 0x23, 0, 0, 45, 0x23, 0, 0, 0]);
            let length = (items.len() + 10) as u16;
            let mut units = vec![0x1c, 0x10, length, 0];
            units.extend(&items);
            units.extend([0xffff, 0, length, 0, 0x10, 0x1f]);
            units.extend([0x1c, 0x30, 12, 0, 0, 48, 0xff, 0, 12, 0, 0x30, 0x1f]);
            units.extend("甲".encode_utf16());
            units.extend([0x1c, 0x30, 12, 0, 52, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
            units.extend("乙".encode_utf16());
            units.push(0x0e);
            let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units))]);
            let flow = read(&data).unwrap().flow.unwrap();
            let table = flow.body.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("table");
            let Block::Paragraph(p) = &table.rows[0].cells[0].blocks[0] else { panic!("cell paragraph") };
            assert!(p.snap_to_grid, "table cell 0x20 {feed:?} must keep snap_to_grid=true");
        }
    }

    #[test]
    fn k0290_a2_body_ratio_0x20_grows_by_larger_text() {
        // K0290-0x20-grid-and-grow.md A2 (R2): in continuous growth mode (`grid_lines_grow == true`),
        // body paragraphs with ratio 0x20 feeds (kinds 2..=6, 9) and standard feeds (0, 255) set
        // `exact_line_grows = true`, while fixed mm (8) and zero feed (1) keep `exact_line_grows = false`.
        let grows = |feed: [u16; 4]| {
            let payload = [0, 0x20, 4, feed[0], feed[1], feed[2], feed[3], 0xffff, 0];
            let length = (payload.len() + 7) as u16;
            let mut units = vec![0x1c, 0x10, length];
            units.extend(payload);
            units.extend([length, 0, 0x10, 0x1f, 0x7532]);
            let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units))]);
            let flow = read(&data).unwrap().flow.unwrap();
            let Block::Paragraph(p) = &flow.body[0] else { panic!("paragraph") };
            p.exact_line_grows
        };
        for feed in [[2, 0, 2, 0], [3, 0, 3, 0], [4, 0, 4, 0], [5, 0, 5, 0], [6, 0, 6, 0], [9, 900, 9, 900], [0, 0, 5, 0], [5, 0, 0, 0]] {
            assert!(grows(feed), "body ratio 0x20 {feed:?} must set exact_line_grows=true");
        }
        for feed in [[8, 500, 8, 500], [1, 0, 1, 0], [2, 0, 8, 500], [8, 423, 5, 0]] {
            assert!(!grows(feed), "body fixed/zero 0x20 {feed:?} must keep exact_line_grows=false");
        }
    }

    #[test]
    fn rejects_invalid_and_unsupported() {
        assert!(read(&[]).is_err());
        let b = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream(
            "DocumentText",
            b"SsmgV.01".to_vec(),
        )]);
        assert!(read(&b).is_err());
        let mut b = fixture("test");
        b[30] = 255;
        assert!(read(&b).is_err());
    }

    /// K0290 B-3 L2: `LayoutBox` insets/valign/default_size + `LayoutBoxText` rich formatting & 0x8f table
    /// are restored into `TextBody.flow` with `snap_to_grid == false` and plain `read_as`, and corpus files match.
    #[test]
    fn k0290_b3_l2_layout_box_rich_text_and_corpus() {
        use ibis_doc_model::VerticalAnchor;
        use ibis_ooxml::cfb::Item;

        // Build a paragraph header with 0x24 (center) and 0x26 (left indent 4 half-chars = 2 full chars = 200),
        // followed by a right-aligned paragraph and an 0x8f ruled row.
        let mut box_units: Vec<u16> = Vec::new();
        let para_payload = [0u16, 0x24, 1, 1, 0x26, 5, 0, 4, 0, 0, 0, 0xffff, 0];
        let plen = (para_payload.len() + 7) as u16;
        box_units.extend([0x1c, 0x10, plen]);
        box_units.extend(para_payload);
        box_units.extend([plen, 0, 0x10, 0x1f]);
        box_units.extend("見出し\r".encode_utf16());
        let right_payload = [0u16, 0x24, 1, 2, 0xffff, 0];
        let rlen = (right_payload.len() + 7) as u16;
        box_units.extend([0x1c, 0x10, rlen]);
        box_units.extend(right_payload);
        box_units.extend([rlen, 0, 0x10, 0x1f]);
        box_units.extend("右揃え\r".encode_utf16());
        let row_items = [0x8f, 15, 100, 0, 3, 0x23, 0, 0, 45, 0x23, 0, 0, 45, 0x23, 0, 0, 0];
        let row_len = (row_items.len() + 10) as u16;
        box_units.extend([0x1c, 0x10, row_len, 0]);
        box_units.extend(row_items);
        box_units.extend([0xffff, 0, row_len, 0, 0x10, 0x1f]);
        box_units.extend([0x1c, 0x30, 12, 0, 0, 48, 0xff, 0, 12, 0, 0x30, 0x1f]);
        box_units.extend("甲".encode_utf16());
        box_units.extend([0x1c, 0x30, 12, 0, 52, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
        box_units.extend("乙".encode_utf16());
        box_units.push(0x0e);

        // LayoutBox stream for frame #0: 0x6006 (top/bot 127, left/right 254), 0x6005[16]=1 (Middle), 0x6004 size=423 (12pt).
        let mut lb = vec![0x00, 0x01, 0x00, 0x04, 0x00, 0x01, 0x00, 0x01];
        lb.extend([0x02, 0x01, 0x00, 0x08, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]);
        let mut sub = Vec::new();
        let r6006 = [0x3c, 0x00, 0x7f, 0x00, 0x7f, 0x00, 0xfe, 0x00, 0xfe];
        sub.extend(0x6006u16.to_be_bytes());
        sub.extend((r6006.len() as u16).to_be_bytes());
        sub.extend(r6006);
        let r6004 = [0x03, 0x01, 0xff, 0x00, 0x00, 0x01, 0xa7, 0x00];
        sub.extend(0x6004u16.to_be_bytes());
        sub.extend((r6004.len() as u16).to_be_bytes());
        sub.extend(r6004);
        let mut r6005 = vec![0u8; 20];
        r6005[16] = 1;
        sub.extend(0x6005u16.to_be_bytes());
        sub.extend((r6005.len() as u16).to_be_bytes());
        sub.extend(r6005);
        sub.extend([0xff, 0xff, 0x00, 0x00]);
        lb.extend(b"fh");
        lb.extend((sub.len() as u32).to_be_bytes());
        lb.extend(sub);

        let frames = frame_stream(&[(0, 2, 1000, 1000, 10000, 8000)]);
        let mut doc_units = vec![0x7532u16];
        doc_units.extend([0x1c, 0, 0xe, 0, 0x30, 0xffff, 0x507, 0x12, 0, 0, 0xe, 0, 0, 0x1f]);
        let data = ibis_ooxml::cfb::write(&[
            Item::stream("DocumentText", decode::fixture(&doc_units)),
            Item::stream("LayoutBoxText", decode::fixture_streams(&[(0, &box_units)])),
            Item::stream("Frame", frames.clone()),
            Item::stream("LayoutBox", lb),
        ]);
        let flow = read(&data).unwrap().flow.unwrap();
        let shape = flow.body.iter().find_map(|b| match b {
            Block::Paragraph(p) => p.runs.iter().find_map(|r| match &r.kind {
                FlowRunKind::Shape(s) => Some(s.as_ref()),
                _ => None,
            }),
            _ => None,
        }).expect("placed shape");
        let body = shape.text_body().expect("text body");
        assert_eq!(body.insets.top, 127 * 360);
        assert_eq!(body.insets.bottom, 127 * 360);
        assert_eq!(body.insets.left, 254 * 360);
        assert_eq!(body.insets.right, 254 * 360);
        assert_eq!(body.anchor, VerticalAnchor::Middle);
        assert!(body.text().contains("見出し"), "read_as keeps plain text");
        let blocks = body.flow_blocks().expect("TextBody.flow must be populated");
        let Block::Paragraph(p0) = &blocks[0] else { panic!("first block should be paragraph") };
        assert_eq!(p0.align, ibis_doc_model::FlowAlign::Center);
        assert_eq!(p0.left_chars, Some(200));
        assert!(!p0.snap_to_grid, "box paragraph must have snap_to_grid=false");
        assert_eq!(p0.mark.size, (423u64 * 7200 / 2540) as u32);
        let Block::Paragraph(p1) = &blocks[1] else { panic!("second block should be paragraph") };
        assert_eq!(p1.align, ibis_doc_model::FlowAlign::Right);
        assert!(!p1.snap_to_grid);
        let table = blocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("box 0x8f table must be restored");
        let Block::Paragraph(cell_p) = &table.rows[0].cells[0].blocks[0] else { panic!("cell para") };
        assert!(!cell_p.snap_to_grid, "box table cell paragraph must have snap_to_grid=false");

        // Styled runs inside a LayoutBoxText (size, bold, color, prop 18 spacing) are preserved in `TextBody.flow`.
        let mut styled_decoded = decode::decode(&decode::fixture(&"強調\r".encode_utf16().collect::<Vec<_>>())).unwrap();
        let mut props = std::collections::BTreeMap::new();
        // prop 2 = size (1/100 mm, 494 -> 14.00 pt), prop 15 = color (0x00_00_00_ff = red), prop 18 = spacing (100 -> 1.00 mm),
        // prop 20 = flags (enable 0x8000_0000 | bold bit 26 = 0x0400_0000 | prop18 mode 0x200).
        props.insert(2, 494u32.to_be_bytes().to_vec());
        props.insert(15, 0x0000_00ffu32.to_be_bytes().to_vec());
        props.insert(18, 100i16.to_be_bytes().to_vec());
        props.insert(20, (0x8400_0200u32).to_be_bytes().to_vec());
        styled_decoded.styles = vec![StyleSpan { units: 0..2, properties: std::sync::Arc::new(props) }];
        let box_props = std::collections::BTreeMap::from([(
            0u32,
            frame::LayoutBoxProps { inset_top: 100, inset_bottom: 100, inset_left: 200, inset_right: 200, valign: 2, default_size: Some(370), line_gap: None, fill_color: None },
        )]);
        let defaults = FlowRunStyle { size: ICHITARO_DEFAULT_SIZE, ..FlowRunStyle::default() };
        let template = ibis_doc_model::FlowParagraph::default();
        let ctx = BoxContext { defaults: &defaults, fonts: &[], template: &template, grow_mode: ibis_doc_model::ExactLineGrowMode::Continuous, lines_grow: true, pitch: Some(180_000), doc_size_mm100: None, vertical: false, box_props: &box_props };
        let place = BoxPlace { x: 0, y: 0, width: 3_600_000, height: 1_800_000, relative: ("page", "page"), wrap: "none" };
        let mut nid = 1u32;
        let styled_tb = box_text_body(&styled_decoded, 0, &place, &ctx, &mut nid, None).expect("styled box body");
        assert_eq!(styled_tb.anchor, VerticalAnchor::Bottom);
        let sblocks = styled_tb.flow_blocks().expect("styled flow blocks");
        let Block::Paragraph(sp) = &sblocks[0] else { panic!("styled para") };
        assert!(!sp.snap_to_grid);
        assert_eq!(sp.runs[0].style.size, (494u64 * 7200 / 2540) as u32);
        assert!(sp.runs[0].style.bold);
        assert_eq!(sp.runs[0].style.color, Rgb::from_rgb(255, 0, 0));
        assert_eq!(sp.runs[0].style.spacing, 100 * HUNDREDTH_MM);

        // Oversized LayoutBox stream must not panic and must fall back to defaults.
        let oversized = ibis_ooxml::cfb::write(&[
            Item::stream("DocumentText", decode::fixture(&doc_units)),
            Item::stream("LayoutBoxText", decode::fixture_streams(&[(0, &box_units)])),
            Item::stream("Frame", frames),
            Item::stream("LayoutBox", vec![0u8; MAX_STREAM + 1]),
        ]);
        let fallback_flow = read(&oversized).unwrap().flow.unwrap();
        let fallback_shape = fallback_flow.body.iter().find_map(|b| match b {
            Block::Paragraph(p) => p.runs.iter().find_map(|r| match &r.kind {
                FlowRunKind::Shape(s) => Some(s.as_ref()),
                _ => None,
            }),
            _ => None,
        }).expect("fallback shape");
        assert_eq!(fallback_shape.text_body().unwrap().insets, ibis_doc_model::text::Insets { left: 0, top: 0, right: 0, bottom: 0 });
        assert_eq!(fallback_shape.text_body().unwrap().anchor, VerticalAnchor::Top);

        // Corpus real documents (when ICHITARO_CORPUS_DIR is set).
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let dir = std::path::Path::new(&dir);
            let shapes_of = |name: &str| {
                let bytes = std::fs::read(dir.join(name)).expect(name);
                let flow = read(&bytes).unwrap().flow.unwrap();
                let mut out = Vec::new();
                for block in &flow.body {
                    if let Block::Paragraph(p) = block {
                        for r in &p.runs {
                            if let FlowRunKind::Shape(s) = &r.kind {
                                if let Some(tb) = s.text_body() {
                                    out.push(tb.clone());
                                }
                            }
                        }
                    }
                }
                out
            };
            // noin1-2: frame #0 has top/bottom=1.27mm, left/right=2.54mm, and contains a FlowTable.
            let noin_boxes = shapes_of("city_akita_lg_jp_noin1-2.jtd");
            assert!(!noin_boxes.is_empty());
            assert_eq!(noin_boxes[0].insets.top, 127 * 360);
            assert_eq!(noin_boxes[0].insets.bottom, 127 * 360);
            assert_eq!(noin_boxes[0].insets.left, 254 * 360);
            assert_eq!(noin_boxes[0].insets.right, 254 * 360);
            let noin_blocks = noin_boxes[0].flow_blocks().expect("noin1-2 flow blocks");
            assert!(noin_blocks.iter().any(|b| matches!(b, Block::Table(_))), "noin1-2 box must contain FlowTable");

            // 458040: box#1 (※１/入札金額) is Middle + lr 0.86mm; box#2 (百) is Top + lr 0.86mm.
            let f458040 = shapes_of("pref_fukushima_lg_jp_458040.jtd");
            let b1 = f458040.iter().find(|tb| tb.text().contains("入札金額")).expect("458040 box#1");
            assert_eq!(b1.anchor, VerticalAnchor::Middle);
            assert_eq!(b1.insets.left, 86 * 360);
            assert_eq!(b1.insets.right, 86 * 360);
            let b2 = f458040.iter().find(|tb| tb.text().trim() == "百").expect("458040 box#2");
            assert_eq!(b2.anchor, VerticalAnchor::Top);
            assert_eq!(b2.insets.left, 86 * 360);
            assert_eq!(b2.insets.right, 86 * 360);
        }
    }

    /// K0290-tall-line-modes.md B3: `0x1012`/`0x1013` 3-mode classification:
    /// Continuous (absent/mask=0/0x1013 inactive), GridMultiple (`01`/`02` + active `0x1013`),
    /// Proportional130 (`00` + active `0x1013`), and unknown mode byte -> no growth fallback.
    #[test]
    fn k0290_b3_0x1012_0x1013_three_modes() {
        use ibis_doc_model::ExactLineGrowMode;
        let read_mode = |r12: Option<&[u8]>, r13: Option<&[u8]>| {
            let mut body = Vec::new();
            for (tag, val) in [(0x1012u16, r12), (0x1013u16, r13)] {
                if let Some(v) = val {
                    body.extend_from_slice(&tag.to_be_bytes());
                    body.extend_from_slice(&(v.len() as u16).to_be_bytes());
                    body.extend_from_slice(v);
                }
            }
            let mut styles = vec![0, 1, 0, 2, 0x10, 0];
            styles.extend_from_slice(&(body.len() as u32).to_be_bytes());
            styles.extend(body);
            let data = ibis_ooxml::cfb::write(&[
                ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&[0x7532])),
                ibis_ooxml::cfb::Item::stream("DocumentViewStyles", styles),
            ]);
            let flow = read(&data).unwrap().flow.unwrap();
            let Block::Paragraph(p) = &flow.body[0] else { panic!("paragraph") };
            (flow.exact_line_grow_mode, p.exact_line_grows)
        };
        // Continuous fallbacks
        assert_eq!(read_mode(None, None), (ExactLineGrowMode::Continuous, true));
        assert_eq!(read_mode(Some(&[0x00, 0x00, 0x01]), Some(&[0x01, 0x15, 0x00])), (ExactLineGrowMode::Continuous, true));
        assert_eq!(read_mode(Some(&[0x01, 0x00, 0x01]), None), (ExactLineGrowMode::Continuous, true));
        assert_eq!(read_mode(Some(&[0x01, 0x00, 0x01]), Some(&[0x00, 0x15, 0x00])), (ExactLineGrowMode::Continuous, true));
        assert_eq!(read_mode(Some(&[0x01, 0x00, 0x01]), Some(&[0x01, 0xff, 0xff])), (ExactLineGrowMode::Continuous, true));
        assert_eq!(read_mode(Some(&[0x01, 0x00, 0x00]), Some(&[0x01, 0xff, 0xff])), (ExactLineGrowMode::Continuous, true));
        // GridMultiple (R2): 01 and 02 with active 0x1013
        assert_eq!(read_mode(Some(&[0x01, 0x00, 0x01]), Some(&[0x01, 0x15, 0x00])), (ExactLineGrowMode::GridMultiple, true));
        assert_eq!(read_mode(Some(&[0x01, 0x00, 0x02]), Some(&[0x01, 0x15, 0x10])), (ExactLineGrowMode::GridMultiple, true));
        // Proportional130 (R3): 00 with active 0x1013
        assert_eq!(read_mode(Some(&[0x01, 0x00, 0x00]), Some(&[0x01, 0x0f, 0x00])), (ExactLineGrowMode::Proportional130, true));
        // Unknown third byte: safe non-growing fallback
        assert_eq!(read_mode(Some(&[0x01, 0x00, 0x09]), Some(&[0x01, 0x15, 0x00])), (ExactLineGrowMode::Continuous, false));
        // Real corpus: 509575 uses Proportional130 and preserves styled 12pt mark size on blank paragraphs.
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let bytes = std::fs::read(std::path::Path::new(&dir).join("pref_fukushima_lg_jp_509575.jtd")).expect("509575");
            let flow = read(&bytes).unwrap().flow.unwrap();
            assert_eq!(flow.exact_line_grow_mode, ExactLineGrowMode::Proportional130);
            let blank_12pt = flow.body.iter().any(|b| matches!(b, Block::Paragraph(p) if p.runs.is_empty() && p.mark.size >= 1190));
            assert!(blank_12pt, "509575 blank paragraphs must preserve their 12pt Control(10) mark size");
        }
    }

    /// K0290-gridmultiple-table-rows.md U1 (R1): in `GridMultiple`, a `0x8f` table row with `c10`
    /// subrecord `0xa2 = [1, 1]` and a positive fixed-mm `0x20` feed clamps `< pitch` rows up to `pitch`
    /// and sets `CellAnchor::Bottom` (both `< pitch` and `> pitch`), while rows without `0xa2 = [1, 1]`,
    /// zero-feed rows, `Continuous`, and `Proportional130` documents stay unclamped with `CellAnchor::Top`.
    #[test]
    fn k0290_u1_0xa2_gridmultiple_table_clamp() {
        use ibis_doc_model::{CellAnchor, ExactLineGrowMode, LineHeight, RowHeight};
        let read_row = |r12: Option<&[u8]>, r13: Option<&[u8]>, feed: [u16; 4], a2: Option<[u16; 2]>| {
            let mut body = Vec::new();
            for (tag, val) in [
                (0x100du16, Some([0x02u8, 0x00, 40].as_slice())),
                (0x1012u16, r12),
                (0x1013u16, r13),
            ] {
                if let Some(v) = val {
                    body.extend_from_slice(&tag.to_be_bytes());
                    body.extend_from_slice(&(v.len() as u16).to_be_bytes());
                    body.extend_from_slice(v);
                }
            }
            let mut styles = vec![0, 1, 0, 2, 0x10, 0];
            styles.extend_from_slice(&(body.len() as u32).to_be_bytes());
            styles.extend(body);

            let mut items = vec![0x20, 4];
            items.extend(feed);
            if let Some([a, b]) = a2 {
                items.extend([0xa2, 2, a, b]);
            }
            items.extend([0x8f, 15, 100, 0, 3, 0x23, 0, 0, 45, 0x23, 0, 0, 45, 0x23, 0, 0, 0]);
            let length = (items.len() + 10) as u16;
            let mut units = vec![0x1c, 0x10, length, 0];
            units.extend(&items);
            units.extend([0xffff, 0, length, 0, 0x10, 0x1f]);
            units.extend([0x1c, 0x30, 12, 0, 0, 48, 0xff, 0, 12, 0, 0x30, 0x1f]);
            units.extend("甲".encode_utf16());
            units.extend([0x1c, 0x30, 12, 0, 52, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
            units.extend("乙".encode_utf16());
            units.push(0x0e);

            let data = ibis_ooxml::cfb::write(&[
                ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units)),
                ibis_ooxml::cfb::Item::stream("DocumentViewStyles", styles),
            ]);
            let flow = read(&data).unwrap().flow.unwrap();
            let pitch = flow.page.line_pitch.expect("page line pitch");
            let table = flow
                .body
                .iter()
                .find_map(|b| if let Block::Table(t) = b { Some(t) } else { None })
                .expect("table");
            let row = &table.rows[0];
            let cell = &row.cells[0];
            let Block::Paragraph(p) = &cell.blocks[0] else { panic!("cell paragraph") };
            (flow.exact_line_grow_mode, pitch, row.height, p.line, p.exact_line_grows, cell.anchor)
        };

        let gm12 = Some([0x01u8, 0x00, 0x01].as_slice());
        let p130_12 = Some([0x01u8, 0x00, 0x00].as_slice());
        let active13 = Some([0x01u8, 0x15, 0x00].as_slice());
        let small_feed = [8, 271, 8, 271];
        let small_emu = 271 * 360i64;
        let tall_feed = [8, 740, 8, 740];
        let tall_emu = 740 * 360i64;

        // GridMultiple + 0xa2=[1,1] + fixed-mm (< pitch) -> clamped to pitch + CellAnchor::Bottom
        let (mode, pitch, rh, pl, grows, anchor) = read_row(gm12, active13, small_feed, Some([1, 1]));
        assert_eq!(mode, ExactLineGrowMode::GridMultiple);
        assert!(small_emu < pitch && tall_emu > pitch, "test setup requires small < pitch < tall");
        assert_eq!(rh, RowHeight::Exact(pitch), "0xa2=[1,1] must clamp row.height to pitch");
        assert_eq!(pl, LineHeight::Exact(pitch), "0xa2=[1,1] must clamp cell_para.line to pitch");
        assert!(!grows);
        assert_eq!(anchor, CellAnchor::Bottom, "0xa2=[1,1] must set CellAnchor::Bottom");

        // GridMultiple + 0xa2=[1,1] + fixed-mm (> pitch) -> unclamped height + CellAnchor::Bottom
        let (_, _, rh, pl, _, anchor) = read_row(gm12, active13, tall_feed, Some([1, 1]));
        assert_eq!(rh, RowHeight::Exact(tall_emu));
        assert_eq!(pl, LineHeight::Exact(tall_emu));
        assert_eq!(anchor, CellAnchor::Bottom, "0xa2=[1,1] > pitch must also set CellAnchor::Bottom");

        // GridMultiple without 0xa2 or with 0xa2!=[1,1] -> unclamped + CellAnchor::Top
        for a2 in [None, Some([0, 0]), Some([1, 0])] {
            let (_, _, rh, pl, _, anchor) = read_row(gm12, active13, small_feed, a2);
            assert_eq!(rh, RowHeight::Exact(small_emu), "a2={a2:?} must not clamp row.height");
            assert_eq!(pl, LineHeight::Exact(small_emu), "a2={a2:?} must not clamp cell_para.line");
            assert_eq!(anchor, CellAnchor::Top, "a2={a2:?} must keep CellAnchor::Top");
            let (_, _, rh, _, _, anchor) = read_row(gm12, active13, tall_feed, a2);
            assert_eq!(rh, RowHeight::Exact(tall_emu));
            assert_eq!(anchor, CellAnchor::Top, "a2={a2:?} > pitch must keep CellAnchor::Top");
        }

        // GridMultiple + 0xa2=[1,1] + zero feed -> must NOT expand and stays CellAnchor::Top
        let (_, _, rh, pl, _, anchor) = read_row(gm12, active13, [1, 0, 1, 0], Some([1, 1]));
        assert_eq!(rh, RowHeight::Exact(0), "zero feed must not expand even with 0xa2=[1,1]");
        assert_eq!(pl, LineHeight::Exact(0), "zero feed cell_para.line must stay 0");
        assert_eq!(anchor, CellAnchor::Top, "zero feed must keep CellAnchor::Top");

        // Continuous + 0xa2=[1,1] -> must NOT clamp and stays CellAnchor::Top;
        // Proportional130 + 0xa2=[1,1] -> clamps to max(pitch, 1.3*size) + CellAnchor::Bottom
        // (K0290-prop130-a2-table-rows.md R1, copy c02).
        let (mode, _, rh, pl, _, anchor) = read_row(None, None, small_feed, Some([1, 1]));
        assert_eq!(mode, ExactLineGrowMode::Continuous);
        assert_eq!(rh, RowHeight::Exact(small_emu));
        assert_eq!(pl, LineHeight::Exact(small_emu));
        assert_eq!(anchor, CellAnchor::Top);

        let (mode, p_pitch, rh, pl, _, anchor) = read_row(p130_12, active13, small_feed, Some([1, 1]));
        assert_eq!(mode, ExactLineGrowMode::Proportional130);
        assert_eq!(rh, RowHeight::Exact(p_pitch));
        assert_eq!(pl, LineHeight::Exact(p_pitch));
        assert_eq!(anchor, CellAnchor::Bottom);

        // Real corpus: `noin1-2` LayoutBoxText table keeps `r24` (211*360, Top) and `r25` (900*360, Top) unclamped
        // and clamps `r35` (375*360, 0xa2=[1,1]) to pitch with CellAnchor::Bottom; `kifukojo` clamps all rows >= pitch.
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let bytes = std::fs::read(std::path::Path::new(&dir).join("city_akita_lg_jp_noin1-2.jtd")).expect("noin1-2");
            let flow = read(&bytes).unwrap().flow.unwrap();
            let mut box_rows = Vec::new();
            for block in &flow.body {
                if let Block::Paragraph(p) = block {
                    for run in &p.runs {
                        if let FlowRunKind::Shape(shape) = &run.kind
                            && let Some(body) = shape.text_body()
                            && let Some(blocks) = body.flow_blocks()
                        {
                            for b in blocks {
                                if let Block::Table(t) = b {
                                    for r in &t.rows {
                                        if let RowHeight::Exact(h) = r.height {
                                            box_rows.push((h, r.cells[0].anchor));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            assert!(
                box_rows.contains(&(211 * 360, CellAnchor::Top)),
                "noin1-2 must keep r24 (211*360, Top): {box_rows:?}"
            );
            assert!(
                box_rows.contains(&(900 * 360, CellAnchor::Top)),
                "noin1-2 must keep r25 (900*360, Top): {box_rows:?}"
            );
            // Box#0 has its own line-gap pitch (0x6004=370 + 0x6009 b1=265 = 635*360), independent of DVS (633*360).
            let box_pitch = 635 * 360;
            assert!(
                box_rows.contains(&(box_pitch, CellAnchor::Bottom)),
                "noin1-2 must clamp r35 (0xa2=[1,1]) to box pitch ({box_pitch}) with Bottom: {box_rows:?}"
            );
            assert!(
                !box_rows.iter().any(|&(h, _)| h == 375 * 360),
                "noin1-2 must not leave r35 at 375*360: {box_rows:?}"
            );

            let bytes = std::fs::read(std::path::Path::new(&dir).join("pref_aomori_lg_jp_kifukojo.jtd")).expect("kifukojo");
            let flow = read(&bytes).unwrap().flow.unwrap();
            let k_pitch = flow.page.line_pitch.expect("kifukojo pitch");
            let k_rows: Vec<(i64, CellAnchor)> = flow
                .body
                .iter()
                .filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None })
                .flat_map(|t| t.rows.iter())
                .filter_map(|r| if let RowHeight::Exact(h) = r.height { Some((h, r.cells[0].anchor)) } else { None })
                .collect();
            assert!(!k_rows.is_empty());
            assert!(
                k_rows.iter().all(|&(h, _)| h >= k_pitch),
                "kifukojo GridMultiple 0xa2=[1,1] fixed-mm rows must all clamp to >= pitch ({k_pitch}): {k_rows:?}"
            );
            assert!(
                k_rows.iter().filter(|&&(_, a)| a == CellAnchor::Bottom).count() == 17,
                "kifukojo must mark all 17 0xa2=[1,1] fixed-mm rows as CellAnchor::Bottom"
            );
        }
    }

    /// K0290-rec30-cell-align.md A1 (R1・R2・R3): `REC 0x30` `values[3]` sets explicit cell alignment
    /// (`0=Left, 1=Center, 2=Right, 3=Distribute`) overriding `c10 0x24`, while `255` and unknown values
    /// inherit the row's alignment; `values[4]` (`0/2/4`) does not alter alignment.
    #[test]
    fn k0290_a1_rec30_cell_alignment() {
        use ibis_doc_model::FlowAlign;
        let read_aligns = |row_0x24: u16, specs: &[(u16, u16, u16, u16, &str)]| -> Vec<(String, FlowAlign)> {
            let mut items = vec![0x24, 1, row_0x24];
            items.extend([0x8f, 7, 120, 0, 1, 0x23, 0, 0, 117]);
            let length = (items.len() + 10) as u16;
            let mut units = vec![0x1c, 0x10, length, 0];
            units.extend(&items);
            units.extend([0xffff, 0, length, 0, 0x10, 0x1f]);
            for &(left, right, v3, v4, text) in specs {
                units.extend([0x1c, 0x30, 12, 0, left, right, v3, v4, 12, 0, 0x30, 0x1f]);
                units.extend(text.encode_utf16());
            }
            units.push(0x0e);
            let data = ibis_ooxml::cfb::write(&[
                ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units)),
            ]);
            let flow = read(&data).unwrap().flow.unwrap();
            let table = flow
                .body
                .iter()
                .find_map(|b| if let Block::Table(t) = b { Some(t) } else { None })
                .expect("table");
            table.rows[0]
                .cells
                .iter()
                .filter_map(|c| {
                    let Block::Paragraph(p) = c.blocks.first()? else { return None };
                    let text: String = p
                        .runs
                        .iter()
                        .filter_map(|r| if let FlowRunKind::Text(t) = &r.kind { Some(t.as_str()) } else { None })
                        .collect();
                    (!text.is_empty()).then_some((text, p.align))
                })
                .collect()
        };

        // 1: 0x24 = 1 (Center) with v3 = 0, 1 (v4=2), 2, 3, 255 (v4=4), 99 (unknown)
        let got = read_aligns(
            1,
            &[
                (2, 18, 0, 0, "左"),
                (22, 38, 1, 2, "中央"),
                (42, 58, 2, 0, "右"),
                (62, 78, 3, 0, "均等"),
                (82, 98, 255, 4, "継承"),
                (102, 118, 99, 0, "未知"),
            ],
        );
        assert_eq!(
            got,
            vec![
                ("左".into(), FlowAlign::Left),
                ("中央".into(), FlowAlign::Center),
                ("右".into(), FlowAlign::Right),
                ("均等".into(), FlowAlign::Distribute),
                ("継承".into(), FlowAlign::Center),
                ("未知".into(), FlowAlign::Center),
            ]
        );

        // 2: 0x24 = 0 (Left) with v3 = 1 (Center wins) and v3 = 255 (Left inherited)
        let got_left = read_aligns(0, &[(2, 50, 1, 0, "中央勝"), (54, 118, 255, 0, "左継")]);
        assert_eq!(
            got_left,
            vec![
                ("中央勝".into(), FlowAlign::Center),
                ("左継".into(), FlowAlign::Left),
            ]
        );

        // 3: Real corpus (`kifukojo` and `alps_146`)
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let cell_align_of = |fname: &str, needle: &str| -> FlowAlign {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                let flow = read(&bytes).unwrap().flow.unwrap();
                for b in &flow.body {
                    if let Block::Table(t) = b {
                        for r in &t.rows {
                            for c in &r.cells {
                                for cb in &c.blocks {
                                    if let Block::Paragraph(p) = cb {
                                        let txt: String = p
                                            .runs
                                            .iter()
                                            .filter_map(|run| if let FlowRunKind::Text(s) = &run.kind { Some(s.as_str()) } else { None })
                                            .collect();
                                        if txt.contains(needle) {
                                            return p.align;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                panic!("{fname}: cell containing {needle:?} not found");
            };
            assert_eq!(cell_align_of("pref_aomori_lg_jp_kifukojo.jtd", "寄附金（税額）控除のための書類"), FlowAlign::Center);
            assert_eq!(cell_align_of("pref_aomori_lg_jp_kifukojo.jtd", "氏名"), FlowAlign::Distribute);
            assert_eq!(cell_align_of("pref_aomori_lg_jp_kifukojo.jtd", "政党又は政治資金団体"), FlowAlign::Center);
            assert_eq!(cell_align_of("pref_aomori_lg_jp_kifukojo.jtd", "構成員である国会議員の氏名"), FlowAlign::Left);
            assert_eq!(cell_align_of("alps_or_jp_146.jtd", "変 更 理 由 書"), FlowAlign::Center);
            assert_eq!(cell_align_of("alps_or_jp_146.jtd", "第○○条(○○○○)"), FlowAlign::Center);
        }
    }

    /// K0290-line-gap-mode.md G1 (R1・R2・R3): `0x100b` / `0x400a` / `0x6009` line-gap mode
    /// (`b6 == 1 && b0 == 1` -> `(size_mm100 + b1) * 360` EMU; `b6 == 0` / absent / `b0 != 1` / truncated -> equal division).
    #[test]
    fn k0290_g1_line_gap_mode() {
        use ibis_doc_model::{LineHeight, RowHeight};
        use ibis_ooxml::cfb::Item;

        // Helper: build a DocumentViewStyles stream with A4 (21000x29700), margins 20/15/30/18mm (usable 26200),
        // 41 lines (calc = 639), default text size 370 (10.5pt), and caller-supplied 0x100b payload.
        let make_doc = |rec_100b: &[u8], pls: Option<Vec<u8>>, body_units: &[u16]| -> std::sync::Arc<ibis_doc_model::FlowDocument> {
            let mut paper = vec![0x06u8];
            paper.extend_from_slice(&21000u32.to_be_bytes());
            paper.extend_from_slice(&29700u32.to_be_bytes());
            let mut margins = vec![0x00u8, 0x78u8];
            for m in [2000u16, 1500, 3000, 1800] {
                margins.extend_from_slice(&m.to_be_bytes());
            }
            let mut text = vec![0x01u8];
            text.extend_from_slice(&370u32.to_be_bytes());
            let lines = [0x02u8, 0x00, 41];
            let view = view_stream(&[
                (0x1001, &paper),
                (0x1002, &margins),
                (0x1006, &text),
                (0x100b, rec_100b),
                (0x100d, &lines),
            ]);
            let mut items = vec![
                Item::stream("DocumentText", decode::fixture(body_units)),
                Item::stream("DocumentViewStyles", view),
            ];
            if let Some(p) = pls {
                items.push(Item::stream("PageLayoutStyle", p));
            }
            read(&ibis_ooxml::cfb::write(&items)).unwrap().flow.unwrap()
        };

        // 0. Direct shared parser (`parse_line_gap`) & PageStyle `0x400a` assertions (G1-1 & G1-2).
        assert_eq!(parse_line_gap(&[0xc3, 0x01, 0x01, 0x09, 0x01, 0x00, 0x57]), Some(LineGap::Mm100(265)));
        assert_eq!(parse_line_gap(&[0xc3, 0x01, 0x01, 0x4a, 0x00, 0x00, 0x57]), None);
        assert_eq!(parse_line_gap(&[0x83, 0x01, 0x01, 0x4a, 0x00, 0x57]), None);
        assert_eq!(parse_line_gap(&[0xc3, 0x00, 0x01, 0x09, 0x01, 0x00, 0x57]), Some(LineGap::Permille(265)));
        assert_eq!(parse_line_gap(&[0xc3, 0x02, 0x01, 0x09, 0x01, 0x00, 0x57]), None);
        assert_eq!(parse_line_gap(&[0xff, 0x01, 0x00, 0xe6, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 0x00, 0x63]), Some(LineGap::Mm100(230)));
        assert_eq!(parse_line_gap(&[0xff, 0x01, 0x00, 0x6e, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x63]), None);
        assert_eq!(parse_line_gap(&[0xc3, 0x01, 0x01, 0x09]), None);
        assert_eq!(parse_line_gap(&[]), None);
        assert_eq!(page_style::read_style(&[]).line_gap, None);
        assert_eq!(
            page_style::read_style(&[(0x400a, &[0xff, 0x01, 0x00, 0x6e, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x63])]).line_gap,
            Some(None)
        );
        assert_eq!(
            page_style::read_style(&[(0x400a, &[0xff, 0x01, 0x00, 0xe6, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 0x00, 0x63])]).line_gap,
            Some(Some(LineGap::Mm100(230)))
        );

        // 1. DocumentViewStyles 0x100b: b6=1 && b0=1 -> (370 + 265) * 360 = 635 * 360; b6=0 / b6 absent / unknown b0=2 / truncated -> calc (639 * 360).
        let calc_pitch = (29700 - 2000 - 1500) / 41 * 360; // 639 * 360
        let f_on = make_doc(&[0xc3, 0x01, 0x01, 0x09, 0x01, 0x00, 0x57], None, &[0x3042]);
        assert_eq!(f_on.page.line_pitch, Some((370 + 265) * 360));
        let f_b6_0 = make_doc(&[0xc3, 0x01, 0x01, 0x4a, 0x00, 0x00, 0x57], None, &[0x3042]);
        assert_eq!(f_b6_0.page.line_pitch, Some(calc_pitch));
        let f_no_b6 = make_doc(&[0x83, 0x01, 0x01, 0x4a, 0x00, 0x57], None, &[0x3042]);
        assert_eq!(f_no_b6.page.line_pitch, Some(calc_pitch));
        let f_b0_2 = make_doc(&[0xc3, 0x02, 0x01, 0x09, 0x01, 0x00, 0x57], None, &[0x3042]);
        assert_eq!(f_b0_2.page.line_pitch, Some(calc_pitch));
        let f_trunc = make_doc(&[0xc3, 0x01, 0x01, 0x09], None, &[0x3042]);
        assert_eq!(f_trunc.page.line_pitch, Some(calc_pitch));

        // 2. PageLayoutStyle 0x400a: b6=1 && b0=1 enables (370+230)*360 = 600*360; b6=0 overrides DVS back to equal division; absent 0x400a inherits DVS.
        let make_pls = |rec_400a: Option<&[u8]>| -> Vec<u8> {
            let mut body = Vec::new();
            body.extend_from_slice(&1u16.to_be_bytes());
            body.extend_from_slice(&0u16.to_be_bytes());
            let mut push_rec = |tag: u16, val: &[u8]| {
                body.extend_from_slice(&tag.to_be_bytes());
                body.extend_from_slice(&(val.len() as u16).to_be_bytes());
                body.extend_from_slice(val);
            };
            push_rec(0x4008, &[0x02, 0x00, 55]); // calc = 26200 / 55 = 476
            if let Some(v) = rec_400a {
                push_rec(0x400a, v);
            }
            body.extend_from_slice(&0xffffu16.to_be_bytes());
            let mut out = vec![0u8; 0x114];
            out[..8].copy_from_slice(b"SsmgV.01");
            out.extend_from_slice(&[0x44, 0x44]);
            out.extend_from_slice(&(body.len() as u16).to_be_bytes());
            out.extend_from_slice(&body);
            out
        };
        let open_pls1: Vec<u16> = vec![0x1c, 0x20, 12, 0, 16, 1, 0, 1, 12, 0, 0x20, 0x1f, 0x3042];
        // PLS#1 with mask=0xff, b0=1, b1=230 (0x00e6), b6=1 -> (370+230)*360 = 600*360
        let pls_on = make_pls(Some(&[0xff, 0x01, 0x00, 0xe6, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 0x00, 0x63]));
        let f_pls_on = make_doc(&[0x83, 0x01, 0x00, 0x7b, 0x00, 0x57], Some(pls_on), &open_pls1);
        assert_eq!(f_pls_on.page.line_pitch, Some((370 + 230) * 360));
        // PLS#1 with b6=0 overrides DVS (b6=1, b1=265) back to equal division (26200 / 55 = 476)
        let pls_off = make_pls(Some(&[0xff, 0x01, 0x00, 0xe6, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x63]));
        let f_pls_off = make_doc(&[0xc3, 0x01, 0x01, 0x09, 0x01, 0x00, 0x57], Some(pls_off), &open_pls1);
        assert_eq!(f_pls_off.page.line_pitch, Some((26200 / 55) * 360));
        // PLS#1 without 0x400a inherits DVS line-gap mode (370 + 265 = 635)
        let pls_inh = make_pls(None);
        let f_pls_inh = make_doc(&[0xc3, 0x01, 0x01, 0x09, 0x01, 0x00, 0x57], Some(pls_inh), &open_pls1);
        assert_eq!(f_pls_inh.page.line_pitch, Some((370 + 265) * 360));

        // 3. LayoutBox 0x6009: independent box_pitch = (370 + 350) * 360 = 720*360 for both box paragraphs and 0x8f tables, unaffected by DVS b1.
        let mut lb = vec![0x00u8, 0x01, 0x00, 0x04, 0x00, 0x01, 0x00, 0x01];
        let mut sub = Vec::new();
        // 0x6004: default_size = 370 (0x0172) at bytes 5..7
        let rec_6004 = [0x03u8, 0x01, 0xff, 0x00, 0x00, 0x01, 0x72];
        sub.extend_from_slice(&0x6004u16.to_be_bytes());
        sub.extend_from_slice(&(rec_6004.len() as u16).to_be_bytes());
        sub.extend_from_slice(&rec_6004);
        // 0x6009: mask=0xff, b0=1, b1=350 (0x015e), b6=1
        let rec_6009 = [0xffu8, 0x01, 0x01, 0x5e, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 0x00, 0x58];
        sub.extend_from_slice(&0x6009u16.to_be_bytes());
        sub.extend_from_slice(&(rec_6009.len() as u16).to_be_bytes());
        sub.extend_from_slice(&rec_6009);
        lb.extend_from_slice(b"fh");
        lb.extend_from_slice(&(sub.len() as u32).to_be_bytes());
        lb.extend_from_slice(&sub);

        let mut box_units: Vec<u16> = vec![0x3042, 0x0a]; // normal paragraph
        // 0x8f table row inside box (grid-height row without explicit 0x20)
        let row_items: [u16; 9] = [0x8f, 7, 120, 0, 1, 0x23, 0, 0, 117];
        let row_cnt = (row_items.len() + 10) as u16;
        box_units.extend([0x1c, 0x10, row_cnt, 0]);
        box_units.extend(&row_items);
        box_units.extend([0xffff, 0, row_cnt, 0, 0x10, 0x1f]);
        box_units.extend([
            0x1c, 0x30, 12, 0, 2, 58, 255, 0, 12, 0, 0x30, 0x1f, 0x3044,
            0x1c, 0x30, 12, 0, 62, 118, 255, 0, 12, 0, 0x30, 0x1f, 0x3046,
            0x0e,
        ]);

        let frames = frame_stream(&[(0, 2, 1000, 1000, 10000, 10000)]);
        let mut text_dvs = vec![0x01u8];
        text_dvs.extend_from_slice(&369u32.to_be_bytes());
        let dvs_100 = view_stream(&[
            (0x1006, &text_dvs),
            (0x100b, &[0xc3, 0x01, 0x00, 0x64, 0x01, 0x00, 0x61]), // DVS b1=100 (469*360)
            (0x100d, &[0x02, 0x00, 43]),
        ]);
        let doc_units: Vec<u16> = vec![0x7532, 0x1c, 0, 0xe, 0, 0x30, 0xffff, 0x507, 0x12, 0, 0, 0xe, 0, 0, 0x1f];
        let container = ibis_ooxml::cfb::write(&[
            Item::stream("DocumentText", decode::fixture(&doc_units)),
            Item::stream("DocumentViewStyles", dvs_100),
            Item::stream("Frame", frames),
            Item::stream("LayoutBox", lb),
            Item::stream("LayoutBoxText", decode::fixture_streams(&[(0, &box_units)])),
        ]);
        let box_flow = read(&container).unwrap().flow.unwrap();
        assert_eq!(box_flow.page.line_pitch, Some((369 + 100) * 360));
        let shape = box_flow.body.iter().find_map(|b| match b {
            Block::Paragraph(p) => p.runs.iter().find_map(|r| match &r.kind {
                FlowRunKind::Shape(s) => Some(s.as_ref()),
                _ => None,
            }),
            _ => None,
        }).expect("layout box shape");
        let bblocks = shape.text_body().unwrap().flow_blocks().unwrap();
        let Block::Paragraph(bp) = &bblocks[0] else { panic!("expected box paragraph") };
        assert_eq!(bp.line, LineHeight::Exact((370 + 350) * 360));
        let btable = bblocks.iter().find_map(|b| if let Block::Table(t) = b { Some(t) } else { None }).expect("box table");
        let Block::Paragraph(cp) = &btable.rows[0].cells[0].blocks[0] else { panic!("expected box cell paragraph") };
        assert_eq!(cp.line, LineHeight::Exact((370 + 350) * 360));

        // 4. Real corpus: shiteiishi_shinseisyo, noin1-2, saitama_11758.
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let load = |fname: &str| {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                read(&bytes).unwrap().flow.unwrap()
            };
            let sh = load("city_akita_lg_jp_shiteiishi_shinseisyo.jtd");
            assert_eq!(sh.page.line_pitch, Some(635 * 360));

            let n1 = load("city_akita_lg_jp_noin1-2.jtd");
            assert_eq!(n1.page.line_pitch, Some(633 * 360));
            let mut found_box_para = false;
            let mut found_box_grid_row = false;
            for block in &n1.body {
                if let Block::Paragraph(p) = block {
                    for run in &p.runs {
                        if let FlowRunKind::Shape(shape) = &run.kind
                            && let Some(body) = shape.text_body()
                            && let Some(blocks) = body.flow_blocks()
                        {
                            for b in blocks {
                                match b {
                                    Block::Paragraph(bp) if bp.line == LineHeight::Exact(635 * 360) => found_box_para = true,
                                    Block::Table(t) if t.rows.iter().any(|r| r.height == RowHeight::Exact(635 * 360)) => found_box_grid_row = true,
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            }
            assert!(found_box_para, "noin1-2 Box#0 paragraphs must have line_pitch = 635*360");
            assert!(found_box_grid_row, "noin1-2 Box#0 0x8f table grid rows must have height = 635*360");

            // saitama_11758: section 0 (DVS mask=0x83, no b6) stays equal division 510*360,
            // and final section (PLS#1 b6=0) stays equal division 481*360 (not 480*360).
            let s11758 = load("pref_saitama_lg_jp_11758.jtd");
            let sec0_pitch = s11758.body.iter().find_map(|b| match b {
                Block::Paragraph(p) if p.section_break == ibis_doc_model::SectionBreak::NextPage => {
                    p.section.as_ref().and_then(|s| s.page.line_pitch)
                }
                _ => None,
            });
            assert_eq!(sec0_pitch, Some(510 * 360));
            assert_eq!(s11758.page.line_pitch, Some(481 * 360));
        }
    }

    /// K0290-line-gap-permille.md P1 (R1・R2・R3): `0x100b` / `0x400a` / `0x6009` permille line-gap mode
    /// (`b6 == 1 && (b0 == 0 || b0 absent)` -> `(size_mm100 + size_mm100 * b1 / 1000) * 360` EMU, floor division).
    #[test]
    fn k0290_p1_line_gap_permille() {
        use ibis_ooxml::cfb::Item;

        let make_doc = |size_mm100: u32, rec_100b: &[u8]| -> std::sync::Arc<ibis_doc_model::FlowDocument> {
            let mut paper = vec![0x06u8];
            paper.extend_from_slice(&21000u32.to_be_bytes());
            paper.extend_from_slice(&29700u32.to_be_bytes());
            let mut margins = vec![0x00u8, 0x78u8];
            for m in [2100u16, 2000, 2000, 2000] {
                margins.extend_from_slice(&m.to_be_bytes());
            }
            let mut text = vec![0x01u8];
            text.extend_from_slice(&size_mm100.to_be_bytes());
            let lines = [0x02u8, 0x00, 43];
            let view = view_stream(&[
                (0x1001, &paper),
                (0x1002, &margins),
                (0x1006, &text),
                (0x100b, rec_100b),
                (0x100d, &lines),
            ]);
            read(&ibis_ooxml::cfb::write(&[
                Item::stream("DocumentText", decode::fixture(&[0x3042])),
                Item::stream("DocumentViewStyles", view),
            ]))
            .unwrap()
            .flow
            .unwrap()
        };

        let calc_pitch = (29700 - 2100 - 2000) / 43 * 360; // 595 * 360
        // Direct parser & pitch arithmetic assertions (P1-1 & P1-2).
        assert_eq!(parse_line_gap(&[0xc3, 0x01, 0x01, 0x09, 0x01, 0x00, 0x57]), Some(LineGap::Mm100(265)));
        assert_eq!(parse_line_gap(&[0xc3, 0x00, 0x01, 0x7c, 0x01, 0x00, 0x50]), Some(LineGap::Permille(380)));
        assert_eq!(parse_line_gap(&[0x42, 0x01, 0x5d, 0x01]), Some(LineGap::Permille(349)));
        assert_eq!(parse_line_gap(&[0xc2, 0x02, 0xa8, 0x01, 0x00, 0x4a]), Some(LineGap::Permille(680)));
        assert_eq!(parse_line_gap(&[0xc3, 0x00, 0x01, 0xf4, 0x00, 0x00, 0x50]), None);
        assert_eq!(parse_line_gap(&[0xc3, 0x02, 0x01, 0xf4, 0x01, 0x00, 0x50]), None);
        assert_eq!(line_gap_pitch(Some(423), Some(LineGap::Permille(500))), Some(634 * 360));
        assert_eq!(line_gap_pitch(Some(423), Some(LineGap::Permille(380))), Some(583 * 360));
        assert_eq!(line_gap_pitch(Some(370), Some(LineGap::Permille(600))), Some(592 * 360));
        // b0=0, b1=500, b6=1, sz=423 -> 423 + floor(423 * 500 / 1000) = 634 (NOT rounded 635; copy p02).
        let f_floor = make_doc(423, &[0xc3, 0x00, 0x01, 0xf4, 0x01, 0x00, 0x50]);
        assert_eq!(f_floor.page.line_pitch, Some(634 * 360));
        // b0=0, b1=380, b6=1, sz=423 -> 423 + floor(423 * 380 / 1000) = 583 (copy p01).
        let f_380 = make_doc(423, &[0xc3, 0x00, 0x01, 0x7c, 0x01, 0x00, 0x50]);
        assert_eq!(f_380.page.line_pitch, Some(583 * 360));
        // b0=0, b1=600, b6=1, sz=370 -> 370 + floor(370 * 600 / 1000) = 592 (copy p04).
        let f_600 = make_doc(370, &[0xc3, 0x00, 0x02, 0x58, 0x01, 0x00, 0x57]);
        assert_eq!(f_600.page.line_pitch, Some(592 * 360));
        // b0 absent (mask=0x42), b1=349, b6=1, sz=423 -> 423 + floor(423 * 349 / 1000) = 570.
        let f_no_b0 = make_doc(423, &[0x42, 0x01, 0x5d, 0x01]);
        assert_eq!(f_no_b0.page.line_pitch, Some(570 * 360));
        // b6=0 or unknown b0=2 -> equal division fallback.
        let f_b6_0 = make_doc(423, &[0xc3, 0x00, 0x01, 0xf4, 0x00, 0x00, 0x50]);
        assert_eq!(f_b6_0.page.line_pitch, Some(calc_pitch));
        let f_b0_2 = make_doc(423, &[0xc3, 0x02, 0x01, 0xf4, 0x01, 0x00, 0x50]);
        assert_eq!(f_b0_2.page.line_pitch, Some(calc_pitch));

        // Real corpus: h20jinken_cyousa (DVS mask=0x42 b1=349 -> 570*360, overridden by PLS#3 b0=0 b1=380 -> 583*360)
        // and 001188742 (DVS mask=0xc2 b1=680 overridden by PLS#1 b6=0 -> unchanged equal division).
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let load_bytes = |fname: &str| {
                std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname)
            };
            let h20_bytes = load_bytes("pref_ishikawa_lg_jp_h20jinken_cyousa.jtd");
            let h20_dvs = ibis_ooxml::cfb::stream_path(&h20_bytes, "DocumentViewStyles").unwrap();
            assert_eq!(view_line_gap(&h20_dvs), Some(LineGap::Permille(349)));
            assert_eq!(
                line_gap_pitch(view_default_size_mm100(&h20_dvs), view_line_gap(&h20_dvs)),
                Some(570 * 360)
            );
            let h20 = read(&h20_bytes).unwrap().flow.unwrap();
            assert_eq!(h20.page.line_pitch, Some(583 * 360));

            let h742_bytes = load_bytes("houmukyoku_moj_go_jp_001188742.jtd");
            let h742_dvs = ibis_ooxml::cfb::stream_path(&h742_bytes, "DocumentViewStyles").unwrap();
            assert_eq!(view_line_gap(&h742_dvs), Some(LineGap::Permille(680)));
            let h742_dvs_pitch = line_gap_pitch(view_default_size_mm100(&h742_dvs), view_line_gap(&h742_dvs));
            let h742 = read(&h742_bytes).unwrap().flow.unwrap();
            assert_eq!(h742.page.line_pitch, Some(585 * 360));
            assert_ne!(h742.page.line_pitch, h742_dvs_pitch);
        }
    }

    /// K0290-pagebreak-blank-line.md B1 (R1・R2): `Control(12)` (`0x0c`) followed immediately by `Control(10)` (`0x0a`)
    /// preserves the blank line at the top of the new page (copies `p05..p07`: `jiko`, `seizo1reiyo5`).
    #[test]
    fn k0290_b1_page_break_blank_line() {
        let is_break = |b: &Block| matches!(b, Block::Paragraph(p) if p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::PageBreak)));
        let is_empty_para = |b: &Block| matches!(b, Block::Paragraph(p) if p.runs.is_empty());
        let para_text = |b: &Block| match b { Block::Paragraph(p) => p.text(), _ => String::new() };

        // 1. `甲\n` + `0x0c` + `0x0a` + `乙`: 1 blank paragraph after the PageBreak paragraph.
        let b1 = body_of(&sheet_container(Some(&[0x7532, 10, 12, 10, 0x4e59]), &[]));
        assert_eq!(b1.len(), 4, "expected [甲, PageBreak, empty, 乙], got {} blocks", b1.len());
        assert_eq!(para_text(&b1[0]), "甲");
        assert!(is_break(&b1[1]));
        assert!(is_empty_para(&b1[2]));
        assert_eq!(para_text(&b1[3]), "乙");

        // 2. `甲\n` + `0x0c` + `0x0a` + `0x0a` + `乙`: 2 blank paragraphs after the PageBreak paragraph.
        let b2 = body_of(&sheet_container(Some(&[0x7532, 10, 12, 10, 10, 0x4e59]), &[]));
        assert_eq!(b2.len(), 5, "expected [甲, PageBreak, empty, empty, 乙], got {} blocks", b2.len());
        assert!(is_break(&b2[1]));
        assert!(is_empty_para(&b2[2]));
        assert!(is_empty_para(&b2[3]));
        assert_eq!(para_text(&b2[4]), "乙");

        // 3. `甲\n` + `0x0c` + `乙` (not followed by 0x0a): PageBreak closes its paragraph with no blank paragraph before `乙`.
        let b3 = body_of(&sheet_container(Some(&[0x7532, 10, 12, 0x4e59]), &[]));
        assert_eq!(b3.len(), 3, "expected [甲, PageBreak, 乙], got {} blocks", b3.len());
        assert_eq!(para_text(&b3[0]), "甲");
        assert!(is_break(&b3[1]));
        assert!(!is_empty_para(&b3[2]));
        assert_eq!(para_text(&b3[2]), "乙");

        // 4. Trailing `0x0c` + `0x0a` (`makes_page == false`): neither page break nor blank line.
        let b4 = body_of(&sheet_container(Some(&[0x7532, 10, 12, 10]), &[]));
        assert_eq!(b4.len(), 1);
        assert_eq!(para_text(&b4[0]), "甲");
        assert!(!is_break(&b4[0]));

        // 5. Real corpus: `jiko.jtd` (1 `0x0c+0x0a`) and `seizo1reiyo5.jtd` (5 `0x0c+0x0a`).
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let break_followed_by_empty = |fname: &str| {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                let flow = read(&bytes).unwrap().flow.unwrap();
                flow.body.windows(2).filter(|w| is_break(&w[0]) && is_empty_para(&w[1])).count()
            };
            assert!(break_followed_by_empty("wwwcms_pref_fukushima_jp_jiko.jtd") >= 1);
            assert!(break_followed_by_empty("wwwcms_pref_fukushima_jp_seizo1reiyo5.jtd") >= 5);
        }
    }

    /// K0290-trailing-whitespace-page.md W1 (R1・R2): trailing paragraphs containing spaces (`0x20`, `U+3000`)
    /// or tabs (`0x09`) are preserved as data (Ichitaro 2026 copies `w02..w04`), while pure empty lines are trimmed (`w01b`).
    #[test]
    fn k0290_w1_trailing_whitespace_page() {
        // 1. Trailing half-width space, full-width space, and tab paragraphs are preserved.
        let b_hs = body_of(&sheet_container(Some(&[0x7532, 10, 0x0020]), &[]));
        assert_eq!(b_hs.len(), 2, "half-width space paragraph must be kept");
        assert_eq!(last_text(&b_hs), " ");

        let b_zs = body_of(&sheet_container(Some(&[0x7532, 10, 0x3000]), &[]));
        assert_eq!(b_zs.len(), 2, "full-width space paragraph must be kept");
        assert_eq!(last_text(&b_zs), "\u{3000}");

        let b_tab = body_of(&sheet_container(Some(&[0x7532, 10, 0x0009]), &[]));
        assert_eq!(b_tab.len(), 2, "tab paragraph must be kept");
        assert!(matches!(b_tab.last(), Some(Block::Paragraph(p)) if p.runs.iter().any(|r| matches!(r.kind, FlowRunKind::Tab))));

        // 2. Pure trailing line feeds (no whitespace chars) are still trimmed (`w01b`).
        let b_lf = body_of(&sheet_container(Some(&[0x7532, 10, 10, 10, 10, 10]), &[]));
        assert_eq!(b_lf.len(), 1);
        assert_eq!(last_text(&b_lf), "甲");

        // 3. Table followed by pure empty paragraphs keeps exactly 1 trailing empty paragraph.
        let mut t_body = vec![
            Block::Table(ibis_doc_model::FlowTable::default()),
            paragraph_of(Vec::new()),
            paragraph_of(Vec::new()),
        ];
        trim_trailing_blank(&mut t_body);
        assert_eq!(t_body.len(), 2);

        // 4. Real corpus: `onlinetyuuijiko.jtd` (trailing 14x U+3000) and `isetu.jtd` (trailing 32x space/U+3000).
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let load_body = |fname: &str| {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                read(&bytes).unwrap().flow.unwrap().body.clone()
            };
            let online = load_body("city_akita_lg_jp_onlinetyuuijiko.jtd");
            assert_eq!(last_text(&online), "\u{3000}".repeat(14));
            let isetu = load_body("wwwcms_pref_fukushima_jp_isetu.jtd");
            assert_eq!(last_text(&isetu).chars().count(), 32);
            assert!(last_text(&isetu).chars().all(|c| c == ' ' || c == '\u{3000}'));
        }
    }

    /// K0290-char-gap-mode.md K1 (R1・R2): when line/char-gap mode (`0x100b b6 == 1`, not
    /// overridden back to equal division by `0x400a` or `style.columns`) is active and `0x1006`
    /// has the 8-byte absolute char-gap tail `03 01 <val: i16> 00 00`, `page.char_space` is set
    /// to `val * 2 * HUNDREDTH_MM` (`val * 720 EMU`; copies `c07`, `s06`, `s07`, `g01` vs `g04`, `g11..g14`).
    #[test]
    fn k0290_k1_char_gap_mode() {
        let make_doc = |rec_1006: &[u8], rec_100b: &[u8]| {
            let mut paper = vec![0x06u8];
            paper.extend_from_slice(&21_000u32.to_be_bytes());
            paper.extend_from_slice(&29_700u32.to_be_bytes());
            let mut margins = vec![0x00u8, 0xf8];
            for m in [3000u16, 3000, 3000, 3000] {
                margins.extend_from_slice(&m.to_be_bytes());
            }
            let view = view_stream(&[
                (0x1001, &paper),
                (0x1002, &margins),
                (0x1006, rec_1006),
                (0x100b, rec_100b),
                (0x100d, &[0x02, 0x00, 40]),
            ]);
            read(&ibis_ooxml::cfb::write(&[
                ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&[0x3042])),
                ibis_ooxml::cfb::Item::stream("DocumentViewStyles", view),
            ]))
            .unwrap()
            .flow
            .unwrap()
        };

        // 0. Direct parser unit assertions (`parse_char_gap_abs`, R1).
        let rec_1006_v20: [u8; 21] = [
            0x1f, 0x00, 0x00, 0x01, 0x72, 0x00, 0x0c, 0x00, 0x0c, 0x00, 0x00, 0xff, 0xfd, 0x01, 0x00, 0x03, 0x01, 0x00, 0x14, 0x00, 0x00,
        ];
        assert_eq!(parse_char_gap_abs(&rec_1006_v20), Some(20));
        let mut rec_1006_v0 = rec_1006_v20;
        rec_1006_v0[18] = 0x00;
        assert_eq!(parse_char_gap_abs(&rec_1006_v0), Some(0));
        // Signed negative within range (-10 = 0xfff6) and out-of-range (2001 = 0x07d1).
        let mut rec_1006_neg = rec_1006_v20;
        rec_1006_neg[17..19].copy_from_slice(&(-10i16).to_be_bytes());
        assert_eq!(parse_char_gap_abs(&rec_1006_neg), Some(-10));
        let mut rec_1006_oob = rec_1006_v20;
        rec_1006_oob[17..19].copy_from_slice(&2001i16.to_be_bytes());
        assert_eq!(parse_char_gap_abs(&rec_1006_oob), None);
        // Relative (`03 00 02`), truncated, and mask 0x1e (no bit 0, `sin-torisage` shape).
        let rec_1006_rel: [u8; 20] = [
            0x1f, 0x00, 0x00, 0x01, 0x72, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0xff, 0xfd, 0x03, 0x00, 0x02, 0x00, 0x0d, 0x00, 0x00,
        ];
        assert_eq!(parse_char_gap_abs(&rec_1006_rel), None);
        assert_eq!(parse_char_gap_abs(&rec_1006_v20[..19]), None);
        let rec_1006_1e: [u8; 17] = [
            0x1e, 0x00, 0x00, 0x00, 0x00, 0xff, 0xfe, 0xff, 0xfe, 0x03, 0x00, 0x03, 0x01, 0x00, 0x06, 0x00, 0x00,
        ];
        assert_eq!(parse_char_gap_abs(&rec_1006_1e), Some(6));

        // `0x1006`: val = 100 (0x0064).
        let mut rec_1006_v100 = rec_1006_v20;
        rec_1006_v100[17] = 0x00;
        rec_1006_v100[18] = 0x64;
        // `0x100b`: b0=1, b1=220, b6=1, columns=76 (alps_101).
        let rec_100b_b6_1 = [0xc3, 0x01, 0x00, 0xdc, 0x01, 0x00, 0x4c];
        // `0x100b`: b0=1, b1=220, b6=0, columns=76.
        let rec_100b_b6_0 = [0xc3, 0x01, 0x00, 0xdc, 0x00, 0x00, 0x4c];
        // `0x100b`: b6 absent, columns=76.
        let rec_100b_no_b6 = [0x83, 0x01, 0x00, 0xdc, 0x00, 0x4c];

        // 1. b6 == 1 + val=20 -> char_space = 20 * 720 EMU, LinesAndChars.
        let flow_on = make_doc(&rec_1006_v20, &rec_100b_b6_1);
        assert_eq!(flow_on.page.char_space, Some(20 * 720));
        assert_eq!(flow_on.page.doc_grid_type, ibis_doc_model::DocGridType::LinesAndChars);

        // 2. b6 == 0 or b6 absent + val=100 -> ignored, equal division from columns=76.
        let flow_b6_0 = make_doc(&rec_1006_v100, &rec_100b_b6_0);
        let axis_w = flow_b6_0.page.size.width - flow_b6_0.page.left - flow_b6_0.page.right;
        let expected_eq = axis_w * 2 / 76 - i64::from(hundredth_mm_to_size(370).unwrap()) * 127;
        assert_eq!(flow_b6_0.page.char_space, Some(expected_eq));
        assert_eq!(make_doc(&rec_1006_v100, &rec_100b_no_b6).page.char_space, Some(expected_eq));

        // 3. Real corpus verification.
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let load_cs = |fname: &str| {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                read(&bytes).unwrap().flow.unwrap().page.char_space
            };
            assert_eq!(load_cs("alps_or_jp_101.jtd"), Some(20 * 720));
            assert_eq!(load_cs("pref_fukushima_lg_jp_509575.jtd"), Some(0));
            assert_eq!(load_cs("city_akita_lg_jp_shiteiishi_shinseisyo.jtd"), Some(0));
            assert_eq!(load_cs("pref_fukushima_lg_jp_458040.jtd"), Some(2 * 720));
            // `okhotsk 変更届` has b6 absent (equal division, NOT 13 * 720 = 9360).
            assert_ne!(load_cs("okhotsk_pref_hokkaido_lg_jp_変更届.jtd"), Some(13 * 720));
        }
    }

    /// K0290-table-rule-colors.md R15-T1 (R1・R2): `0x8f` table rule color properties
    /// (`ID 15/16/17/20`, `0x00BBGGRR`; `0xffffffff` is default black on `15..=17` and white on `20`)
    /// restore per-edge `FlowBorder.color` on cell borders and `row.lines` (copies `b01..b04`).
    #[test]
    fn k0290_r15_t1_table_rule_colors() {
        let make_decoded = |props: &[(u8, &[u8])]| {
            let mut map = std::collections::BTreeMap::new();
            for &(k, v) in props {
                map.insert(k, v.to_vec());
            }
            DecodedText {
                block_size: 256,
                units: vec![0x3042],
                pieces: Vec::new(),
                styles: vec![decode::StyleSpan {
                    units: 0..1,
                    properties: std::sync::Arc::new(map),
                }],
                records: Vec::new(),
                diagnostics: Vec::new(),
                undecoded_styles: Vec::new(),
                piece_list_trailer: None,
            }
        };

        // 1. Direct `rule_colors` decoding (COLORREF 0x00BBGGRR on IDs 15, 16, 17, 20).
        let red = Rgb::from_rgb(0xff, 0x00, 0x00);
        let green = Rgb::from_rgb(0x00, 0xff, 0x00);
        let blue = Rgb::from_rgb(0x00, 0x00, 0xff);
        let cyan = Rgb::from_rgb(0x00, 0xff, 0xff);
        let colored = make_decoded(&[
            (15, &0x0000_00ffu32.to_be_bytes()),
            (16, &0x0000_ff00u32.to_be_bytes()),
            (17, &0x00ff_0000u32.to_be_bytes()),
            (20, &0x00ff_ff00u32.to_be_bytes()),
        ]);
        assert_eq!(rule_colors(&colored, 0), [red, green, blue, cyan]);

        // 2. Asymmetry of `0xffffffff`: unset black on 15/16/17, explicit white on 20; bad/absent -> black.
        let ffs = make_decoded(&[
            (15, &0xffff_ffffu32.to_be_bytes()),
            (16, &0xffff_ffffu32.to_be_bytes()),
            (17, &0xffff_ffffu32.to_be_bytes()),
            (20, &0xffff_ffffu32.to_be_bytes()),
        ]);
        assert_eq!(rule_colors(&ffs, 0), [Rgb::BLACK, Rgb::BLACK, Rgb::BLACK, Rgb::WHITE]);
        let bad = make_decoded(&[(15, &[0x01, 0x02]), (20, &[0xff])]);
        assert_eq!(rule_colors(&bad, 0), [Rgb::BLACK; 4]);
        assert_eq!(rule_colors(&bad, 99), [Rgb::BLACK; 4]);

        // 3. Synthetic `RuleLayout`: split vertical edge with top=blue, bottom=green (b02) and
        // mid-cell bottom color change (red -> cyan) fall back to per-segment `row.lines`.
        let line = FlowBorder {
            width: 7_620,
            color: Rgb::BLACK,
            style: BorderStyle::Single,
            space: 0,
            art: None,
            auto: false,
            theme: None,
        };
        let layout = RuleLayout {
            points: vec![
                RulePoint {
                    position: 10,
                    flags: 0x33,
                    partial: 0,
                    link: 0x08,
                    types: [1; 4],
                    linked_types: [1; 4],
                    colors: [blue, green, Rgb::BLACK, Rgb::BLACK],
                    linked_colors: [Rgb::BLACK, Rgb::BLACK, Rgb::BLACK, red],
                },
                RulePoint {
                    position: 30,
                    flags: 0x10,
                    partial: 0,
                    link: 0x08,
                    types: [1; 4],
                    linked_types: [1; 4],
                    colors: [Rgb::BLACK; 4],
                    linked_colors: [Rgb::BLACK, Rgb::BLACK, Rgb::BLACK, cyan],
                },
                RulePoint {
                    position: 50,
                    flags: 0x33,
                    partial: 0,
                    link: 0,
                    types: [1; 4],
                    linked_types: [1; 4],
                    colors: [red, red, Rgb::BLACK, Rgb::BLACK],
                    linked_colors: [Rgb::BLACK; 4],
                },
            ],
        };
        let borders = rule_cell_borders(&layout, 10, 50, [false; 2], line);
        assert_eq!(borders[3], Some(None), "split-color left vertical must not collapse into cell border");
        assert_eq!(borders[1], Some(Some(FlowBorder { color: red, ..line })), "uniform red right vertical stays cell border");
        assert_eq!(borders[2], Some(None), "mid-cell bottom color change must not collapse into cell border");
        let grid = [0, 10, 30, 50, 100];
        let cells = vec![(10, 50, 1, 3, None, Vec::new())];
        let row_lines = rule_row_lines(&layout, 100, line, &cells, &grid);
        assert!(row_lines.iter().any(|l| l.x1 == 1000 && l.y1 == 0 && l.y2 == 5_000 && l.border.color == blue));
        assert!(row_lines.iter().any(|l| l.x1 == 1000 && l.y1 == 5_000 && l.y2 == 10_000 && l.border.color == green));
        assert!(row_lines.iter().any(|l| l.x1 == 1000 && l.x2 == 3000 && l.y1 == 10_000 && l.border.color == red));
        assert!(row_lines.iter().any(|l| l.x1 == 3000 && l.x2 == 5000 && l.y1 == 10_000 && l.border.color == cyan));

        // 4. Real corpus verification.
        let collect_table_colors = |flow: &ibis_doc_model::FlowDocument| -> Vec<Rgb> {
            let mut out = Vec::new();
            for block in &flow.body {
                if let Block::Table(table) = block {
                    for row in &table.rows {
                        for l in &row.lines {
                            if !out.contains(&l.border.color) {
                                out.push(l.border.color);
                            }
                        }
                        for cell in &row.cells {
                            for b in cell.borders.iter().flatten() {
                                if !out.contains(&b.color) {
                                    out.push(b.color);
                                }
                            }
                        }
                    }
                }
            }
            out
        };
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let load = |fname: &str| {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                collect_table_colors(&read(&bytes).unwrap().flow.unwrap())
            };
            let rirekisyo = load("city_akita_lg_jp_shiteiisi_rirekisyo.jtd");
            assert!(rirekisyo.contains(&Rgb::from_rgb(0xc0, 0xc0, 0xc0)), "rirekisyo gray #c0c0c0: {rirekisyo:?}");
            assert!(rirekisyo.contains(&Rgb::BLACK), "rirekisyo outer black: {rirekisyo:?}");
            let mext002 = load("mext_go_jp_1242588_002.jtd");
            assert!(mext002.contains(&Rgb::from_rgb(0x88, 0x88, 0x88)), "1242588_002 #888888: {mext002:?}");
            assert!(mext002.contains(&Rgb::from_rgb(0xaa, 0xaa, 0xaa)), "1242588_002 #aaaaaa: {mext002:?}");
            let moj748 = load("houmukyoku_moj_go_jp_001188748.jtd");
            assert!(moj748.contains(&Rgb::from_rgb(0x00, 0xff, 0xff)), "001188748 cyan #00ffff: {moj748:?}");
        }
    }

    /// K0290-punct-pair-kerning.md R16-T1 (R1): `DocumentViewStyles 0x1007` third mask bit 1
    /// (`m3[1] != Some(3)`, default true) enables Ichitaro's consecutive punctuation pair kerning
    /// via `defaults_run.kern = Some(2)` and run `style.kern = Some(2)` (copies `k01..k06`).
    #[test]
    fn k0290_r16_t1_punct_pair_kerning() {
        let kerns = |record: &[u8]| punct_kern_mode(&view_stream(&[(0x1007, record)])).is_some();
        // k01 (m3[1] absent), k03 (m3[1]=1), k04 (no oikomi, m3[1] absent) -> ON
        assert!(kerns(&[0x84, 0x07, 0x00, 0x00, 0x84, 0x0a, 0x07, 0x05, 0x01, 0x01, 0x00]));
        assert!(kerns(&[0x84, 0x07, 0x00, 0x00, 0x80, 0x07, 0x06, 0x01, 0x01, 0x08, 0x00]));
        assert!(kerns(&[0x84, 0x07, 0x00, 0x00, 0x04, 0x0a, 0x05, 0x01, 0x01, 0x00]));
        // k02 (m3[1]=3, m3[4,5,6]=2) and k05 (m3[1]=3, m3[4,5,6]=0) -> OFF
        assert!(!kerns(&[0x84, 0x04, 0x00, 0x00, 0xe7, 0x00, 0x0a, 0x08, 0x02, 0x02, 0x07, 0x76, 0x03, 0x01, 0x02, 0x02, 0x02, 0x00]));
        assert!(!kerns(&[0x84, 0x04, 0x00, 0x00, 0xe7, 0x00, 0x0a, 0x08, 0x02, 0x02, 0x07, 0x76, 0x03, 0x01, 0x00, 0x00, 0x00, 0x00]));
        // Absent 0x1007 or unknown mask -> default true
        assert!(punct_kern_mode(&view_stream(&[(0x1011, &[0, 0, 0x10])])).is_some());
        assert!(kerns(&[0xff, 0x00]));

        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let load_kerns = |fname: &str| {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                let flow = read(&bytes).unwrap().flow.unwrap();
                let first_run_kern = flow.body.iter().find_map(|b| match b {
                    Block::Paragraph(p) => p.runs.first().map(|r| r.style.kern),
                    _ => None,
                });
                (flow.styles.defaults_run.kern, first_run_kern)
            };
            assert_eq!(load_kerns("wwwcms_pref_fukushima_jp_keibinahenkou2402.jtd"), (Some(2), Some(Some(2))));
            assert_eq!(load_kerns("wwwcms_pref_fukushima_jp_hanmani.jtd"), (None, Some(None)));
        }
    }

    /// K0290-halfwidth-brackets.md R18-T1 (R1): `DocumentViewStyles 0x1007` third mask bit 1
    /// (`m3[1] == Some(1)`) maps to `kern = Some(1)` (括弧類を半角にする), `m3[1] == Some(3)` to `None`,
    /// and absent/other/unknown to `Some(2)` (copies `k03`, `o07`).
    #[test]
    fn k0290_r18_t1_halfwidth_brackets() {
        let read_kern = |records: &[(u16, &[u8])]| {
            let units: Vec<u16> = "様式〔願〕".encode_utf16().collect();
            let input = ibis_ooxml::cfb::write(&[
                ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units)),
                ibis_ooxml::cfb::Item::stream("DocumentViewStyles", view_stream(records)),
            ]);
            let flow = read(&input).unwrap().flow.unwrap();
            let first_run = flow.body.iter().find_map(|b| match b {
                Block::Paragraph(p) => p.runs.first().map(|r| r.style.kern),
                _ => None,
            });
            (flow.styles.defaults_run.kern, first_run)
        };
        // k03 / alps_203 (m3[1] = 1) -> Some(1)
        assert_eq!(read_kern(&[(0x1007, &[0x84, 0x07, 0x00, 0x00, 0x80, 0x07, 0x06, 0x01, 0x01, 0x08, 0x00])]), (Some(1), Some(Some(1))));
        // k01 (m3[1] absent) -> Some(2)
        assert_eq!(read_kern(&[(0x1007, &[0x84, 0x07, 0x00, 0x00, 0x84, 0x0a, 0x07, 0x05, 0x01, 0x01, 0x00])]), (Some(2), Some(Some(2))));
        // k02 / k05 (m3[1] = 3) -> None
        assert_eq!(read_kern(&[(0x1007, &[0x84, 0x04, 0x00, 0x00, 0xe7, 0x00, 0x0a, 0x08, 0x02, 0x02, 0x07, 0x76, 0x03, 0x01, 0x02, 0x02, 0x02, 0x00])]), (None, Some(None)));
        assert_eq!(read_kern(&[(0x1007, &[0x84, 0x04, 0x00, 0x00, 0xe7, 0x00, 0x0a, 0x08, 0x02, 0x02, 0x07, 0x76, 0x03, 0x01, 0x00, 0x00, 0x00, 0x00])]), (None, Some(None)));
        // Absent 0x1007 / unknown mask -> Some(2)
        assert_eq!(read_kern(&[(0x1011, &[0, 0, 0x10])]), (Some(2), Some(Some(2))));
        assert_eq!(read_kern(&[(0x1007, &[0xff, 0x00])]), (Some(2), Some(Some(2))));

        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let load_kern = |fname: &str| {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                let flow = read(&bytes).unwrap().flow.unwrap();
                flow.styles.defaults_run.kern
            };
            assert_eq!(load_kern("alps_or_jp_203.jtd"), Some(1));
            assert_eq!(load_kern("wwwcms_pref_fukushima_jp_keibinahenkou2402.jtd"), Some(2));
            assert_eq!(load_kern("wwwcms_pref_fukushima_jp_hanmani.jtd"), None);
        }
    }

    /// K0290-footer-page-number.md R20-T1 (R1): `0x3106` ON/OFF/distance (with `PageLayoutStyle` override),
    /// `Header` `"TextV.01"` slot-1 template (`"- ? -"` / `"P.?  "`), `0x3104` size (`380`/`500`/`0x40` inherit),
    /// `0x1006` 3rd font slot, `0x1002` start_page (`1`/`26`/`0`/`-1` safe skip), and multi-section propagation.
    #[test]
    fn k0290_r20_t1_footer_page_number() {
        let make_header = |tmpl: &str| {
            let mut out = b"SsmgV.01\x00\x00\x00\x01\x00\x00\x01\x00\x00\x00\x00\x02TextV.01".to_vec();
            let units: Vec<u16> = tmpl.encode_utf16().collect();
            out.extend_from_slice(&(units.len() as u32).to_be_bytes());
            for u in units {
                out.extend_from_slice(&u.to_be_bytes());
            }
            out
        };
        let make_1002 = |start: Option<i32>| {
            // mask1=0x00, mask2=0xf8 (top=20mm, bottom=25.9mm, left=20.7mm, right=20.7mm, extra=0)
            let mut v = vec![0x00, 0xf8, 0x07, 0xd0, 0x0a, 0x1e, 0x08, 0x16, 0x08, 0x16, 0x00, 0x00];
            match start {
                None => v.push(0x40),
                Some(n) => {
                    v.push(0x41);
                    v.extend_from_slice(&n.to_be_bytes());
                }
            }
            for _ in 0..10 {
                v.extend_from_slice(&700u16.to_be_bytes());
            }
            v.push(0x00);
            v
        };
        let make_pls = |style_records: &[&[(u16, &[u8])]]| {
            let mut data = b"SsmgV.01".to_vec();
            data.resize(0x114, 0);
            for (idx, recs) in style_records.iter().enumerate() {
                if idx > 0 {
                    let next = (data.len() + 0xff - 0x14) / 0x100 * 0x100 + 0x14;
                    data.resize(next, 0);
                }
                let mut payload = vec![0, 1, 0, 0]; // 1 UTF-16 NUL name unit
                for &(tag, val) in *recs {
                    payload.extend_from_slice(&tag.to_be_bytes());
                    payload.extend_from_slice(&(val.len() as u16).to_be_bytes());
                    payload.extend_from_slice(val);
                }
                payload.extend_from_slice(&0xffffu16.to_be_bytes());
                data.extend_from_slice(&[0x44, 0x44]);
                data.extend_from_slice(&(payload.len() as u16).to_be_bytes());
                data.extend_from_slice(&payload);
            }
            data
        };
        let build = |units: &[u16], dvs: &[(u16, &[u8])], hdr: Option<&str>, pls: Option<Vec<u8>>| {
            let mut items = vec![
                ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(units)),
                ibis_ooxml::cfb::Item::stream("DocumentViewStyles", view_stream(dvs)),
            ];
            if let Some(t) = hdr {
                items.push(ibis_ooxml::cfb::Item::stream("Header", make_header(t)));
            }
            if let Some(p) = pls {
                items.push(ibis_ooxml::cfb::Item::stream("PageLayoutStyle", p));
            }
            read(&ibis_ooxml::cfb::write(&items)).unwrap().flow.unwrap()
        };
        let footer_summary = |blocks: &[Block]| -> Option<(ibis_doc_model::FlowAlign, Vec<String>, u32)> {
            let Block::Paragraph(p) = blocks.first()? else { return None };
            let mut parts = Vec::new();
            let mut sz = p.mark.size;
            for r in &p.runs {
                sz = r.style.size;
                match &r.kind {
                    FlowRunKind::Text(t) => parts.push(t.clone()),
                    FlowRunKind::PageNumber => parts.push("{PAGE}".to_string()),
                    _ => {}
                }
            }
            Some((p.align, parts, sz))
        };

        let body_u: Vec<u16> = "本文".encode_utf16().collect();
        let m_def = make_1002(None);
        let m_26 = make_1002(Some(26));
        let m_0 = make_1002(Some(0));
        let m_neg1 = make_1002(Some(-1));
        let r3106_on_10mm = [0x03, 0x00, 0x09, 0x01, 0x03, 0xe8];
        let r3106_off = [0x03, 0x00, 0x08, 0x00, 0x00];
        let r3104_380 = [0x00, 0x00, 0x41, 0x00, 0x00, 0x01, 0x7c, 0x80, 0x00];
        let r3104_500 = [0x00, 0x00, 0x41, 0x00, 0x00, 0x01, 0xf4, 0x80, 0x00];
        let r3104_inherit = [0x00, 0x00, 0x40, 0x80, 0x00];

        // 1. ON + dist=10mm + "- ? -" + size=380 (10.77pt -> 1077) + start_page=1
        let f_on = build(&body_u, &[(0x1002, &m_def), (0x3104, &r3104_380), (0x3106, &r3106_on_10mm)], Some("- ? -"), None);
        assert_eq!(f_on.page.footer, 1000 * 360);
        assert!(f_on.page.bottom_exact);
        assert_eq!(f_on.page.first_page, 1);
        assert!(!f_on.title_page);
        let (align, parts, sz) = footer_summary(&f_on.footer).expect("footer paragraph");
        assert_eq!(align, ibis_doc_model::FlowAlign::Center);
        assert_eq!(parts, vec!["- ", "{PAGE}", " -"]);
        assert_eq!(sz, hundredth_mm_to_size(380).unwrap());
        let (_, resolved_parts) = ibis_doc_model::flow_command::all_section_setups_and_parts(&f_on);
        assert!(!resolved_parts[0][ibis_doc_model::PartKind::Footer.index()].is_empty(), "footer must not be masked by doc.linked");

        // 2. OFF (`0x3106` bit 0 = 0) -> no footer
        let f_off = build(&body_u, &[(0x1002, &m_def), (0x3106, &r3106_off)], Some("- ? -"), None);
        assert!(f_off.footer.is_empty());

        // 3. Explicit size=500 (f07) and "P.?  " template (f08)
        let f_p = build(&body_u, &[(0x1002, &m_26), (0x3104, &r3104_500), (0x3106, &r3106_on_10mm)], Some("P.?  "), None);
        assert_eq!(f_p.page.first_page, 26);
        let (_, parts_p, sz_p) = footer_summary(&f_p.footer).expect("P.? footer");
        assert_eq!(parts_p, vec!["P.", "{PAGE}", "  "]);
        assert_eq!(sz_p, hundredth_mm_to_size(500).unwrap());

        // 4. Inherited size (`0x3104 0x40`) inherits document default size (1000 = 10.0pt when 0x1006 absent)
        let f_inh = build(&body_u, &[(0x1002, &m_def), (0x3104, &r3104_inherit), (0x3106, &r3106_on_10mm)], Some("- ? -"), None);
        assert_eq!(footer_summary(&f_inh.footer).unwrap().2, ICHITARO_DEFAULT_SIZE);

        // 5. start_page = 0 -> first_page = 0, title_page = true, footer_first empty (f04)
        let f_0 = build(&body_u, &[(0x1002, &m_0), (0x3106, &r3106_on_10mm)], Some("- ? -"), None);
        assert_eq!(f_0.page.first_page, 0);
        assert!(f_0.title_page);
        assert!(f_0.footer_first.is_empty());
        assert!(!f_0.footer.is_empty());

        // 6. start_page = -1 -> Option A safe skip (no footer)
        let f_neg = build(&body_u, &[(0x1002, &m_neg1), (0x3106, &r3106_on_10mm)], Some("- ? -"), None);
        assert!(f_neg.footer.is_empty());

        // 7. PageLayoutStyle #1 overrides 0x3106 OFF (iburimoderu pattern)
        let style_rec = |n: u16| vec![0x1c, 0x20, 12, 0, 16, n, 0, 1, 12, 0, 0x20, 0x1f];
        let u_pls1 = [style_rec(1), body_u.clone()].concat();
        let pls_off = make_pls(&[&[(0x3106, &r3106_off)]]);
        let f_pls_off = build(&u_pls1, &[(0x1002, &m_def), (0x3106, &r3106_on_10mm)], Some("- ? -"), Some(pls_off));
        assert!(f_pls_off.footer.is_empty());

        // 8. Multi-section with start_page = 0: section 0 has title_page=true + footer,
        //    section 1 inherits footer + bottom_exact=true and has title_page=false.
        let u_2sec = [body_u.clone(), vec![10], style_rec(1), vec![10], body_u.clone()].concat();
        let pls_on = make_pls(&[&[(0x4008, &[0x03, 0x01, 0x00, 0x20])]]);
        let f_2sec = build(&u_2sec, &[(0x1002, &m_0), (0x3106, &r3106_on_10mm)], Some("- ? -"), Some(pls_on));
        let sec0 = f_2sec.body.iter().find_map(|b| match b {
            Block::Paragraph(p) => p.section.as_deref(),
            _ => None,
        }).expect("section 0 setup");
        assert!(sec0.title_page);
        assert_eq!(sec0.page.first_page, 0);
        assert!(sec0.page.bottom_exact);
        assert_eq!(sec0.page.footer, 1000 * 360);
        assert!(sec0.parts[ibis_doc_model::PartKind::Footer.index()].as_ref().is_some_and(|v| !v.is_empty()));
        assert!(!f_2sec.title_page, "subsequent section must NOT suppress its first page");
        assert!(f_2sec.page.bottom_exact);
        assert_eq!(f_2sec.page.footer, 1000 * 360);
        assert!(!f_2sec.footer.is_empty());

        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let load = |fname: &str| {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                read(&bytes).unwrap().flow.unwrap()
            };
            let furo = load("wwwcms_pref_fukushima_jp_furo.jtd");
            assert!(furo.page.bottom_exact);
            assert_eq!(furo.page.first_page, 1);
            assert!(!furo.title_page);
            assert!(footer_summary(&furo.footer).is_some_and(|(_, p, _)| p == vec!["- ", "{PAGE}", " -"]));

            let hanmani = load("wwwcms_pref_fukushima_jp_hanmani.jtd");
            assert_eq!(hanmani.page.first_page, 0);
            assert!(hanmani.title_page);
            assert!(hanmani.footer_first.is_empty());
            assert!(!hanmani.footer.is_empty());

            let iburi = load("dokyoi_pref_hokkaido_lg_jp_iburimoderu.jtd");
            assert!(iburi.footer.is_empty(), "iburimoderu PLS #2 disables footer");

            let s11758 = load("pref_saitama_lg_jp_11758.jtd");
            assert!(s11758.footer.is_empty(), "saitama 11758 start_page=-1 safe skip");

            let f458082 = load("pref_fukushima_lg_jp_458082.jtd");
            assert!(f458082.footer.is_empty(), "458082 front sheet disables footer");

            let moj415 = load("houmukyoku_moj_go_jp_001189415.jtdc");
            assert!(!moj415.footer.is_empty(), "compressed .jtdc footer enabled");
        }
    }

    /// K0290-paragraph-anchor-frame.md R21-T1 (R1/R2): standalone `ANCHOR_PARAGRAPH = 1` text frames
    /// are placed at `relative: ("margin", "paragraph")` with right-margin clamp (`a01`..`a03`),
    /// table-interstitial anchors attach to the next row's first cell without splitting the table,
    /// and unanchored frames remain unplaced (`l06`).
    #[test]
    fn k0290_r21_t1_paragraph_anchor_frame() {
        let anchor_rec = |n: u16| vec![0x001c, 0x0000, 0x000e, 0x0000, 0x0030, 0xffff, 0x0507, 0x0012, n, 0x0000, 0x000e, 0x0000, 0x0000, 0x001f];
        let para_frame = |num: u32, x: i16, y: i16, w: u16, h: u16| {
            let mut data = frame_stream(&[(num, 2, x, y, w, h)]);
            data[16 + 16..16 + 18].copy_from_slice(&1u16.to_be_bytes());
            data
        };
        let collect_shapes = |blocks: &[Block]| -> Vec<(String, String, i64, i64, i64, i64, bool, String)> {
            let mut out = Vec::new();
            fn walk(blocks: &[Block], out: &mut Vec<(String, String, i64, i64, i64, i64, bool, String)>) {
                for b in blocks {
                    match b {
                        Block::Paragraph(p) => {
                            for r in &p.runs {
                                if let FlowRunKind::Shape(s) = &r.kind
                                    && let Some(f) = &s.floating
                                {
                                    let txt = match &s.kind {
                                        ibis_doc_model::model::ShapeKind::Auto(a) => a
                                            .text
                                            .as_ref()
                                            .map(|t| t.paragraphs.iter().flat_map(|p| p.runs.iter().map(|r| r.text.as_str())).collect::<String>())
                                            .unwrap_or_default(),
                                        _ => String::new(),
                                    };
                                    out.push((f.relative_h.clone(), f.relative_v.clone(), f.offset_x, f.offset_y, s.frame.width, s.frame.height, f.layout_in_cell, txt));
                                }
                            }
                        }
                        Block::Table(t) => {
                            for row in &t.rows {
                                for cell in &row.cells {
                                    walk(&cell.blocks, out);
                                }
                            }
                        }
                    }
                }
            }
            walk(blocks, &mut out);
            out
        };

        // 1. Standalone paragraph-anchored frame (unclamped: x=8000, w=5000 in default A4 text width 15000 mm100)
        let mut body_u = anchor_rec(0);
        body_u.extend("本文".encode_utf16());
        let data_ok = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&body_u)),
            ibis_ooxml::cfb::Item::stream("Frame", para_frame(0, 8000, 300, 5000, 1500)),
            ibis_ooxml::cfb::Item::stream("LayoutBoxText", decode::fixture_streams(&[(0, &"枠内".encode_utf16().collect::<Vec<_>>())])),
        ]);
        assert_eq!(omitted_content(&data_ok).unwrap().unplaced_frames, 0);
        let flow_ok = read(&data_ok).unwrap().flow.unwrap();
        let shapes_ok = collect_shapes(&flow_ok.body);
        assert_eq!(shapes_ok.len(), 1, "expected 1 placed paragraph frame: {shapes_ok:?}");
        assert_eq!(shapes_ok[0].0, "margin");
        assert_eq!(shapes_ok[0].1, "paragraph");
        assert_eq!(shapes_ok[0].2, 8000 * 360);
        assert_eq!(shapes_ok[0].3, 300 * 360);
        assert!(!shapes_ok[0].6, "layout_in_cell must be false for margin-relative JTD frame");
        assert!(shapes_ok[0].7.contains("枠内"));

        // 2. Right-margin clamp (`a01`: x=12000 + w=5000 = 17000 > text_width=15000 -> clamped to 10000)
        let data_clamp = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&body_u)),
            ibis_ooxml::cfb::Item::stream("Frame", para_frame(0, 12000, 300, 5000, 1500)),
            ibis_ooxml::cfb::Item::stream("LayoutBoxText", decode::fixture_streams(&[(0, &"枠内".encode_utf16().collect::<Vec<_>>())])),
        ]);
        let flow_clamp = read(&data_clamp).unwrap().flow.unwrap();
        let text_w = text_axis_width(&flow_clamp.page);
        let shapes_clamp = collect_shapes(&flow_clamp.body);
        assert_eq!(shapes_clamp.len(), 1);
        assert_eq!(shapes_clamp[0].2, (text_w - 5000 * 360).max(0), "clamped x must fit right margin");

        // 3. Real corpus: alps_115, iburimoderu, h20jinken_cyousa
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let load = |fname: &str| {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                (omitted_content(&bytes).unwrap(), read(&bytes).unwrap().flow.unwrap())
            };
            let (om_115, fl_115) = load("alps_or_jp_115.jtd");
            assert_eq!(om_115.unplaced_frames, 0, "alps_115 frame #0 must be placed");
            let sh_115 = collect_shapes(&fl_115.body);
            assert!(sh_115.iter().any(|s| s.0 == "margin" && s.1 == "paragraph" && s.7.contains("共済事業をおこなう場合のみ")), "alps_115 #0 shape missing: {sh_115:?}");

            let (om_ib, fl_ib) = load("dokyoi_pref_hokkaido_lg_jp_iburimoderu.jtd");
            assert_eq!(om_ib.unplaced_frames, 0, "iburimoderu frame #4 must be placed");
            let sh_ib = collect_shapes(&fl_ib.body);
            assert!(sh_ib.iter().any(|s| s.0 == "margin" && s.1 == "paragraph" && s.7.contains("精神障害者")), "iburimoderu #4 shape missing: {sh_ib:?}");
            // Must NOT be appended as plain body paragraph at the end
            let last_is_box = fl_ib.body.last().is_some_and(|b| matches!(b, Block::Paragraph(p) if p.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Text(t) if t.contains("精神障害者") || t.contains("保健福祉手帳")))));
            assert!(!last_is_box, "iburimoderu #4 must not spill to trailing body paragraph");

            let (om_h20, fl_h20) = load("pref_ishikawa_lg_jp_h20jinken_cyousa.jtd");
            assert_eq!(om_h20.unplaced_frames, 0, "h20jinken_cyousa frames #12/#14 must be placed");
            let sh_h20 = collect_shapes(&fl_h20.body);
            let h20_matches = sh_h20.iter().filter(|s| s.0 == "margin" && s.1 == "paragraph" && s.7.contains("外部講師")).count();
            assert_eq!(h20_matches, 2, "h20jinken_cyousa must place both #12 and #14: {sh_h20:?}");
        }
    }

    /// K0290-section-table-geometry.md R22A-T1 (R1/R2): a `Segment::Table` after a `Segment::PageStyle`
    /// switch must use the current section's width, line pitch, and vertical direction instead of `flow.page`.
    #[test]
    fn k0290_r22a_t1_section_table_geometry() {
        let style_rec = |n: u16| vec![0x1c, 0x20, 12, 0, 16, n, 0, 1, 12, 0, 0x20, 0x1f];
        let mut units: Vec<u16> = Vec::new();
        units.extend("表紙".encode_utf16());
        units.push(0x0a);
        // Switch to style #2 (landscape A4: 297x210 mm, 30 lines/page)
        units.extend(style_rec(2));
        units.push(0x0a);
        // One `0x8f` ruled row (total=100, two cells 6..46 and 50..90)
        units.extend([
            0x1c, 0x10, 27, 0, 0x8f, 15, 100, 0, 3, 0x2b, 0, 8, 42, 0x23, 0, 0, 42, 0x23, 0, 0, 6,
            0xffff, 0, 27, 0, 0x10, 0x1f,
        ]);
        units.extend([0x1c, 0x30, 12, 0, 0, 2, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend([0x1c, 0x30, 12, 0, 6, 46, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("甲".encode_utf16());
        units.extend([0x1c, 0x30, 12, 0, 50, 90, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("乙".encode_utf16());
        units.extend([0x1c, 0x30, 12, 0, 94, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.push(0x0e);

        let data = styled_container(&units, &[(21000, 29700, 40, None), (29700, 21000, 30, None)]);
        let flow = read(&data).unwrap().flow.unwrap();
        // Word-style sections store section 1 on the breaking paragraph and the final section (section 2) in `flow.page`.
        let sec1_page = flow
            .body
            .iter()
            .find_map(|b| match b {
                Block::Paragraph(p) if p.section_break == ibis_doc_model::SectionBreak::NextPage => {
                    p.section.as_ref().map(|s| s.page.clone())
                }
                _ => None,
            })
            .expect("section 1 setup");
        let sec2_page = &flow.page;
        let sec1_w = text_axis_width(&sec1_page);
        let sec2_w = text_axis_width(sec2_page);
        assert_ne!(sec1_w, sec2_w, "test requires distinct section widths");
        assert_ne!(sec1_page.line_pitch, sec2_page.line_pitch, "test requires distinct section line pitches");

        let tbl = flow
            .body
            .iter()
            .find_map(|b| match b {
                Block::Table(t) => Some(t),
                _ => None,
            })
            .expect("table in section 2");
        let tbl_w: i64 = tbl.columns.iter().sum();
        assert_eq!(tbl_w, sec2_w, "section 2 table width must match section 2 ({sec2_w}), not section 1 ({sec1_w})");
        assert_eq!(
            tbl.rows[0].height,
            RowHeight::Exact(sec2_page.line_pitch.unwrap()),
            "section 2 table row height must match section 2 line pitch",
        );

        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let table_text = |t: &FlowTable| -> String {
                t.rows
                    .iter()
                    .flat_map(|r| r.cells.iter())
                    .flat_map(|c| c.blocks.iter())
                    .filter_map(|b| match b {
                        Block::Paragraph(p) => Some(p),
                        _ => None,
                    })
                    .flat_map(|p| p.runs.iter())
                    .filter_map(|r| match &r.kind {
                        FlowRunKind::Text(s) => Some(s.as_str()),
                        _ => None,
                    })
                    .collect()
            };
            // saitama_11790 p16 (style#3: landscape A4, L=11 R=11 => text_w = 275 mm = 779.53 pt; 304/312 = 759.54 pt)
            let bytes90 = std::fs::read(std::path::Path::new(&dir).join("pref_saitama_lg_jp_11790.jtd")).expect("11790");
            let fl90 = read(&bytes90).unwrap().flow.unwrap();
            let t16 = fl90
                .body
                .iter()
                .filter_map(|b| match b {
                    Block::Table(t) => Some(t),
                    _ => None,
                })
                .find(|t| table_text(t).contains("余掘り込み"))
                .expect("saitama_11790 p16 table");
            let w16_pt = t16.columns.iter().sum::<i64>() as f64 / 12_700.0;
            assert!(
                (w16_pt - 779.53).abs() < 1.0,
                "saitama_11790 p16 table width must be ~779.53 pt (style#3), got {w16_pt:.2} pt",
            );

            // saitama_11800 p2 (first table, portrait A4 style#1: L=25 R=11 => text_w = 174 mm = 493.23 pt, not DVS landscape 756.85 pt)
            // and style#4 landscape table (`仮設の`: L=13 R=11 => text_w = 273 mm = 773.86 pt)
            let bytes00 = std::fs::read(std::path::Path::new(&dir).join("pref_saitama_lg_jp_11800.jtd")).expect("11800");
            let fl00 = read(&bytes00).unwrap().flow.unwrap();
            let t2 = fl00
                .body
                .iter()
                .find_map(|b| match b {
                    Block::Table(t) => Some(t),
                    _ => None,
                })
                .expect("saitama_11800 p2 first table");
            let w2_pt = t2.columns.iter().sum::<i64>() as f64 / 12_700.0;
            assert!(
                (w2_pt - 493.23).abs() < 1.0,
                "saitama_11800 p2 table width must be style#1 portrait (~493.23 pt), got {w2_pt:.2} pt",
            );
            let t_land = fl00
                .body
                .iter()
                .filter_map(|b| match b {
                    Block::Table(t) => Some(t),
                    _ => None,
                })
                .find(|t| table_text(t).contains("仮設の"))
                .expect("saitama_11800 style#4 landscape table");
            let w_land_pt = t_land.columns.iter().sum::<i64>() as f64 / 12_700.0;
            assert!(
                (w_land_pt - 773.86).abs() < 1.0,
                "saitama_11800 style#4 table width must be ~773.86 pt, got {w_land_pt:.2} pt",
            );
        }
    }

    /// K0290-table-wrap-and-fw-digit-space.md R22B-T1 (R1-3): `build_table_segment` strips the
    /// cell-terminating `0x0a` (`LineBreak`) at the end of a `0x30` cell (or immediately before a
    /// trailing `PageBreak`, `manyuaruhonbun`), while keeping any interior `LineBreak`.
    #[test]
    fn k0290_r22b_t1_strip_cell_trailing_linebreak() {
        let mut units: Vec<u16> = vec![
            0x1c, 0x10, 35, 0, 0x8f, 23, 100, 0, 5, 0x23, 0, 0, 25, 0x23, 0, 0, 25, 0x23, 0, 0, 25, 0x23, 0, 0, 25, 0x23, 0, 0, 0,
            0xffff, 0, 35, 0, 0x10, 0x1f,
        ];
        // Cell 1: "甲<0a>"
        units.extend([0x1c, 0x30, 12, 0, 0, 25, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("甲".encode_utf16());
        units.push(0x0a);
        // Cell 2: "<0a>" (empty cell with trailing paragraph mark)
        units.extend([0x1c, 0x30, 12, 0, 25, 50, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.push(0x0a);
        // Cell 3: "丙<0a><0c>" (trailing 0x0a immediately before PageBreak)
        units.extend([0x1c, 0x30, 12, 0, 50, 75, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("丙".encode_utf16());
        units.extend([0x0a, 0x0c]);
        // Cell 4: "上<0a>下<0a>" (interior LineBreak preserved, trailing 0x0a stripped)
        units.extend([0x1c, 0x30, 12, 0, 75, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("上".encode_utf16());
        units.push(0x0a);
        units.extend("下".encode_utf16());
        units.push(0x0a);
        units.push(0x0e);

        let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units))]);
        let flow = read(&data).unwrap().flow.unwrap();
        let tbl = flow
            .body
            .iter()
            .find_map(|b| match b {
                Block::Table(t) => Some(t),
                _ => None,
            })
            .expect("synthetic table");
        let cell_runs = |idx: usize| -> &[FlowRun] {
            match &tbl.rows[0].cells[idx].blocks[0] {
                Block::Paragraph(p) => &p.runs,
                _ => panic!("expected paragraph"),
            }
        };
        let lb_count = |runs: &[FlowRun]| runs.iter().filter(|r| matches!(r.kind, FlowRunKind::LineBreak)).count();
        assert_eq!(lb_count(cell_runs(0)), 0, "cell 0 trailing 0x0a must be stripped: {:?}", cell_runs(0));
        assert!(cell_runs(1).is_empty(), "cell 1 empty 0x0a must leave no runs: {:?}", cell_runs(1));
        assert_eq!(lb_count(cell_runs(2)), 0, "cell 2 0x0a before PageBreak must be stripped: {:?}", cell_runs(2));
        assert!(matches!(cell_runs(2).last().map(|r| &r.kind), Some(FlowRunKind::PageBreak)), "cell 2 PageBreak must stay");
        assert_eq!(lb_count(cell_runs(3)), 1, "cell 3 interior 0x0a must stay and trailing 0x0a be stripped: {:?}", cell_runs(3));

        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let count_table_lbs = |fname: &str| -> usize {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                let fl = read(&bytes).unwrap().flow.unwrap();
                fl.body
                    .iter()
                    .filter_map(|b| match b {
                        Block::Table(t) => Some(t),
                        _ => None,
                    })
                    .flat_map(|t| t.rows.iter())
                    .flat_map(|r| r.cells.iter())
                    .flat_map(|c| c.blocks.iter())
                    .filter_map(|b| match b {
                        Block::Paragraph(p) => Some(p),
                        _ => None,
                    })
                    .flat_map(|p| p.runs.iter())
                    .filter(|r| matches!(r.kind, FlowRunKind::LineBreak))
                    .count()
            };
            for fname in ["alps_or_jp_147.jtd", "mext_go_jp_1242587_001.jtd", "pref_saitama_lg_jp_11790.jtd"] {
                assert_eq!(count_table_lbs(fname), 0, "{fname} must have 0 trailing LineBreak runs in 0x8f cells");
            }
        }
    }

    #[test]
    fn k0290_r23c_t1_prop20_bit23_and_rel_spacing() {
        // K0290-prop20-bit23-and-rel-spacing.md R23C-T1 (R1, copies m04 & m05):
        // 1) prop 20 bit 23 (0x0080_0000) sets snap_to_grid = false; clearing it keeps true.
        // 2) prop 20 & 0x300 == 0x100 applies prop 18 (signed i16) as 1/1000 em of result.size (1/100 pt = 127 EMU).
        use std::{collections::BTreeMap, sync::Arc};
        let mut document = decode::decode(&decode::fixture(&[0x7532; 6])).unwrap();
        let mk = |i: usize, flags: u32, p18: Option<i16>| {
            let mut props = BTreeMap::from([(20u8, flags.to_be_bytes().to_vec())]);
            if let Some(v) = p18 {
                props.insert(18, v.to_be_bytes().to_vec());
            }
            StyleSpan { units: i..i + 1, properties: Arc::new(props) }
        };
        document.styles = vec![
            mk(0, 0x8000_0000, None),
            mk(1, 0x8080_0000, None),
            mk(2, 0x8000_0100, Some(-102)),
            mk(3, 0x8000_0100, Some(0)),
            mk(4, 0x8000_0100, Some(200)),
            mk(5, 0x8000_0100, None),
        ];
        let mut defaults = FlowRunStyle::default();
        defaults.size = 800; // 8.00 pt
        let at = |i| {
            let s = run_style(&document, i, &defaults, &[]);
            (s.snap_to_grid, s.spacing)
        };
        assert_eq!(at(0), (true, 0), "0x000 without bit 23 keeps snap_to_grid=true");
        assert_eq!(at(1), (false, 0), "bit 23 (0x0080_0000) turns snap_to_grid off");
        assert_eq!(at(2), (false, 800 * 127 * -102 / 1000), "0x100 with prop 18 = -102 applies relative 1/1000 em");
        assert_eq!(at(3), (false, 0), "0x100 with prop 18 = 0 gives zero spacing");
        assert_eq!(at(4), (false, 800 * 127 * 200 / 1000), "0x100 with prop 18 = +200 applies relative 1/1000 em");
        assert_eq!(at(5), (false, 0), "0x100 without prop 18 gives zero spacing");

        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let find_runs = |fname: &str, needle: &str| -> Vec<FlowRunStyle> {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                let fl = read(&bytes).unwrap().flow.unwrap();
                fn collect(blocks: &[Block], needle: &str, out: &mut Vec<FlowRunStyle>) {
                    for b in blocks {
                        match b {
                            Block::Paragraph(p) => {
                                let full: String = p
                                    .runs
                                    .iter()
                                    .filter_map(|r| match &r.kind {
                                        FlowRunKind::Text(t) => Some(t.as_str()),
                                        _ => None,
                                    })
                                    .collect();
                                if let Some(start) = full.find(needle) {
                                    let end = start + needle.len();
                                    let mut pos = 0;
                                    for r in &p.runs {
                                        if let FlowRunKind::Text(t) = &r.kind {
                                            let next = pos + t.len();
                                            if next > start && pos < end {
                                                out.push(r.style.clone());
                                            }
                                            pos = next;
                                        }
                                    }
                                }
                            }
                            Block::Table(t) => {
                                for row in &t.rows {
                                    for cell in &row.cells {
                                        collect(&cell.blocks, needle, out);
                                    }
                                }
                            }
                        }
                    }
                }
                let mut out = Vec::new();
                collect(&fl.body, needle, &mut out);
                out
            };
            let mext = find_runs("mext_go_jp_1242588_002.jtd", "所属研究機関の長の職名・氏名");
            assert!(!mext.is_empty(), "mext_1242588_002 must contain target run");
            assert!(mext.iter().all(|s| !s.snap_to_grid), "mext_1242588_002 target must have snap_to_grid=false: {mext:?}");

            let dokyoi: Vec<_> = find_runs("dokyoi_pref_hokkaido_lg_jp_1-2_別紙様式(申出書).jtd", "なる場合に記載すること")
                .into_iter()
                .filter(|s| s.fit_text.is_none())
                .collect();
            assert!(!dokyoi.is_empty(), "dokyoi_1-2 must contain non-fit_text target run");
            assert!(
                dokyoi.iter().all(|s| !s.snap_to_grid && s.spacing < 0),
                "dokyoi_1-2 target must have snap_to_grid=false and negative spacing: {dokyoi:?}"
            );
        }
    }

    #[test]
    fn k0290_r24_t1_prop19_vertical_shift() {
        // K0290-prop19-vertical-shift.md R24-T1 (R1, copies v01..v03):
        // prop 20 bit 12 (0x1000) enables prop 19 (signed i16 % of result.size; positive = lower, negative = raise),
        // converted to FlowRunStyle::raise (half-pt; positive = raise, negative = lower) with rounding.
        use std::{collections::BTreeMap, sync::Arc};
        let mut document = decode::decode(&decode::fixture(&[0x7532; 6])).unwrap();
        let mk = |i: usize, flags: u32, p19: Option<i16>| {
            let mut props = BTreeMap::from([(20u8, flags.to_be_bytes().to_vec())]);
            if let Some(v) = p19 {
                props.insert(19, v.to_be_bytes().to_vec());
            }
            StyleSpan { units: i..i + 1, properties: Arc::new(props) }
        };
        document.styles = vec![
            mk(0, 0x8000_1000, Some(-30)),
            mk(1, 0x8000_1000, Some(50)),
            mk(2, 0x8000_1000, Some(-100)),
            mk(3, 0x8000_1000, Some(100)),
            mk(4, 0x8000_0000, Some(30)),
            mk(5, 0x8000_1000, None),
        ];
        let raise_of = |i: usize, size_hp: u32| -> i32 {
            let mut defaults = FlowRunStyle::default();
            defaults.size = size_hp;
            run_style(&document, i, &defaults, &[]).raise
        };
        assert_eq!(raise_of(0, 2001), 12, "20.01 pt, p19=-30% -> +12 half-pt (+6.0 pt up)");
        assert_eq!(raise_of(1, 1298), -13, "12.98 pt, p19=+50% -> -13 half-pt (-6.5 pt down)");
        assert_eq!(raise_of(2, 1000), 20, "10.00 pt, p19=-100% -> +20 half-pt (+10.0 pt up)");
        assert_eq!(raise_of(3, 1000), -20, "10.00 pt, p19=+100% -> -20 half-pt (-10.0 pt down)");
        assert_eq!(raise_of(4, 1044), 0, "0x1000 OFF must ignore prop 19 (+30%)");
        assert_eq!(raise_of(5, 1000), 0, "0x1000 ON without prop 19 gives raise=0");

        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let find_runs = |fname: &str, needle: &str| -> Vec<FlowRunStyle> {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                let fl = read(&bytes).unwrap().flow.unwrap();
                fn collect(blocks: &[Block], needle: &str, out: &mut Vec<FlowRunStyle>) {
                    for b in blocks {
                        match b {
                            Block::Paragraph(p) => {
                                let full: String = p
                                    .runs
                                    .iter()
                                    .filter_map(|r| match &r.kind {
                                        FlowRunKind::Text(t) => Some(t.as_str()),
                                        _ => None,
                                    })
                                    .collect();
                                let compact: String = full.chars().filter(|c| !matches!(c, ' ' | '\u{3000}')).collect();
                                if compact.contains(needle) {
                                    for r in &p.runs {
                                        if let FlowRunKind::Text(t) = &r.kind
                                            && t.chars().any(|c| !matches!(c, ' ' | '\u{3000}'))
                                            && t.chars().any(|c| needle.contains(c))
                                        {
                                            out.push(r.style.clone());
                                        }
                                    }
                                }
                            }
                            Block::Table(t) => {
                                for row in &t.rows {
                                    for cell in &row.cells {
                                        collect(&cell.blocks, needle, out);
                                    }
                                }
                            }
                        }
                    }
                }
                let mut out = Vec::new();
                collect(&fl.body, needle, &mut out);
                out
            };
            let jukyo = find_runs("city_akita_lg_jp_jukyoshinseisho3.jtd", "住居表示申請書");
            assert!(!jukyo.is_empty(), "jukyoshinseisho3 must contain 住居表示申請書");
            assert!(jukyo.iter().all(|s| s.raise > 0), "jukyoshinseisho3 title must have positive raise: {jukyo:?}");

            let mext = find_runs("mext_go_jp_1242588_002.jtd", "所属研究機関の本部の");
            assert!(!mext.is_empty(), "mext_1242588_002 must contain 所属研究機関の本部の");
            assert!(mext.iter().all(|s| s.raise < 0), "mext_1242588_002 cell must have negative raise: {mext:?}");
        }
    }

    #[test]
    fn k0290_r25a_t1_trailing_table_empty_para() {
        // K0290-trailing-table-empty-para.md T1 (R1):
        // Distinguish a genuine explicit 0x10 empty paragraph after a trailing table (direct.line.is_some(),
        // e.g. shiteiisi_rirekisyo) from a direct <0x0e> end (mhlw y-1) or folded blank line (direct.line.is_none()),
        // while keeping `line` = Exact(pitch) in all cases.
        let build_jtd = |tail: &[u16]| -> Vec<u8> {
            let mut units: Vec<u16> = vec![
                // Real 0x8f row structure from shiteiisi_rirekisyo (width 0x9e, rules at 1 and 0x98).
                0x1c, 0x10, 23, 0, 0x8f, 11, 0x9e, 0, 1, 0x2b, 0, 8, 0x98, 0x23, 0, 0, 0,
                0xffff, 0, 23, 0, 0x10, 0x1f,
                // Single 0x30 cell spanning 4..0x9a with '甲'.
                0x1c, 0x30, 12, 0, 4, 0x9a, 0xff, 0, 12, 0, 0x30, 0x1f,
                0x7532,
                0x0e,
            ];
            units.extend_from_slice(tail);
            // DocumentViewStyles with margins (0x1002) and 37 lines/page (0x100d = 02 00 25) so page.line_pitch is Exact.
            let dvs = view_stream(&[
                (0x1002, &[0x00, 0xf8, 0x08, 0x34, 0x07, 0x08, 0x07, 0xf9, 0x07, 0xf7, 0x0b, 0xb8]),
                (0x100d, &[0x02, 0x00, 0x25]),
            ]);
            ibis_ooxml::cfb::write(&[
                ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units)),
                ibis_ooxml::cfb::Item::stream("DocumentViewStyles", dvs),
            ])
        };
        let last_para = |bytes: &[u8]| -> ibis_doc_model::FlowParagraph {
            let fl = read(bytes).unwrap().flow.unwrap();
            assert!(fl.body.len() >= 2, "expected table + trailing paragraph");
            assert!(matches!(fl.body[fl.body.len() - 2], Block::Table(_)), "expected trailing table");
            match fl.body.last().unwrap() {
                Block::Paragraph(p) => p.clone(),
                other => panic!("expected trailing paragraph, got {other:?}"),
            }
        };

        // 1. Direct <0x0e> end (mhlw y-1 form): dummy trailing paragraph -> direct.line is None.
        let p_direct = last_para(&build_jtd(&[]));
        assert!(matches!(p_direct.line, ibis_doc_model::LineHeight::Exact(_)), "direct <0x0e> keeps Exact line: {:?}", p_direct.line);
        assert!(p_direct.direct.line.is_none(), "direct <0x0e> dummy paragraph must have direct.line=None: {:?}", p_direct.direct.line);

        // 2. <0x0e> followed by explicit empty TLV 0x10 record (shiteiisi_rirekisyo form): direct.line is Some(line).
        let empty_0x10: &[u16] = &[0x1c, 0x10, 0x0a, 0x00, 0xffff, 0x00, 0x0a, 0x00, 0x10, 0x1f];
        let p_explicit = last_para(&build_jtd(empty_0x10));
        assert!(matches!(p_explicit.line, ibis_doc_model::LineHeight::Exact(_)), "explicit 0x10 keeps Exact line: {:?}", p_explicit.line);
        assert_eq!(p_explicit.direct.line, Some(p_explicit.line), "explicit 0x10 after table must keep direct.line=Some(line)");

        // 3. <0x0e> followed by blank newline 0x0a (folded by trim_trailing_blank): direct.line is None.
        let p_folded = last_para(&build_jtd(&[0x0a]));
        assert!(matches!(p_folded.line, ibis_doc_model::LineHeight::Exact(_)), "folded blank keeps Exact line: {:?}", p_folded.line);
        assert!(p_folded.direct.line.is_none(), "folded blank after table must have direct.line=None: {:?}", p_folded.direct.line);

        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let check = |fname: &str, want_some: bool| {
                let bytes = std::fs::read(std::path::Path::new(&dir).join(fname)).expect(fname);
                let p = last_para(&bytes);
                assert_eq!(p.direct.line.is_some(), want_some, "{fname}: direct.line={:?}", p.direct.line);
            };
            check("city_akita_lg_jp_shiteiisi_rirekisyo.jtd", true);
            check("mhlw_go_jp_y-1.jtd", false);
        }
    }

    #[test]
    fn k0290_r25b_t1_table_row_indent_ignore() {
        // K0290-table-row-indent-ignore.md T1 & T2 (R1, copy e03):
        // (a) A body paragraph with 0x26 non-zero indent keeps its indent fields.
        // (b) A 0x8f ruled table row with 0x26 non-zero indent clears all 6 indent fields and direct.* on its cells.
        let units: Vec<u16> = vec![
            // (a) Body paragraph with 0x26 [0, left=4, right=2, first=8, 0] + "本文\n"
            0x1c, 0x10, 17, 0, 0x26, 5, 0, 4, 2, 8, 0, 0xffff, 0, 17, 0, 0x10, 0x1f,
            0x672c, 0x6587, 0x0a,
            // (b) 0x8f ruled row with 0x26 [0, left=8, right=4, first=4, 0] + 0x8f (shiteiisi_rirekisyo form)
            0x1c, 0x10, 30, 0, 0x26, 5, 0, 8, 4, 4, 0, 0x8f, 11, 0x9e, 0, 1, 0x2b, 0, 8, 0x98, 0x23, 0, 0, 0,
            0xffff, 0, 30, 0, 0x10, 0x1f,
            // One 0x30 cell (4..0x9a) with '甲' + 0x0e
            0x1c, 0x30, 12, 0, 4, 0x9a, 0xff, 0, 12, 0, 0x30, 0x1f,
            0x7532,
            0x0e,
        ];
        let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units))]);
        let fl = read(&data).unwrap().flow.unwrap();
        let body_p = match &fl.body[0] {
            Block::Paragraph(p) => p,
            other => panic!("expected body paragraph first, got {other:?}"),
        };
        assert!(body_p.left > 0 && body_p.right > 0 && body_p.first_line > 0, "body 0x26 indent must be kept: left={} right={} first={}", body_p.left, body_p.right, body_p.first_line);
        assert!(body_p.direct.left.is_some() && body_p.direct.right.is_some() && body_p.direct.first_line.is_some());

        let assert_all_table_cells_zero_indent = |fl: &ibis_doc_model::FlowDocument, label: &str| {
            let mut checked = 0usize;
            for b in &fl.body {
                if let Block::Table(t) = b {
                    for row in &t.rows {
                        for cell in &row.cells {
                            for cb in &cell.blocks {
                                if let Block::Paragraph(p) = cb {
                                    checked += 1;
                                    assert_eq!(
                                        (p.left, p.right, p.first_line, p.left_chars, p.right_chars, p.first_line_chars),
                                        (0, 0, 0, None, None, None),
                                        "{label}: table cell paragraph indent must be zero"
                                    );
                                    assert_eq!(
                                        (p.direct.left, p.direct.right, p.direct.first_line, p.direct.left_chars, p.direct.right_chars, p.direct.first_line_chars),
                                        (None, None, None, None, None, None),
                                        "{label}: table cell paragraph direct indent must be None"
                                    );
                                }
                            }
                        }
                    }
                }
            }
            assert!(checked > 0, "{label}: must have at least one table cell paragraph");
        };
        assert_all_table_cells_zero_indent(&fl, "synthetic 0x26+0x8f");

        // T2: real corpus keibinahenkou2402.jtd and e03_keibi_indent_x2.jtd
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let orig_path = std::path::Path::new(&dir).join("wwwcms_pref_fukushima_jp_keibinahenkou2402.jtd");
            let orig_fl = read(&std::fs::read(&orig_path).expect("keibinahenkou2402")).unwrap().flow.unwrap();
            assert_all_table_cells_zero_indent(&orig_fl, "keibinahenkou2402");

            let e03_path = std::path::Path::new(&dir).parent().unwrap().join("k0290-r25/in/e03_keibi_indent_x2.jtd");
            if e03_path.exists() {
                let e03_fl = read(&std::fs::read(&e03_path).expect("e03")).unwrap().flow.unwrap();
                assert_all_table_cells_zero_indent(&e03_fl, "e03_keibi_indent_x2");
            }
        }
    }

    /// K0290-para-0002-columns.md T1 (R1・R2): `0x10` subrecord `0x0002 = [0, half_cells, 0]`
    /// overrides the paragraph/row character pitch via `mark.snap_to_grid = false` and
    /// `mark.spacing = text_width * 2 / half_cells - base_emu`, scales `0x8f` column boundaries
    /// and rule positions by `denom = 2 * half_cells` (clamped to `width` / `10_000`), and separates
    /// adjacent tables whose `denom` differs (copies `c01a`, `c01b`).
    #[test]
    fn k0290_r26a_t1_para_0002_columns() {
        let mut units: Vec<u16> = Vec::new();
        let push_row = |units: &mut Vec<u16>, half_cells: Option<u16>, c1: u16, c2: u16| {
            let mut payload: Vec<u16> = vec![0];
            if let Some(hc) = half_cells {
                payload.extend([0x0002, 3, 0, hc, 0]);
            }
            // 0x8f: total=152 (0x98), points at 1, 27 (+0x1a), 149 (+0x7a)
            payload.extend([0x8f, 15, 0x98, 0, 1, 0x23, 0, 0, 0x1a, 0x23, 0, 0, 0x7a, 0x23, 0, 0, 0]);
            payload.extend([0xffff, 0]);
            let len = (payload.len() + 7) as u16;
            units.extend([0x1c, 0x10, len]);
            units.extend(payload);
            units.extend([len, 0, 0x10, 0x1f]);
            // Cell 1: 4..0x1c, Cell 2: 0x20..0x94
            units.extend([0x1c, 0x30, 12, 0, 4, 0x1c, 0xff, 0, 12, 0, 0x30, 0x1f, c1]);
            units.extend([0x1c, 0x30, 12, 0, 0x20, 0x94, 0xff, 0, 12, 0, 0x30, 0x1f, c2, 0x0e]);
        };
        // (a) no 0x0002, total=152
        push_row(&mut units, None, 0x7532, 0x4e59);
        // (b) 0x0002 half_cells=76 (denom=152 == total)
        push_row(&mut units, Some(76), 0x4e19, 0x4e01);
        // (c) 0x0002 half_cells=60 (denom=120 != total 152, c01b pattern)
        push_row(&mut units, Some(60), 0x620a, 0x5df1);

        let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units))]);
        let fl = read(&data).unwrap().flow.unwrap();
        let width = text_axis_width(&fl.page);

        let tables: Vec<&ibis_doc_model::FlowTable> = fl
            .body
            .iter()
            .filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None })
            .collect();
        // (a) and (b) share denom=152 (may merge into 1 table); (c) has denom=120 and MUST be a separate table.
        assert!(tables.len() >= 2, "row (c) with half_cells=60 must not merge with row (b) half_cells=76: got {} tables", tables.len());
        let rows: Vec<(&ibis_doc_model::FlowTable, &ibis_doc_model::FlowRow)> = tables
            .iter()
            .flat_map(|t| t.rows.iter().map(move |r| (*t, r)))
            .collect();
        assert_eq!(rows.len(), 3, "expected 3 rows");
        fn cell_para<'a>(row: &'a ibis_doc_model::FlowRow, needle: &str) -> &'a ibis_doc_model::FlowParagraph {
            row.cells
                .iter()
                .flat_map(|c| c.blocks.iter())
                .find_map(|b| if let Block::Paragraph(p) = b { p.text().contains(needle).then_some(p) } else { None })
                .expect(needle)
        }
        let pa = cell_para(rows[0].1, "甲");
        let pb = cell_para(rows[1].1, "丙");
        let pc = cell_para(rows[2].1, "戊");
        let base_emu = i64::from(pa.mark.size) * 127;

        assert!(pa.mark.snap_to_grid && pa.mark.spacing == 0, "(a) no 0x0002 must keep snap_to_grid=true, spacing=0");
        assert!(!pb.mark.snap_to_grid, "(b) 0x0002=76 must set mark.snap_to_grid=false");
        assert_eq!(pb.mark.spacing, width * 2 / 76 - base_emu, "(b) mark.spacing mismatch");
        assert!(!pc.mark.snap_to_grid, "(c) 0x0002=60 must set mark.snap_to_grid=false");
        assert_eq!(pc.mark.spacing, width * 2 / 60 - base_emu, "(c) mark.spacing mismatch");

        // (c) table columns use denom=120 clamped to width, and sum to width; all row lines <= 10_000.
        let tc = rows[2].0;
        let tb = rows[1].0;
        assert!(!std::ptr::eq(tb, tc), "(b) and (c) must be distinct FlowTable blocks");
        assert_eq!(tc.columns.iter().sum::<i64>(), width, "(c) columns sum must equal text width");
        // First cell starts at 4: at denom=120, x(4) = 4*width/120 vs 4*width/152 at denom=152.
        let x_of = |t: &ibis_doc_model::FlowTable, upto: usize| t.columns[..upto].iter().sum::<i64>();
        assert_eq!(x_of(tb, 1), 4 * width / 152);
        assert_eq!(x_of(tc, 1), 4 * width / 120);
        for line in &rows[2].1.lines {
            assert!(line.x1 <= 10_000 && line.x2 <= 10_000, "(c) rule line must clamp <= 10_000: {line:?}");
        }

        // Real corpus spot check: police_01.jtd p3 rows have 0x0002 = 76.
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let p01 = std::path::Path::new(&dir).join("police_pref_hokkaido_lg_jp_01.jtd");
            let fl01 = read(&std::fs::read(&p01).expect("police_01")).unwrap().flow.unwrap();
            let hit = fl01.body.iter().any(|b| match b {
                Block::Table(t) => t.rows.iter().any(|r| {
                    r.cells.iter().any(|c| {
                        c.blocks.iter().any(|cb| match cb {
                            Block::Paragraph(p) => p.text().contains("青色回転灯等") && !p.mark.snap_to_grid,
                            _ => false,
                        })
                    })
                }),
                _ => false,
            });
            assert!(hit, "police_01 p3 '青色回転灯等' cell must have 0x0002 override (mark.snap_to_grid=false)");
        }
    }

    /// K0290-compat15-wrap-and-0x30.md T1 (R3): a 12-unit `0x30` cell record whose 12th end-mark
    /// unit is corrupted (non-`0x1f`) is still kept as `class: 0x8030` with a diagnostic in `decode.rs`
    /// (preserving `#80 A05`), while `extract_decoded_with` recovers `Segment::CellStart` when
    /// `[0x30, 12, 0, left, right, align, _, 12, 0, 0x30, _]` has `left <= right`.
    #[test]
    fn k0290_r26b_t1_corrupted_0x30_recovery() {
        let mut units: Vec<u16> = Vec::new();
        // 0x8f table row: total=152 (0x98), boundaries at 0x02, 0x08, 0x58, 0x64, 0x8a
        let mut payload: Vec<u16> = vec![0];
        payload.extend([0x8f, 23, 0x98, 0, 0x02, 0x23, 0, 0, 0x06, 0x23, 0, 0, 0x50, 0x23, 0, 0, 0x0c, 0x23, 0, 0, 0x26, 0x23, 0, 0, 0]);
        payload.extend([0xffff, 0]);
        let len = (payload.len() + 7) as u16;
        units.extend([0x1c, 0x10, len]);
        units.extend(payload);
        units.extend([len, 0, 0x10, 0x1f]);
        // Normal cell 0 (0x02..0x06): "用"
        units.extend([0x1c, 0x30, 12, 0, 0x02, 0x06, 0xff, 0, 12, 0, 0x30, 0x1f, 0x7528]);
        // Normal cell 1 (0x08..0x56): "代表者名"
        units.extend([0x1c, 0x30, 12, 0, 0x08, 0x56, 0xff, 0, 12, 0, 0x30, 0x1f, 0x4ee3, 0x8868, 0x8005, 0x540d]);
        // Corrupted end-mark cell 2 (0x5a..0x62, unit 11 = 0x96fb instead of 0x1f): followed by "電話" (2 chars)
        units.extend([0x1c, 0x30, 12, 0, 0x5a, 0x62, 0xff, 0, 12, 0, 0x30, 0x96fb, 0x96fb, 0x8a71]);
        // Corrupted end-mark cell 3 (0x66..0x88, unit 11 = 0x25cb instead of 0x1f): followed by spaces (NO '○')
        units.extend([0x1c, 0x30, 12, 0, 0x66, 0x88, 0xff, 0, 12, 0, 0x30, 0x25cb, 0x3000, 0x3000, 0x0e]);

        let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units))]);
        // Diagnostic from decode.rs is preserved (#80 A05).
        let decoded = inspect(&data).unwrap();
        assert!(!decoded.diagnostics.is_empty(), "0x8030 diagnostic must be preserved for #80 A05");

        let fl = read(&data).unwrap().flow.unwrap();
        let cell_texts: Vec<String> = fl
            .body
            .iter()
            .filter_map(|b| if let Block::Table(t) = b { Some(t) } else { None })
            .flat_map(|t| t.rows.iter())
            .flat_map(|r| r.cells.iter())
            .map(|c| {
                c.blocks
                    .iter()
                    .filter_map(|b| if let Block::Paragraph(p) = b { Some(p.text()) } else { None })
                    .collect::<String>()
            })
            .collect();
        assert!(
            cell_texts.iter().any(|s| s == "電話"),
            "recovered cell must contain exact 2-char \"電話\", got cells={cell_texts:?}"
        );
        assert!(
            cell_texts.iter().all(|s| !s.contains('○') && !s.contains("電電話")),
            "corrupted 12th unit must not leak into text: cells={cell_texts:?}"
        );

        // Real corpus check: pref_tokushima_lg_jp_598375.jtd must recover both "電話" (2 cells) and "者" in table cells.
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let p598 = std::path::Path::new(&dir).join("pref_tokushima_lg_jp_598375.jtd");
            let fl598 = read(&std::fs::read(&p598).expect("598375")).unwrap().flow.unwrap();
            let mut denwa_cells = 0usize;
            let mut sha_cell = false;
            for b in &fl598.body {
                if let Block::Table(t) = b {
                    for r in &t.rows {
                        for c in &r.cells {
                            let txt: String = c
                                .blocks
                                .iter()
                                .filter_map(|cb| if let Block::Paragraph(p) = cb { Some(p.text()) } else { None })
                                .collect();
                            if txt.trim() == "電話" {
                                denwa_cells += 1;
                            }
                            if txt.trim() == "者" {
                                sha_cell = true;
                            }
                            assert!(!txt.contains("電電話"), "598375 must not duplicate 電: {txt:?}");
                        }
                    }
                }
            }
            assert_eq!(denwa_cells, 2, "598375 must have 2 table cells with \"電話\" (労働組合 & 使用者)");
            assert!(sha_cell, "598375 must recover \"者\" as a table cell");
        }
    }

    /// K0290-size-rounding.md T1 (R1): `hundredth_mm_to_size` rounds `mm100 * 7200 / 2540` to the
    /// nearest hundredth of a point (`+ 1270`) instead of truncating, matching Ichitaro 2026 copies
    /// `r01_509575_sizes` (`370 -> 10.4873 pt`) and `r02_y5_387` (`388` vs `387`).
    #[test]
    fn k0290_r27a_t1_hundredth_mm_to_size_rounds_nearest() {
        assert_eq!(hundredth_mm_to_size(317), Some(899));
        assert_eq!(hundredth_mm_to_size(353), Some(1001));
        assert_eq!(hundredth_mm_to_size(370), Some(1049));
        assert_eq!(hundredth_mm_to_size(388), Some(1100));
        assert_eq!(hundredth_mm_to_size(423), Some(1199));
        // Boundaries
        assert_eq!(hundredth_mm_to_size(34), None);
        assert_eq!(hundredth_mm_to_size(35), Some(99));
        assert_eq!(hundredth_mm_to_size(35_278), Some(100_001));
        assert_eq!(hundredth_mm_to_size(35_279), None);
    }

    /// K0290-pagebreak-para-reset.md T1 (R1): body `0x0c` (`Segment::PageBreak`) commits the
    /// preceding paragraph and resets `0x10` paragraph formatting (`0x20` line feed, `0x24` align,
    /// etc.) so the top of the next page starts fresh (copies `r03_jiko_0c_20`/`r04_hanmani_0c_24`),
    /// while `0x0c + 0x0a` leaves exactly one blank paragraph without double blank lines.
    #[test]
    fn k0290_r27b_t1_pagebreak_resets_para_format() {
        let r10 = |items: &[u16]| -> Vec<u16> {
            let mut payload = vec![0u16];
            payload.extend_from_slice(items);
            payload.extend([0xffff, 0]);
            let len = (payload.len() + 7) as u16;
            let mut rec = vec![0x1c, 0x10, len];
            rec.extend(payload);
            rec.extend([len, 0, 0x10, 0x1f]);
            rec
        };
        let utf16 = |s: &str| -> Vec<u16> { s.encode_utf16().collect() };
        let paras_of = |units: &[u16]| -> Vec<ibis_doc_model::FlowParagraph> {
            let data = ibis_ooxml::cfb::write(&[
                ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(units)),
            ]);
            read(&data)
                .unwrap()
                .flow
                .unwrap()
                .body
                .iter()
                .filter_map(|b| if let Block::Paragraph(p) = b { Some(p.clone()) } else { None })
                .collect()
        };

        // (a) `0x20=(2,0,2,0)` (half pitch) + `0x24=1` (Center) on "前頁" + `<0c>` + "次頁" + `<0a>`:
        // "前頁" + PageBreak keeps Center & half pitch; "次頁" is a separate paragraph with default Justify & normal pitch.
        let mut units_a = r10(&[0x20, 4, 2, 0, 2, 0, 0x24, 1, 1]);
        units_a.extend(utf16("前頁"));
        units_a.push(0x0c);
        units_a.extend(utf16("次頁"));
        units_a.push(0x0a);
        let pa = paras_of(&units_a);
        assert_eq!(pa.len(), 2, "(a) must split into 2 paragraphs, got {}: {:?}", pa.len(), pa.iter().map(|p| p.text()).collect::<Vec<_>>());
        assert_eq!(pa[0].align, ibis_doc_model::FlowAlign::Center);
        assert!(pa[0].runs.iter().any(|r| matches!(r.kind, FlowRunKind::PageBreak)));
        assert_eq!(pa[1].text(), "次頁");
        assert_eq!(pa[1].align, ibis_doc_model::FlowAlign::Justify, "(a) next page paragraph must reset align to default Justify");
        assert_ne!(pa[0].line, pa[1].line, "(a) next page paragraph must reset 0x20 half-pitch line feed");

        // (b) "前" + `<0a>` + `<0c>` + `<0a>` + "空行後" + `<0a>`:
        // PageBreak paragraph -> exactly 1 empty paragraph -> "空行後" (no double blank line).
        let mut units_b = utf16("前");
        units_b.extend([0x0a, 0x0c, 0x0a]);
        units_b.extend(utf16("空行後"));
        units_b.push(0x0a);
        let pb = paras_of(&units_b);
        assert_eq!(pb.len(), 4, "(b) expected [前, PageBreak, empty, 空行後], got {}", pb.len());
        assert!(pb[1].runs.iter().any(|r| matches!(r.kind, FlowRunKind::PageBreak)));
        assert!(pb[2].runs.is_empty(), "(b) must have exactly 1 empty paragraph after PageBreak");
        assert_eq!(pb[3].text(), "空行後");

        // (c) "前" + `<0a>` + `<0c>` + `0x10(0x24=2 Right)` + "右揃え" + `<0a>`:
        // `0x10` immediately after `<0c>` applies to the new paragraph on the next page.
        let mut units_c = utf16("前");
        units_c.extend([0x0a, 0x0c]);
        units_c.extend(r10(&[0x24, 1, 2]));
        units_c.extend(utf16("右揃え"));
        units_c.push(0x0a);
        let pc = paras_of(&units_c);
        let right_p = pc.iter().find(|p| p.text().contains("右揃え")).expect("右揃え paragraph");
        assert_eq!(right_p.align, ibis_doc_model::FlowAlign::Right, "(c) 0x10 after <0c> must set Right align");
    }

    /// K0290-odd-base-cell-pitch.md T1 (R1): in `columns` mode (`!gap_mode`), body paragraphs
    /// record `hundredth_mm_to_size(base_mm & !1)` in `mark.cs_size` while keeping `mark.size`
    /// untouched; in char/line-gap mode (`b6 == 1`), `mark.cs_size` remains `None`.
    #[test]
    fn k0290_r27c_t1_columns_even_base_cs_size() {
        let make_doc = |base_mm: u16, rec_1006_tail: &[u8], rec_100b: &[u8]| {
            let mut paper = vec![0x06u8];
            paper.extend_from_slice(&21_000u32.to_be_bytes());
            paper.extend_from_slice(&29_700u32.to_be_bytes());
            let mut margins = vec![0x00u8, 0xf8];
            for m in [2100u16, 1800, 2041, 2040] {
                margins.extend_from_slice(&m.to_be_bytes());
            }
            let mut rec_1006 = vec![0x1fu8, 0x00, 0x00];
            rec_1006.extend_from_slice(&base_mm.to_be_bytes());
            rec_1006.extend_from_slice(&[0x00, 0x00, 0xff, 0xfe, 0x00, 0x01, 0xff, 0xfd]);
            rec_1006.extend_from_slice(rec_1006_tail);
            let view = view_stream(&[
                (0x1001, &paper),
                (0x1002, &margins),
                (0x1006, &rec_1006),
                (0x100b, rec_100b),
                (0x100d, &[0x02, 0x00, 40]),
            ]);
            read(&ibis_ooxml::cfb::write(&[
                ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&[0x3042])),
                ibis_ooxml::cfb::Item::stream("DocumentViewStyles", view),
            ]))
            .unwrap()
            .flow
            .unwrap()
        };
        let first_para = |flow: &ibis_doc_model::FlowDocument| match &flow.body[0] {
            Block::Paragraph(p) => p.clone(),
            _ => panic!("expected first block to be a paragraph"),
        };

        let rel_tail = [0x03, 0x00, 0x02, 0x00, 0x0c, 0x00, 0x00];
        let abs_tail = [0x01, 0x00, 0x03, 0x01, 0x00, 0x00, 0x00, 0x00];
        let rec_100b_cols = [0x82, 0x02, 0x0d, 0x00, 0x4f, 0x00, 0x04, 0x00, 0x00, 0x00, 0x08];
        let rec_100b_gap = [0xc3, 0x01, 0x00, 0x6f, 0x01, 0x00, 0x5a];

        // (a) b6 == 0 columns mode, odd base = 423 -> mark.size = 1199, mark.cs_size = Some(1196) (422)
        let pa = first_para(&make_doc(423, &rel_tail, &rec_100b_cols));
        assert_eq!(pa.mark.size, 1199);
        assert_eq!(pa.mark.cs_size, Some(1196), "(a) odd base 423 in columns mode must record even base 422 (1196)");

        // (b) b6 == 0 columns mode, even base = 424 -> mark.size = 1202, mark.cs_size = Some(1202) (424)
        let pb = first_para(&make_doc(424, &rel_tail, &rec_100b_cols));
        assert_eq!(pb.mark.size, 1202);
        assert_eq!(pb.mark.cs_size, Some(1202), "(b) even base 424 in columns mode must record 424 (1202)");

        // (c) b6 == 1 gap mode, odd base = 369 -> mark.cs_size = None
        let pc = first_para(&make_doc(369, &abs_tail, &rec_100b_gap));
        assert_eq!(pc.mark.size, 1046);
        assert_eq!(pc.mark.cs_size, None, "(c) gap mode (b6 == 1) must keep mark.cs_size == None");
    }

    /// K0290-prop13-underline-styles.md T1 (R1): StyleSpan prop 13 underline styles
    /// (`1..=10, 12, 14` when `flags & 0x10 != 0`) map to `UnderlineStyle`, while
    /// `flags & 0x10 == 0`, `0`, `None`, and undefined values keep `underline == false`.
    #[test]
    fn k0290_r28a_t1_prop13_underline_styles() {
        use ibis_doc_model::UnderlineStyle::*;

        let defaults = FlowRunStyle::default();
        let make_span = |flags: u32, prop13: Option<u16>| {
            let mut props = std::collections::BTreeMap::new();
            props.insert(20u8, flags.to_be_bytes().to_vec());
            if let Some(code) = prop13 {
                props.insert(13u8, code.to_be_bytes().to_vec());
            }
            decode::DecodedText {
                block_size: 0,
                units: vec![0x3042],
                pieces: Vec::new(),
                styles: vec![decode::StyleSpan { units: 0..1, properties: std::sync::Arc::new(props) }],
                records: vec![decode::Record { units: 0..1, kind: decode::RecordKind::Text }],
                diagnostics: Vec::new(),
                undecoded_styles: Vec::new(),
                piece_list_trailer: None,
            }
        };

        let expected = [
            (1u16, Single),
            (2, Thick),
            (3, Thick),
            (4, Dash),
            (5, DashedHeavy),
            (6, DashedHeavy),
            (7, Double),
            (8, DotDash),
            (9, DashDotHeavy),
            (10, DotDotDash),
            (12, Wave),
            (14, WavyHeavy),
        ];
        for (code, style) in expected {
            let doc = make_span(0x8000_0010, Some(code));
            let st = run_style(&doc, 0, &defaults, &[]);
            assert!(st.underline, "prop 13 = {code} with flags & 0x10 must enable underline");
            assert_eq!(st.underline_style, style, "prop 13 = {code} must map to {style:?}");
        }

        // flags & 0x10 == 0: underline must remain false and underline_style untouched.
        let st_off = run_style(&make_span(0x8000_0000, Some(4)), 0, &defaults, &[]);
        assert!(!st_off.underline, "flags & 0x10 == 0 must keep underline false");
        assert_eq!(st_off.underline_style, Single, "flags & 0x10 == 0 must leave underline_style default");

        // None, 0, and undefined codes (11, 99): underline must remain false and style untouched.
        for bad in [None, Some(0u16), Some(11), Some(99)] {
            let st = run_style(&make_span(0x8000_0010, bad), 0, &defaults, &[]);
            assert!(!st.underline, "prop 13 = {bad:?} must keep underline false");
            assert_eq!(st.underline_style, Single, "prop 13 = {bad:?} must leave underline_style default");
        }

        // Corpus check: alps_or_jp_201.jtd must extract Dash-underlined runs.
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let path = std::path::Path::new(&dir).join("alps_or_jp_201.jtd");
            if let Ok(bytes) = std::fs::read(&path) {
                let flow = read(&bytes).unwrap().flow.unwrap();
                let dash_runs = flow
                    .body
                    .iter()
                    .filter_map(|b| match b {
                        Block::Paragraph(p) => Some(p.runs.iter()),
                        _ => None,
                    })
                    .flatten()
                    .filter(|r| r.style.underline && r.style.underline_style == Dash)
                    .count();
                assert!(dash_runs >= 4, "alps_or_jp_201.jtd must have >= 4 Dash underline runs, got {dash_runs}");
            }
        }
    }

    /// K0290-0x26-halfcell-indent.md T1 (R1): `0x26 unit == 0` indents (`left`/`right`/`first_line`)
    /// use the current section's half-cell width `(size * 127 + char_space) / 2`, update across
    /// `Segment::PageStyle` section switches, and preserve `*_chars` for DOCX roundtrip.
    #[test]
    fn k0290_r28b_t1_0x26_half_cell_indent() {
        let make_0x10_26 = |left: i16, right: i16, first: i16| -> Vec<u16> {
            let items: Vec<u16> = vec![0x0000, 0x0026, 5, 0, left as u16, right as u16, first as u16, 0, 0xffff, 0];
            let len = (items.len() + 7) as u16;
            let mut rec = vec![0x1c, 0x10, len];
            rec.extend_from_slice(&items);
            rec.extend([len, 0, 0x10, 0x1f]);
            rec
        };
        let mut units = Vec::new();
        // Para 0 (section 1: room=16919*360, cols=79 -> cell=154_198, half_cell=77_099 EMU): [0, 2, 0, 0]
        units.extend(make_0x10_26(2, 0, 0));
        units.extend([0x3042, 10]);
        // Para 1 (section 1): [0, 4, 0, 2]
        units.extend(make_0x10_26(4, 0, 2));
        units.extend([0x3044, 10]);
        // Section switch to PageLayoutStyle slot 1 (same room=16919*360, cols=60 -> cell=203_028, half_cell=101_514 EMU)
        units.extend([0x1c, 0x20, 12, 0, 16, 1, 0, 1, 12, 0, 0x20, 0x1f]);
        units.extend(make_0x10_26(2, 0, 0));
        units.extend([0x3046, 10]);

        let mut paper = vec![0x06u8];
        paper.extend_from_slice(&21_000u32.to_be_bytes());
        paper.extend_from_slice(&29_700u32.to_be_bytes());
        let mut margins = vec![0x00u8, 0xf8];
        for m in [2100u16, 1800, 2041, 2040, 3000] {
            margins.extend_from_slice(&m.to_be_bytes());
        }
        let mut rec_1006 = vec![0x1fu8, 0x00, 0x00];
        rec_1006.extend_from_slice(&423u16.to_be_bytes());
        rec_1006.extend_from_slice(&[0x00, 0x00, 0xff, 0xfe, 0x00, 0x01, 0xff, 0xfd, 0x03, 0x00, 0x02, 0x00, 0x0c, 0x00, 0x00]);
        let rec_100b = [0x82u8, 0x02, 0x0d, 0x00, 0x4f, 0x00, 0x04, 0x00, 0x00, 0x00, 0x08];
        let view = view_stream(&[
            (0x1001, &paper),
            (0x1002, &margins),
            (0x1006, &rec_1006),
            (0x100b, &rec_100b),
            (0x100d, &[0x02, 0x00, 40]),
        ]);

        // PageLayoutStyle slot 1: cols = 60 (0x003c)
        let name: Vec<u8> = [0x04u16, 0x0053, 0x0031, 0x0031, 0]
            .iter()
            .flat_map(|u| u.to_be_bytes())
            .collect();
        let mut slot_body = name;
        slot_body.extend([0x40, 0x0a, 0, 10, 0xc3, 0x00, 0x02, 0x0d, 0x00, 0x00, 0x3c, 0x40, 0x01, 0x00, 0xff, 0xff]);
        let mut pls = b"SsmgV.01".to_vec();
        pls.resize(0x114, 0);
        pls.extend([0x44, 0x44]);
        pls.extend((slot_body.len() as u16).to_be_bytes());
        pls.extend(slot_body);

        let flow = read(&ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units)),
            ibis_ooxml::cfb::Item::stream("DocumentViewStyles", view),
            ibis_ooxml::cfb::Item::stream("PageLayoutStyle", pls),
        ]))
        .unwrap()
        .flow
        .unwrap();

        let paras: Vec<_> = flow
            .body
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph(p) => Some(p),
                _ => None,
            })
            .collect();

        let p0 = paras.iter().find(|p| p.text().contains('あ')).expect("para 0");
        let p1 = paras.iter().find(|p| p.text().contains('い')).expect("para 1");
        let p2 = paras.iter().find(|p| p.text().contains('う')).expect("para 2");

        let half_s1 = (16_919i64 * 360 * 2 / 79) / 2;
        assert_eq!(p0.left, 2 * half_s1, "sec1 [0,2,0,0] left must be 2 * half_cell ({}), got {}", 2 * half_s1, p0.left);
        assert_eq!(p0.first_line, -2 * half_s1, "sec1 [0,2,0,0] first_line must cancel left");
        assert_eq!(p0.left + p0.first_line, 0);
        assert_eq!(p0.left_chars, Some(100), "left_chars preserved for DOCX roundtrip");
        assert_eq!(p0.first_line_chars, Some(-100), "first_line_chars preserved for DOCX roundtrip");

        assert_eq!(p1.left, 4 * half_s1, "sec1 [0,4,0,2] left must be 4 * half_cell");
        assert_eq!(p1.first_line, -2 * half_s1, "sec1 [0,4,0,2] first_line must be -2 * half_cell");
        assert_eq!(p1.left + p1.first_line, 2 * half_s1, "sec1 [0,4,0,2] first-line start must be 2 * half_cell");

        let half_s2 = (16_919i64 * 360 * 2 / 60) / 2;
        assert_eq!(p2.left, 2 * half_s2, "sec2 (cols=60) [0,2,0,0] left must use sec2 half_cell ({}), got {}", 2 * half_s2, p2.left);
        assert_eq!(p2.first_line, -2 * half_s2, "sec2 [0,2,0,0] first_line must cancel left");
    }

    /// K0290-prop130-a2-table-rows.md T1 (R1): in `Proportional130` (`0x1012=[1,0,0]`, `0x1013=[1,15,0]`),
    /// a `0x8f` table row with `0xa2=[1,1]` and fixed-mm `0x20` sets `CellAnchor::Bottom` and clamps up
    /// to `max(pitch, cell_max_size * 13 / 10)` (copy `c02`: `0x20=400`, `12 pt` -> `15.60 pt`), while
    /// rows without `0xa2=[1,1]` stay `CellAnchor::Top` and unclamped.
    #[test]
    fn k0290_r28c_t1_prop130_a2_table_rows() {
        use ibis_doc_model::{CellAnchor, ExactLineGrowMode, LineHeight, RowHeight};

        // 509575-like DVS: base_size = 370 (10.49 pt), line_gap = 111 -> pitch = 481 * 360 = 173_160 EMU (13.635 pt),
        // 0x1012 = [1, 0, 0], 0x1013 = [1, 15, 0] -> Proportional130.
        let mut body = Vec::new();
        for (tag, val) in [
            (0x1006u16, [0x1fu8, 0, 0, 0x01, 0x72, 0, 0x10, 0, 0x10, 0, 0, 0xff, 0xfd, 1, 0, 3, 1, 0, 0, 0, 0].as_slice()),
            (0x100bu16, [0xc3u8, 0x01, 0x00, 0x6f, 0x01, 0x00, 0x5a, 0x40, 0, 6, 1, 0, 0, 0x04, 0xf5].as_slice()),
            (0x1012u16, [0x01u8, 0x00, 0x00].as_slice()),
            (0x1013u16, [0x01u8, 0x0f, 0x00].as_slice()),
        ] {
            body.extend_from_slice(&tag.to_be_bytes());
            body.extend_from_slice(&(val.len() as u16).to_be_bytes());
            body.extend_from_slice(val);
        }
        let mut dvs = vec![0, 1, 0, 2, 0x10, 0];
        dvs.extend_from_slice(&(body.len() as u32).to_be_bytes());
        dvs.extend(body);

        let build_row = |feed: [u16; 4], a2: Option<[u16; 2]>, text: &str| {
            let mut items = vec![0x20, 4];
            items.extend(feed);
            if let Some([a, b]) = a2 {
                items.extend([0xa2, 2, a, b]);
            }
            items.extend([0x8f, 15, 100, 0, 3, 0x23, 0, 0, 45, 0x23, 0, 0, 45, 0x23, 0, 0, 0]);
            let len = (items.len() + 10) as u16;
            let mut u = vec![0x1c, 0x10, len, 0];
            u.extend(&items);
            u.extend([0xffff, 0, len, 0, 0x10, 0x1f]);
            u.extend([0x1c, 0x30, 12, 0, 0, 48, 0xff, 0, 12, 0, 0x30, 0x1f]);
            u.extend(text.encode_utf16());
            u.extend([0x1c, 0x30, 12, 0, 52, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
            u.push(0x0e);
            u
        };

        let mut units = Vec::new();
        // (a) 0xa2=[1,1], 0x20=[8,978] (27.72 pt > 15.60 pt)
        units.extend(build_row([8, 978, 8, 978], Some([1, 1]), "工事名"));
        // (b) 0xa2=[1,1], 0x20=[8,400] (11.34 pt < 15.60 pt) with 12 pt (423 mm100) text
        let b_start = units.len();
        units.extend(build_row([8, 400, 8, 400], Some([1, 1]), "工期"));
        let b_end = units.len();
        // (c) no 0xa2, 0x20=[8,400]
        units.extend(build_row([8, 400, 8, 400], None, "備考"));

        // Style stream: apply prop 2 = 423 (11.99 pt) + prop 20 enable bit (0x8000_0000) across the document.
        let mut style_bytes = Vec::new();
        let _ = (b_start, b_end);
        style_bytes.extend_from_slice(&[0xfe, 0x02, 0x02, 0x01, 0xa7, 0x14, 0x04, 0x80, 0x00, 0x00, 0x00, 0xff, 0x00]); // 1 unit
        style_bytes.push(0x00);
        style_bytes.extend_from_slice(&((units.len() - 1) as u32).to_be_bytes());

        let data = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture_with_styles(&units, &style_bytes)),
            ibis_ooxml::cfb::Item::stream("DocumentViewStyles", dvs),
        ]);
        let flow = read(&data).unwrap().flow.unwrap();
        assert_eq!(flow.exact_line_grow_mode, ExactLineGrowMode::Proportional130);
        let table = flow
            .body
            .iter()
            .find_map(|b| if let Block::Table(t) = b { Some(t) } else { None })
            .expect("table");
        assert_eq!(table.rows.len(), 3);

        // (a) 0xa2=[1,1], 0x20=[8,978] -> unclamped 978*360 + CellAnchor::Bottom
        assert_eq!(table.rows[0].height, RowHeight::Exact(978 * 360));
        assert_eq!(table.rows[0].cells[0].anchor, CellAnchor::Bottom, "(a) 0xa2=[1,1] tall row must be Bottom");

        // (b) 0xa2=[1,1], 0x20=[8,400] (11.34 pt) with 12 pt (size=1199) -> clamped to 1199*127*13/10 (~15.59 pt) + Bottom
        let expected_clamp = 1199i64 * 127 * 13 / 10;
        assert_eq!(table.rows[1].height, RowHeight::Exact(expected_clamp), "(b) 0xa2=[1,1] short row must clamp to 1.3*size");
        assert_eq!(table.rows[1].cells[0].anchor, CellAnchor::Bottom, "(b) 0xa2=[1,1] short row must be Bottom");
        let Block::Paragraph(p_b) = &table.rows[1].cells[0].blocks[0] else { panic!("cell para") };
        assert_eq!(p_b.line, LineHeight::Exact(expected_clamp), "(b) clamped cell_para.line must match row height");

        // (c) no 0xa2, 0x20=[8,400] -> unclamped 400*360 + CellAnchor::Top
        assert_eq!(table.rows[2].height, RowHeight::Exact(400 * 360));
        assert_eq!(table.rows[2].cells[0].anchor, CellAnchor::Top, "(c) row without 0xa2 must keep Top");
    }

    /// K0290-inline-0x406-cell-indent.md T1 (R1/R2): inline `REC 0x00 0x406` cell indents
    /// (`unit=0` section half-cell / `unit=1` 1/100 mm), first-wins precedence within a logical
    /// paragraph, multi-row continuation inheritance per `(left, right)` column until `<0a>` or
    /// bottom border (`own_borders[2]`), and `0x26` coexistence (0x26 remains ignored on `0x8f` rows).
    #[test]
    fn k0290_r29a_t1_inline_0x406_cell_indent() {
        // A4 (210mm), left=20mm, right=20mm -> text_width = 170mm = 6_120_000 EMU; columns=80 -> half_cell = 76_500 EMU.
        let mut body = Vec::new();
        for (tag, val) in [
            (0x1002u16, [0x00u8, 0x78, 0x0b, 0xb8, 0x0b, 0xb8, 0x07, 0xd0, 0x07, 0xd0, 0x00].as_slice()),
            (0x1006u16, [0x01u8, 0, 0, 0x01, 0x72].as_slice()),
            (0x100bu16, [0x80u8, 0x00, 0x50].as_slice()),
        ] {
            body.extend_from_slice(&tag.to_be_bytes());
            body.extend_from_slice(&(val.len() as u16).to_be_bytes());
            body.extend_from_slice(val);
        }
        let mut dvs = vec![0, 1, 0, 2, 0x10, 0];
        dvs.extend_from_slice(&(body.len() as u32).to_be_bytes());
        dvs.extend(body);

        let rec406 = |unit: u16, la: u16, ra: u16, lf: u16, rf: u16| -> Vec<u16> {
            vec![0x1c, 0x00, 21, 0, 0x56, 0, 0x406, 16, unit, la, 0, ra, 0, lf, 0, rf, 0, 21, 0, 0x00, 0x1f]
        };
        let build_row = |indent_26: Option<[u16; 5]>, bottom_left: bool, c0: &[u16], c1: &[u16]| -> Vec<u16> {
            let mut items = Vec::new();
            if let Some(ind) = indent_26 {
                items.extend([0x26, 5]);
                items.extend(ind);
            }
            let link0 = if bottom_left { 0x08 } else { 0x00 };
            // Points at positions 1, 50, 99 (final position = 100 == total); cells (1, 49) and (51, 99).
            items.extend([0x8f, 13, 100, 0, 0, 0x13, 0, link0, 47, 0x13, 0, 0, 47, 0x13, 0]);
            let len = (items.len() + 10) as u16;
            let mut u = vec![0x1c, 0x10, len, 0];
            u.extend(&items);
            u.extend([0xffff, 0, len, 0, 0x10, 0x1f]);
            u.extend([0x1c, 0x30, 12, 0, 1, 49, 0xff, 0, 12, 0, 0x30, 0x1f]);
            u.extend_from_slice(c0);
            u.extend([0x1c, 0x30, 12, 0, 51, 99, 0xff, 0, 12, 0, 0x30, 0x1f]);
            u.extend_from_slice(c1);
            u.push(0x0e);
            u
        };

        let mut units = Vec::new();
        // (a) Row 0: unit=0 la=3, ra=1, lf=0, no <0a>, no bottom border -> opens continuation on (0, 48)
        let mut r0_c0 = rec406(0, 3, 1, 0, 1);
        r0_c0.extend("あ".encode_utf16());
        units.extend(build_row(None, false, &r0_c0, &[]));
        // (a) Row 1: continuation row with mid-cell conflicting 0x406 (ignored) + trailing <0a> (closes)
        let mut r1_c0: Vec<u16> = "い".encode_utf16().collect();
        r1_c0.extend(rec406(0, 9, 5, 4, 5));
        r1_c0.extend("う".encode_utf16());
        r1_c0.push(0x0a);
        units.extend(build_row(None, false, &r1_c0, &[]));
        // (a) Row 2: fresh paragraph after Row 1's <0a> -> (0, 0, 0)
        let mut r2_c0: Vec<u16> = "え".encode_utf16().collect();
        r2_c0.push(0x0a);
        units.extend(build_row(None, false, &r2_c0, &[]));
        // (b) Row 3: multiple 0x406 in same cell -> first wins (la=7, ra=1, lf=2 beats la=5, ra=2, lf=3)
        let mut r3_c0 = rec406(0, 7, 1, 2, 1);
        r3_c0.extend(rec406(0, 5, 2, 3, 2));
        r3_c0.extend("お".encode_utf16());
        r3_c0.push(0x0a);
        units.extend(build_row(None, false, &r3_c0, &[]));
        // (c) Row 4: unit=1 la=0, lf=413 (509575 type), no <0a> -> Row 5 gets (0, 0, 0)
        let mut r4_c0 = rec406(1, 0, 0, 413, 0);
        r4_c0.extend("自".encode_utf16());
        units.extend(build_row(None, false, &r4_c0, &[]));
        let mut r5_c0: Vec<u16> = "至".encode_utf16().collect();
        r5_c0.push(0x0a);
        units.extend(build_row(None, false, &r5_c0, &[]));
        // (d) Row 6: unit=1 la=565, lf=0, NO <0a>, WITH bottom border (kifukojo type) -> Row 7 gets (0, 0, 0)
        let mut r6_c0 = rec406(1, 565, 0, 0, 0);
        r6_c0.extend("か".encode_utf16());
        units.extend(build_row(None, true, &r6_c0, &[]));
        let mut r7_c0: Vec<u16> = "き".encode_utf16().collect();
        r7_c0.push(0x0a);
        units.extend(build_row(None, false, &r7_c0, &[]));
        // (e) Row 8: 0x26 present on 0x8f row + 0x406 in cell 0, no 0x406 in cell 1 -> 0x26 ignored, only 0x406 applied
        let mut r8_c0 = rec406(0, 2, 0, 1, 0);
        r8_c0.extend("く".encode_utf16());
        r8_c0.push(0x0a);
        let mut r8_c1: Vec<u16> = "け".encode_utf16().collect();
        r8_c1.push(0x0a);
        units.extend(build_row(Some([0, 4, 2, 2, 0]), false, &r8_c0, &r8_c1));

        let data = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&units)),
            ibis_ooxml::cfb::Item::stream("DocumentViewStyles", dvs),
        ]);
        let flow = read(&data).unwrap().flow.unwrap();
        let table = flow
            .body
            .iter()
            .find_map(|b| if let Block::Table(t) = b { Some(t) } else { None })
            .expect("table");
        assert_eq!(table.rows.len(), 9);

        let cell_of = |row: usize, needle: &str| {
            table.rows[row]
                .cells
                .iter()
                .find(|c| matches!(c.blocks.first(), Some(Block::Paragraph(p)) if p.text().contains(needle)))
                .unwrap_or_else(|| panic!("row {row} cell containing {needle:?}"))
        };
        let cell_indents = |row: usize, needle: &str| {
            let Block::Paragraph(p) = &cell_of(row, needle).blocks[0] else { panic!("cell para") };
            assert_eq!((p.left_chars, p.right_chars, p.first_line_chars), (None, None, None));
            (p.left, p.first_line, p.right)
        };
        let h = (text_axis_width(&flow.page) * 2 / 80) / 2;
        // (a)
        assert_eq!(cell_indents(0, "あ"), (3 * h, -3 * h, h), "(a) row 0 start");
        assert_eq!(cell_indents(1, "い"), (3 * h, 0, h), "(a) row 1 continuation");
        assert_eq!(cell_indents(2, "え"), (0, 0, 0), "(a) row 2 after <0a>");
        // (b)
        assert_eq!(cell_indents(3, "お"), (7 * h, -5 * h, h), "(b) first 0x406 wins");
        // (c)
        assert_eq!(cell_indents(4, "自"), (0, 413 * 360, 0), "(c) unit=1 lf=413");
        assert_eq!(cell_indents(5, "至"), (0, 0, 0), "(c) next row unaffected");
        // (d)
        assert!(matches!(cell_of(6, "か").own_borders[2], Some(Some(_))), "(d) row 6 must have bottom border");
        assert_eq!(cell_indents(6, "か"), (565 * 360, -565 * 360, 0), "(d) unit=1 la=565");
        assert_eq!(cell_indents(7, "き"), (0, 0, 0), "(d) closed by bottom border");
        // (e)
        assert_eq!(cell_indents(8, "く"), (2 * h, -h, 0), "(e) 0x406 applied over ignored 0x26");
        assert_eq!(cell_indents(8, "け"), (0, 0, 0), "(e) cell without 0x406 ignores 0x26");
    }

    /// K0290-footnote-stream.md T1 (R1/R2): `Footnote` stream (`0xd87` entries up to `0x0d`,
    /// ignoring `0xffff` `"Note"` sentinel) + body `REC 0x00 0x187` reference with half-size
    /// top-aligned superscript mark + `NoteSeparator::Full`, while sentinel-only `Footnote`
    /// streams leave `footnotes` empty and defaults untouched.
    #[test]
    fn k0290_r29b_t1_footnote_stream() {
        use ibis_doc_model::{FlowAlign, LineHeight, NoteSeparator};

        let inline01 = |s: &str| -> Vec<u16> {
            let mut u = vec![0x1c, 0x01, 0x07, 0, 0, 1, 0x1d];
            u.extend(s.encode_utf16());
            u.extend([0x1e, 0x05, 0, 1, 0x1f]);
            u
        };
        let rec_ref = |id: u16| -> Vec<u16> {
            vec![0x1c, 0x00, 13, 0, 0x0e, 0, 0x187, 0x10, id, 13, 0, 0x00, 0x1f]
        };
        let rec_note = |id: u16| -> Vec<u16> {
            vec![0x1c, 0x00, 13, 0, 0x0f, 0, 0xd87, 0x30, id, 13, 0, 0x00, 0x1f]
        };

        // (a) Document with 1 real footnote (id=0 -> OOXML id=1) + sentinel 0xffff "Note"
        let mut doc_units: Vec<u16> = "本文".encode_utf16().collect();
        doc_units.extend(rec_ref(0));
        doc_units.extend(inline01("*1"));
        doc_units.push(0x0a);

        let mut fn_units = rec_note(0);
        fn_units.extend(inline01("*1"));
        fn_units.extend("　脚注本文".encode_utf16());
        fn_units.push(0x0d);
        fn_units.extend(rec_note(0xffff));
        fn_units.extend(inline01("Note"));

        let data = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&doc_units)),
            ibis_ooxml::cfb::Item::stream("Footnote", decode::fixture(&fn_units)),
        ]);
        let flow = read(&data).unwrap().flow.unwrap();
        assert_eq!(flow.footnotes.len(), 1, "sentinel 0xffff must be excluded");
        let note = &flow.footnotes[0];
        assert_eq!(note.id, 1, "JTD note_id=0 maps to OOXML id=1");
        assert!(note.custom_mark, "Ichitaro footnote uses custom_mark=true");
        let Block::Paragraph(np) = &note.blocks[0] else { panic!("note para") };
        assert_eq!(np.text(), "*1\u{3000}脚注本文");
        assert_eq!(np.align, FlowAlign::Left);
        if let Some(pitch) = flow.page.line_pitch {
            assert_eq!(np.line, LineHeight::Exact(pitch));
        }
        assert_eq!(flow.note_separators[0], NoteSeparator::Full);

        let Block::Paragraph(bp) = &flow.body[0] else { panic!("body para") };
        let ref_pos = bp
            .runs
            .iter()
            .position(|r| matches!(r.kind, FlowRunKind::NoteRef { endnote: false, id: 1 }))
            .expect("body NoteRef(1)");
        let mark_run = &bp.runs[ref_pos + 1];
        assert!(matches!(&mark_run.kind, FlowRunKind::Text(t) if t == "*1"), "mark run: {:?}", mark_run.kind);
        assert_eq!(mark_run.style.size, ICHITARO_DEFAULT_SIZE / 2, "half-size mark");
        assert!(mark_run.style.raise > 0, "top-aligned superscript raise > 0, got {}", mark_run.style.raise);

        // (b) Sentinel-only empty Footnote stream -> no footnotes, default separator untouched
        let mut empty_fn = rec_note(0xffff);
        empty_fn.extend(inline01("Note"));
        let plain_units: Vec<u16> = "本文のみ".encode_utf16().collect();
        let data_empty = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&plain_units)),
            ibis_ooxml::cfb::Item::stream("Footnote", decode::fixture(&empty_fn)),
        ]);
        let flow_empty = read(&data_empty).unwrap().flow.unwrap();
        assert!(flow_empty.footnotes.is_empty());
        assert_eq!(flow_empty.note_separators[0], NoteSeparator::Standard);
    }

    /// K0290-overlap-cell-and-0x4006-font.md T1 (R1/R2):
    /// (a) `table_candidates` clamps an overlapping `0x30` cell right edge (`prev.0 <= a < prev.1`)
    ///     instead of rejecting the row, while still rejecting out-of-order starts (`prev.0 > a`).
    /// (b) `PageLayoutStyle 0x4006` (`inner & 2 != 0`) overrides the document default font on both
    ///     opening `body_style` and mid-body `Segment::PageStyle` switches (and reverts when unset).
    #[test]
    fn k0290_r29c1_t1_overlap_cell_and_0x4006_font() {
        // (a) Overlapping trailing cell `(0x96, 0xc0)` followed by `(0xbe, 0xc0)` -> clamped to `(0x96, 0xbe)`.
        let rules = RuleLayout {
            points: vec![RulePoint {
                position: 0,
                flags: 0x23,
                link: 0,
                partial: 0,
                types: [1; 4],
                linked_types: [1; 4],
                colors: [Rgb::BLACK; 4],
                linked_colors: [Rgb::BLACK; 4],
            }],
        };
        let segs_overlap = vec![
            Segment::RowStart(0xc0),
            Segment::RowRules(rules.clone()),
            Segment::CellStart(0x04, 0x1c, None),
            Segment::Text("ならないこと".into()),
            Segment::CellStart(0x96, 0xc0, None),
            Segment::CellStart(0xbe, 0xc0, None),
            Segment::RowEnd,
        ];
        let out = table_candidates(segs_overlap);
        assert_eq!(out.len(), 1, "overlapping right-edge 0x30 must stay a single Segment::Table");
        let Segment::Table { cells, .. } = &out[0] else {
            panic!("expected Segment::Table, got {:?}", out[0]);
        };
        assert_eq!(cells.len(), 3);
        assert_eq!((cells[1].0, cells[1].1), (0x96, 0xbe), "prev cell right clamped to next cell left");
        assert_eq!((cells[2].0, cells[2].1), (0xbe, 0xc0));

        // Out-of-order start `(0x96, 0xc0)` followed by `(0x90, 0xc0)` (`prev.0 > a`) must still be rejected.
        let segs_backwards = vec![
            Segment::RowStart(0xc0),
            Segment::RowRules(rules),
            Segment::CellStart(0x04, 0x1c, None),
            Segment::Text("逆順".into()),
            Segment::CellStart(0x96, 0xc0, None),
            Segment::CellStart(0x90, 0xc0, None),
            Segment::RowEnd,
        ];
        let out_bad = table_candidates(segs_backwards);
        assert!(
            !out_bad.iter().any(|s| matches!(s, Segment::Table { .. })),
            "out-of-order 0x30 start must stay invalid"
        );

        // (b) Direct `page_style::read_style` checks for `0x4006` (`f2 == f1`, `f2 == 0xfffe`, mismatched `f2`).
        let s1 = page_style::read_style(&[(0x4006, &[0x00, 0x00, 0xdf, 0x00, 0x00, 0x01, 0x72, 0x00, 0x03, 0x00, 0x03, 0x00, 0x01, 0xff, 0xfd])]);
        assert_eq!(s1.font, Some(3), "0x4006 f2 == f1");
        let s2 = page_style::read_style(&[(0x4006, &[0x00, 0x00, 0x07, 0x00, 0x00, 0x01, 0x72, 0x00, 0x00, 0xff, 0xfe])]);
        assert_eq!(s2.font, Some(0), "0x4006 f2 == 0xfffe");
        let s3 = page_style::read_style(&[(0x4006, &[0x00, 0x00, 0x07, 0x00, 0x00, 0x01, 0x72, 0x00, 0x03, 0x00, 0x01])]);
        assert_eq!(s3.font, None, "0x4006 mismatched f2 must be ignored");

        // `read()` with DVS font = 0 (ＭＳ 明朝), PageStyle #1 `0x4006` font = 3 (ＭＳ ゴシック, f2=3),
        // PageStyle #2 `0x4006` font = 0 (ＭＳ 明朝, f2=0xfffe), and PageStyle #3 with mismatched f2=1 (ignored).
        let build_pls = |styles: &[Vec<(u16, Vec<u8>)>]| -> Vec<u8> {
            let mut out = Vec::new();
            out.extend_from_slice(b"SsmgV.01");
            out.resize(0x114, 0);
            for (idx, recs) in styles.iter().enumerate() {
                let start = 0x114 + idx * 0x100;
                if out.len() < start {
                    out.resize(start, 0);
                }
                let mut body = Vec::new();
                body.extend_from_slice(&1u16.to_be_bytes());
                body.extend_from_slice(&0u16.to_be_bytes());
                for (tag, val) in recs {
                    body.extend_from_slice(&tag.to_be_bytes());
                    body.extend_from_slice(&(val.len() as u16).to_be_bytes());
                    body.extend_from_slice(val);
                }
                body.extend_from_slice(&0xffffu16.to_be_bytes());
                out.extend_from_slice(&[0x44, 0x44]);
                out.extend_from_slice(&(body.len() as u16).to_be_bytes());
                out.extend_from_slice(&body);
            }
            out
        };
        let pls = build_pls(&[
            // Style #1: 0x4006 mask=0xdf, size=370 (0x0172), f1=3, f2=3
            vec![(0x4006, vec![0x00, 0x00, 0xdf, 0x00, 0x00, 0x01, 0x72, 0x00, 0x03, 0x00, 0x03, 0x00, 0x01, 0xff, 0xfd])],
            // Style #2: 0x4006 mask=0x07, size=370, f1=0, f2=0xfffe (valid)
            vec![(0x4006, vec![0x00, 0x00, 0x07, 0x00, 0x00, 0x01, 0x72, 0x00, 0x00, 0xff, 0xfe])],
            // Style #3: 0x4006 mask=0x07, size=370, f1=3, f2=1 (mismatched -> ignored, reverts to DVS 0)
            vec![(0x4006, vec![0x00, 0x00, 0x07, 0x00, 0x00, 0x01, 0x72, 0x00, 0x03, 0x00, 0x01])],
        ]);
        let fonts_raw = font::fixture(&[
            (0, "ＭＳ 明朝", 400, false),
            (1, "Times New Roman", 400, false),
            (3, "ＭＳ ゴシック", 400, false),
        ]);
        // 0x1006: mask=0x07, size=370, f1=0, f2=0 (wrapped in DocumentViewStyles 0x1000 container)
        let v1006 = [0x07u8, 0x00, 0x00, 0x01, 0x72, 0x00, 0x00, 0x00, 0x00];
        let mut body = Vec::new();
        body.extend_from_slice(&0x1006u16.to_be_bytes());
        body.extend_from_slice(&(v1006.len() as u16).to_be_bytes());
        body.extend_from_slice(&v1006);
        let mut dvs = vec![0x00, 0x01, 0x00, 0x02, 0x10, 0x00];
        dvs.extend_from_slice(&(body.len() as u32).to_be_bytes());
        dvs.extend_from_slice(&body);

        let ps_rec = |n: u16| -> Vec<u16> {
            vec![0x1c, 0x20, 12, 0, 16, n, 0, 1, 12, 0, 0x20, 0x1f]
        };
        let mut doc_units = ps_rec(1);
        doc_units.extend("一頁目".encode_utf16());
        doc_units.push(0x0a);
        doc_units.extend(ps_rec(2));
        doc_units.extend("二頁目".encode_utf16());
        doc_units.push(0x0a);
        doc_units.extend(ps_rec(3));
        doc_units.extend("三頁目".encode_utf16());
        doc_units.push(0x0a);

        let data = ibis_ooxml::cfb::write(&[
            ibis_ooxml::cfb::Item::stream("DocumentText", decode::fixture(&doc_units)),
            ibis_ooxml::cfb::Item::stream("DocumentViewStyles", dvs),
            ibis_ooxml::cfb::Item::stream("PageLayoutStyle", pls),
            ibis_ooxml::cfb::Item::stream("Font", fonts_raw),
        ]);
        let flow = read(&data).unwrap().flow.unwrap();
        assert_eq!(flow.styles.defaults_run.east_asian_font.as_deref(), Some("ＭＳ ゴシック"));
        let face_of = |needle: &str| -> Option<String> {
            flow.body.iter().find_map(|b| match b {
                Block::Paragraph(p) => p.runs.iter().find_map(|r| match &r.kind {
                    FlowRunKind::Text(t) if t.contains(needle) => r.style.east_asian_font.clone(),
                    _ => None,
                }),
                _ => None,
            })
        };
        assert_eq!(face_of("一頁目").as_deref(), Some("ＭＳ ゴシック"), "opening PageStyle #1 font");
        assert_eq!(face_of("二頁目").as_deref(), Some("ＭＳ 明朝"), "mid-body PageStyle #2 font (f2=0xfffe)");
        assert_eq!(face_of("三頁目").as_deref(), Some("ＭＳ 明朝"), "mismatched f2 reverts to DVS font");
    }

    /// K0290-prop12-shading-and-outline.md T1 (R1/R2):
    /// (a) `prop 12` (1..=100%) + `prop 16` (`0x00BBGGRR`, unset/0xffffffff = black) halftone blend
    ///     `((255*(100-d) + c*d) / 100) as u8`, ignoring 0 / >100 / 255.
    /// (b) `prop 10` & `prop 11` (both 1 byte `!= 0xff`) set whiteout text (`Rgb::WHITE`); `0xff` keeps normal color.
    /// (c) `0x30` cell with `left < right` and `prop 12 = 10` on its start unit sets `FlowCell::shading`,
    ///     while a zero-width cell stays unshaded.
    #[test]
    fn k0290_r29c2_t1_prop12_shading_and_outline() {
        use std::{collections::BTreeMap, sync::Arc};
        let defaults = FlowRunStyle::default();
        let eval = |props: BTreeMap<u8, Vec<u8>>| -> FlowRunStyle {
            let mut document = decode::decode(&decode::fixture(&[0x7532])).unwrap();
            document.styles[0].properties = Arc::new(props);
            run_style(&document, 0, &defaults, &[])
        };

        // (a) Halftone shading blend exact values (10% black, 60% #dddddd, 50% black, 100% BGR blue, invalid 0/106/255)
        let r_10 = eval(BTreeMap::from([(12, vec![10]), (20, vec![0x80, 0, 0, 0])]));
        assert_eq!(r_10.highlight, Some(Rgb::from_rgb(229, 229, 229)), "10% black -> 229");
        let r_60 = eval(BTreeMap::from([
            (12, vec![60]),
            (16, vec![0x00, 0xdd, 0xdd, 0xdd]),
            (20, vec![0x80, 0, 0, 0]),
        ]));
        assert_eq!(r_60.highlight, Some(Rgb::from_rgb(234, 234, 234)), "60% #dddddd -> 234");
        let r_50 = eval(BTreeMap::from([(12, vec![50]), (20, vec![0x80, 0, 0, 0])]));
        assert_eq!(r_50.highlight, Some(Rgb::from_rgb(127, 127, 127)), "50% black -> 127");
        let r_blue = eval(BTreeMap::from([
            (12, vec![100]),
            (16, vec![0x00, 0xff, 0x00, 0x00]), // Windows COLORREF 0x00BBGGRR -> pure blue
            (20, vec![0x80, 0, 0, 0]),
        ]));
        assert_eq!(r_blue.highlight, Some(Rgb::from_rgb(0, 0, 255)), "100% BGR 0x00ff0000 -> blue");
        for bad in [0u8, 106, 255] {
            let r_bad = eval(BTreeMap::from([(12, vec![bad]), (20, vec![0x80, 0, 0, 0])]));
            assert_eq!(r_bad.highlight, None, "prop 12 = {bad} must not shade");
        }

        // (b) prop 10/11 whiteout vs 0xff
        let r_bar = eval(BTreeMap::from([
            (10, vec![0x14]),
            (11, vec![0x10]),
            (12, vec![100]),
            (20, vec![0x80, 0, 1, 0]),
        ]));
        assert_eq!(r_bar.highlight, Some(Rgb::BLACK), "100% black bar highlight");
        assert_eq!(r_bar.color, Rgb::WHITE, "prop 10=0x14 & prop 11=0x10 -> white text");
        let r_nobar = eval(BTreeMap::from([
            (10, vec![0xff]),
            (11, vec![0xff]),
            (12, vec![100]),
            (20, vec![0x80, 0, 1, 0]),
        ]));
        assert_eq!(r_nobar.highlight, Some(Rgb::BLACK), "prop 12=100 keeps black highlight");
        assert_eq!(r_nobar.color, defaults.color, "prop 10/11 = 0xff keeps non-white text");
        let r_zero_outline = eval(BTreeMap::from([
            (10, vec![0]),
            (11, vec![0]),
            (12, vec![0xff]),
            (20, vec![0x80, 0, 0, 0]),
        ]));
        assert_eq!(r_zero_outline.highlight, None);
        assert_eq!(r_zero_outline.color, defaults.color, "prop 10/11 = 0 must not trigger whiteout");

        // (c) Direct `style_shading_rgb` + synthetic .jtd with `0x8f` row containing a shaded `0x30` cell (prop 12=10) + unshaded cell + zero-width shaded cell
        assert_eq!(
            style_shading_rgb(&BTreeMap::from([(12, vec![10]), (20, vec![0x80, 0, 0, 0])])),
            Some(Rgb::from_rgb(229, 229, 229))
        );
        assert_eq!(
            style_shading_rgb(&BTreeMap::from([(12, vec![10]), (20, vec![0, 0, 0, 0])])),
            None,
            "disabled enable flag must not shade"
        );
        let mut units: Vec<u16> = vec![
            0x1c, 0x10, 25, 0, 0x8f, 13, 100, 0, 0, 0x13, 0, 0, 47, 0x13, 0, 0, 47, 0x13, 0, 0xffff, 0, 25, 0, 0x10, 0x1f,
        ];
        let cell1_pos = units.len();
        units.extend([0x1c, 0x30, 12, 0, 0, 50, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("灰セル".encode_utf16());
        let cell2_pos = units.len();
        units.extend([0x1c, 0x30, 12, 0, 50, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.extend("白セル".encode_utf16());
        let cell3_pos = units.len();
        units.extend([0x1c, 0x30, 12, 0, 100, 100, 0xff, 0, 12, 0, 0x30, 0x1f]);
        units.push(0x0e);

        // Build TextV.01 substream with StyleSpan:
        // [0..cell1_pos): default
        // [cell1_pos..cell2_pos): prop 12 = 10, prop 20 = 0x80000000
        // [cell2_pos..cell3_pos): prop 12 = 0xff, prop 20 = 0
        // [cell3_pos..units.len()): prop 12 = 10, prop 20 = 0x80000000 (zero-width cell -> must not shade!)
        let mut sub = b"TextV.01".to_vec();
        sub.extend_from_slice(&(units.len() as u32).to_be_bytes());
        for &u in &units {
            sub.extend_from_slice(&u.to_be_bytes());
        }
        let push_run_len = |buf: &mut Vec<u8>, n: usize| {
            if n == 0 { return; }
            buf.push(0);
            buf.extend_from_slice(&(n as u32).to_be_bytes());
        };
        push_run_len(&mut sub, cell1_pos);
        // Set prop 12=10, prop 20=0x80000000 at cell1_pos (consumes 1 unit), then remaining cell1 units
        sub.extend_from_slice(&[0xfe, 12, 1, 10, 20, 4, 0x80, 0, 0, 0, 0xff, 0]);
        push_run_len(&mut sub, cell2_pos - cell1_pos - 1);
        // Clear at cell2_pos
        sub.extend_from_slice(&[0xfe, 12, 1, 0xff, 20, 4, 0, 0, 0, 0, 0xff, 0]);
        push_run_len(&mut sub, cell3_pos - cell2_pos - 1);
        // Set prop 12=10 on zero-width cell3
        sub.extend_from_slice(&[0xfe, 12, 1, 10, 20, 4, 0x80, 0, 0, 0, 0xff, 0]);
        push_run_len(&mut sub, units.len() - cell3_pos - 1);
        sub.push(0xff);

        // Wrap single substream in SsmgV.01 container
        let block_size = 256usize;
        let blocks = sub.len().div_ceil(block_size);
        let mut ssmg = b"SsmgV.01".to_vec();
        ssmg.extend_from_slice(&1u32.to_be_bytes());
        ssmg.extend_from_slice(&(block_size as u32).to_be_bytes());
        ssmg.extend_from_slice(&(blocks as u32).to_be_bytes());
        ssmg.extend_from_slice(&sub);
        ssmg.resize(20 + blocks * block_size, 0);
        ssmg.extend_from_slice(&0u32.to_be_bytes()); // stream index 0
        ssmg.extend_from_slice(&0u32.to_be_bytes()); // reserved
        ssmg.extend_from_slice(&(sub.len() as u32).to_be_bytes());
        ssmg.extend_from_slice(&(blocks as u32).to_be_bytes());
        ssmg.extend_from_slice(&(blocks as u32).to_be_bytes());
        for bid in 0..blocks as u32 {
            ssmg.extend_from_slice(&bid.to_be_bytes());
        }
        ssmg.extend_from_slice(&0u32.to_be_bytes());

        let data = ibis_ooxml::cfb::write(&[ibis_ooxml::cfb::Item::stream("DocumentText", ssmg)]);
        let flow = read(&data).unwrap().flow.unwrap();
        let table = flow.body.iter().find_map(|b| match b {
            Block::Table(t) => Some(t),
            _ => None,
        }).expect("0x8f table");
        assert_eq!(table.rows[0].cells.len(), 2, "zero-width cell dropped");
        assert_eq!(
            table.rows[0].cells[0].shading,
            Some(Rgb::from_rgb(229, 229, 229)),
            "0x30 cell with prop 12=10 gets 10% black shading"
        );
        assert_eq!(table.rows[0].cells[1].shading, None, "unshaded 0x30 cell stays None");
    }

    #[test]
    fn k0290_table_rule_width_em16() {
        // 1. Direct formula checks (R1): em / 16, fallback 7_620 for size == 0.
        assert_eq!(rule_base_width(0), 7_620);
        assert_eq!(rule_base_width(800), 6_350);
        assert_eq!(rule_base_width(1050), 8_334);
        assert_eq!(rule_base_width(1200), 9_525);
        assert_eq!(rule_base_width(1494), 11_858);
        assert_eq!(rule_base_width(2001), 15_882);

        // 2. Multiplier checks via typed_border (R2): kind 1/2/3/16 and floor 1.
        let base_12 = FlowBorder {
            width: rule_base_width(1200),
            color: Rgb::BLACK,
            style: BorderStyle::Single,
            space: 0,
            art: None,
            auto: false,
            theme: None,
        };
        assert_eq!(typed_border(base_12, 1, Rgb::BLACK).width, 9_525);
        assert_eq!(typed_border(base_12, 2, Rgb::BLACK).width, 19_050);
        assert_eq!(typed_border(base_12, 3, Rgb::BLACK).width, 28_575);
        assert_eq!(typed_border(base_12, 16, Rgb::BLACK).width, 3_175);
        let tiny = FlowBorder { width: 1, ..base_12 };
        assert_eq!(typed_border(tiny, 16, Rgb::BLACK).width, 1);

        // 3. Synthetic JTD with DVS 0x1006 = 423 (11.99 pt) and a 0x8f table having cell borders.
        let make_jtd_with_size = |sz_mm: u32| -> Vec<u8> {
            let mut units: Vec<u16> = vec![
                0x1c, 0x10, 25, 0, 0x8f, 13, 100, 0, 0, 0x13, 0, 0, 47, 0x13, 0, 0, 47, 0x13, 0, 0xffff, 0, 25, 0, 0x10, 0x1f,
            ];
            units.extend([0x1c, 0x30, 12, 0, 0, 50, 0xff, 0, 12, 0, 0x30, 0x1f]);
            units.extend("枠".encode_utf16());
            units.push(0x0e);

            let mut sub = b"TextV.01".to_vec();
            sub.extend_from_slice(&(units.len() as u32).to_be_bytes());
            for &u in &units {
                sub.extend_from_slice(&u.to_be_bytes());
            }
            sub.push(0);
            sub.extend_from_slice(&(units.len() as u32).to_be_bytes());
            sub.push(0xff);

            let block_size = 256usize;
            let blocks = sub.len().div_ceil(block_size);
            let mut ssmg = b"SsmgV.01".to_vec();
            ssmg.extend_from_slice(&1u32.to_be_bytes());
            ssmg.extend_from_slice(&(block_size as u32).to_be_bytes());
            ssmg.extend_from_slice(&(blocks as u32).to_be_bytes());
            ssmg.extend_from_slice(&sub);
            ssmg.resize(20 + blocks * block_size, 0);
            ssmg.extend_from_slice(&0u32.to_be_bytes());
            ssmg.extend_from_slice(&0u32.to_be_bytes());
            ssmg.extend_from_slice(&(sub.len() as u32).to_be_bytes());
            ssmg.extend_from_slice(&(blocks as u32).to_be_bytes());
            ssmg.extend_from_slice(&(blocks as u32).to_be_bytes());
            for bid in 0..blocks as u32 {
                ssmg.extend_from_slice(&bid.to_be_bytes());
            }
            ssmg.extend_from_slice(&0u32.to_be_bytes());

            // Minimal DocumentViewStyles with 0x1006 mask=0x01 + sz_mm (u32 BE).
            let mut rec = Vec::new();
            rec.extend_from_slice(&0x1006u16.to_be_bytes());
            rec.extend_from_slice(&5u16.to_be_bytes());
            rec.push(0x01);
            rec.extend_from_slice(&sz_mm.to_be_bytes());
            let mut dvs = vec![0u8, 1, 0, 2, 0x10, 0];
            dvs.extend_from_slice(&(rec.len() as u32).to_be_bytes());
            dvs.extend_from_slice(&rec);

            ibis_ooxml::cfb::write(&[
                ibis_ooxml::cfb::Item::stream("DocumentText", ssmg),
                ibis_ooxml::cfb::Item::stream("DocumentViewStyles", dvs),
            ])
        };

        let table_border_widths = |flow: &ibis_doc_model::FlowDocument| -> Vec<i64> {
            let mut widths = Vec::new();
            for block in &flow.body {
                if let Block::Table(t) = block {
                    for row in &t.rows {
                        for cell in &row.cells {
                            for side in cell.borders.iter().flatten() {
                                widths.push(side.width);
                            }
                        }
                        for line in &row.lines {
                            widths.push(line.border.width);
                        }
                    }
                }
            }
            widths.sort_unstable();
            widths.dedup();
            widths
        };

        // 12 pt (423 -> 1199 hundredth-pt -> 9517 EMU) and 15 pt (527 -> 1494 -> 11858 EMU).
        let flow_12 = read(&make_jtd_with_size(423)).unwrap().flow.unwrap();
        let w12 = table_border_widths(&flow_12);
        assert!(
            w12.iter().any(|&w| (9_400..=9_600).contains(&w)),
            "12pt synthetic 0x8f table must scale thin rule width to em/16 (~9517 EMU), got {w12:?}"
        );
        let flow_15 = read(&make_jtd_with_size(527)).unwrap().flow.unwrap();
        let w15 = table_border_widths(&flow_15);
        assert!(
            w15.iter().any(|&w| (11_800..=12_000).contains(&w)),
            "15pt synthetic 0x8f table must scale thin rule width to em/16 (~11858 EMU), got {w15:?}"
        );

        // Real corpus checks (when ICHITARO_CORPUS_DIR is set).
        if let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") {
            let dir = std::path::Path::new(&dir);
            let load_widths = |name: &str| {
                let bytes = std::fs::read(dir.join(name)).expect(name);
                let flow = read(&bytes).unwrap().flow.unwrap();
                table_border_widths(&flow)
            };

            // 12 pt document with thin (kind=1) and extra-thick (kind=3) rules.
            let w_rirekisyo = load_widths("city_akita_lg_jp_shiteiisi_rirekisyo.jtd");
            assert!(
                w_rirekisyo.iter().any(|&w| (9_400..=9_600).contains(&w)),
                "shiteiisi_rirekisyo thin rule must be ~9517 EMU, got {w_rirekisyo:?}"
            );
            assert!(
                w_rirekisyo.iter().any(|&w| (28_200..=28_800).contains(&w)),
                "shiteiisi_rirekisyo thick(kind=3) rule must be ~28551 EMU, got {w_rirekisyo:?}"
            );

            // 15 pt document.
            let w_15 = load_widths("mext_go_jp_1242588_007.jtd");
            assert!(
                w_15.iter().any(|&w| (11_800..=12_000).contains(&w)),
                "mext_1242588_007 thin rule must be ~11858 EMU, got {w_15:?}"
            );

            // PLS 0x4006 override document (DVS 12 pt, PLS 0x4006 10.01/10.49 pt).
            let w_pls = load_widths("police_pref_hokkaido_lg_jp_3-2.jtdc");
            assert!(
                w_pls.iter().any(|&w| (7_900..=8_400).contains(&w))
                    && !w_pls.iter().any(|&w| (9_400..=9_600).contains(&w)),
                "police_3-2 must follow PLS 0x4006 (10~10.5pt -> ~7945..8326 EMU), not DVS 12pt, got {w_pls:?}"
            );

            // Cell text is 9 pt, DVS section base size is 12 pt -> must follow section base size.
            let w_alps = load_widths("alps_or_jp_127.jtd");
            assert!(
                w_alps.iter().any(|&w| (9_400..=9_600).contains(&w)),
                "alps_127 must follow section base size 12pt (~9517 EMU), not 9pt cell text, got {w_alps:?}"
            );
        }
    }

    #[test]
    fn k0290_r30c1_t1_fdm_vector_corpus() {
        let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") else { return };
        let dir = std::path::Path::new(&dir);
        let collect_shapes = |name: &str| -> Vec<ibis_doc_model::model::Shape> {
            let bytes = std::fs::read(dir.join(name)).expect(name);
            let flow = read(&bytes).unwrap().flow.unwrap();
            let mut out = Vec::new();
            for block in &flow.body {
                match block {
                    Block::Paragraph(p) => {
                        for r in &p.runs {
                            if let FlowRunKind::Shape(s) = &r.kind {
                                out.push((**s).clone());
                            }
                        }
                    }
                    Block::Table(t) => {
                        for row in &t.rows {
                            for cell in &row.cells {
                                for cb in &cell.blocks {
                                    if let Block::Paragraph(p) = cb {
                                        for r in &p.runs {
                                            if let FlowRunKind::Shape(s) = &r.kind {
                                                out.push((**s).clone());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            out
        };

        // 1. jukyoshinseisho3: 35 figure frames (0x0160 lines, 0x0660 rects, 0x0b60 4-line group -> 38 shapes total),
        //    including negative offset_x frames.
        let jukyo = collect_shapes("city_akita_lg_jp_jukyoshinseisho3.jtd");
        assert!(
            jukyo.len() >= 38,
            "jukyoshinseisho3 must restore >= 38 FDMVector shapes, got {}",
            jukyo.len()
        );
        assert!(
            jukyo.iter().any(|s| s.floating.as_ref().is_some_and(|f| f.offset_x < 0)),
            "jukyoshinseisho3 must preserve negative offset_x without clamping to 0"
        );

        // 2. 001189433: red circles (0x0460, Rgb(255,0,0), Fill::None, left-margin clipped in Round 30C-2).
        let moj = collect_shapes("houmukyoku_moj_go_jp_001189433.jtdc");
        let red_ellipses = moj
            .iter()
            .filter(|s| {
                matches!(
                    &s.kind,
                    ibis_doc_model::model::ShapeKind::Auto(a)
                        if a.fill == ibis_doc_model::drawing::Fill::None
                            && a.stroke.as_ref().is_some_and(|st| st.color == ibis_doc_model::drawing::Color::opaque(Rgb::from_rgb(255, 0, 0)))
                ) && s.floating.as_ref().is_some_and(|f| f.offset_x == 0)
            })
            .count();
        assert_eq!(red_ellipses, 2, "001189433 must have 2 red unfilled left-clipped arcs");

        // 3. y-17: 2 lines (one with negative offset_x).
        let y17 = collect_shapes("mhlw_go_jp_y-17.jtd");
        let y17_lines = y17
            .iter()
            .filter(|s| matches!(&s.kind, ibis_doc_model::model::ShapeKind::Line(_)))
            .count();
        assert_eq!(y17_lines, 2, "y-17 must have 2 Line shapes");
        assert!(
            y17.iter().any(|s| s.floating.as_ref().is_some_and(|f| f.offset_x < 0)),
            "y-17 Frame #39 must keep negative offset_x"
        );
    }

    #[test]
    fn k0290_r30c2_t1_fdm_vector_corpus() {
        let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") else { return };
        let dir = std::path::Path::new(&dir);
        let collect_body_and_box_shapes = |name: &str| -> (Vec<ibis_doc_model::model::Shape>, Vec<ibis_doc_model::model::Shape>) {
            let bytes = std::fs::read(dir.join(name)).expect(name);
            let flow = read(&bytes).unwrap().flow.unwrap();
            let mut body_shapes = Vec::new();
            let mut box_shapes = Vec::new();
            let walk_blocks = |blocks: &[Block], dst: &mut Vec<ibis_doc_model::model::Shape>, nested: Option<&mut Vec<ibis_doc_model::model::Shape>>| {
                let mut nested = nested;
                for block in blocks {
                    if let Block::Paragraph(p) = block {
                        for r in &p.runs {
                            if let FlowRunKind::Shape(s) = &r.kind {
                                if let Some(ref mut n_dst) = nested {
                                    if let Some(tb) = s.text_body() {
                                        if let Some(fb) = tb.flow_blocks() {
                                            for bb in fb {
                                                match bb {
                                                    Block::Paragraph(bp) => {
                                                        for br in &bp.runs {
                                                            if let FlowRunKind::Shape(bs) = &br.kind {
                                                                n_dst.push((**bs).clone());
                                                            }
                                                        }
                                                    }
                                                    Block::Table(bt) => {
                                                        for row in &bt.rows {
                                                            for cell in &row.cells {
                                                                for cb in &cell.blocks {
                                                                    if let Block::Paragraph(cp) = cb {
                                                                        for br in &cp.runs {
                                                                            if let FlowRunKind::Shape(bs) = &br.kind {
                                                                                n_dst.push((**bs).clone());
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                dst.push((**s).clone());
                            }
                        }
                    }
                }
            };
            walk_blocks(&flow.body, &mut body_shapes, Some(&mut box_shapes));
            (body_shapes, box_shapes)
        };

        let has_cubic = |s: &ibis_doc_model::model::Shape| -> bool {
            matches!(
                &s.kind,
                ibis_doc_model::model::ShapeKind::Auto(a)
                    if matches!(
                        &a.geometry,
                        ibis_doc_model::drawing::Geometry::Formula(f)
                            if f.def.paths.iter().any(|p| p.ops.iter().any(|op| matches!(op, ibis_doc_model::shape_geometry::PathOp::CubicTo(..))))
                    )
            )
        };

        // 1. noin1-2: 4 cubic Bezier curly braces (0x0960) + Frame #0 opaque white fill (LayoutBox 0x0403).
        let (noin1_body, _) = collect_body_and_box_shapes("city_akita_lg_jp_noin1-2.jtd");
        let noin1_beziers = noin1_body.iter().filter(|s| has_cubic(s)).count();
        assert_eq!(noin1_beziers, 4, "noin1-2 must restore 4 0x0960 cubic Bezier shapes, got {noin1_beziers}");
        let noin1_white_boxes = noin1_body
            .iter()
            .filter(|s| {
                s.text_body().is_some()
                    && matches!(
                        &s.kind,
                        ibis_doc_model::model::ShapeKind::Auto(a)
                            if a.fill == ibis_doc_model::drawing::Fill::Solid(ibis_doc_model::drawing::Color::opaque(Rgb::from_rgb(255, 255, 255)))
                    )
            })
            .count();
        assert_eq!(noin1_white_boxes, 2, "noin1-2 LayoutBox frames (#0/#5) must have opaque white fill from 0x0403, got {noin1_white_boxes}");
        let (alps_body, _) = collect_body_and_box_shapes("alps_or_jp_115.jtd");
        let alps_filled_boxes = alps_body
            .iter()
            .filter(|s| {
                s.text_body().is_some()
                    && matches!(&s.kind, ibis_doc_model::model::ShapeKind::Auto(a) if a.fill != ibis_doc_model::drawing::Fill::None)
            })
            .count();
        assert_eq!(alps_filled_boxes, 0, "alps_115 LayoutBox (0x0403 fill_enabled=0) must remain Fill::None");

        // 2. noin2-2: 4 body 0x0960 Beziers + 3 layout_data 0 unfilled circles inside LayoutBoxText.
        let (noin2_body, noin2_box) = collect_body_and_box_shapes("city_akita_lg_jp_noin2-2.jtd");
        let noin2_beziers = noin2_body.iter().filter(|s| has_cubic(s)).count();
        assert_eq!(noin2_beziers, 4, "noin2-2 must restore 4 body 0x0960 Bezier shapes, got {noin2_beziers}");
        let noin2_circles = noin2_box
            .iter()
            .filter(|s| {
                matches!(
                    &s.kind,
                    ibis_doc_model::model::ShapeKind::Auto(a)
                        if a.geometry == ibis_doc_model::drawing::Geometry::Ellipse
                            && a.fill == ibis_doc_model::drawing::Fill::None
                )
            })
            .count();
        assert_eq!(noin2_circles, 3, "noin2-2 must restore 3 layout_data 0 unfilled circles in LayoutBoxText, got {noin2_circles}");

        // 3. 509549: 0x0a60 white-filled arrow (Fill::Solid(WHITE) + PathFill::Norm).
        let (f509549, _) = collect_body_and_box_shapes("pref_fukushima_lg_jp_509549.jtd");
        let white_arrows = f509549
            .iter()
            .filter(|s| {
                matches!(
                    &s.kind,
                    ibis_doc_model::model::ShapeKind::Auto(a)
                        if a.fill == ibis_doc_model::drawing::Fill::Solid(ibis_doc_model::drawing::Color::opaque(Rgb::from_rgb(255, 255, 255)))
                            && matches!(
                                &a.geometry,
                                ibis_doc_model::drawing::Geometry::Formula(f)
                                    if f.def.paths.first().is_some_and(|p| p.fill == ibis_doc_model::shape_geometry::PathFill::Normal)
                            )
                )
            })
            .count();
        assert_eq!(white_arrows, 1, "509549 must restore 1 white-filled 0x0a60 arrow, got {white_arrows}");

        // 4. 001365861: red circle clipped at left margin (offset_x == 0, FormulaGeometry with CubicTo, Fill::None).
        let (moj, _) = collect_body_and_box_shapes("houmukyoku_moj_go_jp_001365861.jtdc");
        let clipped_red = moj
            .iter()
            .filter(|s| {
                has_cubic(s)
                    && matches!(
                        &s.kind,
                        ibis_doc_model::model::ShapeKind::Auto(a)
                            if a.fill == ibis_doc_model::drawing::Fill::None
                                && a.stroke.as_ref().is_some_and(|st| st.color == ibis_doc_model::drawing::Color::opaque(Rgb::from_rgb(255, 0, 0)))
                    )
                    && s.floating.as_ref().is_some_and(|f| f.offset_x == 0)
            })
            .count();
        assert_eq!(clipped_red, 1, "001365861 must restore 1 left-margin-clipped red arc (offset_x == 0), got {clipped_red}");
    }

    /// K0290 Round 31A (`K0290-object-sheets-pagebreak.md` T1): ObjectSheets boundaries insert
    /// `FlowRunKind::PageBreak` (preserving `#80 A03` sheet order, avoiding a leading blank page
    /// when the body has no visible content, and leaving unplaced `LayoutBoxText` unchanged).
    #[test]
    fn k0290_r31a_object_sheets_pagebreak_separation() {
        let count_page_breaks = |body: &[Block]| -> usize {
            body.iter()
                .filter_map(|b| match b {
                    Block::Paragraph(p) => Some(p.runs.iter().filter(|r| matches!(r.kind, FlowRunKind::PageBreak)).count()),
                    _ => None,
                })
                .sum()
        };
        let starts_with_page_break = |body: &[Block]| -> bool {
            matches!(
                body.first(),
                Some(Block::Paragraph(p)) if p.runs.first().is_some_and(|r| matches!(r.kind, FlowRunKind::PageBreak))
            )
        };
        let block_texts = |body: &[Block]| -> Vec<String> {
            body.iter()
                .filter_map(|b| match b {
                    Block::Paragraph(p) => {
                        let s: String = p
                            .runs
                            .iter()
                            .filter_map(|r| match &r.kind {
                                FlowRunKind::Text(t) => Some(t.as_str()),
                                _ => None,
                            })
                            .collect();
                        Some(s)
                    }
                    _ => None,
                })
                .collect()
        };

        // 1. Body + 2 ObjectSheets: 2 PageBreaks (body|sheet1 and sheet1|sheet2), all texts in order.
        let multi = sheet_container(Some(&[0x7532]), &[("DOCS_0000", &[0x4e59]), ("DOCS_0001", &[0x4e19])]);
        let multi_body = body_of(&multi);
        assert_eq!(count_page_breaks(&multi_body), 2, "body + 2 sheets must have 2 PageBreaks");
        assert!(!starts_with_page_break(&multi_body), "must not start with a leading PageBreak");
        let joined = block_texts(&multi_body).join("|");
        let i_a = joined.find('甲').expect("甲");
        let i_b = joined.find('乙').expect("乙");
        let i_c = joined.find('丙').expect("丙");
        assert!(i_a < i_b && i_b < i_c, "sheet order must be preserved: {joined}");

        // 2. Empty body (`NO_VISIBLE_CONTENT`) + 2 ObjectSheets: no leading PageBreak, only 1 between sheet1 and sheet2.
        let empty_root = sheet_container(Some(&[10]), &[("DOCS_0000", &[0x4e59]), ("DOCS_0001", &[0x4e19])]);
        let empty_body = body_of(&empty_root);
        assert!(!starts_with_page_break(&empty_body), "empty body + sheets must not emit a leading blank page");
        assert_eq!(count_page_breaks(&empty_body), 1, "empty body + 2 sheets must have exactly 1 PageBreak between the 2 sheets");
        let empty_joined = block_texts(&empty_body).join("|");
        assert!(empty_joined.find('乙').unwrap() < empty_joined.find('丙').unwrap(), "sheet order: {empty_joined}");

        // 3. Unplaced LayoutBoxText: no PageBreak inserted (still joined as a new paragraph).
        let unplaced_box = layout_container(&[0x7532], &[(0, &[0x4e59])]);
        let unplaced_body = body_of(&unplaced_box);
        assert_eq!(count_page_breaks(&unplaced_body), 0, "unplaced LayoutBoxText must not insert PageBreak");
        let unplaced_joined = block_texts(&unplaced_body).join("|");
        assert!(unplaced_joined.contains('甲') && unplaced_joined.contains('乙'), "unplaced box text preserved: {unplaced_joined}");

        // 4. R3: `0x10` paragraph alignment on the body's last paragraph does not leak into sheet 1.
        let centered_body: Vec<u16> = vec![0x1c, 0x10, 0x0e, 0, 0x24, 2, 1, 0, 0xffff, 0, 0x0e, 0, 0x10, 0x1f, 0x7532];
        let reset_doc = sheet_container(Some(&centered_body), &[("DOCS_0000", &[0x4e59])]);
        let reset_body = body_of(&reset_doc);
        let sheet_para = reset_body
            .iter()
            .find_map(|b| match b {
                Block::Paragraph(p)
                    if p.runs.iter().any(|r| matches!(&r.kind, FlowRunKind::Text(t) if t.contains('乙'))) =>
                {
                    Some(p)
                }
                _ => None,
            })
            .expect("sheet 1 paragraph");
        assert_eq!(sheet_para.align, ibis_doc_model::FlowAlign::Justify, "sheet 1 must reset to default alignment after PageBreak");
    }

    /// K0290 Round 31A (`K0290-object-sheets-pagebreak.md` T1 #4): real multi-sheet corpus documents
    /// (`okhotsk_解散届`, `police_2-8`, `police_2-1`) separate the front sheet from following sheets
    /// with `FlowRunKind::PageBreak`.
    #[test]
    fn k0290_r31a_corpus_object_sheets_pagebreak() {
        let Ok(dir) = std::env::var("ICHITARO_CORPUS_DIR") else {
            return;
        };
        let split_pages = |name: &str| -> Vec<String> {
            let bytes = std::fs::read(std::path::Path::new(&dir).join(name)).expect(name);
            let flow = read(&bytes).unwrap().flow.unwrap();
            let mut pages = vec![String::new()];
            for block in &flow.body {
                match block {
                    Block::Paragraph(p) => {
                        for r in &p.runs {
                            match &r.kind {
                                FlowRunKind::Text(t) => pages.last_mut().unwrap().push_str(t),
                                FlowRunKind::PageBreak => pages.push(String::new()),
                                _ => {}
                            }
                        }
                    }
                    Block::Table(t) => {
                        for row in &t.rows {
                            for cell in &row.cells {
                                for cb in &cell.blocks {
                                    if let Block::Paragraph(cp) = cb {
                                        for r in &cp.runs {
                                            if let FlowRunKind::Text(txt) = &r.kind {
                                                pages.last_mut().unwrap().push_str(txt);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            pages
        };

        // 1. okhotsk_解散届: front sheet has 決議書, next sheet has 注2）この様式の内容 on a separate page.
        let kaisan = split_pages("okhotsk_pref_hokkaido_lg_jp_解散届.jtd");
        assert!(kaisan.len() >= 2, "okhotsk_解散届 must have PageBreak between sheets, got {} segments", kaisan.len());
        assert!(kaisan[0].contains("決議書"), "front sheet must contain 決議書");
        assert!(!kaisan[0].contains("注2）この様式の内容"), "sheet 2 text must not bleed onto front sheet");
        assert!(kaisan[1..].iter().any(|p| p.contains("注2）この様式の内容")), "sheet 2 must be preserved on a later page");

        // 2. police_2-8: front sheet has 記載要領, next sheet has 別記第７号様式 on a separate page.
        let p28 = split_pages("police_pref_hokkaido_lg_jp_2-8.jtd");
        assert!(p28.len() >= 2, "police_2-8 must have PageBreak between sheets, got {} segments", p28.len());
        assert!(p28[0].contains("記載要領"), "front sheet must contain 記載要領");
        assert!(!p28[0].contains("別記第７号様式"), "sheet 2 heading must not bleed onto front sheet");
        assert!(p28[1..].iter().any(|p| p.contains("別記第７号様式")), "sheet 2 must be preserved on a later page");

        // 3. police_2-1: front sheet (記載要領) separated from following sheets by PageBreak.
        let p21 = split_pages("police_pref_hokkaido_lg_jp_2-1.jtd");
        assert!(p21.len() >= 2, "police_2-1 must have PageBreak between sheets, got {} segments", p21.len());
        assert!(p21[0].contains("記載要領"), "front sheet must contain 記載要領");
        assert!(!p21[0].contains("規格は、Ａ列４番縦長とする。"), "sheet 2 text must not bleed onto front sheet");
        assert!(p21[1..].iter().any(|p| p.contains("規格は、Ａ列４番縦長とする。")), "following sheets must be preserved on later pages");
    }
}
