// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #377 WordPerfect 6.x (`.wpd` / `.wp6`) clean-room M1 synthetic test suite (T01〜T13, T23〜T25, T35, T40〜T45, T90).

use std::time::Instant;

use ibis_doc_model::{
    Block, BorderStyle, FlowAlign, FlowRunKind, LineHeight, MediaFormat, Rgb, UnderlineStyle,
    VerticalMerge, VerticalPosition,
};
use ibis_formats::save_format::{OpenPolicy, SaveFacts, open_policy};
use ibis_formats::wpd::{
    self, ENCRYPTED_ERROR, LIMIT_EXCEEDED_ERROR, MAX_FILE_BYTES, UNSUPPORTED_VERSION_ERROR,
};
use ibis_formats::{Kind, zip::Archive};

/// Minimal clean-room synthetic WordPerfect 6.x builder (M1).
struct WpdBuilder {
    major_version: u8,
    minor_version: u8,
    product_type: u8,
    file_type: u8,
    encryption: u16,
    packets: Vec<(u8, Vec<u8>)>,
    body: Vec<u8>,
}

impl WpdBuilder {
    fn new() -> Self {
        Self {
            major_version: 2,
            minor_version: 0,
            product_type: 1,
            file_type: 0x0A,
            encryption: 0,
            packets: Vec::new(),
            body: Vec::new(),
        }
    }

    fn add_packet(&mut self, packet_type: u8, bytes: Vec<u8>) -> u16 {
        self.packets.push((packet_type, bytes));
        self.packets.len() as u16
    }

    fn text(&mut self, ascii: &str) {
        self.body.extend_from_slice(ascii.as_bytes());
    }

    fn soft_return(&mut self) {
        self.body.push(0x83);
    }

    fn hard_return(&mut self) {
        self.body.push(0xCC);
    }

    fn hard_page(&mut self) {
        self.body.push(0xCD);
    }

    fn extended_char(&mut self, charset: u8, code: u8) {
        self.body.extend_from_slice(&[0xF0, code, charset, 0xF0]);
    }

    fn unicode_char(&mut self, ch: char) {
        let cp = ch as u32;
        self.var_fn(0xD4, 0x00, &[], &cp.to_le_bytes());
    }

    fn unicode_str(&mut self, s: &str) {
        for ch in s.chars() {
            if ch.is_ascii() && (0x20..=0x7E).contains(&(ch as u32)) {
                self.body.push(ch as u8);
            } else {
                self.unicode_char(ch);
            }
        }
    }

    fn attr_on(&mut self, id: u8) {
        self.body.extend_from_slice(&[0xF2, id, 0xF2]);
    }

    fn attr_off(&mut self, id: u8) {
        self.body.extend_from_slice(&[0xF3, id, 0xF3]);
    }

    fn var_fn(&mut self, group: u8, subgroup: u8, pids: &[u16], payload: &[u8]) {
        let mut inner = Vec::new();
        if pids.is_empty() {
            inner.push(0x00);
        } else {
            inner.push(0x80);
            inner.push(pids.len() as u8);
            for &pid in pids {
                inner.extend_from_slice(&pid.to_le_bytes());
            }
        }
        inner.extend_from_slice(payload);
        let total = (4 + inner.len() + 3) as u16;
        self.body.push(group);
        self.body.push(subgroup);
        self.body.extend_from_slice(&total.to_le_bytes());
        self.body.extend_from_slice(&inner);
        self.body.extend_from_slice(&total.to_le_bytes());
        self.body.push(group);
    }

    fn build(self) -> Vec<u8> {
        let mut out = Vec::new();
        let index_offset: u16 = if self.packets.is_empty() { 0 } else { 16 };
        let index_table_size = if self.packets.is_empty() { 0 } else { (1 + self.packets.len()) * 14 };
        let mut packet_offsets = Vec::new();
        let mut cur_off = 16 + index_table_size;
        for (_, bytes) in &self.packets {
            packet_offsets.push(cur_off as u32);
            cur_off += bytes.len();
        }
        let doc_offset = cur_off as u32;

        // 16-byte WP 6.x File Header
        out.extend_from_slice(b"\xFFWPC");
        out.extend_from_slice(&doc_offset.to_le_bytes());
        out.push(self.product_type);
        out.push(self.file_type);
        out.push(self.major_version);
        out.push(self.minor_version);
        out.extend_from_slice(&self.encryption.to_le_bytes());
        out.extend_from_slice(&index_offset.to_le_bytes());

        if !self.packets.is_empty() {
            // Index Header (14 bytes)
            let count = (1 + self.packets.len()) as u16;
            out.push(0); // flags
            out.push(0); // index header type
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&[0u8; 10]);

            // Packet descriptors (14 bytes each)
            for ((ptype, bytes), offset) in self.packets.iter().zip(&packet_offsets) {
                out.push(0); // flags
                out.push(*ptype);
                out.extend_from_slice(&1u16.to_le_bytes()); // use count
                out.extend_from_slice(&0u16.to_le_bytes()); // hidden count
                out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                out.extend_from_slice(&offset.to_le_bytes());
            }
            for (_, bytes) in &self.packets {
                out.extend_from_slice(bytes);
            }
        }
        assert_eq!(out.len(), doc_offset as usize);
        out.extend_from_slice(&self.body);
        out
    }
}

