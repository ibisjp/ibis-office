// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The box a shape on a sheet is anchored by (`xdr:twoCellAnchor`'s `from` and `to`): delegates to `ibis_doc_model::sheet_anchor` so there is a single source of truth (#365 T24e, #439).

pub(crate) use ibis_doc_model::sheet_anchor::anchor_box;
