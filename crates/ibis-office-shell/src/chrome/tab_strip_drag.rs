// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Shared tab-strip drag-reorder state machine (`K0257` D1–D3).
//!
//! Single implementation used by both:
//! - XLSX bottom sheet tabs (`crates/ibis-office-xlsx/src/sheet_tab_drag.rs`, `Id = SlideId`), and
//! - Title-bar document file tabs (`crates/ibis-office-shell/src/chrome/tab_bar.rs`, `Id = u64`).
//!
//! Swaps the dragged tab with a neighbour once the pointer passes `1/3` (`TAB_SWAP_RATIO`) of that
//! neighbour's width, with a single-direction anti-oscillation guard for unequal-width tabs (e.g. 1:4
//! width ratio) so a swap never ping-pongs or loops.

use std::collections::HashMap;
use std::hash::Hash;

/// Fraction of the neighbour tab's width the pointer must cross before swapping (`K0257` D2).
pub const TAB_SWAP_RATIO: f32 = 1.0 / 3.0;
/// Duration of the neighbour slide-aside animation in milliseconds (`K0257` D1 / R03).
pub const TAB_SLIDE_ANIMATION_MS: u64 = 160;
/// Pointer travel in logical pixels before a press turns into a drag.
pub const START_DISTANCE: f32 = 4.0;
/// Distance from the visible strip edges within which dragging auto-scrolls the strip.
pub const EDGE: f32 = 16.0;
/// Pixels scrolled per pointer-move step while near a strip edge.
pub const EDGE_STEP: f32 = 12.0;
/// Vertical detach margin expressed as a fraction of the title-bar height (`0.5 * H`, `K0257` D3).
pub const VERTICAL_DETACH_MARGIN_RATIO: f32 = 0.5;
/// Small hysteresis buffer (px) added when clamping unequal-width (> 3x) swaps so the pointer
/// cannot immediately satisfy the reverse threshold on the next frame (`K0257` D2).
const UNEQUAL_WIDTH_HYSTERESIS: f32 = 0.5;

/// Generic horizontal tab-strip drag state shared by sheet tabs and document tabs.
#[derive(Clone, Debug)]
pub struct TabStripDrag<Id: Copy + Eq + Hash> {
    /// Tab being dragged.
    pub id: Id,
    /// Pointer position where the press began (window coordinates).
    pub press: (f32, f32),
    /// Latest pointer x in window coordinates.
    pub pointer_x: f32,
    /// Pointer's horizontal offset from the dragged tab's left edge.
    pub grab: f32,
    /// Visible strip horizontal bounds `(left, right)` in window coordinates.
    pub view: (f32, f32),
    /// Current horizontal scroll offset (`<= 0.0`, where negative means scrolled right).
    pub offset: f32,
    /// Inter-tab gap in logical pixels (`0.0` for sheet tabs, `2.0` for document tabs).
    pub gap: f32,
    /// Order when the press began.
    pub original: Vec<Id>,
    /// Current visual order while dragging.
    pub order: Vec<Id>,
    /// Measured logical width of each tab at drag start.
    pub widths: HashMap<Id, f32>,
    /// Incremented each time `order` changes; used as animation key generation.
    pub generation: usize,
    /// Previous logical left edge of every tab right before the last swap (for slide animation).
    pub starts: HashMap<Id, f32>,
}

impl<Id: Copy + Eq + Hash> TabStripDrag<Id> {
    /// Start a new drag state from the strip's measured tab order and widths.
    pub fn new(
        id: Id,
        press: (f32, f32),
        grab: f32,
        view: (f32, f32),
        offset: f32,
        gap: f32,
        order: Vec<Id>,
        widths: HashMap<Id, f32>,
    ) -> Self {
        Self {
            id,
            press,
            pointer_x: press.0,
            grab,
            view,
            offset,
            gap: gap.max(0.0),
            original: order.clone(),
            order,
            widths,
            generation: 0,
            starts: HashMap::new(),
        }
    }