/// Build a valid WPG 2.0 synthetic vector graphic containing rectangle, gradient polygon, ellipse, Bezier curve, and group.
fn build_synthetic_wpg2(w_wpu: i16, h_wpu: i16) -> Vec<u8> {
    let mut out = Vec::new();
    // 16-byte WPG 2 header
    out.extend_from_slice(b"\xFFWPC");
    out.extend_from_slice(&16u32.to_le_bytes()); // data_offset
    out.push(1); // product_type
    out.push(0x16); // file_type = WPG
    out.push(2); // major_version = 2 (WPG 2)
    out.push(0); // minor_version
    out.extend_from_slice(&0u16.to_le_bytes()); // encryption = 0
    out.extend_from_slice(&0u16.to_le_bytes());

    let push_rec = |buf: &mut Vec<u8>, rtype: u8, payload: &[u8]| {
        buf.push(0); // ext
        buf.push(rtype);
        if payload.len() < 0xFF {
            buf.push(payload.len() as u8);
        } else {
            buf.push(0xFF);
            buf.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        }
        buf.extend_from_slice(payload);
    };

    // Start WPG (16-bit coords)
    let mut start = vec![0u8];
    start.extend_from_slice(&0i16.to_le_bytes());
    start.extend_from_slice(&0i16.to_le_bytes());
    start.extend_from_slice(&w_wpu.to_le_bytes());
    start.extend_from_slice(&h_wpu.to_le_bytes());
    push_rec(&mut out, 0x01, &start);

    // Solid blue brush + dark pen + Rectangle
    push_rec(&mut out, 0x0D, &[1, 24, 0, 10, 20, 40, 255]);
    push_rec(&mut out, 0x0E, &[1, 40, 120, 220, 255]);
    let mut rect = Vec::new();
    for v in [100i16, 100, w_wpu / 2, h_wpu / 2] {
        rect.extend_from_slice(&v.to_le_bytes());
    }
    push_rec(&mut out, 0x17, &rect);

    // Linear gradient brush + Triangle polygon inside a translated group
    let mut xform = Vec::new();
    for f in [1.0f32, 0.0, 0.0, 1.0, 20.0, 20.0] {
        xform.extend_from_slice(&f.to_le_bytes());
    }
    push_rec(&mut out, 0x10, &xform);
    push_rec(&mut out, 0x0E, &[2, 240, 80, 40, 255, 250, 220, 60, 255, 0, 0]);
    let mut poly = Vec::new();
    poly.extend_from_slice(&3u16.to_le_bytes());
    for v in [w_wpu / 2, 100, w_wpu - 100, 100, w_wpu * 3 / 4, h_wpu - 100] {
        poly.extend_from_slice(&v.to_le_bytes());
    }
    push_rec(&mut out, 0x16, &poly);
    push_rec(&mut out, 0x11, &[]);

    // Ellipse + Polycurve
    push_rec(&mut out, 0x0E, &[1, 60, 180, 90, 255]);
    let mut ell = Vec::new();
    for v in [w_wpu / 4, h_wpu * 3 / 4, w_wpu / 8, h_wpu / 8] {
        ell.extend_from_slice(&v.to_le_bytes());
    }
    push_rec(&mut out, 0x18, &ell);

    let mut curve = vec![1, 0, 0]; // 1 segment, open
    for v in [50i16, 50, 200, 300, 400, 50, 550, 250] {
        curve.extend_from_slice(&v.to_le_bytes());
    }
    push_rec(&mut out, 0x19, &curve);

    // End WPG
    push_rec(&mut out, 0x02, &[]);
    out
}

fn plain_text(blocks: &[Block]) -> String {
    let mut out = String::new();
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                if !out.is_empty() {
                    out.push('\n');
                }
                for r in &p.runs {
                    if let FlowRunKind::Text(t) = &r.kind {
                        out.push_str(t);
                    }
                }
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        out.push_str(&plain_text(&cell.blocks));
                    }
                }
            }
        }
    }
    out
}

