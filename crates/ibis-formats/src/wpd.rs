// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Clean-room pure-Rust WordPerfect 6.x (`.wpd` / `.wp6`) importer producing editable DOCX (#377).
//!
//! Specification reference: public Corel WordPerfect 6.x/7–X9 binary container structure
//! (`\xFFWPC` prefix header, product type 1, file type 10, major version 2, prefix packet index,
//! document area single-byte / fixed-length `0xF0..=0xFF` / variable-length `0xD0..=0xEF` functions,
//! WP character sets 0–14, and embedded WPG 2.0 graphics via [`crate::wpg`]).
//! Zero external C/C++ libraries and zero code derived from `libwpd`, `libwpg`, or any external SDK copy.

use std::collections::HashMap;
use std::io::Cursor;

use ibis_doc_model::{
    Block, BorderStyle, Emu, EmuSize, FlowAlign, FlowBorder, FlowCell, FlowDocument, FlowParagraph,
    FlowRow, FlowRun, FlowRunKind, FlowTable, ImportNotice, LineHeight, MediaFormat, PageSetup,
    ParaFormat, PictureLook, Presentation, Rgb, RowHeight, RunFormat, UnderlineStyle,
    VerticalMerge, VerticalPosition,
};

use crate::wpg::{self, EMU_PER_WPU};
use crate::{Error, Opened};

/// Start of the error for an encrypted/password-protected WordPerfect file (translated in UI via `fixed_layout::readable`).
pub const ENCRYPTED_ERROR: &str = "an encrypted WordPerfect document";
/// Start of the error for an unsupported WordPerfect version (4.2, 5.x, Mac WP, etc.).
pub const UNSUPPORTED_VERSION_ERROR: &str = "an unsupported WordPerfect version";
/// Start of the error when a WordPerfect document exceeds safety limits (#377 D6 / T44).
pub const LIMIT_EXCEEDED_ERROR: &str = "WordPerfect document exceeds safety limit";

/// Maximum accepted WordPerfect file size: 64 MiB (#377 D6 / T44).
pub const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;
/// Maximum prefix packets read from the index area.
const MAX_PACKETS: usize = 16_384;
/// Maximum document records processed per file (generous for 1,000-page + 500-table docs while preventing hangs).
const MAX_RECORDS: usize = 4_000_000;
/// Maximum nesting depth for grouped attributes / tables (#377 D6: 64).
const MAX_NESTING_DEPTH: usize = 64;
/// Maximum columns per table.
const MAX_TABLE_COLS: usize = 256;
/// Maximum rows per table.
const MAX_TABLE_ROWS: usize = 20_000;
/// Maximum total cells per table (#377 D6: 1,000,000).
const MAX_TABLE_CELLS: usize = 1_000_000;

/// Whether `extension` (with or without leading dot) is a WordPerfect extension (`.wpd` or `.wp6`).
pub fn is_extension(extension: &str) -> bool {
    ibis_doc_model::document_types::is_wordperfect(extension)
}

/// Whether `data` begins with a WordPerfect document prefix header (`\xFFWPC`, file type `0x0A`).
pub fn is_wordperfect(data: &[u8]) -> bool {
    data.len() >= 16 && &data[0..4] == b"\xFFWPC" && data[9] == 0x0A
}

/// Route a file to the WordPerfect importer using `#375` D8 content-first rules (T35):
/// - Any file whose bytes start with `\xFFWPC` document magic routes here regardless of extension.
/// - A file named `.wpd`/`.wp6` routes here UNLESS its bytes are another known container (ZIP/OOXML, PDF, RTF, CFB).
pub fn detect(extension: Option<&str>, data: &[u8]) -> bool {
    if is_wordperfect(data) {
        return true;
    }
    if extension.is_some_and(is_extension) {
        let other_container = data.starts_with(b"PK\x03\x04")
            || data.starts_with(b"%PDF-")
            || data.starts_with(b"{\\rtf")
            || data.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
        return !other_container;
    }
    false
}

/// Open a WordPerfect 6.x document as an editable DOCX-backed [`Opened`] document (carrying [`ImportNotice`]).
pub fn open(data: &[u8]) -> Result<Opened, Error> {
    let (docx, notice) = to_docx_with_notice(data)?;
    let mut opened = crate::open(docx)?;
    opened.presentation.import_notice = notice;
    Ok(opened)
}

/// Convert a WordPerfect 6.x document into editable `.docx` bytes.
pub fn to_docx(data: &[u8]) -> Result<Vec<u8>, Error> {
    Ok(to_docx_with_notice(data)?.0)
}

/// Convert a WordPerfect 6.x document into `.docx` bytes plus the non-fatal [`ImportNotice`] (R2/R7/R8).
pub fn to_docx_with_notice(data: &[u8]) -> Result<(Vec<u8>, ImportNotice), Error> {
    let mut notice = ImportNotice::default();
    let docx = crate::hwpx::document_to_docx(|presentation| {
        let (doc, rep) = read_document(data, presentation)?;
        notice = rep;
        Ok(doc)
    })?;
    Ok((docx, notice))
}

#[derive(Clone, Debug)]
struct PrefixPacket<'a> {
    packet_type: u8,
    bytes: &'a [u8],
}

#[derive(Clone, Copy, Debug)]
struct Header {
    doc_offset: usize,
    index_offset: usize,
}

