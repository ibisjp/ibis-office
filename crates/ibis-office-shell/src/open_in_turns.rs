// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A file that was read is laid out in turns of the window's thread before the window has it (K0426, `tasks/doc/design/2026-12-25-k0426-b1-layout-in-turns.md`): until then the window says
//! 「読み込み中...」, or shows what it had, and draws and takes what is pressed between two turns. `BaseEditor::load` then finds it ready and does not lay it out again.

use gpui_kit::*;
use ibis_doc_model::Presentation;

use crate::editor::BaseEditor;
use crate::format::PrepareProgress;
use crate::render::shape_view::Resources;

/// A file being laid out for a window that does not have it yet.
pub(crate) struct Preparing {
    /// What it is drawn with: the window's once it is loaded.
    resources: Resources,
    /// The format being asked (each is, as each does its own), and how far it is.
    format: usize,
    progress: PrepareProgress,
}

impl BaseEditor {
    /// What `presentation` is drawn with in this window.
    pub(crate) fn resources_for(&mut self, presentation: &Presentation, window: &Window, cx: &App) -> Resources {
        // The pictures are decoded for this window's scale (a first decode at the size shown times it).
        ibis_office_base::picture_cache::set_display_scale(window.scale_factor());
        let shown = std::mem::replace(&mut self.resources, Resources::new(presentation, cx));
        // What the formats' settings of the window say goes on with the next file (a document's display of hidden text).
        for (_, driver) in crate::format::drivers() {
            driver.resources_renewed(self);
        }
        std::mem::replace(&mut self.resources, shown)
    }

    /// One turn of preparing `presentation`, to be shown under `name`. True: it is ready, and `load` is to be called with it at once (fonts that come before that would leave it with pages of other
    /// widths).
    pub(crate) fn prepare_in_turn(&mut self, preparing: &mut Option<Preparing>, presentation: &mut Presentation, name: &str, window: &Window, cx: &App) -> bool {
        let p = match preparing {
            Some(p) => p,
            None => preparing.insert(Preparing { resources: self.resources_for(presentation, window, cx), format: 0, progress: Default::default() }),
        };
        while let Some((_, driver)) = crate::format::drivers().get(p.format) {
            if !driver.prepare_model_in_turns(presentation, &p.resources, window.text_system(), Some(name), &mut p.progress) {
                return false;
            }
            p.format += 1;
            p.progress = Default::default();
        }
        self.prepared = preparing.take().map(|p| p.resources);
        true
    }

    /// Calls `turn` on the window's thread until it says there is no more (false), with the window drawing and taking what is pressed between two calls.
    pub(crate) async fn in_turns(this: &WeakEntity<Self>, cx: &mut AsyncWindowContext, mut turn: impl FnMut(&mut Self, &mut Window, &mut Context<Self>) -> bool) {
        while this.update_in(cx, |this, window, cx| turn(this, window, cx)).unwrap_or(false) {
            cx.background_executor().timer(std::time::Duration::from_millis(1)).await;
        }
    }
}