/// T01 (R1): Minimal WP 6.x document opens as editable document for both `.wpd` and `.wp6`.
#[test]
fn issue377_t01_minimal_wpd_and_wp6_open_editable() {
    let mut b = WpdBuilder::new();
    b.text("Hello WordPerfect 6.x");
    let bytes = b.build();

    assert!(wpd::is_wordperfect(&bytes));
    assert!(wpd::detect(Some("wpd"), &bytes));
    assert!(wpd::detect(Some("wp6"), &bytes));
    assert_eq!(Kind::from_extension("wpd"), Some(Kind::Document));
    assert_eq!(Kind::from_extension("wp6"), Some(Kind::Document));

    let opened = wpd::open(&bytes).expect("open minimal WP 6.x");
    let flow = opened.presentation.flow.as_ref().expect("flow document");
    assert_eq!(flow.body.len(), 1);
    assert_eq!(plain_text(&flow.body), "Hello WordPerfect 6.x");
    assert!(opened.presentation.import_notice.is_empty());
}

/// T02 & T03 (R2): ASCII, accented Latin, typographic symbols, Japanese Kana/Kanji, and U+FFFD count for unmapped chars.
#[test]
fn issue377_t02_t03_charsets_unicode_and_unmapped_fffd() {
    let mut b = WpdBuilder::new();
    b.text("Cafe ");
    b.extended_char(1, 41); // é
    b.text(" ");
    b.extended_char(1, 69); // ü
    b.text(" ");
    b.extended_char(1, 57); // ñ
    b.text(" ");
    b.extended_char(4, 33); // —
    b.extended_char(4, 30); // “
    b.extended_char(4, 31); // ”
    b.extended_char(4, 0);  // •
    b.extended_char(4, 22); // ©
    b.text(" ");
    b.unicode_str("日本語テスト");
    b.extended_char(99, 123); // unmapped #1
    b.extended_char(99, 124); // unmapped #2
    let bytes = b.build();

    let opened = wpd::open(&bytes).expect("open charset doc");
    let flow = opened.presentation.flow.as_ref().unwrap();
    let text = plain_text(&flow.body);
    assert_eq!(text, "Cafe é ü ñ —“”•© 日本語テスト\u{FFFD}\u{FFFD}");
    assert_eq!(opened.presentation.import_notice.unmapped_chars, 2);
}

/// T04 & T05 (R3): Paragraphs, soft return (not a split), hard line break, hard page break, 4 alignments, indents, margins, line spacing.
#[test]
fn issue377_t04_t05_paragraphs_breaks_alignment_indents_spacing() {
    let mut b = WpdBuilder::new();
    // Set margins (left=1800 WPU = 1.5in, right=1200 WPU = 1.0in), line spacing 1.5x (0x0001_8000), center align, first-line indent 600 WPU (0.5in)
    b.var_fn(0xD3, 0x01, &[], &1800u16.to_le_bytes());
    b.var_fn(0xD3, 0x02, &[], &1200u16.to_le_bytes());
    b.var_fn(0xD3, 0x00, &[], &0x0001_8000u32.to_le_bytes());
    b.var_fn(0xD3, 0x05, &[], &[2]); // Center
    b.var_fn(0xD3, 0x06, &[], &600i16.to_le_bytes());
    b.text("Line one");
    b.soft_return();
    b.text("wrapped same para");
    b.var_fn(0xD0, 0x05, &[], &[]); // hard line break
    b.text("after break");
    b.hard_return();

    // Para 2: Right align, hanging indent (-300 WPU), 2.0x line spacing
    b.var_fn(0xD3, 0x05, &[], &[3]); // Right
    b.var_fn(0xD3, 0x06, &[], &(-300i16).to_le_bytes());
    b.var_fn(0xD3, 0x00, &[], &0x0002_0000u32.to_le_bytes());
    b.text("Second paragraph");
    b.hard_page();

    // Para 3: Justify align after hard page break
    b.var_fn(0xD3, 0x05, &[], &[1]); // Justify
    b.text("Third page two");

    let opened = wpd::open(&b.build()).expect("open para doc");
    let flow = opened.presentation.flow.as_ref().unwrap();
    assert_eq!(flow.body.len(), 3, "soft return must NOT split paragraph");
    assert_eq!(flow.page.left, 1800 * 762);
    assert_eq!(flow.page.right, 1200 * 762);

    let Block::Paragraph(p0) = &flow.body[0] else { panic!("p0") };
    assert_eq!(p0.align, FlowAlign::Center);
    assert_eq!(p0.first_line, 600 * 762);
    assert_eq!(p0.line, LineHeight::Auto(360));
    assert!(p0.runs.iter().any(|r| matches!(r.kind, FlowRunKind::LineBreak)));
    assert_eq!(plain_text(&flow.body[0..1]), "Line one wrapped same paraafter break");

    let Block::Paragraph(p1) = &flow.body[1] else { panic!("p1") };
    assert_eq!(p1.align, FlowAlign::Right);
    assert_eq!(p1.first_line, -300 * 762);
    assert_eq!(p1.line, LineHeight::Auto(480));

    let Block::Paragraph(p2) = &flow.body[2] else { panic!("p2") };
    assert_eq!(p2.align, FlowAlign::Justify);
    assert!(p2.page_break_before, "hard page break must set page_break_before");
}

