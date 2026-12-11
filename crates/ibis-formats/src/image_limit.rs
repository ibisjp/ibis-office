// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The app's one limit of the size of a picture: this is the name the crates above use. The one definition (and its tests) is in `ibis_ooxml::image_limit`, a crate the readers of
//! XPS, OFD and DocuWorks and the Windows shell extension can reach too (so that no format keeps a limit of its own).
pub use ibis_ooxml::image_limit::*;