    /// Measured width of `id` (falls back to a safe default if a tab had not yet painted).
    pub fn width(&self, id: Id) -> f32 {
        self.widths.get(&id).copied().unwrap_or(80.0).max(1.0)
    }

    /// Logical left edge of every tab in `self.order`, relative to slot 0 (`0.0`).
    pub fn positions(&self) -> HashMap<Id, f32> {
        let mut x = 0.0_f32;
        let mut map = HashMap::with_capacity(self.order.len());
        for (idx, &id) in self.order.iter().enumerate() {
            if idx > 0 {
                x += self.gap;
            }
            map.insert(id, x);
            x += self.width(id);
        }
        map
    }

    /// Total width occupied by all tabs in `self.order` including inter-tab gaps.
    pub fn total_width(&self) -> f32 {
        let sum: f32 = self.order.iter().map(|&id| self.width(id)).sum();
        let gaps = self.order.len().saturating_sub(1) as f32 * self.gap;
        sum + gaps
    }

    /// Clamped window-coordinate left edge for rendering the floating dragged tab inside the strip.
    pub fn dragged_left(&self) -> f32 {
        float_left(
            self.pointer_x,
            self.grab,
            self.view,
            self.offset,
            self.width(self.id),
            self.total_width(),
        )
    }

    /// Whether the current order differs from the initial order.
    pub fn changed(&self) -> bool {
        self.order != self.original
    }

    /// Immediate neighbours `(previous, next)` of the dragged tab in `self.order`.
    pub fn adjacent_ids(&self) -> (Option<Id>, Option<Id>) {
        let Some(k) = self.order.iter().position(|&id| id == self.id) else {
            return (None, None);
        };
        let previous = k.checked_sub(1).map(|i| self.order[i]);
        let next = self.order.get(k + 1).copied();
        (previous, next)
    }

    /// Update pointer x and scroll offset, swapping across neighbours whose `1/3` threshold is passed.
    ///
    /// Returns `true` when `self.order` changed.
    ///
    /// Anti-oscillation (`K0257` D2):
    /// - When `w_neighbour <= 3 * w_dragged`, the forward threshold is strictly `b_left + w_b / 3`
    ///   and the backward threshold is strictly `a_left + w_a * 2 / 3`.
    /// - When `w_neighbour > 3 * w_dragged` (e.g. 50 px vs 200 px), the threshold is clamped past
    ///   the post-swap reverse threshold (`w_b * 2/3 - w_d + 0.5` forward; `w_d + w_a / 3 - 0.5`
    ///   backward) and a single `moved()` call locks to one monotonic direction (`forward` or
    ///   `backward`), making ping-pong swaps and infinite loops impossible.
    pub fn moved(&mut self, x: f32, offset: f32) -> bool {
        self.pointer_x = x;
        self.offset = offset;
        let at = x - self.view.0 - offset;
        let before = self.positions();
        let mut swapped = false;
        // Lock a single update call to one direction (`Some(true)` = right, `Some(false)` = left).
        let mut locked_dir: Option<bool> = None;
        let dragged_w = self.width(self.id);

        for _ in 0..self.order.len() {
            let Some(k) = self.order.iter().position(|&id| id == self.id) else {
                break;
            };
            let (left_edge, left_w, right_edge, right_w) = self.neighbours(k);

            let forward_hit = if locked_dir != Some(false) {
                right_w.is_some_and(|wb| {
                    let basic = wb * TAB_SWAP_RATIO;
                    // After swapping D and B, B sits at d_left = right_edge - gap - dragged_w, and
                    // B's backward threshold would be d_left + wb * (2/3). Require `at` to exceed
                    // that post-swap reverse threshold by UNEQUAL_WIDTH_HYSTERESIS so a swap can
                    // never immediately reverse.
                    let safe_min = wb * (1.0 - TAB_SWAP_RATIO) - dragged_w - self.gap + UNEQUAL_WIDTH_HYSTERESIS;
                    let threshold = right_edge + basic.max(safe_min);
                    at > threshold
                })
            } else {
                false
            };

            let backward_hit = if !forward_hit && locked_dir != Some(true) {
                left_w.is_some_and(|wa| {
                    let basic = wa * (1.0 - TAB_SWAP_RATIO);
                    // After swapping A and D, A sits at left_edge + dragged_w + gap, and A's
                    // forward threshold would be left_edge + dragged_w + gap + wa / 3. Require `at`
                    // to be strictly below that threshold minus UNEQUAL_WIDTH_HYSTERESIS.
                    let safe_max = dragged_w + self.gap + wa * TAB_SWAP_RATIO - UNEQUAL_WIDTH_HYSTERESIS;
                    let threshold = left_edge + basic.min(safe_max);
                    at < threshold
                })
            } else {
                false
            };

            if forward_hit {
                locked_dir = Some(true);
                self.order.swap(k, k + 1);
                swapped = true;
            } else if backward_hit {
                locked_dir = Some(false);
                self.order.swap(k, k - 1);
                swapped = true;
            } else {
                break;
            }
        }

        if swapped {
            self.starts = before;
            self.generation += 1;
        }
        swapped
    }