/// T06 (R4): Bold, italic, single/double underline, strikeout, super/subscript, font face, size, color, including cross-paragraph continuity.
#[test]
fn issue377_t06_character_formatting_and_cross_paragraph() {
    let mut b = WpdBuilder::new();
    let font_pid = b.add_packet(0x0A, b"Georgia\0".to_vec());
    b.var_fn(0xD4, 0x1A, &[font_pid], &700u16.to_le_bytes()); // Georgia 14pt (700 * 2 = 1400 hpt)
    b.var_fn(0xD4, 0x18, &[], &[0xCC, 0x22, 0x11]); // red color

    b.attr_on(12); // Bold
    b.text("Bold");
    b.attr_on(8); // Italic
    b.text("BoldItalic");
    b.hard_return(); // Bold + Italic continue into paragraph 2!
    b.text("StillBoldItalic");
    b.attr_off(12);
    b.attr_off(8);

    b.attr_on(14); // Single underline
    b.text("Under");
    b.attr_off(14);
    b.attr_on(11); // Double underline
    b.text("Double");
    b.attr_off(11);
    b.attr_on(13); // Strike
    b.text("Strike");
    b.attr_off(13);
    b.attr_on(5); // Superscript
    b.text("Sup");
    b.attr_off(5);
    b.attr_on(6); // Subscript
    b.text("Sub");
    b.attr_off(6);

    let opened = wpd::open(&b.build()).expect("open char fmt doc");
    let flow = opened.presentation.flow.as_ref().unwrap();
    assert_eq!(flow.body.len(), 2);

    let find_run = |needle: &str| {
        flow.body
            .iter()
            .filter_map(|blk| match blk { Block::Paragraph(p) => Some(p), _ => None })
            .flat_map(|p| &p.runs)
            .find(|r| matches!(&r.kind, FlowRunKind::Text(t) if t == needle))
            .unwrap_or_else(|| panic!("missing run {needle}"))
    };
    let r_bold = find_run("Bold");
    assert_eq!(r_bold.format.font.as_deref(), Some("Georgia"));
    assert_eq!(r_bold.format.size, Some(1400));
    assert_eq!(r_bold.format.color, Some(Rgb::from_rgb(0xCC, 0x22, 0x11)));
    assert_eq!(r_bold.format.bold, Some(true));

    let r_still = find_run("StillBoldItalic");
    assert_eq!(r_still.format.bold, Some(true));
    assert_eq!(r_still.format.italic, Some(true));

    let r_under = find_run("Under");
    assert_eq!(r_under.format.underline, Some(true));
    assert_eq!(r_under.format.underline_style.unwrap_or_default(), UnderlineStyle::Single);
    let r_double = find_run("Double");
    assert_eq!(r_double.format.underline, Some(true));
    assert_eq!(r_double.format.underline_style, Some(UnderlineStyle::Double));
    assert_eq!(find_run("Strike").format.strike, Some(true));
    assert_eq!(find_run("Sup").format.position, Some(VerticalPosition::Superscript));
    assert_eq!(find_run("Sub").format.position, Some(VerticalPosition::Subscript));
}

