// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0276 (`tasks/doc/test-design/K0276.md`): the Quick Look preview of a table (CSV, TSV) is one page as large as its cells, of the heading and at most
//! 1000 lines under it, with a grey notice under the last line when the file has more (or was cut where Quick Look stops reading). The thumbnail reads
//! the heading and 50 lines. Only Quick Look: the app's own export and printing of the same files keep their pages.
use ibis_doc_model::sheet::{CellAlign, CellKind, CellStyle, CellValue, Sheet, SheetCell};
use ibis_doc_model::{Presentation, Rgb, ShapeKind};

/// The lines under the heading the preview shows (the user, 2026-12-16: "最大行を1000行とかにして").
pub(crate) const PREVIEW_LINES: usize = 1000;
/// The lines under the heading a thumbnail reads (the user: "サムネイルのときは、50行ぐらい読むだけで良い").
pub(crate) const THUMBNAIL_LINES: usize = 50;
/// The longest side of a PDF page, in points (ISO 32000-1, annex C: 14,400 units of the default user space).
const PDF_PAGE_LIMIT_PT: i64 = 14_400;
const EMU_PER_PT: i64 = 12_700;
/// The paper round the cells: a quarter of an inch on each side.
const MARGIN: i64 = ibis_doc_model::EMU_PER_INCH / 4;
/// The grey of the notice: the secondary text of the app's light palette.
const NOTICE_GREY: Rgb = Rgb(0x80_80_80);

/// Whether a file of this name is a table the preview shows on one page.
/// The extensions come from the one list (`document_types`, K0189): those marked as text tables.
pub(crate) fn is_table(name: &str) -> bool {
    ibis_formats::document_types::path_extension(std::path::Path::new(name)).is_some_and(ibis_formats::document_types::is_text_table)
}

/// Whether a file of this name is Markdown, which the preview shows on one tall page.
/// The extensions come from the one list (`document_types`, K0189): those marked as Markdown.
pub(crate) fn is_markdown(name: &str) -> bool {
    ibis_formats::document_types::path_extension(std::path::Path::new(name)).is_some_and(ibis_formats::document_types::is_markdown)
}

/// A Markdown document on one tall page: the paper keeps a portrait paper's width (its narrower side: the text never runs wider than the reader's paper, so
/// nothing scrolls sideways), and runs down to a PDF page's limit with no header or footer; the export ends that page under the text
/// (`export::set_document_last_page_fitted`). A document longer than the limit goes on to a second page there (the user's question Q4: see
/// `page_within_the_limit`).
pub(crate) fn one_tall_document(presentation: &mut Presentation) {
    let Some(doc) = presentation.flow.as_mut() else { return };
    let doc = std::sync::Arc::make_mut(doc);
    let tall = |page: &mut ibis_doc_model::PageSetup| {
        let width = page.size.width.min(page.size.height);
        page.size = ibis_doc_model::EmuSize::new(width, PDF_PAGE_LIMIT_PT * EMU_PER_PT);
        page.header = 0;
        page.footer = 0;
    };
    tall(&mut doc.page);
    for block in &mut doc.body {
        if let ibis_doc_model::Block::Paragraph(p) = block
            && let Some(section) = p.section.as_mut()
        {
            tall(&mut std::sync::Arc::make_mut(section).page);
        }
    }
}

/// The first `lines` lines of a table file and whether more follows. A line break inside a quoted cell does not end a line. UTF-16 (with its byte order
/// mark) is first made UTF-8 with a mark, so that the line breaks are found; every other encoding the reader knows has its `\n` and `"` as single bytes.
pub(crate) fn head_of_table(bytes: &[u8], lines: usize) -> (std::borrow::Cow<'_, [u8]>, bool) {
    let utf16 = match bytes {
        [0xFF, 0xFE, rest @ ..] => Some((rest, true)),
        [0xFE, 0xFF, rest @ ..] => Some((rest, false)),
        _ => None,
    };
    if let Some((rest, little)) = utf16 {
        let units = rest.chunks_exact(2).map(|p| if little { u16::from_le_bytes([p[0], p[1]]) } else { u16::from_be_bytes([p[0], p[1]]) });
        let text: String = char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
        let mut utf8 = vec![0xEF, 0xBB, 0xBF];
        utf8.extend_from_slice(text.as_bytes());
        // limit-ok: one level only. The text given again starts with the UTF-8 BOM (EF BB BF), which neither UTF-16 BOM above matches,
        // so this call reads it as UTF-8 and does not come back here.
        let (head, more) = head_of_table(&utf8, lines);
        return (std::borrow::Cow::Owned(head.into_owned()), more);
    }
    let mut quoted = false;
    let mut seen = 0;
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'"' => quoted = !quoted,
            b'\n' if !quoted => {
                seen += 1;
                if seen == lines {
                    let more = bytes[i + 1..].iter().any(|b| !b.is_ascii_whitespace());
                    return (std::borrow::Cow::Borrowed(&bytes[..=i]), more);
                }
            }
            _ => {}
        }
    }
    (std::borrow::Cow::Borrowed(bytes), false)
}

