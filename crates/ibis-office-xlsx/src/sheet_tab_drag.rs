// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Dragging a sheet tab along the bottom strip to reorder the sheets.
//!
//! Delegates the horizontal drag state machine (`1/3` swap threshold, slide `starts`/`generation`,
//! `dragged_left()`, `edge_scroll()`) to the shared [`TabStripDrag`] in
//! `ibis_office_shell::chrome::tab_strip_drag` (`K0257` D1). Only XLSX-specific workbook protection
//! (`locked`) and touch long-press state (`finger`, `carrying`, `hold`) live here.

use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

use ibis_doc_model::SlideId;
use ibis_office_shell::chrome::tab_strip_drag::{
    self, START_DISTANCE as SHARED_START_DISTANCE, TabStripDrag,
};

/// The pointer has to travel this far (logical px) before a press turns into a drag.
pub(crate) const START_DISTANCE: f32 = SHARED_START_DISTANCE;

/// A sheet-tab drag from press to drop, wrapping the shared [`TabStripDrag<SlideId>`].
pub(crate) struct TabDrag {
    /// Shared tab-strip drag state machine (`1/3` threshold, order, slide animation starts).
    pub(crate) strip: TabStripDrag<SlideId>,
    /// True once the pointer has moved `START_DISTANCE` (or after a touch long-press).
    pub(crate) active: bool,
    /// True when the workbook's structure is protected (drag refuses on movement, click still selects).
    pub(crate) locked: bool,
    /// True when the drag was started by a finger's long press (K0079).
    pub(crate) finger: bool,
    /// True once a finger's long press has settled on dragging rather than opening the sheet menu.
    pub(crate) carrying: bool,
    /// Pending timer task for the touch long-press menu fallback.
    pub(crate) hold: Option<gpui_kit::Task<()>>,
}

impl Deref for TabDrag {
    type Target = TabStripDrag<SlideId>;

    fn deref(&self) -> &Self::Target {
        &self.strip
    }
}

impl DerefMut for TabDrag {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.strip
    }
}

impl TabDrag {
    /// Start from a press on sheet `id` at `press` (window coordinates), given `(id, width)` for
    /// each visible tab, the dragged tab's current window `tab_left`, the visible strip's horizontal
    /// span `view`, and whether the workbook structure is protected.
    pub(crate) fn press(
        id: SlideId,
        press: (f32, f32),
        tabs: &[(SlideId, f32)],
        tab_left: f32,
        view: (f32, f32),
        locked: bool,
    ) -> Self {
        let order: Vec<SlideId> = tabs.iter().map(|&(s, _)| s).collect();
        let widths: HashMap<SlideId, f32> = tabs.iter().copied().collect();
        let strip = TabStripDrag::new(
            id,
            press,
            press.0 - tab_left,
            view,
            0.0,
            0.0,
            order,
            widths,
        );
        Self {
            strip,
            active: false,
            locked,
            finger: false,
            carrying: false,
            hold: None,
        }
    }

    /// Immediate neighbours `(previous, next)` of the dragged sheet in `self.order`.
    pub(crate) fn neighbours(&self) -> (Option<SlideId>, Option<SlideId>) {
        self.strip.adjacent_ids()
    }
}

/// Edge auto-scroll using the shared `tab_strip_drag::edge_scroll`.
pub(crate) fn edge_scroll(x: f32, view: (f32, f32), offset: f32, max: f32) -> Option<f32> {
    tab_strip_drag::edge_scroll(x, view, offset, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ibis_office_shell::chrome::tab_strip_drag::{EDGE_STEP, float_left};

    fn ids() -> [SlideId; 4] {
        [SlideId(1), SlideId(2), SlideId(3), SlideId(4)]
    }

    fn four() -> TabDrag {
        let [a, b, c, d] = ids();
        TabDrag::press(a, (50., 12.), &[(a, 100.), (b, 100.), (c, 100.), (d, 100.)], 0., (0., 500.), false)
    }

    /// Updated from the legacy 1/2-width test to the K0257 1/3-width specification (T08).
    #[test]
    fn a_tab_moves_when_the_pointer_passes_one_third() {
        let [a, b, c, d] = ids();
        let mut drag = four();
        // 1/3 of b (100 px) is 33.33 px -> b spans [100..200], threshold = 133.33.
        assert!(!drag.moved(133., 0.));
        assert_eq!(drag.order, vec![a, b, c, d]);
        // Past 1/3 of b: b slides left into a's place.
        assert!(drag.moved(134., 0.));
        assert_eq!(drag.order, vec![b, a, c, d]);
        assert_eq!(drag.generation, 1);
        assert_eq!(drag.starts.get(&b), Some(&100.));
        assert_eq!(drag.positions().get(&b), Some(&0.));
        // Past 1/3 of c and d in one jump.
        assert!(drag.moved(350., 0.));
        assert_eq!(drag.order, vec![b, c, d, a]);
        assert!(drag.changed());
        // Back left past 1/3 of d (right edge 300 -> 266.67), c (200 -> 166.67), b (100 -> 66.67).
        assert!(drag.moved(66., 0.));
        assert_eq!(drag.order, vec![a, b, c, d]);
        assert!(!drag.changed());
    }

    #[test]
    fn scrolled_strip_measures_past_the_scroll() {
        let [a, b, c, d] = ids();
        let mut drag = TabDrag::press(b, (50., 12.), &[(a, 100.), (b, 100.), (c, 100.), (d, 100.)], 0., (0., 250.), false);
        // Strip scrolled right by 100 px (offset = -100): pointer at x = 140 is logical 240 (> 233.33).
        assert!(drag.moved(140., -100.));
        assert_eq!(drag.order, vec![a, c, b, d]);
    }

    #[test]
    fn floating_tab_stays_inside_the_strip_and_before_the_plus() {
        assert_eq!(float_left(-40., 40., (100., 500.), 0., 80., 300.), 100.);
        assert_eq!(float_left(480., 40., (100., 500.), 0., 80., 300.), 320.);
        assert_eq!(float_left(490., 40., (100., 500.), -120., 80., 600.), 420.);
    }

    #[test]
    fn neighbours_report_the_tabs_on_either_side() {
        let [a, b, c, d] = ids();
        let mut drag = four();
        assert_eq!(drag.neighbours(), (None, Some(b)));
        drag.moved(250., 0.);
        assert_eq!(drag.order, vec![b, c, a, d]);
        assert_eq!(drag.neighbours(), (Some(c), Some(d)));
        drag.moved(390., 0.);
        assert_eq!(drag.neighbours(), (Some(d), None));
    }

    #[test]
    fn edge_scroll_runs_near_the_ends_only() {
        assert_eq!(edge_scroll(104., (100., 400.), -40., 200.), Some(-40. + EDGE_STEP));
        assert_eq!(edge_scroll(396., (100., 400.), -40., 200.), Some(-40. - EDGE_STEP));
        assert_eq!(edge_scroll(250., (100., 400.), -40., 200.), None);
    }
}
