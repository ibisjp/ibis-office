// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and masanork (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/247)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Android platform backend of GPUI (empty on any other target but for `appearance`, `input`, `keyboard_check`, `main_queue` and `splash`, so that the workspace checks and unit-tests everywhere).
pub mod appearance;
pub mod input;
pub mod keyboard_check;
pub mod main_queue;
pub mod splash;
#[cfg(target_os = "android")]
mod dispatcher;
#[cfg(target_os = "android")]
mod display;
#[cfg(target_os = "android")]
mod ime_key;
#[cfg(target_os = "android")]
mod jni_bridge;
#[cfg(target_os = "android")]
mod platform;
#[cfg(target_os = "android")]
mod window;

#[cfg(target_os = "android")]
pub use android_activity;
#[cfg(target_os = "android")]
pub use jni_bridge::{set_input_type, KeyboardInfo, KeyboardKind, SafeAreaFn, hide_keyboard, hide_splash, keyboard, move_task_to_back, set_edge_colors, set_full_screen, open_settings_screen, safe_area, sdk_int, set_safe_area_fn, sync_saved_file, has_original, original_place, refresh_from_original, release_working_copy, pick_photo_for_open, pick_image_file_for_open};
#[cfg(target_os = "android")]
pub use platform::AndroidPlatform;

#[cfg(target_os = "android")]
pub fn init_logging() {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("ibisOffice"),
    );
    std::panic::set_hook(Box::new(|info| {
        log::error!("RUST PANIC: {info}");
    }));
}
