// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What every ibisOffice crate shares and that needs nothing of the editor window: the clock (`clock`), where the user's data
//! and settings are kept (`app_data`, `settings`), the UI's words (`i18n`) and the CMYK converter in use (`cmyk`).
//!
//! The crate below the drawing (`ibis-office-render`) and the window (`ibis-office-app`): see tasks/doc/crate-split-plan.md.

pub mod app_data;
#[cfg(all(any(target_os = "macos", target_os = "linux", windows), any(test, feature = "scenarios")))]
pub(crate) mod scenario_folder;
#[cfg(not(target_family = "wasm"))]
pub mod data_migration;
#[cfg(not(target_family = "wasm"))]
pub mod cache_cleanup;
pub mod plain_path;
pub mod clock;
#[cfg(not(target_family = "wasm"))]
pub mod end;
pub mod cmyk;
pub mod body_picture;
pub mod frame_stats;
pub mod picture_cache;
pub mod text_direction;
pub mod touch_mode;
pub mod i18n;
pub mod kept_file;
pub mod settings;
