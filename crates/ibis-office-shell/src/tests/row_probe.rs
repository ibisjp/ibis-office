// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0215 (D9): what the rows of the panes drew, for the scenarios: each labelled row (`ControlRow`, `SegmentControlRow`) records its label, its control and its
//! own bounds, the natural width of a segment control, and where in the source it was made, so a test reads the layout the rows decided (one line or two)
//! without measuring text again.
use gpui_kit::{px, Bounds, Pixels};
use std::cell::RefCell;

/// The kind of control of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Control,
    Segment,
}

#[derive(Clone, Debug)]
pub struct RowRecord {
    pub kind: RowKind,
    /// `file:line` of the code that made the row.
    pub site: String,
    pub label: String,
    pub row: Option<Bounds<Pixels>>,
    pub label_bounds: Option<Bounds<Pixels>>,
    pub control: Option<Bounds<Pixels>>,
    /// A segment control's width with nothing wrapped (its items side by side).
    pub natural: Option<f32>,
    /// The size of the label's text (14 px).
    pub label_text_size: Option<f32>,
}

impl RowRecord {
    /// Whether the label and the control are on one line (the control's top above the label's bottom).
    pub fn one_line(&self) -> Option<bool> {
        let (label, control) = (self.label_bounds?, self.control?);
        Some(control.origin.y < label.origin.y + label.size.height - px(0.5))
    }
}

