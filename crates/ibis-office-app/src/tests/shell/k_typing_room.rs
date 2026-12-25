// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A phone on its side with the soft keyboard up (Android's emulator and an iPhone 17 Pro): the bars took all of the room over the keyboard, and what was typed could not be seen. The title row, the menu
//! bar, the toolbar and the status bar give the body their height while it is low, and are there again when the keyboard goes or the window is upright.

use crate::docx::scenarios::DocSteps;
use crate::shell::keyboard_toolbar::{KeyboardKind, SoftKeyboard, keyboard_toolbar_height};
use crate::shell::mobile_os::ForcedMobileOs;
use crate::shell::safe_area::ForcedSafeArea;
use crate::shell::scenario::{Scenario, button_probe};
use gpui_kit::*;
use ibis_formats::Kind;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::ktr_t1_on_its_side_what_is_typed_is_seen_over_the_keyboard", t1_typed_is_seen),
        ("shell::ktr_t2_the_bars_are_back_when_the_keyboard_goes_or_the_phone_is_upright", t2_bars_come_back),
        ("shell::ktr_t3_a_field_in_a_dialog_and_in_the_bars_can_be_typed_in", t3_dialog_and_bar_fields),
        ("shell::ktr_t6_the_toolbars_size_field_stays_while_it_is_typed_in", t6_toolbar_field),
        ("shell::ktr_t7_the_files_name_can_be_changed_from_the_title", t7_file_name),
        ("shell::ktr_t4_the_notes_give_way_to_the_slide_and_stay_when_typed_in", t4_notes),
        ("shell::ktr_t5_a_slide_keeps_its_scale_over_the_keyboard", t5_scale),
    ]
}

/// A phone on its side: its name, the window, the safe area (left, top, right, bottom) and what the keyboard covers over the safe area.
const SIDES: [(&str, (f32, f32), [f32; 4], f32); 2] = [("Android", (914., 411.), [48., 24., 40., 0.], 262.), ("iPhone", (874., 402.), [62., 0., 62., 20.], 200.)];
const KINDS: [Kind; 3] = [Kind::Document, Kind::Workbook, Kind::Presentation];

fn keyboard(s: &mut Scenario, height: f32) {
    s.update(move |e, _, cx| {
        e.soft_keyboard = if height > 0. { SoftKeyboard { height, kind: KeyboardKind::Docked, duration: 0.25 } } else { SoftKeyboard::HIDDEN };
        cx.notify();
    });
    // (The frame that gives the room, the one the caret is looked for in, and the one it is drawn in after the scroll.)
    for _ in 0..3 {
        s.settle();
        s.update(|_, _, cx| cx.notify());
    }
    s.settle();
}

/// A new file of `kind` with a finger, something being typed in it.
fn typing(kind: Kind, (w, h): (f32, f32)) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(kind, window, cx));
    s.settle();
    s.size(w, h);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    match kind {
        Kind::Document => {
            let (id, _) = s.paragraph(0);
            s.click_text(ibis_doc_model::FlowPos::new(id, 0));
        }
        Kind::Workbook => {}
        _ => s.update(|e, window, cx| {
            let id = e.document.ids().new_shape_id();
            let frame = ibis_doc_model::EmuRect::new(914_400, 3_200_000, 3_657_600, 914_400);
            e.execute(vec![ibis_doc_model::Command::InsertShape { slide: e.current_slide, shapes: vec![(0, ibis_doc_model::Shape::text_box(id, frame, "box"))] }], cx);
            e.begin_text_edit(id, false, false, window, cx);
        }),
    }
    s.settle();
    s.type_text("abc");
    s
}

fn view(s: &mut Scenario) -> Bounds<Pixels> {
    s.with(|e, _| e.workspace_bounds).expect("the body is laid out")
}