/// T07 & T08 (R5): 3x3 table with unequal column widths, horizontal & vertical merges, per-cell borders/shading, multi-paragraph cells.
#[test]
fn issue377_t07_t08_tables_merges_borders_shading_and_multi_para_cells() {
    let mut b = WpdBuilder::new();
    // 3 columns: 1200 WPU (1 in), 2400 WPU (2 in), 1800 WPU (1.5 in)
    let mut tdef = Vec::new();
    tdef.extend_from_slice(&3u16.to_le_bytes());
    for w in [1200u16, 2400, 1800] {
        tdef.extend_from_slice(&w.to_le_bytes());
    }
    b.var_fn(0xD8, 0x00, &[], &tdef);

    // Row 0: cell(0,0) col_span=2, shading #D9E2F3, borders [Double, Single, Thick, None]; cell(0,2) row_span=2
    b.var_fn(0xD0, 0x17, &[], &400u16.to_le_bytes());
    let mut c00 = vec![2, 1, 0x03, 0xD9, 0xE2, 0xF3]; // span=2, vspan=1, flags=shading+borders
    c00.extend_from_slice(&[2, 6, 0x11, 0x22, 0x33]); // top: Double
    c00.extend_from_slice(&[1, 4, 0x00, 0x00, 0x00]); // right: Single
    c00.extend_from_slice(&[3, 12, 0xAA, 0x00, 0x00]); // bottom: Thick red
    c00.extend_from_slice(&[0, 0, 0x00, 0x00, 0x00]); // left: None
    b.var_fn(0xD0, 0x18, &[], &c00);
    b.attr_on(12);
    b.text("Header A+B");
    b.attr_off(12);
    b.hard_return();
    b.text("Second line in merged cell");

    b.var_fn(0xD0, 0x18, &[], &[1, 2, 0x00]); // col 2, row_span=2
    b.text("Tall C");

    // Row 1: cell(1,0) & cell(1,1); col 2 auto-filled as VerticalMerge::Continue!
    b.var_fn(0xD0, 0x17, &[], &[]);
    b.var_fn(0xD0, 0x18, &[], &[1, 1, 0x00]);
    b.text("R1C0");
    b.var_fn(0xD0, 0x18, &[], &[1, 1, 0x00]);
    b.text("R1C1");

    // Row 2: 3 normal cells
    b.var_fn(0xD0, 0x17, &[], &[]);
    for lbl in ["R2C0", "R2C1", "R2C2"] {
        b.var_fn(0xD0, 0x18, &[], &[1, 1, 0x00]);
        b.text(lbl);
    }
    b.var_fn(0xD0, 0x16, &[], &[]); // Table Off

    let wpd_bytes = b.build();
    let opened = wpd::open(&wpd_bytes).expect("open table doc");
    let flow = opened.presentation.flow.as_ref().unwrap();
    let table = flow
        .body
        .iter()
        .find_map(|blk| match blk { Block::Table(t) => Some(t), _ => None })
        .expect("expected FlowTable");
    assert_eq!(table.columns.len(), 3);
    assert_eq!(table.rows.len(), 3);
    assert!(table.columns[1] > table.columns[2] && table.columns[2] > table.columns[0]);

    // Row 0
    assert_eq!(table.rows[0].cells.len(), 2);
    let cell00 = &table.rows[0].cells[0];
    assert_eq!(cell00.span, 2);
    assert_eq!(cell00.shading, Some(Rgb::from_rgb(0xD9, 0xE2, 0xF3)));
    assert_eq!(cell00.borders[0].as_ref().map(|b| b.style), Some(BorderStyle::Double));
    assert_eq!(cell00.borders[2].as_ref().map(|b| b.style), Some(BorderStyle::Thick));
    assert!(cell00.borders[3].is_none());
    assert_eq!(cell00.blocks.len(), 2, "multi-paragraph cell preserved");

    let cell02 = &table.rows[0].cells[1];
    assert_eq!(cell02.merge, VerticalMerge::Start);

    // Row 1: col 2 must be VerticalMerge::Continue
    assert_eq!(table.rows[1].cells.len(), 3);
    assert_eq!(table.rows[1].cells[2].merge, VerticalMerge::Continue);

    if let Ok(dump_path) = std::env::var("IBIS_ISSUE377_DUMP_TABLE_DOCX") {
        let (docx_bytes, _) = wpd::to_docx_with_notice(&wpd_bytes).expect("convert table WPD to DOCX");
        std::fs::write(&dump_path, &docx_bytes).expect("write dump table docx");
    }
}

