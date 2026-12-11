// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0215 (tasks/doc/test-design/K0215-segment-row-dropdown-width.md T15-T17, T19): the dropdown as wide as its items (`Dropdown::fit_items`) and the segment row's
//! switch between one line and two, on a pane of the test's own (`FORCED_SIDEBAR`).
use super::row_probe::{self, RowKind};
use super::{Scenario, button_probe as buttons};
use crate::chrome::segment_control::{Mode, SegmentItem};
use crate::chrome::{Dropdown, DropdownItem, FORCED_SIDEBAR, SegmentControlRow, SidebarPanel};
use crate::editor::BaseEditor;
use gpui_kit::component::v_flex;
use gpui_kit::*;
use std::cell::RefCell;

pub fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0215_fit_dropdown_capped_by_the_pane", t15_capped),
        ("shell::k0215_fit_dropdown_short_items", t16_short),
        ("shell::k0215_fit_dropdown_limit", t17_limit),
        ("shell::k0215_fit_dropdown_over_limit_asserts", t17_over_limit),
        ("shell::k0215_segment_row_switches_at_the_boundary", t19_boundary),
    ]
}

/// What the pane holds: the inner width, the items, whether the dropdown is mixed, whether it is in a labelled row; or a segment row at a width.
#[derive(Clone)]
enum Fixture {
    Dropdown { inner: f32, items: Vec<String>, mixed: bool, labelled: bool },
    Segment { width: f32 },
}

thread_local! { static FIXTURE: RefCell<Option<Fixture>> = const { RefCell::new(None) }; }

struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        FORCED_SIDEBAR.with(|slot| slot.set(None));
        FIXTURE.with(|f| f.borrow_mut().take());
        row_probe::stop();
    }
}

const ID: &str = "k0215-fit";

fn panel(_: &mut BaseEditor, _: &mut Window, cx: &mut Context<BaseEditor>) -> Option<SidebarPanel> {
    let fixture = FIXTURE.with(|f| f.borrow().clone())?;
    let body = match fixture {
        Fixture::Dropdown { inner, items, mixed, labelled } => {
            let shown = if mixed { String::new() } else { items.first().cloned().unwrap_or_default() };
            let entries = items.into_iter().map(DropdownItem::new).collect();
            let mut dropdown = Dropdown::new(ID, shown, entries, &cx.weak_entity()).fit_items();
            if mixed {
                dropdown = dropdown.shown(&crate::chrome::Shown::<i32>::Mixed);
            }
            let control = if labelled { crate::chrome::fit_dropdown_row("Paper", dropdown).into_any_element() } else { div().flex().child(dropdown).into_any_element() };
            div().w(px(inner)).flex_none().child(control).into_any_element()
        }
        Fixture::Segment { width } => div()
            .w(px(width))
            .flex_none()
            .child(SegmentControlRow::new(Mode::Intrinsic).label("Align").children(["Left", "Center", "Right"].into_iter().enumerate().map(|(i, l)| SegmentItem::label(("k0215-align", i), l, i == 0))))
            .into_any_element(),
    };
    Some(SidebarPanel { title: "K0215".into(), body: v_flex().p(px(12.)).child(body).into_any_element() })
}

fn show(s: &mut Scenario, fixture: Fixture) {
    FIXTURE.with(|f| *f.borrow_mut() = Some(fixture));
    s.update(|e, _, cx| {
        e.sidebar_open = true;
        cx.notify();
    });
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn open() -> (Reset, Scenario) {
    let reset = Reset;
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1600., 900.);
    FORCED_SIDEBAR.with(|slot| slot.set(Some((panel, "k0215-fit-dropdown", crate::dialog::DialogMode::Sidebar))));
    (reset, s)
}

fn text_width(s: &mut Scenario, text: &str) -> f32 {
    let text = SharedString::from(text.to_string());
    s.update(|_, window, cx| {
        let mut e = div().text_sm().whitespace_nowrap().flex_none().child(text).into_any_element();
        f32::from(e.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx).width)
    })
}

/// The button's room around its label (P of the design's section 5: an empty button's width), as the dropdown measured it.
fn room() -> f32 {
    row_probe::fit(ID).expect("the dropdown measured its items").room
}

/// The button's outer box (the button probe has the box inside its padding).
fn button() -> Bounds<Pixels> {
    row_probe::fit(ID).and_then(|f| f.bounds).unwrap_or_else(|| panic!("the button {ID}"))
}

