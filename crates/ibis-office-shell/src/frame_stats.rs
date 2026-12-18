// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Re-exports `ibis_office_base::frame_stats` so shell, render, and format crates share one counter registry (#392).

pub use ibis_office_base::frame_stats::*;