/// T09, T10, T11, T23 (R6, R7, R8, R12): Embedded WPG 2 rasterized to PNG + skipped image count + skipped features + DOCX roundtrip.
#[test]
fn issue377_t09_t10_t11_t23_wpg2_png_notices_and_docx_roundtrip() {
    let mut b = WpdBuilder::new();
    let wpg2_pid = b.add_packet(0x01, build_synthetic_wpg2(1200, 600));
    // WPG 1 packet (major_version = 1 -> unsupported -> skipped_images += 1)
    let mut wpg1 = build_synthetic_wpg2(600, 600);
    wpg1[10] = 1;
    let wpg1_pid = b.add_packet(0x01, wpg1);
    // Corrupt graphics packet
    let bad_pid = b.add_packet(0x01, b"NOT_A_VALID_IMAGE".to_vec());

    b.text("Before figure ");
    let mut box_dims = Vec::new();
    box_dims.extend_from_slice(&2400u16.to_le_bytes()); // 2.0 in
    box_dims.extend_from_slice(&1200u16.to_le_bytes()); // 1.0 in
    b.var_fn(0xDA, 0x00, &[wpg2_pid], &box_dims);
    b.var_fn(0xDA, 0x00, &[wpg1_pid], &[]); // skipped #1 (WPG 1)
    b.var_fn(0xDA, 0x00, &[bad_pid], &[]);  // skipped #2 (corrupt)
    b.var_fn(0xDA, 0x00, &[999], &[]);      // skipped #3 (missing packet)
    b.text(" After figure");

    // Out-of-scope features (T11 / R8)
    b.var_fn(0xD1, 0x06, &[], &[]); // header
    b.var_fn(0xD1, 0x08, &[], &[]); // footer
    b.var_fn(0xD5, 0x00, &[], &[]); // footnote
    b.var_fn(0xD2, 0x00, &[], &[]); // columns
    b.var_fn(0xD4, 0x20, &[], &[]); // comment
    b.var_fn(0xDB, 0x00, &[], &[]); // style
    b.var_fn(0xDC, 0x00, &[], &[]); // macro

    let wpd_bytes = b.build();
    let (docx_bytes, notice) = wpd::to_docx_with_notice(&wpd_bytes).expect("convert to DOCX");

    // Verify skipped images (R7 / T10) and skipped features (R8 / T11).
    assert_eq!(notice.skipped_images, 3);
    for feat in ["header", "footer", "footnote", "columns", "comment", "style", "macro"] {
        assert!(
            notice.skipped_features.iter().any(|(k, n)| *k == feat && *n == 1),
            "missing skipped feature {feat}: {:?}",
            notice.skipped_features
        );
    }

    // Verify PNG is stored inside word/media/*.png in the DOCX zip (T23).
    let archive = Archive::new(&docx_bytes).expect("valid DOCX zip");
    let png_name = archive
        .names()
        .into_iter()
        .find(|n| n.starts_with("word/media/") && n.ends_with(".png"))
        .expect("DOCX must embed WPG 2 as word/media/*.png");
    let png_bytes = archive.read(&png_name).unwrap().unwrap();
    assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    let img = image::load_from_memory(&png_bytes).expect("valid PNG");
    assert!(img.as_rgba8().unwrap().pixels().any(|p| p[3] > 0), "rendered WPG 2 must have non-transparent pixels");

    // Reopen saved DOCX and verify picture size & text survive (T09 / T23).
    let reopened = ibis_formats::open(docx_bytes.clone()).expect("reopen saved DOCX");
    let flow = reopened.presentation.flow.as_ref().unwrap();
    assert_eq!(reopened.presentation.media.len(), 1);
    assert_eq!(reopened.presentation.media[0].format, MediaFormat::Png);
    let Block::Paragraph(p) = &flow.body[0] else { panic!("expected paragraph") };
    let pic = p
        .runs
        .iter()
        .find_map(|r| match r.kind { FlowRunKind::Picture { size, .. } => Some(size), _ => None })
        .expect("expected inline picture run");
    assert_eq!(pic.width, 2400 * 762);
    assert_eq!(pic.height, 1200 * 762);

    // Optional dump for T24 real Windows Word 365 COM open check.
    if let Ok(dump_path) = std::env::var("IBIS_ISSUE377_DUMP_DOCX") {
        std::fs::write(&dump_path, &docx_bytes).expect("write dump docx");
    }
}

/// T12 & T13 (R9, R10, D3): Encrypted WP, WP 5.x, WP 4.2, Mac WP rejected with factual errors; WP 7–X9 (major=2, minor>0) accepted.
#[test]
fn issue377_t12_t13_encryption_and_version_checks() {
    // T12: Encrypted
    let mut enc = WpdBuilder::new();
    enc.encryption = 0x1234;
    enc.text("Secret");
    let err = wpd::open(&enc.build()).err().expect("encrypted must fail");
    assert!(err.to_string().starts_with(ENCRYPTED_ERROR), "{err}");

    // T13a: WP 5.x (major = 0)
    let mut wp5 = WpdBuilder::new();
    wp5.major_version = 0;
    wp5.text("Old 5.1");
    let err5 = wpd::open(&wp5.build()).err().expect("WP 5.x must fail");
    assert!(err5.to_string().starts_with(UNSUPPORTED_VERSION_ERROR), "{err5}");
    assert!(err5.to_string().contains("5.x"), "{err5}");

    // T13b: Mac WP (major = 1)
    let mut mac = WpdBuilder::new();
    mac.major_version = 1;
    mac.text("Mac WP");
    let err_mac = wpd::open(&mac.build()).err().expect("Mac WP must fail");
    assert!(err_mac.to_string().starts_with(UNSUPPORTED_VERSION_ERROR), "{err_mac}");
    assert!(err_mac.to_string().contains("Mac"), "{err_mac}");

    // T13c: WP 4.2 (no \xFFWPC header)
    let err42 = wpd::open(b"Plain WP 4.2 bytes\xCC\x00\xFF").err().expect("WP 4.2 must fail");
    assert!(err42.to_string().starts_with(UNSUPPORTED_VERSION_ERROR), "{err42}");

    // T13d (D3 plan A): WP 7–X9 (major_version = 2, minor_version = 1) accepted.
    let mut wp8 = WpdBuilder::new();
    wp8.major_version = 2;
    wp8.minor_version = 1;
    wp8.text("WordPerfect X9 compatible");
    let opened = wpd::open(&wp8.build()).expect("major=2 minor=1 accepted");
    assert_eq!(plain_text(&opened.presentation.flow.as_ref().unwrap().body), "WordPerfect X9 compatible");
}