fn parse_header(data: &[u8]) -> Result<Header, Error> {
    if data.len() > MAX_FILE_BYTES {
        return Err(Error::new(format!("{LIMIT_EXCEEDED_ERROR} (64 MiB max)")));
    }
    if data.is_empty() {
        return Err(Error::new("WordPerfect document is empty"));
    }
    if data.len() < 16 {
        return Err(Error::new("WordPerfect document header is truncated"));
    }
    if &data[0..4] != b"\xFFWPC" {
        return Err(Error::new(format!(
            "{UNSUPPORTED_VERSION_ERROR} (WordPerfect 4.2 or unrecognized binary format)"
        )));
    }
    let doc_offset = u32::from_le_bytes([data[4], data[5], data[6], data[7]]) as usize;
    let product_type = data[8];
    let file_type = data[9];
    let major_version = data[10];
    let encryption = u16::from_le_bytes([data[12], data[13]]);
    let index_offset = u16::from_le_bytes([data[14], data[15]]) as usize;

    if file_type != 0x0A {
        return Err(Error::new(format!("not a WordPerfect document (file type {file_type})")));
    }
    if encryption != 0 {
        return Err(Error::new(format!("{ENCRYPTED_ERROR} cannot be opened")));
    }
    // Product type 1 is WordPerfect; major_version 0 = WP 5.x, 1 = Mac WP, 2 = WP 6.x–X9 (D3 plan A).
    if product_type != 1 {
        return Err(Error::new(format!(
            "{UNSUPPORTED_VERSION_ERROR} (product type {product_type})"
        )));
    }
    match major_version {
        2 => {}
        0 => return Err(Error::new(format!("{UNSUPPORTED_VERSION_ERROR} (WordPerfect 5.x)"))),
        1 => return Err(Error::new(format!("{UNSUPPORTED_VERSION_ERROR} (Mac WordPerfect)"))),
        other => {
            return Err(Error::new(format!(
                "{UNSUPPORTED_VERSION_ERROR} (major version {other})"
            )));
        }
    }
    if doc_offset < 16 || doc_offset > data.len() {
        return Err(Error::new("WordPerfect document area offset is out of bounds"));
    }
    Ok(Header { doc_offset, index_offset })
}

/// Parse WP 6.x Prefix Area packet index (1-based packet IDs -> packet type & byte slice).
fn parse_prefix_packets(data: &[u8], header: Header) -> HashMap<u16, PrefixPacket<'_>> {
    let mut packets = HashMap::new();
    let idx_off = header.index_offset;
    if idx_off < 16 || idx_off + 14 > header.doc_offset || idx_off + 14 > data.len() {
        return packets;
    }
    let count = u16::from_le_bytes([data[idx_off + 2], data[idx_off + 3]]) as usize;
    if count <= 1 {
        return packets;
    }
    let desc_count = (count - 1).min(MAX_PACKETS);
    for i in 0..desc_count {
        let off = idx_off + 14 + i * 14;
        if off + 14 > header.doc_offset || off + 14 > data.len() {
            break;
        }
        let packet_type = data[off + 1];
        let size = u32::from_le_bytes([data[off + 6], data[off + 7], data[off + 8], data[off + 9]]) as usize;
        let offset = u32::from_le_bytes([data[off + 10], data[off + 11], data[off + 12], data[off + 13]]) as usize;
        let Some(end) = offset.checked_add(size) else { continue };
        if offset >= 16 && end <= header.doc_offset && end <= data.len() {
            packets.insert((i + 1) as u16, PrefixPacket { packet_type, bytes: &data[offset..end] });
        }
    }
    packets
}

/// Extract font name strings from Font Descriptor prefix packets (`packet_type == 0x0A`).
fn parse_font_packet(bytes: &[u8]) -> Option<String> {
    // Font packet: optional 2-byte header/flags + NUL-terminated UTF-8/Latin-1 or length-prefixed name.
    if bytes.is_empty() {
        return None;
    }
    let raw = if bytes[0] as usize + 1 == bytes.len() && bytes[0] >= 2 {
        &bytes[1..]
    } else if let Some(nul) = bytes.iter().position(|&b| b == 0) {
        &bytes[..nul]
    } else {
        bytes
    };
    let name = String::from_utf8_lossy(raw).trim().to_string();
    (!name.is_empty()).then_some(name)
}

#[derive(Default)]
struct AttrCounts {
    bold: u16,
    italic: u16,
    underline: u16,
    double_underline: u16,
    strike: u16,
    superscript: u16,
    subscript: u16,
    small_caps: u16,
    size_scale: i8, // >0 large, <0 small
}

struct TableBuilder {
    columns: Vec<Emu>,
    rows: Vec<RowBuilder>,
    total_cells: usize,
    truncated: bool,
}

struct RowBuilder {
    height: RowHeight,
    cells: Vec<CellBuilder>,
}

struct CellBuilder {
    col_span: u32,
    row_span: u32,
    borders: [Option<FlowBorder>; 4],
    shading: Option<Rgb>,
    paragraphs: Vec<FlowParagraph>,
}

struct Parser<'a> {
    data: &'a [u8],
    packets: HashMap<u16, PrefixPacket<'a>>,
    presentation: &'a mut Presentation,
    notice: ImportNotice,
    next_id: u32,
    page: PageSetup,
    blocks: Vec<Block>,
    cur_para_runs: Vec<FlowRun>,
    cur_para_fmt: ParaFormat,
    pending_page_break: bool,
    base_font: Option<String>,
    base_size_hpt: Option<u32>,
    base_color: Option<Rgb>,
    attrs: AttrCounts,
    table_stack: Vec<TableBuilder>,
}

