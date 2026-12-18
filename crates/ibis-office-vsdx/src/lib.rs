// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The drawing (`.vsdx`) format of ibisOffice (#292, the design `tasks/doc/design/292-vsdx-editor.md`). The stencil table, the placement of a stencil's shape on the page and the
//! starter templates are here (`stencil`), on the model `ibis_doc_model::diagram::Diagram`; the format's editor (the window's parts) is added to this crate.

pub mod stencil;
pub mod editor;
pub mod picture;
pub use editor::DiagramFormat;
pub use ibis_vsdx;
