// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0377: small faults on Android (test design: `tasks/doc/test-design/K0375-K0377-android.md`; E01... are its numbers): the find box out of an upright phone's window, the AutoRecover settings
//! showing the app's own folder, and undo while a cell is typed in. What Excel does with the last is measured (`tasks/doc/requests/K0377-excel-undo-while-typing.md`).
use crate::shell::mobile_os::ForcedMobileOs;
use crate::shell::scenario::{Scenario, button_probe};
use crate::xlsx::scenarios::SheetSteps;
use gpui_kit::*;
use ibis_office_xlsx::ext::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0377_e01_the_find_box_is_whole_in_an_upright_phone", e01_find_box as fn()),
        ("shell::k0377_e02_the_autorecover_settings_show_no_inner_folder_on_a_phone", e02_autorecover),
        ("xlsx::k0377_e03_undo_while_a_cell_is_typed_in", e03_undo_typing),
        ("xlsx::k0377_e04_undo_while_typing_never_reaches_an_entered_cell", e04_entered_cells),
        ("xlsx::k0377_e05_redo_while_a_cell_is_typed_in", e05_redo_typing),
    ]
}

const FILES: [&str; 3] = ["test/editing/docx-report.docx", "test/editing/xlsx-sales.xlsx", "test/editing/88-review-order.pptx"];

fn phone(path: &str, w: f32, h: f32) -> Scenario {
    let mut s = Scenario::open(path);
    s.size(w, h);
    s.update(|e, _, cx| {
        e.set_touch_seen(true);
        cx.notify();
    });
    s.settle();
    s
}

/// The controls drawn now, with their places.
fn drawn(s: &mut Scenario) -> Vec<(String, Bounds<Pixels>)> {
    button_probe::clear();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    button_probe::all().into_iter().filter_map(|id| button_probe::bounds(&id).map(|b| (id, b))).collect()
}