/// The last character typed is in the body, whole, and over the keyboard's toolbar.
fn assert_typed_seen(s: &mut Scenario, height: f32, covered: f32, what: &str) {
    let v = view(s);
    let sel = s.update(|e, w, cx| crate::shell::format::with_format!(e, selected_text_range(e, false, w, cx))).expect("a caret");
    let at = sel.range.end;
    let c = s.update(move |e, w, cx| crate::shell::format::with_format!(e, bounds_for_range(e, at - 1..at, Default::default(), w, cx))).expect("the character is on the screen");
    assert!(c.top() >= v.top() && c.bottom() <= v.bottom(), "{what}: the character {c:?} is in the body {v:?}");
    // A worksheet: the whole row of the cell, which the column headers cover from above.
    if let Some((corner, centre, headers)) = s.with(|e, _| {
        use crate::xlsx::ext::*;
        let (column, row) = e.current_cell()?;
        let headers = crate::shell::sheet_metrics::column_header_height(e.current_sheet()?.1);
        Some((e.cell_corner(column, row)?, e.cell_center(column, row)?, headers))
    }) {
        let (top, bottom) = (f32::from(centre.y) * 2. - f32::from(corner.y), f32::from(corner.y));
        assert!(top >= f32::from(v.top()) + headers - 0.5 && bottom <= f32::from(v.bottom()) + 0.5, "{what}: the row {top}..{bottom} is seen whole under the headers ({headers}) in {v:?}");
    }
    assert!(f32::from(v.bottom()) <= height - covered - keyboard_toolbar_height() + 0.5, "{what}: the body {v:?} ends over the keyboard's toolbar");
}

fn t1_typed_is_seen() {
    let _os = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    for (phone, size, area, keys) in SIDES {
        let _area = ForcedSafeArea::new(area);
        for kind in KINDS {
            let what = format!("{phone}, {kind:?}");
            let mut s = typing(kind, size);
            s.screenshot(&format!("{phone}-{kind:?}-1-before"));
            keyboard(&mut s, keys);
            s.screenshot(&format!("{phone}-{kind:?}-2-keyboard"));
            assert_typed_seen(&mut s, size.1 - area[3], keys, &what);
            s.type_text("def");
            assert_typed_seen(&mut s, size.1 - area[3], keys, &format!("{what}, typed on"));
        }
    }
}

fn t2_bars_come_back() {
    let _os = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    let (_, side, area, keys) = SIDES[0];
    let _area = ForcedSafeArea::new(area);
    for kind in KINDS {
        let mut s = typing(kind, side);
        let before = view(&mut s);
        keyboard(&mut s, keys);
        assert!(view(&mut s).top() < before.top(), "{kind:?}: the bars gave their height ({:?}, {before:?} before)", view(&mut s));
        keyboard(&mut s, 0.);
        assert_eq!(view(&mut s), before, "{kind:?}: the keyboard went: the body is where it was");
        // Turned upright with the keyboard up, the title row is there; turned back, it is away again.
        keyboard(&mut s, keys);
        let low = view(&mut s);
        s.size(side.1, side.0);
        keyboard(&mut s, 300.);
        let upright = view(&mut s);
        assert!(f32::from(upright.top()) >= area[1] + 30., "{kind:?}: upright, the title row is over the body {upright:?}");
        s.size(side.0, side.1);
        keyboard(&mut s, keys);
        assert_eq!(view(&mut s), low, "{kind:?}: on its side again");
    }
}

fn t3_dialog_and_bar_fields() {
    use crate::docx::ext::*;
    let _os = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    let (_, side, area, keys) = SIDES[0];
    let _area = ForcedSafeArea::new(area);
    let mut s = typing(Kind::Document, side);
    s.update(|e, w, cx| e.open_field_panel(w, cx));
    s.settle();
    assert!(s.with(|e, _| e.dialog.active), "setup: the dialog is open");
    keyboard(&mut s, keys);
    assert!(s.with(|e, _| e.dialog.active && e.typing_room.is_none()), "the dialog stays, and the bars under it are not moved");
    s.key("escape");
    keyboard(&mut s, keys);
    assert!(s.with(|e, _| !e.dialog.active && e.typing_room_is_low()), "closed: what is typed in is the document again");
    // A list of the bars open: they stay for it.
    keyboard(&mut s, 0.);
    s.update(|e, w, cx| e.open_menu_at(0, w, cx));
    s.settle();
    keyboard(&mut s, keys);
    assert!(s.with(|e, _| e.open_menu.is_some() && !e.typing_room_is_low()), "the open menu keeps the bars");
}

