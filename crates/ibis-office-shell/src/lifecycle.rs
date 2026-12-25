// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What a phone's system does to the app without asking it (K0305 A1): it puts the app in the background and may end it there with no further word, and it changes the language and the region under
//! it. Android and iOS both come here (`ibis-office-app`'s two entries), so that what one of them keeps the other keeps too.

use gpui_kit::component::Root;
use gpui_kit::gpui::AppLifecyclePhase;
use gpui_kit::{AnyWindowHandle, App, Entity};

use crate::editor::BaseEditor;

/// The system says the app is in `phase`. In the background it may be ended at any moment, so every edit not saved is written to the recovery folder before this returns.
pub fn on_phase(phase: AppLifecyclePhase, cx: &mut App) {
    if phase != AppLifecyclePhase::Background {
        return;
    }
    for (window, editor) in editors(cx) {
        window.update(cx, |_, _, cx| editor.update(cx, |e, cx| e.keep_edits_in_background(cx))).ok();
    }
}

/// The app has started, its first window is open: what the last run could not save is offered.
pub fn on_launch(cx: &mut App) {
    if let Some((window, editor)) = editors(cx).into_iter().next() {
        window.update(cx, |_, _, cx| editor.update(cx, |e, cx| e.offer_unsaved_of_last_run(cx))).ok();
    }
}

/// The system's language or region was changed while the app runs (the environment has the new ones): the app shows them where its settings follow the system.
pub fn on_system_settings_changed(cx: &mut App) {
    crate::i18n::forget();
    crate::region_setting::apply();
    crate::app::set_app_menus(cx);
    cx.refresh_windows();
}

fn editors(cx: &mut App) -> Vec<(AnyWindowHandle, Entity<BaseEditor>)> {
    let windows = cx.windows();
    windows
        .into_iter()
        .filter_map(|window| {
            let root = window.downcast::<Root>()?;
            let editor = root.update(cx, |root, _, _| root.view().clone().downcast::<BaseEditor>().ok()).ok().flatten()?;
            Some((window, editor))
        })
        .collect()
}