    /// Logical left edge and width of the left neighbour (`k - 1`) and right neighbour (`k + 1`).
    fn neighbours(&self, k: usize) -> (f32, Option<f32>, f32, Option<f32>) {
        let mut x = 0.0_f32;
        let (mut left_edge, mut left_w) = (0.0_f32, None);
        let (mut right_edge, mut right_w) = (0.0_f32, None);
        for (i, &id) in self.order.iter().enumerate() {
            if i > 0 {
                x += self.gap;
            }
            let w = self.width(id);
            if i + 1 == k {
                left_edge = x;
                left_w = Some(w);
            }
            if i == k + 1 {
                right_edge = x;
                right_w = Some(w);
            }
            x += w;
        }
        (left_edge, left_w, right_edge, right_w)
    }
}

/// Clamped horizontal left coordinate for the dragged tab so it stays inside the visible strip
/// and never passes past the last tab (e.g. over an inline `+` button).
pub fn float_left(x: f32, grab: f32, view: (f32, f32), offset: f32, dragged: f32, total: f32) -> f32 {
    let min = view.0.max(view.0 + offset);
    let max = (view.1 - dragged).min(view.0 + offset + total - dragged).max(min);
    (x - grab).clamp(min, max)
}

/// Edge auto-scroll offset when dragging near the left or right edge of a scrollable strip.
pub fn edge_scroll(x: f32, view: (f32, f32), offset: f32, max: f32) -> Option<f32> {
    if max <= 0.5 {
        return None;
    }
    let delta = if x < view.0 + EDGE {
        EDGE_STEP
    } else if x > view.1 - EDGE {
        -EDGE_STEP
    } else {
        return None;
    };
    let next = (offset + delta).clamp(-max, 0.0);
    ((next - offset).abs() > 0.1).then_some(next)
}

/// Whether vertical pointer coordinate `y` remains inside the horizontal-clamp band
/// `[strip_top - 0.5 * title_bar_height, strip_bottom + 0.5 * title_bar_height]` (`K0257` D3 / R04 / R05).
pub fn within_vertical_detach_band(y: f32, strip_top: f32, strip_bottom: f32, title_bar_height: f32) -> bool {
    let margin = title_bar_height.max(0.0) * VERTICAL_DETACH_MARGIN_RATIO;
    y >= strip_top - margin && y <= strip_bottom + margin
}

#[cfg(test)]
mod tests {
    use super::*;

    fn four_equal_tabs() -> TabStripDrag<u32> {
        let order = vec![1, 2, 3, 4];
        let widths = HashMap::from([(1, 100.0), (2, 100.0), (3, 100.0), (4, 100.0)]);
        TabStripDrag::new(1, (50.0, 12.0), 50.0, (0.0, 500.0), 0.0, 0.0, order, widths)
    }

