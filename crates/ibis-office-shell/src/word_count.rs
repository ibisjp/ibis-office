// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Counting words and characters of a text (Word's 文字カウント): what the document's count panel and the workbook's
//! word-count panel both use. The rule lives in `ibis_doc_model::word_count`, where the `NUMWORDS` field counts by it too (#295).
pub use ibis_doc_model::word_count::*;