/// E01: 編集 > 検索と置換 in the three screens, upright phones of 360 and 390 pt: every control that the command brought is whole in the window.
fn e01_find_box() {
    let _phone = ForcedMobileOs::new();
    let _touch = ibis_office_base::touch_mode::ForcedTouch::new();
    let mut bad = Vec::new();
    for file in FILES {
        for command in ["edit.find-replace"] {
            for (w, h) in [(360., 800.), (390., 844.)] {
                let mut s = phone(file, w, h);
                let _probe = button_probe::Probe::new();
                let before: Vec<String> = drawn(&mut s).into_iter().map(|(id, _)| id).collect();
                s.menu(command);
                s.settle();
                let new: Vec<_> = drawn(&mut s).into_iter().filter(|(id, _)| !before.contains(id)).collect();
                assert!(!new.is_empty(), "{file} {command}: nothing was opened");
                for (id, b) in new {
                    if b.left() < px(-0.5) || b.right() > px(w + 0.5) {
                        bad.push(format!("{file} {command} {w}: {id} {:?}..{:?}", b.left(), b.right()));
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// E02: ツール > 自動回復の設定 on a phone: no folder of the app and no Browse; its other settings are there. On a desktop the folder is there as before.
fn e02_autorecover() {
    for on_a_phone in [false, true] {
        let _phone = on_a_phone.then(ForcedMobileOs::new);
        let mut s = phone(FILES[0], if on_a_phone { 390. } else { 1200. }, 844.);
        let _probe = button_probe::Probe::new();
        s.update(|e, w, cx| e.open_autorecover_settings(w, cx));
        s.settle();
        let ids: Vec<String> = drawn(&mut s).into_iter().map(|(id, _)| id).collect();
        let values: Vec<String> = s.with_app(|cx| button_probe::inputs(cx).iter().map(|i| i.read(cx).value().to_string()).collect());
        let folders = values.iter().filter(|v| v.contains('/') || v.contains('\\')).count();
        assert!(ids.iter().any(|id| id.contains("autorecover-enabled")), "the panel is open: {ids:?}");
        assert_eq!((ids.iter().any(|id| id == "autorecover-browse"), folders), (!on_a_phone, usize::from(!on_a_phone)), "on a phone: {on_a_phone}; {ids:?} {values:?}");
    }
}

/// How a cell's edit begins: by typing in the empty C3, or F2 on the C3 that holds `zz`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Begun {
    Typed,
    F2,
}

/// A new sheet with B2 entered, C3 being edited, and `steps` done (`text:` typed, `paste:` pasted, `ime:` committed by an IME, or a key).
fn editing(begun: Begun, steps: &[&str]) -> Scenario {
    let mut s = Scenario::new_document(ibis_formats::Kind::Workbook);
    s.click_cell("B2");
    s.type_text("kept");
    s.key("enter");
    if begun == Begun::F2 {
        s.click_cell("C3");
        s.type_text("zz");
        s.key("enter");
    }
    s.click_cell("C3");
    if begun == Begun::F2 {
        s.key("f2");
    }
    for step in steps {
        if let Some(t) = step.strip_prefix("text:") {
            s.type_text(t);
        } else if let Some(t) = step.strip_prefix("paste:") {
            let t = t.to_string();
            s.update(|_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(t)));
            s.key("cmd-v");
        } else if let Some(t) = step.strip_prefix("ime:") {
            s.ime("にほん", t);
        } else {
            s.key(step);
        }
    }
    s.settle();
    s
}

/// The text in the cell being edited (`None`: no cell is edited).
fn text(s: &mut Scenario) -> Option<String> {
    s.with(|e, _| e.cell_edit().map(|c| c.text.clone()))
}

/// Excel's: the steps, and the text after 0, 1, 2... undos. The last one stays whatever is pressed after.
type Case = (Begun, &'static [&'static str], &'static [&'static str]);
const CASES: [Case; 9] = [
    (Begun::Typed, &["text:abc"], &["abc", ""]),
    (Begun::F2, &["text:abc"], &["zzabc", "zz"]),
    (Begun::F2, &["text:abc", "left", "text:x"], &["zzabxc", "zzabc", "zz"]),
    (Begun::Typed, &["text:abcdef", "backspace", "backspace", "backspace"], &["abc", ""]),
    (Begun::F2, &["text:abcdef", "backspace", "backspace", "backspace"], &["zzabc", "zz"]),
    (Begun::Typed, &["text:ab", "ime:日本"], &["ab日本", ""]),
    (Begun::F2, &["text:ab", "ime:日本"], &["zzab日本", "zz"]),
    (Begun::Typed, &["text:abc", "paste:PQ", "text:d"], &["abcPQd", "abcPQ", "abc", ""]),
    (Begun::F2, &["text:abc", "paste:PQ", "text:d"], &["zzabcPQd", "zzabcPQ", "zzabc", "zz"]),
];

fn each(f: impl Fn(&mut Scenario, &[&str]) -> Vec<Option<String>>, want: impl Fn(&[&str]) -> Vec<Option<String>>) {
    let mut bad = Vec::new();
    for (begun, steps, texts) in CASES {
        let mut s = editing(begun, steps);
        assert_eq!(text(&mut s).as_deref(), Some(texts[0]), "{begun:?} {steps:?}: setup");
        let (got, want) = (f(&mut s, texts), want(texts));
        if got != want {
            bad.push(format!("{begun:?} {steps:?}: {got:?}, Excel: {want:?}"));
        }
    }
    assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), CASES.len(), bad.join("\n"));
}

/// E03: each undo takes back one stretch of typing or one paste, and once nothing is left the cell stays open.
fn e03_undo_typing() {
    each(
        |s, texts| {
            (0..=texts.len())
                .map(|_| {
                    s.key("cmd-z");
                    text(s)
                })
                .collect()
        },
        |texts| texts[1..].iter().chain([texts.last().unwrap(); 2]).map(|t| Some(t.to_string())).collect(),
    );
}

/// E04: pressed more often than there is to undo: the cell entered before is as it was, and the cell is entered as typed after.
fn e04_entered_cells() {
    for begun in [Begun::Typed, Begun::F2] {
        let mut s = editing(begun, &["text:abc"]);
        for _ in 0..4 {
            s.key("cmd-z");
        }
        assert_eq!(s.shown("B2"), "kept", "{begun:?}: the cell entered before");
        assert_eq!(text(&mut s).as_deref(), Some(if begun == Begun::F2 { "zz" } else { "" }), "{begun:?}: the cell stays open");
        s.type_text("new");
        s.key("enter");
        assert_eq!((s.shown("B2"), s.shown("C3")), ("kept".to_string(), if begun == Begun::F2 { "zznew" } else { "new" }.to_string()), "{begun:?}: entered");
    }
}

/// E05: after all the undos, each redo brings one of them back, and past the last nothing changes.
fn e05_redo_typing() {
    each(
        |s, texts| {
            for _ in 1..texts.len() {
                s.key("cmd-z");
            }
            (0..texts.len())
                .map(|_| {
                    s.key("cmd-shift-z");
                    text(s)
                })
                .collect()
        },
        |texts| texts.iter().rev().skip(1).chain([&texts[0]]).map(|t| Some(t.to_string())).collect(),
    );
}