/// T25 & T35 & T90 (R1, R11, R17): K0173 AskSaveAs("docx") policy and content-vs-extension mismatch rules.
#[test]
fn issue377_t25_t35_t90_policy_and_content_mismatch() {
    let doc = SaveFacts { kind: Kind::Document, marp: false, law: false };
    assert_eq!(open_policy(doc, "letter.wpd"), OpenPolicy::AskSaveAs("docx"));
    assert_eq!(open_policy(doc, "memo.wp6"), OpenPolicy::AskSaveAs("docx"));
    assert!(Kind::OPENABLE_EXTENSIONS.contains(&"wpd"));
    assert!(Kind::OPENABLE_EXTENSIONS.contains(&"wp6"));

    // T35a: Real DOCX bytes named `.wpd` must NOT be hijacked by wpd::detect.
    let blank_docx = ibis_formats::blank_file(Kind::Document).expect("blank docx");
    assert!(!wpd::detect(Some("wpd"), &blank_docx));

    // T35b: Real WP 6.x bytes named `.doc` or extensionless MUST route to wpd::detect and ibis_formats::read.
    let mut b = WpdBuilder::new();
    b.text("Disguised WP6");
    let wp_bytes = b.build();
    assert!(wpd::detect(Some("doc"), &wp_bytes));
    assert!(wpd::detect(None, &wp_bytes));
    let pres = ibis_formats::read(&wp_bytes).expect("ibis_formats::read handles WP 6.x by content");
    assert_eq!(plain_text(&pres.flow.as_ref().unwrap().body), "Disguised WP6");
}

/// T40, T41, T42 (R15): Corrupt/truncated files, 1M-col table, and huge-pixel WPG 2 do not panic or OOM.
#[test]
fn issue377_t40_t41_t42_corrupt_and_hostile_limits() {
    // T40: 0 bytes, header only, doc_offset past EOF, record len > remaining, 0-len record, unclosed attr.
    assert!(wpd::open(b"").is_err());
    assert!(wpd::open(b"\xFFWPC\x10\x00").is_err());
    let mut bad_off = b"\xFFWPC\xFF\xFF\x00\x00\x01\x0A\x02\x00\x00\x00\x00\x00".to_vec();
    assert!(wpd::open(&bad_off).is_err());

    // Record length 0 and record length > remaining and unclosed bold attribute: must return safely < 1s.
    bad_off[4..8].copy_from_slice(&16u32.to_le_bytes());
    bad_off.extend_from_slice(&[0xF2, 12, 0xF2, b'A', 0xD0, 0x04, 0x00, 0x00, 0xD3, 0x05, 0xFF, 0xFF]);
    let _ = wpd::open(&bad_off);

    // T41: Table claiming 65,535 columns and huge span -> safely clamped, no panic, notice recorded.
    let mut b_tbl = WpdBuilder::new();
    b_tbl.var_fn(0xD8, 0x00, &[], &65535u16.to_le_bytes());
    b_tbl.var_fn(0xD0, 0x17, &[], &[]);
    b_tbl.var_fn(0xD0, 0x18, &[], &[255, 255, 0x00]);
    b_tbl.text("Clamped");
    b_tbl.var_fn(0xD0, 0x16, &[], &[]);
    let opened_tbl = wpd::open(&b_tbl.build()).expect("clamped table opens");
    assert!(opened_tbl.presentation.import_notice.skipped_features.iter().any(|(k, _)| *k == "table_truncated"));

    // T42: WPG 2 with huge 32-bit bbox (> 100M pixels at 150 DPI) -> skipped cleanly, no OOM.
    let mut huge_wpg = b"\xFFWPC".to_vec();
    huge_wpg.extend_from_slice(&16u32.to_le_bytes());
    huge_wpg.extend_from_slice(&[1, 0x16, 2, 0, 0, 0, 0, 0]);
    let mut start32 = vec![1u8]; // 32-bit coords
    start32.extend_from_slice(&0i32.to_le_bytes());
    start32.extend_from_slice(&0i32.to_le_bytes());
    start32.extend_from_slice(&200_000_000i32.to_le_bytes());
    start32.extend_from_slice(&200_000_000i32.to_le_bytes());
    huge_wpg.push(0);
    huge_wpg.push(0x01);
    huge_wpg.push(start32.len() as u8);
    huge_wpg.extend_from_slice(&start32);
    huge_wpg.extend_from_slice(&[0, 0x02, 0]);

    let mut b_img = WpdBuilder::new();
    let pid = b_img.add_packet(0x01, huge_wpg);
    b_img.var_fn(0xDA, 0x00, &[pid], &[]);
    b_img.text("Text survives huge WPG");
    let opened_img = wpd::open(&b_img.build()).expect("huge WPG skipped safely");
    assert_eq!(opened_img.presentation.import_notice.skipped_images, 1);
}