impl<'a> Parser<'a> {
    fn new(data: &'a [u8], packets: HashMap<u16, PrefixPacket<'a>>, presentation: &'a mut Presentation) -> Self {
        Self {
            data,
            packets,
            presentation,
            notice: ImportNotice::default(),
            next_id: 1,
            // WordPerfect 6.x default page: US Letter (8.5 × 11 in) with 1 in margins.
            page: PageSetup {
                size: EmuSize::new(12_240 * 635, 15_840 * 635),
                top: 1_440 * 635,
                right: 1_440 * 635,
                bottom: 1_440 * 635,
                left: 1_440 * 635,
                ..PageSetup::default()
            },
            blocks: Vec::new(),
            cur_para_runs: Vec::new(),
            cur_para_fmt: ParaFormat::default(),
            pending_page_break: false,
            base_font: None,
            base_size_hpt: None,
            base_color: None,
            attrs: AttrCounts::default(),
            table_stack: Vec::new(),
        }
    }

    fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        id
    }

    fn current_run_format(&self) -> RunFormat {
        let mut fmt = RunFormat::default();
        if let Some(f) = &self.base_font {
            fmt.font = Some(f.clone());
            fmt.h_ansi_font = Some(f.clone());
        }
        if let Some(sz) = self.base_size_hpt {
            let scaled = match self.attrs.size_scale {
                s if s >= 3 => (sz * 3) / 2,
                2 => (sz * 5) / 4,
                1 => (sz * 23) / 20,
                -1 => (sz * 17) / 20,
                s if s <= -2 => (sz * 7) / 10,
                _ => sz,
            };
            fmt.size = Some(scaled.clamp(100, 163_800));
        }
        if let Some(c) = self.base_color {
            fmt.color = Some(c);
        }
        if self.attrs.bold > 0 {
            fmt.bold = Some(true);
        }
        if self.attrs.italic > 0 {
            fmt.italic = Some(true);
        }
        if self.attrs.double_underline > 0 {
            fmt.underline = Some(true);
            fmt.underline_style = Some(UnderlineStyle::Double);
        } else if self.attrs.underline > 0 {
            fmt.underline = Some(true);
        }
        if self.attrs.strike > 0 {
            fmt.strike = Some(true);
        }
        if self.attrs.small_caps > 0 {
            fmt.small_caps = Some(true);
        }
        if self.attrs.superscript > 0 {
            fmt.position = Some(VerticalPosition::Superscript);
        } else if self.attrs.subscript > 0 {
            fmt.position = Some(VerticalPosition::Subscript);
        }
        fmt
    }

    fn make_run(&self, kind: FlowRunKind) -> FlowRun {
        let format = self.current_run_format();
        let style = format.style();
        FlowRun {
            kind,
            style,
            format,
            ..Default::default()
        }
    }

    fn push_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let format = self.current_run_format();
        if let Some(last) = self.cur_para_runs.last_mut()
            && last.format == format
            && let FlowRunKind::Text(existing) = &mut last.kind
        {
            existing.push_str(text);
            return;
        }
        let style = format.style();
        self.cur_para_runs.push(FlowRun {
            kind: FlowRunKind::Text(text.to_string()),
            style,
            format,
            ..Default::default()
        });
    }

    fn push_char(&mut self, ch: char) {
        let mut buf = [0u8; 4];
        self.push_text(ch.encode_utf8(&mut buf));
    }

    fn flush_paragraph(&mut self) {
        let mut p = FlowParagraph {
            id: self.alloc_id(),
            runs: std::mem::take(&mut self.cur_para_runs),
            ..Default::default()
        };
        let mut direct = self.cur_para_fmt.clone();
        if self.pending_page_break && self.table_stack.is_empty() {
            direct.page_break_before = Some(true);
            self.pending_page_break = false;
        }
        direct.apply_to(&mut p);
        p.direct = direct;

        if let Some(tb) = self.table_stack.last_mut() {
            if let Some(row) = tb.rows.last_mut()
                && let Some(cell) = row.cells.last_mut()
            {
                cell.paragraphs.push(p);
            }
        } else {
            self.blocks.push(Block::Paragraph(p));
        }
    }

    fn push_picture_run(&mut self, png: Vec<u8>, width_emu: Emu, height_emu: Emu) {
        let id = self.presentation.add_media(MediaFormat::Png, png);
        let run = self.make_run(FlowRunKind::Picture {
            media: id,
            size: EmuSize::new(width_emu.max(EMU_PER_WPU), height_emu.max(EMU_PER_WPU)),
            look: PictureLook::default(),
        });
        self.cur_para_runs.push(run);
    }

    fn start_table(&mut self, payload: &[u8]) {
        // Flush any pending paragraph text outside tables before starting the table.
        if self.table_stack.is_empty() && !self.cur_para_runs.is_empty() {
            self.flush_paragraph();
        }
        if self.table_stack.len() >= MAX_NESTING_DEPTH {
            self.notice.record_feature("table_overflow");
            return;
        }
        let raw_cols = payload
            .get(0..2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
            .unwrap_or(1);
        let num_cols = raw_cols.clamp(1, MAX_TABLE_COLS);
        let truncated = raw_cols > MAX_TABLE_COLS;
        if truncated {
            self.notice.record_feature("table_truncated");
        }
        let mut columns = Vec::new();
        for i in 0..num_cols {
            let off = 2 + i * 2;
            let w_wpu = payload
                .get(off..off + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]) as i64)
                .filter(|&w| w > 0)
                .unwrap_or(1800); // 1.5 in default
            columns.push(w_wpu.saturating_mul(EMU_PER_WPU));
        }
        self.table_stack.push(TableBuilder {
            columns,
            rows: Vec::new(),
            total_cells: 0,
            truncated,
        });
    }

    fn start_table_row(&mut self, payload: &[u8]) {
        if !self.cur_para_runs.is_empty() {
            self.flush_paragraph();
        }
        let Some(tb) = self.table_stack.last_mut() else { return };
        if tb.rows.len() >= MAX_TABLE_ROWS || tb.total_cells >= MAX_TABLE_CELLS {
            if !tb.truncated {
                tb.truncated = true;
                self.notice.record_feature("table_truncated");
            }
            return;
        }
        let height = payload
            .get(0..2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as i64)
            .filter(|&h| h > 0)
            .map_or(RowHeight::Auto, |h| RowHeight::AtLeast(h.saturating_mul(EMU_PER_WPU)));
        tb.rows.push(RowBuilder { height, cells: Vec::new() });
    }

    fn start_table_cell(&mut self, payload: &[u8]) {
        if !self.cur_para_runs.is_empty() {
            self.flush_paragraph();
        }
        let Some(tb) = self.table_stack.last_mut() else { return };
        if tb.rows.is_empty() {
            tb.rows.push(RowBuilder { height: RowHeight::Auto, cells: Vec::new() });
        }
        if tb.total_cells >= MAX_TABLE_CELLS {
            if !tb.truncated {
                tb.truncated = true;
                self.notice.record_feature("table_truncated");
            }
            return;
        }
        let num_cols = tb.columns.len() as u32;
        let col_span = payload.first().copied().unwrap_or(1).max(1) as u32;
        let col_span = col_span.min(num_cols);
        let row_span = payload.get(1).copied().unwrap_or(1).max(1) as u32;
        let row_span = row_span.min(MAX_TABLE_ROWS as u32);

        // Optional shading: flags bit 0 (offset 2) + RGB at 3..6.
        let flags = payload.get(2).copied().unwrap_or(0);
        let shading = if (flags & 0x01) != 0 && payload.len() >= 6 {
            Some(Rgb::from_rgb(payload[3], payload[4], payload[5]))
        } else {
            None
        };
        // Optional per-side borders: flags bit 1 -> 4 sides × 5 bytes (style: u8, width_eighths_pt: u8, r, g, b) at 6..26.
        let mut borders = [None; 4];
        if (flags & 0x02) != 0 && payload.len() >= 26 {
            for side in 0..4 {
                let off = 6 + side * 5;
                let style_code = payload[off];
                let width_eighth = payload[off + 1];
                let rgb = Rgb::from_rgb(payload[off + 2], payload[off + 3], payload[off + 4]);
                borders[side] = decode_border(style_code, width_eighth, rgb);
            }
        } else {
            // Default 0.5 pt single black border when not overridden.
            let default_border = Some(FlowBorder {
                width: 6350, // 0.5 pt
                color: Rgb::from_rgb(0, 0, 0),
                style: BorderStyle::Single,
                space: 0,
                art: None,
                auto: true,
                theme: None,
            });
            borders = [default_border; 4];
        }

        if let Some(row) = tb.rows.last_mut() {
            tb.total_cells += 1;
            row.cells.push(CellBuilder {
                col_span,
                row_span,
                borders,
                shading,
                paragraphs: Vec::new(),
            });
        }
    }

    fn finish_table(&mut self) {
        if !self.cur_para_runs.is_empty() {
            self.flush_paragraph();
        }
        let Some(tb) = self.table_stack.pop() else { return };
        if tb.rows.is_empty() {
            return;
        }
        let num_cols = tb.columns.len().max(1);
        let num_rows = tb.rows.len();

        // Track active vertical-merge continuation slots: `vmerge_rem[col] = (remaining_rows, span, borders, shading)`.
        // limit-ok: num_cols is capped at MAX_TABLE_COLS (256) in start_table
        let mut vmerge_rem: Vec<Option<(u32, u32, [Option<FlowBorder>; 4], Option<Rgb>)>> = vec![None; num_cols];
        let mut out_rows: Vec<FlowRow> = Vec::new();

        for r_idx in 0..num_rows {
            let row_src = &tb.rows[r_idx];
            let mut src_iter = row_src.cells.iter();
            let mut out_cells: Vec<FlowCell> = Vec::new();
            let mut col = 0usize;

            while col < num_cols {
                if let Some((rem, span, borders, shading)) = vmerge_rem[col] {
                    let span_usize = (span as usize).min(num_cols - col).max(1);
                    let empty_p = FlowParagraph {
                        id: self.alloc_id(),
                        ..Default::default()
                    };
                    let cell = FlowCell {
                        id: self.alloc_id(),
                        span: span_usize as u32,
                        merge: VerticalMerge::Continue,
                        blocks: vec![Block::Paragraph(empty_p)],
                        borders,
                        own_borders: borders.map(Some),
                        shading,
                        shading_fill: shading,
                        ..Default::default()
                    };
                    out_cells.push(cell);
                    if rem <= 1 {
                        vmerge_rem[col] = None;
                    } else {
                        vmerge_rem[col] = Some((rem - 1, span_usize as u32, borders, shading));
                    }
                    col += span_usize;
                    continue;
                }

                if let Some(src_cell) = src_iter.next() {
                    // Clamp col_span so it does not cross an active vmerge slot or table right edge.
                    let mut max_span = 1usize;
                    while col + max_span < num_cols
                        && max_span < (src_cell.col_span as usize)
                        && vmerge_rem[col + max_span].is_none()
                    {
                        max_span += 1;
                    }
                    let span_u32 = max_span as u32;
                    let clamped_row_span = (src_cell.row_span as usize).min(num_rows - r_idx).max(1);
                    let merge = if clamped_row_span > 1 {
                        vmerge_rem[col] = Some(((clamped_row_span - 1) as u32, span_u32, src_cell.borders, src_cell.shading));
                        VerticalMerge::Start
                    } else {
                        VerticalMerge::None
                    };
                    let blocks: Vec<Block> = if src_cell.paragraphs.is_empty() {
                        vec![Block::Paragraph(FlowParagraph { id: self.alloc_id(), ..Default::default() })]
                    } else {
                        src_cell.paragraphs.iter().cloned().map(Block::Paragraph).collect()
                    };
                    let cell = FlowCell {
                        id: self.alloc_id(),
                        span: span_u32,
                        merge,
                        blocks,
                        borders: src_cell.borders,
                        own_borders: src_cell.borders.map(Some),
                        shading: src_cell.shading,
                        shading_fill: src_cell.shading,
                        ..Default::default()
                    };
                    out_cells.push(cell);
                    col += max_span;
                } else {
                    // Pad trailing cells so every row covers the exact table grid width (Word 365 COM compatibility).
                    let empty_p = FlowParagraph { id: self.alloc_id(), ..Default::default() };
                    out_cells.push(FlowCell {
                        id: self.alloc_id(),
                        span: 1,
                        merge: VerticalMerge::None,
                        blocks: vec![Block::Paragraph(empty_p)],
                        ..Default::default()
                    });
                    col += 1;
                }
            }

            out_rows.push(FlowRow {
                id: self.alloc_id(),
                height: row_src.height,
                cells: out_cells,
                ..Default::default()
            });
        }

        let table = FlowTable {
            id: self.alloc_id(),
            columns: tb.columns,
            rows: out_rows,
            ..Default::default()
        };
        self.blocks.push(Block::Table(table));
    }

    fn handle_graphics_box(&mut self, pids: &[u16], payload: &[u8]) {
        // Optional explicit box dimensions (width_wpu: u16, height_wpu: u16) at start of payload.
        let box_w_emu = payload
            .get(0..2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as i64)
            .filter(|&w| w > 0)
            .map(|w| w.saturating_mul(EMU_PER_WPU));
        let box_h_emu = payload
            .get(2..4)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as i64)
            .filter(|&h| h > 0)
            .map(|h| h.saturating_mul(EMU_PER_WPU));

        let Some(&pid) = pids.first() else {
            self.notice.skipped_images += 1;
            return;
        };
        let Some(pkt) = self.packets.get(&pid) else {
            self.notice.skipped_images += 1;
            return;
        };
        let bytes = pkt.bytes;
        if wpg::is_wpg(bytes) {
            match wpg::render_wpg2_to_png(bytes) {
                Ok(rendered) => {
                    let w = box_w_emu.unwrap_or(rendered.width_emu);
                    let h = box_h_emu.unwrap_or(rendered.height_emu);
                    self.push_picture_run(rendered.png, w, h);
                }
                Err(_) => {
                    self.notice.skipped_images += 1;
                }
            }
            return;
        }
        // Fallback: direct raster image (PNG/JPEG/BMP) embedded in graphics packet -> validate via image_limit & store as PNG.
        if let Some((pw, ph)) = crate::image_limit::declared_size(bytes)
            && crate::image_limit::within(pw, ph)
        {
            let png_bytes = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                Some(bytes.to_vec())
            } else {
                // decode-ok: WPD import normalizes non-PNG embedded raster to PNG for DOCX (#377 R6)
                image::load_from_memory(bytes).ok().and_then(|img| {
                    let mut png = Cursor::new(Vec::new());
                    img.write_to(&mut png, image::ImageFormat::Png).ok().map(|()| png.into_inner())
                })
            };
            if let Some(png_bytes) = png_bytes {
                let default_w = i64::from(pw).saturating_mul(ibis_doc_model::EMU_PER_INCH / 96);
                let default_h = i64::from(ph).saturating_mul(ibis_doc_model::EMU_PER_INCH / 96);
                self.push_picture_run(
                    png_bytes,
                    box_w_emu.unwrap_or(default_w),
                    box_h_emu.unwrap_or(default_h),
                );
                return;
            }
        }
        self.notice.skipped_images += 1;
    }

    fn apply_attribute(&mut self, attr_id: u8, on: bool) {
        let step = |slot: &mut u16| {
            if on {
                *slot = slot.saturating_add(1);
            } else {
                *slot = slot.saturating_sub(1);
            }
        };
        match attr_id {
            0 => self.attrs.size_scale = if on { 3 } else { 0 },
            1 => self.attrs.size_scale = if on { 2 } else { 0 },
            2 => self.attrs.size_scale = if on { 1 } else { 0 },
            3 => self.attrs.size_scale = if on { -1 } else { 0 },
            4 => self.attrs.size_scale = if on { -2 } else { 0 },
            5 => step(&mut self.attrs.superscript),
            6 => step(&mut self.attrs.subscript),
            8 => step(&mut self.attrs.italic),
            11 => step(&mut self.attrs.double_underline),
            12 => step(&mut self.attrs.bold),
            13 => step(&mut self.attrs.strike),
            14 => step(&mut self.attrs.underline),
            15 => step(&mut self.attrs.small_caps),
            _ => {}
        }
    }

    fn parse_stream(&mut self, start: usize) -> Result<(), Error> {
        let mut pos = start;
        let mut records = 0usize;

        while pos < self.data.len() {
            records += 1;
            if records > MAX_RECORDS {
                return Err(Error::new(format!("{LIMIT_EXCEEDED_ERROR} (record count)")));
            }
            let b = self.data[pos];
            match b {
                // Printable ASCII
                0x20..=0x7E => {
                    self.push_char(b as char);
                    pos += 1;
                }
                // Tab
                0x09 => {
                    self.cur_para_runs.push(self.make_run(FlowRunKind::Tab));
                    pos += 1;
                }
                // Soft space / soft return (wrap only, NOT a paragraph break; R3 / T04)
                0x0A | 0x80 | 0x83..=0x87 => {
                    self.push_char(' ');
                    pos += 1;
                }
                // Hard return (paragraph break)
                0x0D | 0xCC => {
                    self.flush_paragraph();
                    pos += 1;
                }
                // Hard page break
                0xCD => {
                    if !self.cur_para_runs.is_empty() {
                        self.flush_paragraph();
                    }
                    self.pending_page_break = true;
                    pos += 1;
                }
                // Soft page break / dormant hyphen / other 1-byte controls
                0x00..=0x08 | 0x0B..=0x0C | 0x0E..=0x1F | 0x7F | 0x81..=0x82 | 0x88..=0xCB | 0xCE..=0xCF => {
                    pos += 1;
                }
                // Variable-length multi-byte functions (0xD0..=0xEF)
                0xD0..=0xEF => {
                    if pos + 4 > self.data.len() {
                        break;
                    }
                    let subgroup = self.data[pos + 1];
                    let size = u16::from_le_bytes([self.data[pos + 2], self.data[pos + 3]]) as usize;
                    if size < 4 || pos.saturating_add(size) > self.data.len() {
                        // Malformed / zero-length / truncated record: advance strictly by 1 byte or stop cleanly (T40).
                        if size == 0 || pos.saturating_add(size) > self.data.len() {
                            break;
                        }
                        pos += 1;
                        continue;
                    }
                    let rec = &self.data[pos..pos + size];
                    self.handle_variable_function(b, subgroup, rec);
                    pos += size;
                }
                // Fixed-length multi-byte functions (0xF0..=0xFF)
                0xF0..=0xFF => {
                    let fixed_len = fixed_function_len(b);
                    if pos + fixed_len > self.data.len() {
                        break;
                    }
                    match b {
                        // Extended Character: [0xF0, char_code, charset, 0xF0]
                        0xF0 => {
                            let char_code = self.data[pos + 1];
                            let charset = self.data[pos + 2];
                            match wp_char_to_unicode(charset, char_code) {
                                Some(ch) => self.push_char(ch),
                                None => {
                                    self.push_char('\u{FFFD}');
                                    self.notice.unmapped_chars += 1;
                                }
                            }
                        }
                        // Attribute On: [0xF2, attr_id, 0xF2]
                        0xF2 => self.apply_attribute(self.data[pos + 1], true),
                        // Attribute Off: [0xF3, attr_id, 0xF3]
                        0xF3 => self.apply_attribute(self.data[pos + 1], false),
                        _ => {}
                    }
                    pos += fixed_len;
                }
            }
        }

        // Flush any remaining open tables and trailing paragraph.
        while !self.table_stack.is_empty() {
            self.finish_table();
        }
        if !self.cur_para_runs.is_empty() || self.pending_page_break || self.blocks.is_empty() {
            self.flush_paragraph();
        }
        Ok(())
    }

    fn handle_variable_function(&mut self, group: u8, subgroup: u8, rec: &[u8]) {
        // Parse optional prefix packet IDs when flags (byte 4) has bit 7 set.
        // Trailer of a standard WP 6.x reversible variable-length function is 3 bytes (`[size_lo, size_hi, group]`).
        let body_end = if rec.len() >= 7 && rec[rec.len() - 1] == group {
            rec.len() - 3
        } else {
            rec.len()
        };
        let mut cursor = 4usize;
        let mut pids: Vec<u16> = Vec::new();
        if cursor < body_end {
            let flags = rec[cursor];
            cursor += 1;
            if (flags & 0x80) != 0 && cursor < body_end {
                let num_pids = usize::from(rec[cursor]);
                cursor += 1;
                for _ in 0..num_pids {
                    if cursor + 2 > body_end {
                        break;
                    }
                    pids.push(u16::from_le_bytes([rec[cursor], rec[cursor + 1]]));
                    cursor += 2;
                }
            }
        }
        let payload = rec.get(cursor..body_end).unwrap_or(&[]);

        match (group, subgroup) {
            // 0xD0: EOL & Table structure
            (0xD0, 0x00..=0x03) => self.push_char(' '), // Soft EOL / Soft Return (wrap, not paragraph break)
            (0xD0, 0x04) => self.flush_paragraph(),     // Hard Return
            (0xD0, 0x05 | 0x07) => self.cur_para_runs.push(self.make_run(FlowRunKind::LineBreak)),
            (0xD0, 0x06 | 0x09 | 0x0A) => {
                if !self.cur_para_runs.is_empty() {
                    self.flush_paragraph();
                }
                self.pending_page_break = true;
            }
            (0xD0, 0x16) => self.finish_table(),
            (0xD0, 0x17) => self.start_table_row(payload),
            (0xD0, 0x18) => self.start_table_cell(payload),

            // 0xD1: Page group (margins, page size, skipped headers/footers)
            (0xD1, 0x00) if payload.len() >= 2 => {
                let wpu = u16::from_le_bytes([payload[0], payload[1]]) as i64;
                self.page.top = wpu.saturating_mul(EMU_PER_WPU).clamp(0, self.page.size.height / 3);
            }
            (0xD1, 0x01) if payload.len() >= 2 => {
                let wpu = u16::from_le_bytes([payload[0], payload[1]]) as i64;
                self.page.bottom = wpu.saturating_mul(EMU_PER_WPU).clamp(0, self.page.size.height / 3);
            }
            (0xD1, 0x05) if payload.len() >= 4 => {
                let w = (u16::from_le_bytes([payload[0], payload[1]]) as i64).saturating_mul(EMU_PER_WPU);
                let h = (u16::from_le_bytes([payload[2], payload[3]]) as i64).saturating_mul(EMU_PER_WPU);
                if (ibis_doc_model::MIN_PAGE_SIDE_EMU..=ibis_doc_model::MAX_PAGE_SIDE_EMU).contains(&w)
                    && (ibis_doc_model::MIN_PAGE_SIDE_EMU..=ibis_doc_model::MAX_PAGE_SIDE_EMU).contains(&h)
                {
                    self.page.size = EmuSize::new(w, h);
                }
            }
            (0xD1, 0x06 | 0x07) => self.notice.record_feature("header"),
            (0xD1, 0x08 | 0x09) => self.notice.record_feature("footer"),

            // 0xD2: Columns (out of scope -> notify R8)
            (0xD2, _) => self.notice.record_feature("columns"),

            // 0xD3: Paragraph formatting (line spacing, margins, alignment, indents)
            (0xD3, 0x00) if payload.len() >= 4 => {
                // WP 6.x fixed-point 16.16 line spacing (0x0001_0000 = 1.0, 0x0001_8000 = 1.5, 0x0002_0000 = 2.0)
                let fixed = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
                let auto_240 = ((u64::from(fixed) * 240 + 32_768) / 65_536).clamp(120, 2400) as u32;
                self.cur_para_fmt.line = Some(LineHeight::Auto(auto_240));
            }
            (0xD3, 0x01) if payload.len() >= 2 => {
                let wpu = u16::from_le_bytes([payload[0], payload[1]]) as i64;
                self.page.left = wpu.saturating_mul(EMU_PER_WPU).clamp(0, self.page.size.width / 3);
            }
            (0xD3, 0x02) if payload.len() >= 2 => {
                let wpu = u16::from_le_bytes([payload[0], payload[1]]) as i64;
                self.page.right = wpu.saturating_mul(EMU_PER_WPU).clamp(0, self.page.size.width / 3);
            }
            (0xD3, 0x05) if !payload.is_empty() => {
                let align = match payload[0] {
                    1 | 4 => FlowAlign::Justify,
                    2 => FlowAlign::Center,
                    3 => FlowAlign::Right,
                    _ => FlowAlign::Left,
                };
                self.cur_para_fmt.align = Some(align);
            }
            (0xD3, 0x06) if payload.len() >= 2 => {
                // First-line / hanging indent (signed WPU)
                let wpu = i16::from_le_bytes([payload[0], payload[1]]) as i64;
                self.cur_para_fmt.first_line = Some(wpu.saturating_mul(EMU_PER_WPU));
            }
            (0xD3, 0x08) if payload.len() >= 4 => {
                // Left / right paragraph indent (WPU)
                let left = u16::from_le_bytes([payload[0], payload[1]]) as i64;
                let right = u16::from_le_bytes([payload[2], payload[3]]) as i64;
                self.cur_para_fmt.left = Some(left.saturating_mul(EMU_PER_WPU));
                self.cur_para_fmt.right = Some(right.saturating_mul(EMU_PER_WPU));
            }

            // 0xD4: Character group (Unicode char, color, font face, font size, comment)
            (0xD4, 0x00) if payload.len() >= 2 => {
                // Extended Unicode character (UTF-16LE code unit / UTF-32LE scalar)
                let ch = if payload.len() >= 4 {
                    char::from_u32(u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]))
                } else {
                    char::from_u32(u32::from(u16::from_le_bytes([payload[0], payload[1]])))
                };
                match ch {
                    Some(c) => self.push_char(c),
                    None => {
                        self.push_char('\u{FFFD}');
                        self.notice.unmapped_chars += 1;
                    }
                }
            }
            (0xD4, 0x18) if payload.len() >= 3 => {
                self.base_color = Some(Rgb::from_rgb(payload[0], payload[1], payload[2]));
            }
            (0xD4, 0x1A) => {
                // Font Face: from prefix Font Map packet (0x0A) or inline UTF-8 name, optional trailing size_50th_pt (u16).
                if let Some(&pid) = pids.first()
                    && let Some(pkt) = self.packets.get(&pid)
                    && pkt.packet_type == 0x0A
                    && let Some(name) = parse_font_packet(pkt.bytes)
                {
                    self.base_font = Some(name);
                } else if !payload.is_empty()
                    && let Some(name) = parse_font_packet(payload)
                {
                    self.base_font = Some(name);
                }
                if payload.len() >= 2 && pids.first().is_some() {
                    let sz50 = u16::from_le_bytes([payload[0], payload[1]]);
                    if sz50 > 0 {
                        self.base_size_hpt = Some(u32::from(sz50) * 2);
                    }
                }
            }
            (0xD4, 0x1B) if payload.len() >= 2 => {
                // WP 6.x font size in 1/50 pt units (12 pt = 600 -> 1200 hundredths of a point)
                let sz50 = u16::from_le_bytes([payload[0], payload[1]]);
                if sz50 > 0 {
                    self.base_size_hpt = Some(u32::from(sz50) * 2);
                }
            }
            (0xD4, 0x20) => self.notice.record_feature("comment"),

            // 0xD5: Footnote / Endnote (out of scope -> notify R8)
            (0xD5, 0x00) => self.notice.record_feature("footnote"),
            (0xD5, 0x01) => self.notice.record_feature("endnote"),

            // 0xD8: Table Definition
            (0xD8, 0x00) => self.start_table(payload),

            // 0xDA: Graphics Box (WPG 2 or embedded raster image)
            (0xDA, 0x00 | 0x01) => self.handle_graphics_box(&pids, payload),

            // 0xDB: Styles (out of scope -> notify R8)
            (0xDB, _) => self.notice.record_feature("style"),

            // 0xDC: Macros / Merge (out of scope -> notify R8)
            (0xDC, _) => self.notice.record_feature("macro"),

            _ => {}
        }
    }
}