    /// K0257 T01: 1/3 swap threshold (forward & backward symmetry) and animation start tracking.
    #[test]
    fn k0257_t01_one_third_threshold_and_starts() {
        let mut drag = four_equal_tabs();
        // (a) x = 133.0 (<= 100 + 100/3 = 133.333): no swap.
        assert!(!drag.moved(133.0, 0.0));
        assert_eq!(drag.order, vec![1, 2, 3, 4]);
        assert_eq!(drag.generation, 0);

        // (b) x = 134.0 (> 133.333): swaps with tab 2.
        assert!(drag.moved(134.0, 0.0));
        assert_eq!(drag.order, vec![2, 1, 3, 4]);
        assert_eq!(drag.generation, 1);
        assert_eq!(drag.starts.get(&2).copied(), Some(100.0));
        assert_eq!(drag.positions().get(&2).copied(), Some(0.0));
        assert!(drag.changed());

        // (c) x = 67.0 (>= 0 + 100*2/3 = 66.667, i.e. <= 1/3 return): stays swapped.
        assert!(!drag.moved(67.0, 0.0));
        assert_eq!(drag.order, vec![2, 1, 3, 4]);
        assert_eq!(drag.generation, 1);

        // (d) x = 66.0 (< 66.667, > 1/3 return): returns to original order.
        assert!(drag.moved(66.0, 0.0));
        assert_eq!(drag.order, vec![1, 2, 3, 4]);
        assert_eq!(drag.generation, 2);
        assert!(!drag.changed());
    }

    /// K0257 T02: Single fast move crosses multiple tabs and records `starts` for every shifted tab.
    #[test]
    fn k0257_t02_fast_drag_crosses_multiple_tabs() {
        let mut drag = four_equal_tabs();
        assert!(drag.moved(350.0, 0.0));
        assert_eq!(drag.order, vec![2, 3, 4, 1]);
        assert_eq!(drag.generation, 1);
        assert_eq!(drag.starts.get(&2).copied(), Some(100.0));
        assert_eq!(drag.starts.get(&3).copied(), Some(200.0));
        assert_eq!(drag.starts.get(&4).copied(), Some(300.0));
        let pos = drag.positions();
        assert_eq!(pos.get(&2).copied(), Some(0.0));
        assert_eq!(pos.get(&3).copied(), Some(100.0));
        assert_eq!(pos.get(&4).copied(), Some(200.0));
    }

    /// K0257 T03: Scrolled strip offset, `float_left` clamping before inline `+`, and `edge_scroll`.
    #[test]
    fn k0257_t03_scroll_offset_float_left_and_edge_scroll() {
        let order = vec![1, 2, 3, 4];
        let widths = HashMap::from([(1, 100.0), (2, 100.0), (3, 100.0), (4, 100.0)]);
        let mut drag = TabStripDrag::new(2, (50.0, 12.0), 50.0, (0.0, 250.0), -100.0, 0.0, order, widths);
        // Logical x = 140 - 0 - (-100) = 240 > tab 3's 1/3 threshold (200 + 33.33 = 233.33).
        assert!(drag.moved(140.0, -100.0));
        assert_eq!(drag.order, vec![1, 3, 2, 4]);

        // float_left clamps within the visible strip and never passes past total_width (before `+`).
        assert_eq!(float_left(-40.0, 40.0, (100.0, 500.0), 0.0, 80.0, 300.0), 100.0);
        assert_eq!(float_left(480.0, 40.0, (100.0, 500.0), 0.0, 80.0, 300.0), 320.0);
        assert_eq!(float_left(490.0, 40.0, (100.0, 500.0), -120.0, 80.0, 600.0), 420.0);

        // edge_scroll scrolls near left/right edges and stops at strip limits.
        assert_eq!(edge_scroll(104.0, (100.0, 400.0), -40.0, 200.0), Some(-40.0 + EDGE_STEP));
        assert_eq!(edge_scroll(104.0, (100.0, 400.0), 0.0, 200.0), None);
        assert_eq!(edge_scroll(396.0, (100.0, 400.0), -40.0, 200.0), Some(-40.0 - EDGE_STEP));
        assert_eq!(edge_scroll(396.0, (100.0, 400.0), -200.0, 200.0), None);
        assert_eq!(edge_scroll(250.0, (100.0, 400.0), -40.0, 200.0), None);
        assert_eq!(edge_scroll(396.0, (100.0, 400.0), 0.0, 0.0), None);
    }

