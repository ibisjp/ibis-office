// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What a format keeps about a document in caches of the process (the document screen's laid-out blocks, say) is let go when the window's editor is released: the one place that every window of
//! the three screens passes through (`BaseEditor::new` asks to be told). A format registers a function that takes the closed window's document (`register`, once, from `register_hooks`).
use ibis_doc_model::Presentation;
use std::sync::Mutex;

static HOOKS: Mutex<Vec<fn(&Presentation)>> = Mutex::new(Vec::new());

/// Ask to be told of every document whose window is gone.
pub fn register(hook: fn(&Presentation)) {
    if let Ok(mut hooks) = HOOKS.lock() {
        hooks.push(hook);
    }
}

/// The window of `presentation` is gone: every format lets go of what it kept for it.
pub(crate) fn released(presentation: &Presentation) {
    let hooks: Vec<fn(&Presentation)> = HOOKS.lock().map(|h| h.clone()).unwrap_or_default();
    for hook in hooks {
        hook(presentation);
    }
}