fn fixed_function_len(op: u8) -> usize {
    match op {
        0xF0 => 4,
        0xF1 | 0xF2 | 0xF3 | 0xF4 | 0xF5 => 3,
        0xF6 | 0xF7 | 0xF8 => 4,
        0xF9 | 0xFA => 5,
        0xFB | 0xFC => 6,
        0xFD | 0xFE => 8,
        0xFF => 4,
        _ => 1,
    }
}

fn decode_border(style_code: u8, width_eighth_pt: u8, color: Rgb) -> Option<FlowBorder> {
    let style = match style_code {
        0 => return None,
        1 => BorderStyle::Single,
        2 => BorderStyle::Double,
        3 => BorderStyle::Thick,
        4 => BorderStyle::Dotted,
        5 => BorderStyle::Dashed,
        _ => BorderStyle::Single,
    };
    let eighths = i64::from(width_eighth_pt.max(2));
    // 1/8 pt = 1587.5 EMU (~1588 EMU); 4 eighths (0.5 pt) = 6350 EMU.
    let width = (eighths * ibis_doc_model::EMU_PER_POINT) / 8;
    Some(FlowBorder {
        width,
        color,
        style,
        space: 0,
        art: None,
        auto: false,
        theme: None,
    })
}

/// Public WordPerfect 6.x character set mapping `(charset, code) -> Option<char>` (R2 / T02 / T03).
pub fn wp_char_to_unicode(charset: u8, code: u8) -> Option<char> {
    match charset {
        // Charset 0: ASCII
        0 => (0x20..=0x7E).contains(&code).then_some(code as char),
        // Charset 1: Multinational 1 (standard Western European accented Latin letters)
        1 => match code {
            23 => Some('ß'),
            26 => Some('Á'),
            27 => Some('á'),
            28 => Some('À'),
            29 => Some('à'),
            30 => Some('Ä'),
            31 => Some('ä'),
            32 => Some('Â'),
            33 => Some('â'),
            34 => Some('Ã'),
            35 => Some('ã'),
            36 => Some('Å'),
            37 => Some('å'),
            38 => Some('Ç'),
            39 => Some('ç'),
            40 => Some('É'),
            41 => Some('é'),
            42 => Some('È'),
            43 => Some('è'),
            44 => Some('Ê'),
            45 => Some('ê'),
            46 => Some('Ë'),
            47 => Some('ë'),
            48 => Some('Í'),
            49 => Some('í'),
            50 => Some('Ì'),
            51 => Some('î'),
            52 => Some('Î'),
            53 => Some('ì'),
            54 => Some('Ï'),
            55 => Some('ï'),
            56 => Some('Ñ'),
            57 => Some('ñ'),
            58 => Some('Ó'),
            59 => Some('ó'),
            60 => Some('Ö'),
            61 => Some('ö'),
            62 => Some('Ô'),
            63 => Some('ô'),
            64 => Some('Ò'),
            65 => Some('ò'),
            66 => Some('Õ'),
            67 => Some('õ'),
            68 => Some('Ü'),
            69 => Some('ü'),
            70 => Some('Û'),
            71 => Some('û'),
            72 => Some('Ú'),
            73 => Some('ú'),
            74 => Some('Ù'),
            75 => Some('ù'),
            76 => Some('Ÿ'),
            77 => Some('ÿ'),
            78 => Some('Ý'),
            79 => Some('ý'),
            80 => Some('Æ'),
            81 => Some('æ'),
            82 => Some('Ø'),
            83 => Some('ø'),
            84 => Some('Œ'),
            85 => Some('œ'),
            _ => None,
        },
        // Charset 4: Typographic Symbols
        4 => match code {
            0 => Some('•'),
            1 => Some('◦'),
            5 => Some('¶'),
            6 => Some('§'),
            7 => Some('¡'),
            8 => Some('¿'),
            9 => Some('«'),
            10 => Some('»'),
            11 => Some('£'),
            12 => Some('¥'),
            19 => Some('¢'),
            22 => Some('©'),
            23 => Some('®'),
            27 => Some('‘'),
            28 => Some('’'),
            29 => Some('’'),
            30 => Some('“'),
            31 => Some('”'),
            32 => Some('“'),
            33 => Some('—'),
            34 => Some('–'),
            39 => Some('†'),
            40 => Some('‡'),
            41 => Some('™'),
            56 => Some('…'),
            72 => Some('€'),
            _ => None,
        },
        // Charset 8: Greek
        8 => match code {
            0..=23 => char::from_u32(0x0391 + u32::from(code)),
            24..=47 => char::from_u32(0x03B1 + u32::from(code - 24)),
            _ => None,
        },
        // Charset 11: Japanese Kana (Hiragana & Katakana)
        11 => match code {
            0 => Some('。'),
            1 => Some('、'),
            2 => Some('「'),
            3 => Some('」'),
            4 => Some('ー'),
            10..=92 => char::from_u32(0x3041 + u32::from(code - 10)),
            100..=185 => char::from_u32(0x30A1 + u32::from(code - 100)),
            _ => None,
        },
        _ => None,
    }
}

fn read_document(data: &[u8], presentation: &mut Presentation) -> Result<(FlowDocument, ImportNotice), Error> {
    let header = parse_header(data)?;
    let packets = parse_prefix_packets(data, header);
    let mut parser = Parser::new(data, packets, presentation);
    parser.parse_stream(header.doc_offset)?;

    let doc = FlowDocument {
        body: parser.blocks,
        page: parser.page,
        ..Default::default()
    };
    Ok((doc, parser.notice))
}