    /// K0257 T04: Vertical detach margin equals `0.5 * title_bar_height` for normal (36 px) and touch (44 px).
    #[test]
    fn k0257_t04_vertical_detach_band_normal_and_touch() {
        // Normal title bar: H = 36.0 -> margin = 18.0.
        let (top, bot, h) = (0.0, 36.0, 36.0);
        assert!(within_vertical_detach_band(bot + 18.0, top, bot, h));
        assert!(!within_vertical_detach_band(bot + 18.5, top, bot, h));
        assert!(within_vertical_detach_band(top - 18.0, top, bot, h));
        assert!(!within_vertical_detach_band(top - 18.5, top, bot, h));

        // Touch title bar: H = 44.0 -> margin = 22.0.
        let (top_t, bot_t, h_t) = (0.0, 44.0, 44.0);
        assert!(within_vertical_detach_band(bot_t + 22.0, top_t, bot_t, h_t));
        assert!(!within_vertical_detach_band(bot_t + 22.5, top_t, bot_t, h_t));
        assert!(within_vertical_detach_band(top_t - 22.0, top_t, bot_t, h_t));
        assert!(!within_vertical_detach_band(top_t - 22.5, top_t, bot_t, h_t));
    }

    /// K0257 T05: Unequal-width tabs (1:4 and 4:1 ratios) scanned in 1 px steps forward and back
    /// must never loop infinitely or ping-pong swap in the reverse direction.
    #[test]
    fn k0257_t05_unequal_width_1_to_4_no_oscillation() {
        for (w_d, w_b, gap) in [(50.0, 200.0, 0.0), (200.0, 50.0, 0.0), (50.0, 200.0, 2.0), (200.0, 50.0, 2.0)] {
            let mut drag = TabStripDrag::new(
                1u32,
                (w_d * 0.5, 12.0),
                w_d * 0.5,
                (0.0, 400.0),
                0.0,
                gap,
                vec![1, 2],
                HashMap::from([(1, w_d), (2, w_b)]),
            );
            // Monotonic forward scan 0..=250: index of dragged tab must be monotonically non-decreasing.
            let mut prev_idx = 0usize;
            for xi in 0..=250 {
                drag.moved(xi as f32, 0.0);
                let idx = drag.order.iter().position(|&id| id == 1).unwrap();
                assert!(
                    idx >= prev_idx,
                    "w_d={w_d}, w_b={w_b}, gap={gap}: reverse ping-pong at forward x={xi} ({prev_idx} -> {idx})"
                );
                prev_idx = idx;
            }
            assert_eq!(drag.order, vec![2, 1], "forward scan must reach [2, 1]");
            let swaps_forward = drag.generation;
            assert_eq!(swaps_forward, 1, "exactly 1 swap on monotonic forward scan");

            // Monotonic backward scan 250..=0: index of dragged tab must be monotonically non-increasing.
            for xi in (0..=250).rev() {
                drag.moved(xi as f32, 0.0);
                let idx = drag.order.iter().position(|&id| id == 1).unwrap();
                assert!(
                    idx <= prev_idx,
                    "w_d={w_d}, w_b={w_b}, gap={gap}: reverse ping-pong at backward x={xi} ({prev_idx} -> {idx})"
                );
                prev_idx = idx;
            }
            assert_eq!(drag.order, vec![1, 2], "backward scan must return cleanly to [1, 2]");
            assert!(!drag.changed());
            assert_eq!(drag.generation, 2, "exactly 1 swap back on monotonic backward scan");
        }
    }
}