/// A table cut where Quick Look stopped reading, without the line it was cut in (the rest of that line is not there: a part of a row, or of a quoted cell).
pub(crate) fn whole_lines(head: std::borrow::Cow<'_, [u8]>) -> std::borrow::Cow<'_, [u8]> {
    match head.iter().rposition(|&b| b == b'\n') {
        Some(end) if end + 1 < head.len() => match head {
            std::borrow::Cow::Borrowed(b) => std::borrow::Cow::Borrowed(&b[..=end]),
            std::borrow::Cow::Owned(mut b) => {
                b.truncate(end + 1);
                std::borrow::Cow::Owned(b)
            }
        },
        _ => head,
    }
}

/// The table read from the file becomes one page: no breaks, no headers and footers, no fitting, the paper round it (`fit_paper`, once the export has measured
/// the text that runs past the cells). `notice`: the words under the last line, in a row of their own: the sheet, its frame and its slide reach to that row's foot, for
/// what is below the slide's end is not drawn.
pub(crate) fn one_page(presentation: &mut Presentation, notice: Option<&str>) {
    for slide in &mut presentation.slides {
        let mut notice_end = 0;
        for shape in &mut slide.shapes {
            let ShapeKind::Sheet(sheet) = &mut shape.kind else { continue };
            let sheet = std::sync::Arc::make_mut(sheet);
            if let Some(words) = notice {
                let row = sheet.cells.iter().map(|c| c.row).max().map_or(0, |r| r + 1);
                let mut style = sheet.styles.first().cloned().unwrap_or_default();
                style.color = NOTICE_GREY;
                style.color_theme = None;
                // From the sheet's first column on, over the empty cells beside it: Arabic and Hebrew words in a sheet that runs from left to right would end in that column, cut
                // at the sheet's edge.
                if !sheet.right_to_left {
                    style.align = CellAlign::Left;
                }
                let height = notice_row(&style, sheet.default_row);
                let before: i64 = sheet.rows.iter().sum();
                if sheet.rows.len() <= row as usize {
                    sheet.rows.resize(row as usize, sheet.default_row);
                    sheet.rows.push(height);
                } else {
                    sheet.rows[row as usize] = sheet.rows[row as usize].max(height);
                }
                shape.frame.height += sheet.rows.iter().sum::<i64>() - before;
                // The grid may go on past the rows in use, and the slide ends where they do: it has to reach the notice's foot.
                notice_end = notice_end.max(shape.frame.y + sheet.rows[..=row as usize].iter().sum::<i64>());
                sheet.styles.push(style);
                let style = (sheet.styles.len() - 1) as u32;
                sheet.cells.push(SheetCell { row, column: 0, value: CellValue::Text(words.to_string()), text: words.to_string(), kind: CellKind::Text, formula: None, style, phonetic: None, runs: None });
            }
            let print = &mut sheet.print;
            print.fit_to = None;
            print.landscape = false;
            print.margins = [MARGIN; 4];
            print.header_margin = 0;
            print.footer_margin = 0;
            print.header_footer = Default::default();
            print.centered = (false, false);
            print.row_breaks.clear();
            print.column_breaks.clear();
            sheet.print_area = None;
        }
        if let Some(size) = &mut slide.size {
            size.height = size.height.max(notice_end);
        }
    }
}

/// The height of the notice's row (EMU): the sheet's default row, or the row its typeface needs where that is taller (the Normal font's row of Excel for Windows,
/// where the typeface can be measured).
fn notice_row(style: &CellStyle, default_row: i64) -> i64 {
    let points = f64::from(style.font_size) / 100.0;
    let needed = style.font.as_deref().and_then(|font| ibis_formats::font_digit::standard_row_px(font, points, 96.0));
    needed.map_or(default_row, |px| default_row.max((f64::from(px) * 0.75 * EMU_PER_PT as f64).round() as i64))
}

/// The paper of a sheet made one page by `one_page`, round its cells and `printed_width` (EMU: as far right as the printed text reaches, the columns it spills
/// into: `export::prepare_sheet_print_text`). The export calls it (`export::set_sheet_paper_fit`) before it cuts the sheet into pages.
pub(crate) fn fit_paper(sheet: &mut Sheet, printed_width: i64) {
    let last_row = sheet.cells.iter().map(|c| c.row).max().unwrap_or(0);
    let last_column = sheet.cells.iter().map(|c| c.column).max().unwrap_or(0);
    let columns = first_sizes(&sheet.columns, last_column, sheet.default_column);
    let rows = first_sizes(&sheet.rows, last_row, sheet.default_row);
    let spilled = (printed_width - columns.iter().sum::<i64>()).max(0);
    let whole_pixels = *sheet.printed;
    let (scale, paper) = page_within_the_limit(|scale| size_at(&columns, scale, whole_pixels) + spilled, |scale| size_at(&rows, scale, whole_pixels));
    sheet.print.scale = scale;
    sheet.print.paper = paper;
}

/// The sizes of the columns (rows) `0..=last`: the sheet's, and `default` past its grid.
fn first_sizes(sizes: &[i64], last: u32, default: i64) -> Vec<i64> {
    (0..=last as usize).map(|i| sizes.get(i).copied().unwrap_or(default)).collect()
}

/// What `sizes` add up to on a page at `scale` percent, in the sheet's own EMU: at 100 % as they are, and at a smaller scale each as `export::zoom_printed_rows` draws it, whole
/// pixels of the printer in a sheet laid out for it (`whole_pixels`), which over many rows may be more than the rows are at 100 %.
fn size_at(sizes: &[i64], scale: i64, whole_pixels: bool) -> i64 {
    if scale == 100 || !whole_pixels {
        return sizes.iter().sum();
    }
    sizes.iter().map(|&size| crate::export::zoomed_row(size, scale as f64 / 100.0)).sum()
}

/// The scale (percent) and the paper (EMU) of one page holding cells `width` by `height` (EMU, at a scale). Where a side would pass a PDF page's limit, the
/// scale goes down until it fits (no smaller than 10 %; past that the export breaks the page there).
///
/// What to do past the limit is the user's question Q4 (`tasks/doc/test-design/K0276.md` 3; (a) one page anyway, (b) a page break there, (c) cut there with a notice,
/// or this smaller scale): this function is the one place that answer goes.
fn page_within_the_limit(width: impl Fn(i64) -> i64, height: impl Fn(i64) -> i64) -> (u32, (i64, i64)) {
    let limit = PDF_PAGE_LIMIT_PT * EMU_PER_PT;
    // Room for the printer's last grid line and a column's border beyond the cells (`export::sheet_pages_with_text`).
    let slack = MARGIN;
    let room = limit - 2 * MARGIN - slack;
    let mut scale = (100 * room / width(100).max(1)).min(100 * room / height(100).max(1)).clamp(10, 100);
    while scale > 10 && (width(scale) * scale / 100 > room || height(scale) * scale / 100 > room) {
        scale -= 1;
    }
    let side = |cells: i64| (cells * scale / 100 + 2 * MARGIN + slack).min(limit);
    (scale as u32, (side(width(scale)), side(height(scale))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn k0276_the_head_of_a_table() {
        let (head, more) = head_of_table(b"h\n1\n2\n3\n", 3);
        assert_eq!((&*head, more), (&b"h\n1\n2\n"[..], true));
        let (head, more) = head_of_table(b"h\n1\n2\n", 3);
        assert_eq!((&*head, more), (&b"h\n1\n2\n"[..], false), "exactly as many lines: nothing more");
        let (head, more) = head_of_table(b"h\n1\n2", 3);
        assert_eq!((&*head, more), (&b"h\n1\n2"[..], false), "no break at the end");
        let (head, more) = head_of_table(b"h\n1\n2\n\n\r\n", 3);
        assert!(!more && head.len() == 6, "only blank lines after");
        let (head, more) = head_of_table(b"h\n\"a\nb\"\n2\n3\n", 3);
        assert_eq!((&*head, more), (&b"h\n\"a\nb\"\n2\n"[..], true), "a break in quotes is in the cell");
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("h\n1\n2\n".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let (head, more) = head_of_table(&utf16, 2);
        assert_eq!((&*head, more), (&b"\xEF\xBB\xBFh\n1\n"[..], true), "UTF-16 is made UTF-8 with its mark");
    }

    #[test]
    fn k0276_a_cut_table_loses_the_line_it_was_cut_in() {
        assert_eq!(&*whole_lines(std::borrow::Cow::Borrowed(b"h\n1\n2,ab")), b"h\n1\n");
        assert_eq!(&*whole_lines(std::borrow::Cow::Borrowed(b"h\n1\n")), b"h\n1\n", "cut at a line's end");
        assert_eq!(&*whole_lines(std::borrow::Cow::Borrowed(b"h,abc")), b"h,abc", "one line: kept");
    }
}
