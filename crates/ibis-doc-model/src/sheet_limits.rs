// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The limits of a worksheet, in one place for the file readers (what a file may say: #339) and the screen (what a person may set): Excel's own, from Microsoft's "Excel
//! specifications and limits" (1,048,576 rows by 16,384 columns, a column at most 255 characters wide, a row at most 409 pt high: the file stores 409.5, which is what Excel's automatic
//! height reaches, so 409.5 is the one value).

/// The rows of a worksheet.
pub const MAX_ROWS: u32 = 1_048_576;
/// The columns of a worksheet (up to XFD).
pub const MAX_COLUMNS: u32 = 16_384;
/// The highest a row can be, in points.
pub const MAX_ROW_HEIGHT_PT: f64 = 409.5;
/// The widest a column can be, in characters of the workbook's default font.
pub const MAX_COLUMN_WIDTH_CHARS: f64 = 255.0;
/// The largest margin a page can have, in inches (the paper's largest side).
pub const MAX_MARGIN_INCHES: f64 = 49.0;