thread_local! {
    static ROWS: RefCell<Vec<RowRecord>> = const { RefCell::new(Vec::new()) };
    static ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Start recording (clearing what was recorded).
pub fn start() {
    ON.with(|on| on.set(true));
    ROWS.with(|rows| rows.borrow_mut().clear());
}
/// Stop recording.
pub fn stop() {
    ON.with(|on| on.set(false));
}
pub(crate) fn on() -> bool {
    ON.with(|on| on.get())
}
/// Clear what was recorded (before drawing a new state).
pub fn clear() {
    ROWS.with(|rows| rows.borrow_mut().clear());
}

/// The rows drawn since the last `clear`, one per row (the last drawing of each).
pub fn rows() -> Vec<RowRecord> {
    ROWS.with(|rows| rows.borrow().clone())
}

/// A part of the row at `slot` (its index in the frame's order is the site, the label and the kind).
pub(crate) fn record(kind: RowKind, site: &str, label: &str, part: Part, bounds: Bounds<Pixels>, natural: Option<f32>, label_text_size: Option<f32>) {
    if !on() {
        return;
    }
    ROWS.with(|rows| {
        let mut rows = rows.borrow_mut();
        // The same row drawn again (each frame): the record whose parts are not all set yet, else the one at the same place.
        let same = |r: &RowRecord| r.kind == kind && r.site == site && r.label == label;
        let at = rows.iter().rposition(|r| same(r) && part.get(r).is_none()).or_else(|| rows.iter().rposition(|r| same(r) && part.get(r).is_some_and(|b| near(b, bounds))));
        let index = match at {
            Some(i) => i,
            None => {
                rows.push(RowRecord { kind, site: site.to_string(), label: label.to_string(), row: None, label_bounds: None, control: None, natural: None, label_text_size: None });
                rows.len() - 1
            }
        };
        let r = &mut rows[index];
        part.set(r, bounds);
        if natural.is_some() {
            r.natural = natural;
        }
        if label_text_size.is_some() {
            r.label_text_size = label_text_size;
        }
    });
}

fn near(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    (a.origin.y - b.origin.y).abs() < px(0.5) && (a.origin.x - b.origin.x).abs() < px(0.5)
}

#[derive(Clone, Copy)]
pub(crate) enum Part {
    Row,
    Label,
    Control,
}
impl Part {
    fn get(self, r: &RowRecord) -> Option<Bounds<Pixels>> {
        match self {
            Part::Row => r.row,
            Part::Label => r.label_bounds,
            Part::Control => r.control,
        }
    }
    fn set(self, r: &mut RowRecord, b: Bounds<Pixels>) {
        match self {
            Part::Row => r.row = Some(b),
            Part::Label => r.label_bounds = Some(b),
            Part::Control => r.control = Some(b),
        }
    }
}

/// The label column and the gap after it (`FIELD_WIDTH` 124 + 8): where the control of a row of one line starts.
pub const COLUMN: f32 = 132.;

/// What is wrong with a row by K0215's rule (R2-R7). A labelled row: one line exactly when the column, the gap and the control's natural width fit the row
/// (a segment row), the control at the column on one line and at the row's left under the label on two, never past the row's right edge. A row with no label:
/// its control at the row's left.
pub fn rule_errors(r: &RowRecord) -> Vec<String> {
    let mut bad = Vec::new();
    let name = if r.label.is_empty() { format!("(no label, {})", r.site) } else { format!("{} ({})", r.label, r.site) };
    let (Some(row), Some(control)) = (r.row, r.control) else { return vec![format!("{name}: not all parts drawn")] };
    let f = f32::from;
    let left = f(control.origin.x) - f(row.origin.x);
    if control.origin.x + control.size.width > row.origin.x + row.size.width + px(1.) {
        bad.push(format!("{name}: the control's right edge {:.1} beyond the row's {:.1}", f(control.origin.x + control.size.width), f(row.origin.x + row.size.width)));
    }
    let Some(label) = r.label_bounds else {
        if r.label.is_empty() && left.abs() > 1. {
            bad.push(format!("{name}: the control at +{left:.1}, not at the row's left"));
        }
        return bad;
    };
    let one = r.one_line().unwrap_or(false);
    // The label column and its gap: 132 (a row with `label_scale` has a wider column, the same in each of its rows).
    let column = f(label.origin.x - row.origin.x + label.size.width) + (COLUMN - 124.);
    if one {
        if (left - column).abs() > 1. {
            bad.push(format!("{name}: one line, the control at +{left:.1}, not +{column:.1}"));
        }
    } else {
        if left.abs() > 1. {
            bad.push(format!("{name}: two lines, the control at +{left:.1}, not at the row's left"));
        }
        if label.intersects(&control) {
            bad.push(format!("{name}: the label and the control overlap"));
        }
    }
    if r.kind == RowKind::Segment
        && let Some(natural) = r.natural
    {
        let fits = COLUMN + natural <= f(row.size.width) + 0.5;
        if fits != one {
            bad.push(format!("{name}: {} with {COLUMN} + {natural:.1} {} the row's {:.1}", if one { "one line" } else { "two lines" }, if fits { "<=" } else { ">" }, f(row.size.width)));
        }
    }
    bad
}

thread_local! {
    static FITS: RefCell<std::collections::HashMap<String, Fit>> = RefCell::new(std::collections::HashMap::new());
}

/// What a dropdown of `fit_items` measured for its button (K0215 R8): each label's width as the button draws it, and the button's room around its label.
#[derive(Clone, Debug)]
pub struct Fit {
    pub labels: Vec<(String, f32)>,
    pub room: f32,
    /// Where the button was drawn (its outer box: the button probe has the box inside its padding).
    pub bounds: Option<Bounds<Pixels>>,
}
impl Fit {
    pub fn widest(&self) -> f32 {
        self.labels.iter().map(|(_, w)| *w).fold(0., f32::max)
    }
}

pub(crate) fn record_fit(id: &str, labels: Vec<(String, f32)>, room: f32) {
    FITS.with(|f| {
        let mut f = f.borrow_mut();
        let bounds = f.get(id).and_then(|x| x.bounds);
        f.insert(id.to_string(), Fit { labels, room, bounds });
    });
}

pub(crate) fn record_fit_bounds(id: &str, bounds: Bounds<Pixels>) {
    FITS.with(|f| {
        if let Some(x) = f.borrow_mut().get_mut(id) {
            x.bounds = Some(bounds);
        }
    });
}

/// The last measure of the dropdown `id` (`Dropdown::fit_items`).
pub fn fit(id: &str) -> Option<Fit> {
    FITS.with(|f| f.borrow().get(id).cloned())
}