/// The size of the font in the toolbar: the field has the focus when the keyboard comes up. It stays in the window, takes what is typed, and the bars go once the document is typed in again.
fn t6_toolbar_field() {
    let _os = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    let _probe = button_probe::Probe::new();
    let (_, side, area, keys) = SIDES[0];
    let _area = ForcedSafeArea::new(area);
    for kind in KINDS {
        let mut s = typing(kind, side);
        if kind == Kind::Workbook {
            s.key("enter");
        }
        // (A presentation's toolbar has no room for it on a phone: it is in the row that the toolbar's last button opens.)
        if button_probe::bounds("font-size-edit").is_none() {
            let more = button_probe::bounds("toolbar-more-button").unwrap_or_else(|| panic!("setup, {kind:?}: the toolbar's ⋮"));
            s.tap((f32::from(more.center().x), f32::from(more.center().y)));
            s.settle();
        }
        let field = button_probe::bounds("font-size-edit").unwrap_or_else(|| panic!("setup, {kind:?}: the field is in the toolbar"));
        s.tap((f32::from(field.center().x), f32::from(field.center().y)));
        let focused = |s: &mut Scenario| s.update(|e, w, cx| e.font_size_edit.input.read(cx).focus_handle(cx).is_focused(w));
        assert!(focused(&mut s), "setup, {kind:?}: the field has the focus");
        keyboard(&mut s, keys);
        button_probe::clear();
        keyboard(&mut s, keys);
        s.screenshot(&format!("size-{kind:?}"));
        let shown = button_probe::bounds("font-size-edit").unwrap_or_else(|| panic!("{kind:?}: the field is still drawn over the keyboard"));
        assert!(f32::from(shown.top()) >= area[1] && f32::from(shown.bottom()) <= side.1 - area[3] - keys - keyboard_toolbar_height() + 0.5, "{kind:?}: the field {shown:?} is over the keyboard");
        assert!(focused(&mut s), "{kind:?}: the field keeps the focus");
        s.key("cmd-a");
        s.type_text("24");
        assert_eq!(s.with(|e, cx| e.font_size_edit.input.read(cx).value().to_string()), "24", "{kind:?}: what is typed is in the field");
        s.key("enter");
        keyboard(&mut s, keys);
        assert!(!focused(&mut s) && s.with(|e, _| e.typing_room_is_low()), "{kind:?}: Enter: the document has the keys, and the height");
    }
}

/// The title's name is typed in a dialog of its own (ファイル名を変更…), not in the title row: it can be typed in over the keyboard, and the dialog is in the window.
fn t7_file_name() {
    let _os = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    let _probe = button_probe::Probe::new();
    let (_, side, area, keys) = SIDES[0];
    let _area = ForcedSafeArea::new(area);
    for file in ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/pptx-plan.pptx"] {
        let mut s = Scenario::open(file);
        s.size(side.0, side.1);
        s.update(|e, w, cx| {
            e.set_touch_seen(true);
            e.open_rename_file_dialog(w, cx);
        });
        s.settle();
        keyboard(&mut s, keys);
        s.screenshot(file.rsplit('/').next().unwrap());
        s.key("cmd-a");
        s.type_text("newname");
        assert_eq!(s.with(|e, cx| e.rename_file.as_ref().map(|r| r.input.read(cx).value().to_string())).as_deref(), Some("newname"), "{file}: what is typed is in the field");
        let button = button_probe::bounds("dialog-cancel").unwrap_or_else(|| panic!("{file}: the dialog's button is drawn: {:?}", button_probe::all()));
        assert!(f32::from(button.top()) >= area[1] && f32::from(button.bottom()) <= side.1 - area[3] - keys, "{file}: the button {button:?} can be pressed");
        s.key("escape");
        s.settle();
    }
}

fn t4_notes() {
    use crate::pptx::ext::*;
    let _os = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    let (_, side, area, keys) = SIDES[0];
    let _area = ForcedSafeArea::new(area);
    let mut s = typing(Kind::Presentation, side);
    // (A new presentation opens with its notes hidden.)
    s.menu("pptx.notes");
    s.settle();
    assert!(s.with(|e, _| e.notes_input().is_some()), "setup: the notes are shown");
    keyboard(&mut s, keys);
    let slide = view(&mut s).size.height;
    // The notes are typed in: they are shown, over the keyboard.
    s.update(|e, w, cx| {
        let field = e.notes_input().expect("the notes' field");
        field.read(cx).focus_handle(cx).focus(w, cx);
    });
    keyboard(&mut s, keys);
    s.screenshot("notes");
    assert!(view(&mut s).size.height < slide, "the notes that are typed in take their height ({slide:?} for the slide before)");
}

fn t5_scale() {
    let _os = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    let (_, side, area, keys) = SIDES[0];
    let _area = ForcedSafeArea::new(area);
    let mut s = typing(Kind::Presentation, side);
    s.update(|e, w, cx| e.set_zoom(None, w, cx));
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let scale = s.with(|e, _| e.slide_layout().unwrap().scale);
    keyboard(&mut s, keys);
    assert_eq!(s.with(|e, _| e.slide_layout().unwrap().scale), scale, "the slide does not become smaller over the keyboard");
    keyboard(&mut s, 0.);
    assert_eq!(s.with(|e, _| e.slide_layout().unwrap().scale), scale, "nor after it");
}
