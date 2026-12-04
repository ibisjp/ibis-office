// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The value of a field of a CSV file the browser version of the SQL panel reads (data, not a field of a panel: a number when the text is one, else the text).

use ibis_doc_model::CellValue;

pub(crate) fn csv_field_value(field: &str, typing: ibis_calc::input::CsvTyping) -> CellValue {
    typing.table_value(field)
}