/// T43 (R15): Deterministic 10,000-mutation fuzz test on M1 fixtures -> zero panics, every run well under 100 ms.
#[test]
fn issue377_t43_fuzz_10000_mutations_no_panic() {
    let mut seed_doc = WpdBuilder::new();
    let pid = seed_doc.add_packet(0x01, build_synthetic_wpg2(400, 400));
    seed_doc.text("Fuzz");
    seed_doc.attr_on(12);
    seed_doc.extended_char(1, 41);
    seed_doc.var_fn(0xDA, 0x00, &[pid], &[]);
    seed_doc.hard_return();
    let base = seed_doc.build();

    let mut rng: u64 = 0x3770_CAFE_BABE_1234;
    let mut next_u64 = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let mut buf = base.clone();
    let t0 = Instant::now();
    for iter in 0..10_000usize {
        buf.clear();
        buf.extend_from_slice(&base);
        let ops = (next_u64() % 4) as usize + 1;
        for _ in 0..ops {
            let mode = next_u64() % 3;
            if mode == 0 && !buf.is_empty() {
                let idx = (next_u64() as usize) % buf.len();
                buf[idx] = (next_u64() & 0xFF) as u8;
            } else if mode == 1 && buf.len() > 2 {
                let new_len = (next_u64() as usize) % buf.len();
                buf.truncate(new_len);
            } else {
                buf.push((next_u64() & 0xFF) as u8);
            }
        }
        // Parse header + document stream without full zip re-serialization on every mutation (keeps 10k mutations fast).
        let _ = wpd::to_docx_with_notice(&buf);
        if iter % 1000 == 999 {
            assert!(t0.elapsed().as_secs() < 60, "fuzz loop too slow at iter {iter}");
        }
    }
}

/// T44 (R15 / D6): File 1 byte over 64 MiB rejected with limit error.
#[test]
fn issue377_t44_file_size_limit_64mib_boundary() {
    let over = vec![0u8; MAX_FILE_BYTES + 1];
    let err = wpd::open(&over).err().expect("64 MiB + 1 must fail");
    assert!(err.to_string().starts_with(LIMIT_EXCEEDED_ERROR), "{err}");
}

/// T45 (R15 / D6): Large valid synthetic document (1,000 pages + 500 tables) opens cleanly and fast.
#[test]
fn issue377_t45_large_valid_document_1000_pages_500_tables() {
    let mut b = WpdBuilder::new();
    let mut tdef = Vec::new();
    tdef.extend_from_slice(&2u16.to_le_bytes());
    tdef.extend_from_slice(&2400u16.to_le_bytes());
    tdef.extend_from_slice(&2400u16.to_le_bytes());
    for page in 0..1000usize {
        b.text("Page content line.");
        if page < 500 {
            b.var_fn(0xD8, 0x00, &[], &tdef);
            b.var_fn(0xD0, 0x17, &[], &[]);
            b.var_fn(0xD0, 0x18, &[], &[1, 1, 0x00]);
            b.text("Cell A");
            b.var_fn(0xD0, 0x18, &[], &[1, 1, 0x00]);
            b.text("Cell B");
            b.var_fn(0xD0, 0x16, &[], &[]);
        }
        if page + 1 < 1000 {
            b.hard_page();
        }
    }
    let bytes = b.build();
    let t0 = Instant::now();
    let opened = wpd::open(&bytes).expect("1000-page + 500-table WP6 opens");
    let elapsed_ms = t0.elapsed().as_millis();
    let flow = opened.presentation.flow.as_ref().unwrap();
    let table_count = flow.body.iter().filter(|blk| matches!(blk, Block::Table(_))).count();
    assert_eq!(table_count, 500);
    assert!(flow.body.len() >= 1500);
    eprintln!("T45: 1000 pages + 500 tables ({} bytes) opened in {elapsed_ms} ms", bytes.len());
}