/// T15: an item of 80 characters in a pane 200 px inside: the button is the inner width and the row two lines; in 1000 px the row is one line.
fn t15_capped() {
    let _probe = buttons::Probe::new();
    let (_reset, mut s) = open();
    let long: String = "Long paper name ".repeat(5);
    assert_eq!(long.chars().count(), 80);
    show(&mut s, Fixture::Dropdown { inner: 200., items: vec![long.clone()], mixed: false, labelled: false });
    let b = button();
    assert!((f32::from(b.size.width) - 200.).abs() <= 1., "the button {:?} in 200", b.size.width);
    row_probe::start();
    show(&mut s, Fixture::Dropdown { inner: 200., items: vec![long.clone()], mixed: false, labelled: true });
    let r = row_probe::rows().into_iter().find(|r| r.label == "Paper" && r.row.is_some()).expect("the row");
    assert_eq!(r.one_line(), Some(false), "two lines in 200");
    assert!(f32::from(button().size.width) <= 201., "the button inside the row");
    row_probe::clear();
    show(&mut s, Fixture::Dropdown { inner: 1000., items: vec![long], mixed: false, labelled: true });
    let r = row_probe::rows().into_iter().find(|r| r.label == "Paper" && r.row.is_some()).expect("the row");
    assert_eq!(r.kind, RowKind::Control);
    assert_eq!(r.one_line(), Some(true), "one line in 1000");
}

/// T16: one item "A": the width of "A" and the room; mixed (an empty label) the same, not 0.
fn t16_short() {
    let _probe = buttons::Probe::new();
    let (_reset, mut s) = open();
    for mixed in [false, true] {
        show(&mut s, Fixture::Dropdown { inner: 1000., items: vec!["A".into()], mixed, labelled: false });
        let want = (text_width(&mut s, "A") + room()).ceil();
        assert!(room() > 0., "the room is measured");
        let w = f32::from(button().size.width);
        assert!((w - want).abs() <= 1., "mixed {mixed}: {w}, not {want}");
    }
}

/// T17: 20 items are measured (the widest's width, not the standard 124).
fn t17_limit() {
    let _probe = buttons::Probe::new();
    let (_reset, mut s) = open();
    let items: Vec<String> = (1..=20).map(|n| format!("Item {n}")).collect();
    let widest = items.iter().map(|i| text_width(&mut s, i)).fold(0., f32::max);
    show(&mut s, Fixture::Dropdown { inner: 1000., items, mixed: false, labelled: false });
    let want = (widest + room()).ceil();
    let w = f32::from(button().size.width);
    assert!((w - want).abs() <= 1., "20 items: {w}, not {want}");
    assert!((w - f32::from(crate::chrome::FIELD_WIDTH)).abs() > 1., "20 items are measured, not the standard width");
}

/// T17: 21 items stop the test build (in the program the button keeps the standard width).
fn t17_over_limit() {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _probe = buttons::Probe::new();
        let (_reset, mut s) = open();
        let items: Vec<String> = (1..=21).map(|n| format!("Item {n}")).collect();
        show(&mut s, Fixture::Dropdown { inner: 1000., items, mixed: false, labelled: false });
    }));
    let message = result.err().map(|e| e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default());
    assert!(message.as_deref().is_some_and(|m| m.contains("fit_items measures at most 20")), "21 items did not stop the test build: {message:?}");
}

/// T19: "Align" and three items of natural width Ws: one line at 132 + Ws, two lines 1 px narrower; the label at 14 px.
fn t19_boundary() {
    let (_reset, mut s) = open();
    row_probe::start();
    show(&mut s, Fixture::Segment { width: 1000. });
    let r = row_probe::rows().into_iter().find(|r| r.label == "Align" && r.natural.is_some()).expect("the row");
    let natural = r.natural.unwrap();
    assert_eq!(r.label_text_size, Some(14.));
    for (width, one) in [(132. + natural, true), (132. + natural - 1., false)] {
        row_probe::clear();
        show(&mut s, Fixture::Segment { width });
        let r = row_probe::rows().into_iter().find(|r| r.label == "Align" && r.row.is_some()).expect("the row");
        assert_eq!(r.one_line(), Some(one), "at {width} (natural {natural})");
    }
}
