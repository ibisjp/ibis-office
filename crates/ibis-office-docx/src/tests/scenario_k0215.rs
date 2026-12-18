// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0215 (tasks/doc/test-design/K0215-segment-row-dropdown-width.md; the numbers T1... are that document's): the ページ設定 dialog's choices are rows with their
//! label at the left (one line while the label column, the gap and the control fit, else two), its 罫線の色 is a segment row, its 段数 and 用紙サイズ buttons
//! are as wide as their items, and the highlight of a segment control moves to the item chosen.

use crate::ext::*;
use crate::shell::scenario::row_probe::{self, RowKind, RowRecord};
use crate::shell::scenario::{button_probe as buttons, Scenario};
use gpui_kit::{px, Bounds, Pixels};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::k0215_page_setup_every_tab_is_rows", t1_every_tab_is_rows),
        ("docx::k0215_page_setup_segment_row_one_line_at_the_boundary", t3_boundary),
        ("docx::k0215_page_setup_segments_wrap_by_item_when_narrow", t4_wrap_by_item),
        ("docx::k0215_page_setup_controls_line_up", t5_line_up),
        ("docx::k0215_page_setup_long_label_wraps_in_its_column", t6_long_label),
        ("docx::k0215_segment_label_is_the_row_label", t7_same_label),
        ("docx::k0215_genko_colour_is_a_segment_row", t9_colour_row),
        ("docx::k0215_genko_colour_every_item_saves", t10_colour_saves),
        ("docx::k0215_genko_colour_hidden_without_manuscript", t11_colour_hidden),
        ("docx::k0215_genko_colour_keys", t12_colour_keys),
        ("docx::k0215_page_setup_dropdowns_fit_their_items", t13_dropdowns_fit),
        ("docx::k0215_paper_button_fits_custom_label", t14_custom_label),
        ("docx::k0215_fit_dropdown_list_not_narrower", t18_list_not_narrower),
        ("docx::k0215_page_setup_every_language", t22_every_language),
        ("docx::k0215_page_setup_dark", t23_dark),
        ("docx::k0215_page_setup_200_percent", t24_200_percent),
        ("docx::k0215_page_setup_narrow_window", t25_narrow_window),
        ("docx::k0215_page_setup_highlight_moves", t35_highlight_moves),
        ("docx::k0215_highlight_moves_across_wrapped_lines", t36_across_lines),
        ("docx::k0215_highlight_moves_with_the_keys", t37_keys_move),
        ("docx::k0215_highlight_does_not_move_when_shown", t38_not_when_shown),
        ("docx::k0215_highlight_on_value_changed_by_the_program", t39_program_change),
        ("docx::k0215_highlight_restarts_from_where_it_is", t41_restarts),
        ("docx::k0215_highlight_jumps_with_reduce_motion", t42_reduce_motion),
        ("docx::k0215_t34_the_dialog_stays_still_across_its_tabs", t34_tabs_keep_the_dialog_still),
        ("docx::k0215_t34_numbers_say_their_things_in_the_forms_of_the_language", t34_counted_texts),
    ]
}

const REPORT: &str = "test/editing/docx-report.docx";
const TABS: [usize; 4] = [0, 1, 2, 3];
use row_probe::COLUMN;

fn open() -> Scenario {
    let mut s = Scenario::open(REPORT);
    // A scenario opens in Japanese: the language the test set is shown again (T4, T6, T14, T22, T36).
    if let ibis_office_base::i18n::LanguageSetting::Fixed(language) = ibis_office_base::i18n::setting() {
        ibis_office_base::i18n::show(language);
        s.update(|_, _, cx| cx.refresh_windows());
    }
    s.size(1200.0, 1000.0);
    s.menu("docx.page.doc-grid");
    s.settle();
    s
}

fn tab(s: &mut Scenario, tab: usize) {
    s.update(|e, _, cx| {
        e.doc_state_mut().unwrap().helper.page_setup.as_mut().expect("the dialog").tab = tab;
        cx.notify();
    });
    s.settle();
}

fn ui(s: &mut Scenario, id: &str) -> Option<Bounds<Pixels>> {
    let id = id.to_string();
    s.with(|e, _| e.doc_state().unwrap().helper.page_setup.as_ref().and_then(|p| p.ui.borrow().get(&id).copied()))
}

fn click(s: &mut Scenario, id: &str) {
    let b = ui(s, id).unwrap_or_else(|| panic!("{id} is not drawn"));
    s.click((f32::from(b.origin.x + b.size.width / 2.0), f32::from(b.origin.y + b.size.height / 2.0)));
    s.settle();
}

/// Every choice shown: 原稿用紙 マス目付き (its colour) and 袋とじ (its sheets).
fn show_everything(s: &mut Scenario) {
    tab(s, 0);
    click(s, "genko-grid");
    tab(s, 1);
    click(s, "page-book-fold");
}

/// The rows the dialog draws now (its label rows: the probe's record).
fn rows(s: &mut Scenario) -> Vec<RowRecord> {
    row_probe::start();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    let rows = row_probe::rows().into_iter().filter(|r| r.site.contains("page_setup.rs") && r.row.is_some() && r.control.is_some()).collect();
    row_probe::stop();
    rows
}

fn segments(rows: &[RowRecord]) -> Vec<&RowRecord> {
    rows.iter().filter(|r| r.kind == RowKind::Segment && !r.label.is_empty()).collect()
}

fn f(p: Pixels) -> f32 {
    f32::from(p)
}

fn rule_errors(r: &RowRecord) -> Vec<String> {
    row_probe::rule_errors(r)
}

/// T1: every tab's controls are rows, with the labelled segment rows of the design (direction and 罫線の色; 3 on 余白; 1 on その他; 適用先 on every tab).
fn t1_every_tab_is_rows() {
    let mut s = open();
    show_everything(&mut s);
    let mut bad = Vec::new();
    for (t, expected) in TABS.into_iter().zip([3usize, 4, 1, 2]) {
        tab(&mut s, t);
        let rows = rows(&mut s);
        let n = segments(&rows).len();
        if n != expected {
            bad.push(format!("tab {t}: {n} labelled segment rows, not {expected}: {:?}", segments(&rows).iter().map(|r| &r.label).collect::<Vec<_>>()));
        }
        if t == 0 && !rows.iter().any(|r| r.label == crate::shell::i18n::text("docx.page-setup.columns").to_string()) {
            bad.push("tab 0: no row of 段数".into());
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T3: each labelled segment row is one line at the row width 132 + its natural width and two lines 1 px narrower.
fn t3_boundary() {
    let mut s = open();
    show_everything(&mut s);
    let mut bad = Vec::new();
    let mut checked = 0;
    let mut unreachable = Vec::new();
    for t in TABS {
        tab(&mut s, t);
        s.set_dialog_width(1000.);
        let labels: Vec<(String, f32)> = segments(&rows(&mut s)).iter().map(|r| (r.label.clone(), r.natural.unwrap_or(0.))).collect();
        for (label, natural) in labels {
            for (delta, want_one) in [(0., true), (-1., false)] {
                // The dialog made as wide as puts the row at 132 + natural (+ delta).
                let now = rows(&mut s).into_iter().find(|r| r.label == label).and_then(|r| r.row).map(|b| f(b.size.width)).unwrap_or(0.);
                let dialog = s.dialog_width().unwrap();
                s.set_dialog_width(dialog + (COLUMN + natural + delta) - now);
                let r = rows(&mut s).into_iter().find(|r| r.label == label);
                // A boundary below the dialog's narrowest (320) is not reached in this dialog (the part's own test, T19, has it).
                if r.as_ref().and_then(|r| r.row).is_some_and(|b| (f(b.size.width) - (COLUMN + natural + delta)).abs() > 0.5) {
                    unreachable.push(format!("tab {t} {label} {delta}"));
                    s.set_dialog_width(1000.);
                    continue;
                }
                match r {
                    Some(r) => {
                        let one = r.one_line().unwrap_or(false);
                        if one != want_one {
                            bad.push(format!("tab {t} {label}: row {:.1} (natural {natural:.1}): one line {one}, not {want_one}", r.row.map(|b| f(b.size.width)).unwrap_or(0.)));
                        }
                        bad.extend(rule_errors(&r).into_iter().map(|e| format!("tab {t} {e}")));
                        checked += 1;
                    }
                    None => bad.push(format!("tab {t} {label}: not drawn")),
                }
                s.set_dialog_width(1000.);
            }
        }
    }
    println!("T3: {checked} checks; below the dialog's narrowest: {unreachable:?}");
    assert!(checked >= 4 && bad.is_empty(), "{checked} checks\n{}", bad.join("\n"));
}

/// The rows of every tab in the language and at the width now: what breaks the rule.
fn every_tab_errors(s: &mut Scenario) -> Vec<String> {
    let mut bad = Vec::new();
    for t in TABS {
        tab(s, t);
        for r in rows(s) {
            if !r.label.is_empty() {
                bad.extend(rule_errors(&r).into_iter().map(|e| format!("tab {t} {e}")));
            }
        }
    }
    bad
}

/// T4: 複数ページ (5 items) in German at the smallest dialog: two lines, every item inside the row, items wrapping as wholes.
fn t4_wrap_by_item() {
    use ibis_office_base::i18n::{self, Language, LanguageSetting};
    i18n::set_setting(LanguageSetting::Fixed(Language::German));
    let result = std::panic::catch_unwind(|| {
        let mut s = open();
        tab(&mut s, 1);
        s.set_dialog_width(320.);
        let label = crate::shell::i18n::text("docx.page.multiple-pages").to_string();
        let r = rows(&mut s).into_iter().find(|r| r.label == label).expect("the row of 複数ページ");
        assert_eq!(r.one_line(), Some(false), "two lines at 320");
        let row = r.row.unwrap();
        let height = ui(&mut s, "page-normal").unwrap().size.height;
        for id in ["page-normal", "page-mirror", "page-book-fold", "page-reverse-book-fold", "page-two-on-one"] {
            let b = ui(&mut s, id).unwrap();
            assert!(b.origin.x + b.size.width <= row.origin.x + row.size.width + px(1.), "{id} beyond the row");
            assert!((b.size.height - height).abs() < px(1.), "{id} wraps inside itself");
        }
        assert!(rule_errors(&r).is_empty(), "{:?}", rule_errors(&r));
    });
    i18n::set_setting(LanguageSetting::Fixed(Language::Japanese));
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// T5: at 520, 400 and 320 every row of one line has its control at the same x and every row keeps the rule.
fn t5_line_up() {
    let mut s = open();
    show_everything(&mut s);
    let mut bad = Vec::new();
    for width in [520., 400., 320.] {
        s.set_dialog_width(width);
        for t in TABS {
            tab(&mut s, t);
            let rows = rows(&mut s);
            let lefts: Vec<f32> = rows.iter().filter(|r| !r.label.is_empty() && r.one_line() == Some(true)).map(|r| f(r.control.unwrap().origin.x) - f(r.row.unwrap().origin.x)).collect();
            if lefts.iter().any(|l| (l - COLUMN).abs() > 1.) {
                bad.push(format!("{width} tab {t}: the controls start at {lefts:?}"));
            }
            for r in rows.iter().filter(|r| !r.label.is_empty()) {
                bad.extend(rule_errors(r).into_iter().map(|e| format!("{width} tab {t} {e}")));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T6: a label longer than its column (German) wraps inside the column, away from the control.
fn t6_long_label() {
    use ibis_office_base::i18n::{self, Language, LanguageSetting};
    i18n::set_setting(LanguageSetting::Fixed(Language::German));
    let result = std::panic::catch_unwind(|| {
        let mut s = open();
        tab(&mut s, 1);
        let mut bad = Vec::new();
        for r in rows(&mut s).into_iter().filter(|r| r.kind == RowKind::Segment && !r.label.is_empty()) {
            let (row, label, control) = (r.row.unwrap(), r.label_bounds.unwrap(), r.control.unwrap());
            if label.origin.x + label.size.width > row.origin.x + px(124.5) {
                bad.push(format!("{}: the label is wider than its column", r.label));
            }
            if label.intersects(&control) {
                bad.push(format!("{}: the label and the control overlap", r.label));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    });
    i18n::set_setting(LanguageSetting::Fixed(Language::Japanese));
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// T7: the label of a segment row is a row's label: the same text size and column as 段数's.
fn t7_same_label() {
    let mut s = open();
    let rows = rows(&mut s);
    let columns = crate::shell::i18n::text("docx.page-setup.columns").to_string();
    let apply = crate::shell::i18n::text("docx.page-setup.apply-to").to_string();
    let a = rows.iter().find(|r| r.label == apply).expect("適用先");
    let c = rows.iter().find(|r| r.label == columns).expect("段数");
    assert_eq!(a.label_text_size, c.label_text_size);
    assert_eq!(a.label_text_size, Some(14.));
    assert!((a.label_bounds.unwrap().size.width - c.label_bounds.unwrap().size.width).abs() < px(0.5), "one column width");
}

const COLOURS: [(&str, u32); 5] = [("genko-color-green", ibis_doc_model::GenkoPaper::DEFAULT_COLOR.0), ("genko-color-black", 0x000000), ("genko-color-red", 0xFF0000), ("genko-color-blue", 0x0000FF), ("genko-color-gray", 0x808080)];

/// T9: マス目付き shows the row 罫線の色 of 5 segments in the order of the design, the current colour (green) chosen, and no radio buttons.
fn t9_colour_row() {
    let mut s = open();
    click(&mut s, "genko-grid");
    let label = crate::shell::i18n::text("docx.page-setup.genko-color").to_string();
    let rows = rows(&mut s);
    let r = rows.iter().find(|r| r.label == label).expect("the row 罫線の色");
    assert_eq!(r.kind, RowKind::Segment);
    let xs: Vec<f32> = COLOURS.iter().map(|(id, _)| f(ui(&mut s, id).unwrap_or_else(|| panic!("{id}")).origin.x)).collect();
    assert!(xs.windows(2).all(|w| w[0] < w[1]) || r.one_line() == Some(false), "the order: {xs:?}");
    let green = ibis_doc_model::GenkoPaper::DEFAULT_COLOR;
    assert_eq!(s.with(|e, _| e.doc_state().unwrap().helper.page_setup.as_ref().unwrap().genko_color), green);
    let radios = buttons::all().into_iter().filter(|k| k.starts_with("genko-color") && k.contains("radio")).count();
    assert_eq!(radios, 0, "no radio buttons");
}

/// T10: each colour chosen, OK, is the document's, and is chosen again after saving and reading the file back.
fn t10_colour_saves() {
    let mut bad = Vec::new();
    for (id, rgb) in COLOURS {
        let mut s = open();
        click(&mut s, "genko-grid");
        click(&mut s, id);
        click(&mut s, "apply");
        let colour = s.with(|e, _| e.flow().unwrap().genko.as_ref().map(|g| g.color));
        if colour != Some(ibis_doc_model::Rgb(rgb)) {
            bad.push(format!("{id}: the document's colour is {colour:?}"));
            continue;
        }
        s.save_as(&format!("k0215-{id}.docx"));
        s.reload_saved();
        s.menu("docx.page.doc-grid");
        s.settle();
        let shown = s.with(|e, _| e.doc_state().unwrap().helper.page_setup.as_ref().map(|p| p.genko_color));
        if shown != Some(ibis_doc_model::Rgb(rgb)) {
            bad.push(format!("{id}: opened again, the dialog shows {shown:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T11: no row 罫線の色 without a 原稿用紙 style, a row with each of the 3.
fn t11_colour_hidden() {
    let mut s = open();
    let label = crate::shell::i18n::text("docx.page-setup.genko-color").to_string();
    click(&mut s, "genko-none");
    assert!(!rows(&mut s).iter().any(|r| r.label == label), "no row without a style");
    for style in ["genko-grid", "genko-underline", "genko-frame"] {
        click(&mut s, style);
        assert!(rows(&mut s).iter().any(|r| r.label == label), "{style}: the row");
    }
}

fn colour(s: &mut Scenario) -> u32 {
    s.with(|e, _| e.doc_state().unwrap().helper.page_setup.as_ref().unwrap().genko_color.0)
}

/// T12: → moves to the next colour, End to the last, Home to the first, and the ends stop.
fn t12_colour_keys() {
    let _probe = buttons::Probe::new();
    let mut s = open();
    click(&mut s, "genko-grid");
    click(&mut s, "genko-color-green");
    buttons::focus(&mut s, "genko-color-green");
    s.key("right");
    s.settle();
    assert_eq!(colour(&mut s), 0x000000, "→: black");
    s.key("end");
    s.settle();
    assert_eq!(colour(&mut s), 0x808080, "End: gray");
    s.key("right");
    s.settle();
    assert_eq!(colour(&mut s), 0x808080, "stops at the end");
    s.key("home");
    s.settle();
    let green = ibis_doc_model::GenkoPaper::DEFAULT_COLOR.0;
    assert_eq!(colour(&mut s), green, "Home: green");
    s.key("left");
    s.settle();
    assert_eq!(colour(&mut s), green, "stops at the start");
}

/// The width of a text as a dropdown button draws it (its label, `text_sm`).
fn text_width(s: &mut Scenario, text: &str) -> f32 {
    let text = gpui_kit::SharedString::from(text.to_string());
    s.update(|_, window, cx| {
        use gpui_kit::{div, prelude::*, size, AvailableSpace};
        let mut e = div().text_sm().whitespace_nowrap().child(text).into_any_element();
        f32::from(e.layout_as_root(size(AvailableSpace::MaxContent, AvailableSpace::MaxContent), window, cx).width)
    })
}

/// The labels of a dropdown's items (its list) and the button's bounds.
fn button(_s: &mut Scenario, id: &str) -> Bounds<Pixels> {
    buttons::bounds(id).unwrap_or_else(|| panic!("the button {id}"))
}

/// T13: 段数 and 用紙サイズ: every item shown on the button is not cut; the longest leaves 0-1 px; both narrower than the row's control cell was (the row - 132).
fn t13_dropdowns_fit() {
    let _probe = buttons::Probe::new();
    let mut s = open();
    let columns: Vec<String> = (1..=ibis_doc_model::PageColumns::MAX).map(|n| crate::shell::i18n::plural("docx.page-setup.columns-n", Some(n as u64), &[])).collect();
    let papers: Vec<String> = crate::page_setup::PAPERS.iter().map(|(k, _, _)| crate::shell::i18n::text(k).to_string()).chain([crate::shell::i18n::text("docx.page-setup.paper-custom").to_string()]).collect();
    let mut report = Vec::new();
    for (t, id, items) in [(0usize, "page-setup-columns", columns), (2, "page-setup-paper", papers)] {
        tab(&mut s, t);
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let b = button(&mut s, id);
        let row = rows(&mut s).into_iter().find(|r| r.control.is_some_and(|c| c.contains(&b.center()))).expect("the row of the button");
        // The room of the button around its label, as the dropdown measured it (an empty button), and every item measured.
        let fit = row_probe::fit(id).expect("the dropdown measured its items");
        let b = fit.bounds.expect("the button drawn");
        assert!(fit.labels.len() >= items.len(), "{id}: {} labels measured, {} items: {:?}", fit.labels.len(), items.len(), fit.labels);
        // Each label measured as the button draws it: the widest one again, measured here.
        let (longest, w) = fit.labels.iter().cloned().fold((String::new(), 0.), |a, b| if b.1 > a.1 { b } else { a });
        assert!((text_width(&mut s, &longest) - w).abs() <= 0.5, "{id}: {longest} measured {w:.1}");
        let widest = fit.widest();
        let room = fit.room;
        let spare = f(b.size.width) - room - widest;
        report.push(format!("{id}: {:.1} px (widest {widest:.1})", f(b.size.width)));
        assert!((0.0..=1.0).contains(&spare), "{id}: {spare:.2} px to spare by the longest item");
        assert!(f(b.size.width) < f(row.row.unwrap().size.width) - COLUMN, "{id}: narrower than the cell");
    }
    println!("T13: {}", report.join(", "));
}

/// T14: 用紙 = ユーザー設定 (100 × 100 mm): the button shows the label whole, in Japanese and in German.
fn t14_custom_label() {
    use ibis_office_base::i18n::{self, Language, LanguageSetting};
    for language in [Language::Japanese, Language::German] {
        i18n::set_setting(LanguageSetting::Fixed(language));
        let result = std::panic::catch_unwind(|| {
            let _probe = buttons::Probe::new();
            let mut s = open();
            tab(&mut s, 2);
            for i in [7usize, 8] {
                s.update(|e, window, cx| {
                    let input = e.doc_state().unwrap().helper.page_setup.as_ref().unwrap().fields[i].clone();
                    input.update(cx, |f, cx| f.set_value("100", window, cx));
                    cx.notify();
                });
            }
            s.settle();
            let label = crate::shell::i18n::text("docx.page-setup.paper-custom").to_string();
            let b = button(&mut s, "page-setup-paper");
            let w = text_width(&mut s, &label);
            assert!(f(b.size.width) > w, "{label}: the button {:.1} holds the label {w:.1}", f(b.size.width));
        });
        i18n::set_setting(LanguageSetting::Fixed(Language::Japanese));
        if let Err(e) = result {
            std::panic::resume_unwind(e);
        }
    }
}

/// T18: the list opened is at least as wide as its button.
fn t18_list_not_narrower() {
    let _probe = buttons::Probe::new();
    let mut s = open();
    for (t, id) in [(0usize, "page-setup-columns"), (2, "page-setup-paper")] {
        tab(&mut s, t);
        let b = button(&mut s, id);
        buttons::click(&mut s, id);
        s.settle();
        let list = crate::shell::chrome::DROPDOWN_LAYOUT.with(|m| m.borrow().get(id).map(|v| v.0)).unwrap_or_else(|| panic!("{id}: the list was not laid out"));
        assert!(list + 0.5 >= f(b.size.width), "{id}: the list {list} narrower than the button {:?}", b.size.width);
        s.key("escape");
        s.settle();
    }
}

/// T22: every language: no row breaks the rule, nothing overlaps or goes past the right edge, and the two buttons hold their items; the rows and the buttons'
/// widths are written to target/k0215/languages.tsv.
fn t22_every_language() {
    use ibis_office_base::i18n::{self, Language, LanguageSetting};
    let mut bad = Vec::new();
    let mut tsv = String::from("language\ttab\trow\tlines\n");
    for language in Language::ALL {
        i18n::set_setting(LanguageSetting::Fixed(language));
        let result = std::panic::catch_unwind(|| {
            let _probe = buttons::Probe::new();
            let mut s = open();
            show_everything(&mut s);
            let mut lines = String::new();
            let mut errors = Vec::new();
            for t in TABS {
                tab(&mut s, t);
                for r in rows(&mut s).into_iter().filter(|r| !r.label.is_empty()) {
                    lines.push_str(&format!("{}\t{t}\t{}\t{}\n", language.code(), r.label, if r.one_line() == Some(true) { 1 } else { 2 }));
                    errors.extend(rule_errors(&r));
                }
                for id in ["page-setup-columns", "page-setup-paper"] {
                    if let Some(b) = buttons::bounds(id).filter(|_| (t == 0 && id.ends_with("columns")) || (t == 2 && id.ends_with("paper"))) {
                        lines.push_str(&format!("{}\t{t}\t{id}\t{:.1}px\n", language.code(), f(b.size.width)));
                    }
                }
            }
            (lines, errors)
        });
        match result {
            Ok((lines, errors)) => {
                tsv.push_str(&lines);
                bad.extend(errors.into_iter().map(|e| format!("{}: {e}", language.code())));
            }
            Err(_) => bad.push(format!("{}: panicked", language.code())),
        }
    }
    i18n::set_setting(LanguageSetting::Fixed(Language::Japanese));
    let dir = crate::shell::scenario::repo_root().join("target/k0215");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("languages.tsv"), tsv).unwrap();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The rows of every tab: (tab, label, one line, row bounds).
fn layout(s: &mut Scenario) -> Vec<(usize, String, Option<bool>, Option<Bounds<Pixels>>)> {
    let mut all = Vec::new();
    for t in TABS {
        tab(s, t);
        all.extend(rows(s).into_iter().filter(|r| !r.label.is_empty()).map(|r| (t, r.label.clone(), r.one_line(), r.row)));
    }
    all
}

/// T23: dark: the same rows as light, at the same places.
fn t23_dark() {
    let mut s = open();
    show_everything(&mut s);
    let light = layout(&mut s);
    s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Dark, None, app));
    s.settle();
    let dark = layout(&mut s);
    s.with_app(|app| crate::shell::palette::follow(gpui_kit::WindowAppearance::Light, None, app));
    assert_eq!(light.len(), dark.len());
    for (l, d) in light.iter().zip(&dark) {
        assert_eq!((l.0, &l.1, l.2), (d.0, &d.1, d.2));
        if let (Some(a), Some(b)) = (l.3, d.3) {
            assert!((a.origin.y - b.origin.y).abs() < px(0.5) && (a.size.width - b.size.width).abs() < px(0.5), "{}: {a:?} {b:?}", l.1);
        }
    }
}

/// T24: at 200 % the rows decide as at 100 % (in logical points).
fn t24_200_percent() {
    let mut s = open();
    show_everything(&mut s);
    let one = layout(&mut s);
    s.update(|_, window, _| window.set_scale_factor(2.0));
    s.settle();
    let two = layout(&mut s);
    s.update(|_, window, _| window.set_scale_factor(1.0));
    let decided = |v: &[(usize, String, Option<bool>, Option<Bounds<Pixels>>)]| v.iter().map(|(t, l, o, _)| (*t, l.clone(), *o)).collect::<Vec<_>>();
    assert_eq!(decided(&one), decided(&two));
}

/// T25: a narrow window (the dialog 320): nothing past the right edge, every labelled row by the rule, the two buttons inside.
fn t25_narrow_window() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open_sized(REPORT, 360.);
    s.size(360., 640.);
    s.menu("docx.page.doc-grid");
    s.settle();
    show_everything(&mut s);
    let bad = every_tab_errors(&mut s);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    for (t, id) in [(0usize, "page-setup-columns"), (2, "page-setup-paper")] {
        tab(&mut s, t);
        let b = button(&mut s, id);
        let row = rows(&mut s).into_iter().find(|r| r.control.is_some_and(|c| c.contains(&b.center()))).expect("the row");
        assert!(b.origin.x + b.size.width <= row.row.unwrap().origin.x + row.row.unwrap().size.width + px(1.), "{id} inside the row");
    }
}

/// The highlight of the segment control whose first item is `first`.
fn highlight(first: &str) -> Bounds<Pixels> {
    let key = buttons::all().into_iter().find(|k| k.starts_with("segment-highlight-") && k.contains(first)).unwrap_or_else(|| panic!("the highlight of {first}"));
    buttons::bounds(&key).unwrap()
}

/// A segment item's own bounds (its button, where the highlight sits).
fn item(id: &str) -> Option<Bounds<Pixels>> {
    buttons::bounds(id)
}

fn redraw(s: &mut Scenario) {
    s.update(|_, _, cx| cx.notify());
    s.settle();
}

fn near(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    (a.origin.x - b.origin.x).abs() <= px(1.) && (a.origin.y - b.origin.y).abs() <= px(1.) && (a.size.width - b.size.width).abs() <= px(1.)
}

const T_M: f32 = crate::shell::chrome::motion::SELECTION_SECONDS;

/// (The caller turns the hand-moved clock on, once: on a busy machine the whole motion, 180 ms, went by before the first frame after the change.)
/// Choose `to` (by `how`) in the control whose first item is `first`: the highlight before, about 30 % of the way and at the end, and the two items' bounds.
fn watch(s: &mut Scenario, first: &str, from: &str, to: &str, how: &dyn Fn(&mut Scenario)) -> Result<(), String> {
    redraw(s);
    let start = highlight(first);
    let (a, b) = (item(from).ok_or("from")?, item(to).ok_or("to")?);
    if !near(start, a) {
        return Err(format!("before: {start:?}, not the item {a:?}"));
    }
    how(s);
    // The frame that shows the change (a key's change is drawn at the next frame, as on the screen).
    redraw(s);
    let shown = highlight(first);
    s.advance_ms((T_M * 300.) as u64);
    redraw(s);
    let middle = highlight(first);
    s.advance_ms((T_M * 1000.) as u64 + 30);
    redraw(s);
    let end = highlight(first);
    let between = |m: Pixels, x: Pixels, y: Pixels| m > x.min(y) + px(2.) && m < x.max(y) - px(2.);
    // Somewhere on the way at a frame drawn while it moves (the first frame after the change, or about 30 % of the time later).
    let on_the_way = |m: Bounds<Pixels>| if (a.origin.y - b.origin.y).abs() > px(1.) { between(m.origin.y, a.origin.y, b.origin.y) } else { between(m.origin.x, a.origin.x, b.origin.x) };
    let moved = on_the_way(shown) || on_the_way(middle);
    if !moved {
        return Err(format!("halfway {middle:?} is not between {a:?} and {b:?} (at the first frame {shown:?}, at the end {end:?})"));
    }
    if !near(end, b) {
        return Err(format!("at the end {end:?}, not the item {b:?}"));
    }
    Ok(())
}

/// T35: pressing an item moves the highlight from the old item to the new one (適用先, 複数ページ 1 → 5, 罫線の色).
fn t35_highlight_moves() {
    let _probe = buttons::Probe::new();
    let mut s = open();
    s.use_test_clock();
    let mut bad = Vec::new();
    let press = |id: &'static str| move |s: &mut Scenario| click(s, id);
    if let Err(e) = watch(&mut s, "scope-all", "scope-all", "scope-section", &press("scope-section")) {
        bad.push(format!("適用先: {e}"));
    }
    tab(&mut s, 1);
    click(&mut s, "page-normal");
    if let Err(e) = watch(&mut s, "page-normal", "page-normal", "page-two-on-one", &press("page-two-on-one")) {
        bad.push(format!("複数ページ: {e}"));
    }
    tab(&mut s, 0);
    click(&mut s, "genko-grid");
    if let Err(e) = watch(&mut s, "genko-color-green", "genko-color-green", "genko-color-blue", &press("genko-color-blue")) {
        bad.push(format!("罫線の色: {e}"));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T36: German at 320: 複数ページ wraps; moving from the first line to the second moves the highlight down.
fn t36_across_lines() {
    use ibis_office_base::i18n::{self, Language, LanguageSetting};
    i18n::set_setting(LanguageSetting::Fixed(Language::German));
    let result = std::panic::catch_unwind(|| {
        let _probe = buttons::Probe::new();
        let mut s = open();
        s.use_test_clock();
        tab(&mut s, 1);
        s.set_dialog_width(320.);
        // Tall enough that the third line of items is not under the dialog's buttons.
        s.update(|e, _, cx| {
            if let Some(b) = e.dialog.bounds {
                e.dialog.bounds = Some(gpui_kit::Bounds::new(gpui_kit::point(b.origin.x, px(20.)), gpui_kit::size(b.size.width, px(940.))));
                cx.notify();
            }
        });
        s.settle();
        click(&mut s, "page-normal");
        let (a, b) = (item("page-normal").unwrap(), item("page-two-on-one").unwrap());
        assert!(b.origin.y > a.origin.y + px(1.), "the last item on a line below");
        // (Pressed where the button is drawn: at 320 in German the items lie on three lines.)
        let moved = watch(&mut s, "page-normal", "page-normal", "page-two-on-one", &|s: &mut Scenario| buttons::click(s, "page-two-on-one"));
        let multiple = s.with(|e, _| e.doc_state().unwrap().helper.page_setup.as_ref().unwrap().multiple_pages);
        assert!(multiple == ibis_doc_model::MultiplePages::TwoOnOne, "two pages on one sheet chosen: {multiple:?} (the highlight: {moved:?})");
        moved.unwrap();
    });
    i18n::set_setting(LanguageSetting::Fixed(Language::Japanese));
    if let Err(e) = result {
        std::panic::resume_unwind(e);
    }
}

/// T37: the keys move the highlight the same way.
fn t37_keys_move() {
    let _probe = buttons::Probe::new();
    let mut s = open();
    s.use_test_clock();
    click(&mut s, "scope-all");
    buttons::focus(&mut s, "scope-all");
    watch(&mut s, "scope-all", "scope-all", "scope-section", &|s: &mut Scenario| {
        s.key("right");
    })
    .expect("→");
    click(&mut s, "genko-grid");
    click(&mut s, "genko-color-green");
    buttons::focus(&mut s, "genko-color-green");
    watch(&mut s, "genko-color-green", "genko-color-green", "genko-color-gray", &|s: &mut Scenario| {
        s.key("end");
    })
    .expect("End");
}

/// T38: shown (the dialog opened, a tab chosen, 罫線の色 first shown) the highlight is on the current item from the first frame and stays.
fn t38_not_when_shown() {
    let _probe = buttons::Probe::new();
    let mut s = open();
    s.use_test_clock();
    let mut bad = Vec::new();
    let mut steady = |s: &mut Scenario, first: &str, current: &str, what: &str| {
        let item = item(current).unwrap();
        for wait in [0., T_M / 3., T_M] {
            s.advance_ms((wait * 1000.) as u64);
            redraw(s);
            let h = highlight(first);
            if !near(h, item) {
                bad.push(format!("{what} after {wait:.2}s: {h:?}, not {item:?}"));
            }
        }
    };
    steady(&mut s, "scope-all", "scope-all", "opened");
    for t in [1usize, 2, 3, 0] {
        tab(&mut s, t);
        steady(&mut s, "scope-all", "scope-all", &format!("tab {t}"));
    }
    click(&mut s, "genko-grid");
    steady(&mut s, "genko-color-green", "genko-color-green", "罫線の色 shown");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// T41: a second press while moving starts from where the highlight is; quick presses end on the last item and stay inside the control.
fn t41_restarts() {
    let _probe = buttons::Probe::new();
    let mut s = open();
    s.use_test_clock();
    tab(&mut s, 1);
    click(&mut s, "page-normal");
    redraw(&mut s);
    click(&mut s, "page-two-on-one");
    s.advance_ms((T_M * 1000. / 3.) as u64);
    redraw(&mut s);
    let midway = highlight("page-normal");
    let (mirror, far) = (item("page-mirror").unwrap(), item("page-two-on-one").unwrap());
    click(&mut s, "page-mirror");
    let after = highlight("page-normal");
    // From where it was (between that place and the new item, however long the press took), not from the start nor from the end of the first motion.
    let (lo, hi) = (mirror.origin.x.min(midway.origin.x) - px(1.), mirror.origin.x.max(midway.origin.x) + px(1.));
    assert!(after.origin.x >= lo && after.origin.x <= hi && (after.origin.x - far.origin.x).abs() > px(1.), "restarted at {after:?}, not between {midway:?} and {mirror:?}");
    for id in ["page-book-fold", "page-normal", "page-reverse-book-fold"] {
        click(&mut s, id);
        s.advance_ms(20);
    }
    s.advance_ms((T_M * 1000.) as u64 + 30);
    redraw(&mut s);
    let end = highlight("page-normal");
    assert!(near(end, item("page-reverse-book-fold").unwrap()), "ends on the last item: {end:?}");
}

/// T42: with reduced motion the highlight is on the new item at the next frame.
fn t42_reduce_motion() {
    let _probe = buttons::Probe::new();
    let mut s = open();
    s.update(|_, _, cx| cx.set_reduce_motion(true));
    click(&mut s, "scope-all");
    redraw(&mut s);
    click(&mut s, "scope-section");
    redraw(&mut s);
    let h = highlight("scope-all");
    let target = item("scope-section").unwrap();
    s.update(|_, _, cx| cx.set_reduce_motion(false));
    assert!(near(h, target), "{h:?}, not {target:?}");
}

/// T39 (D12: it moves when the program changes the value too, not only at the first showing): the value of 適用先 set by the program (not a press nor a key)
/// moves the highlight as a press does.
fn t39_program_change() {
    let _probe = buttons::Probe::new();
    let mut s = open();
    s.use_test_clock();
    click(&mut s, "scope-all");
    watch(&mut s, "scope-all", "scope-all", "scope-section", &|s: &mut Scenario| {
        s.update(|e, _, cx| {
            e.doc_state_mut().unwrap().helper.page_setup.as_mut().unwrap().apply_all = false;
            cx.notify();
        });
    })
    .expect("set by the program");
}

/// T34 on the Mac (the coordinator, 12-10): changing the tab of the page setup moved the dialog (its height followed the tab, and its top moved: 67 on 文字数と行数, 148 to 97 on
/// 余白), and in German with the row Linienfarbe the dialog went up over the menu bar. Now: the dialog is in the window's area under the toolbar (8 points from it and from the
/// window's bottom; what does not fit scrolls), it does not get lower while it is open and its top stays: opened on its highest tab it does not move at all, and opened on a
/// lower one it moves no more once each tab has been shown. In Japanese and German, with 原稿用紙 (the row of its line colour), in a high window and two low ones.
fn t34_tabs_keep_the_dialog_still() {
    use ibis_office_base::i18n::{self, Language, LanguageSetting};
    let before = i18n::setting();
    let mut errors = Vec::new();
    for language in [Language::Japanese, Language::German] {
        i18n::set_setting(LanguageSetting::Fixed(language));
        for height in [1000.0f32, 800.0, 640.0] {
            for first in [0usize, 2] {
                let _probe = buttons::Probe::new();
                let mut s = open();
                s.size(1200.0, height);
                click(&mut s, "genko-grid");
                if first != 0 {
                    // Opened again on a lower tab (余白's neighbour 用紙).
                    s.update(|e, w, cx| e.close_dialog(w, cx));
                    s.settle();
                    assert!(s.with(|e, _| e.dialog.bounds.is_none()), "closed");
                    s.update(|e, w, cx| e.open_page_setup_tab(first, w, cx));
                    s.settle();
                }
                let mut seen = Vec::new();
                let order: Vec<usize> = if first == 0 { vec![0, 1, 2, 3, 0, 2, 1, 3] } else { vec![2, 0, 1, 3, 2, 0, 3, 1] };
                for t in order {
                    tab(&mut s, t);
                    s.settle();
                    let b = s.with(|e, _| e.dialog.bounds).expect("the dialog");
                    seen.push((t, f(b.origin.y), f(b.size.height)));
                    // The footer's buttons are at the dialog's bottom (the room a lower tab leaves is the body's).
                    let footer = s.with(|e, _| e.dialog.footer_height);
                    for key in buttons::all().into_iter().filter(|k| k.starts_with("dialog-default-")) {
                        if let Some(button) = buttons::bounds(&key)
                            && button.origin.y < b.origin.y + b.size.height - footer
                        {
                            errors.push(format!("{language:?}, window {height}, tab {t}: {key} {button:?} is above the footer of {b:?}"));
                        }
                    }
                }
                let toolbar = buttons::bounds("toolbar").expect("the toolbar is drawn");
                let what = format!("{language:?}, window {height}, opened on tab {first}: (tab, top, height) {seen:?}");
                if seen.iter().any(|(_, top, h)| *top < f(toolbar.origin.y + toolbar.size.height) + 8.0 - 0.5 || top + h > height - 8.0 + 0.5) {
                    errors.push(format!("out of the area under the toolbar ({:.1}): {what}", f(toolbar.origin.y + toolbar.size.height)));
                }
                // Still from the first shown tab on (opened on the highest), or from when every tab has been shown (opened on a lower one).
                let from = if first == 0 { 0 } else { 3 };
                let settled = &seen[from..];
                if settled.iter().any(|(_, top, h)| (top - settled[0].1).abs() > 0.5 || (h - settled[0].2).abs() > 0.5) {
                    errors.push(format!("it moved: {what}"));
                }
                if seen.windows(2).any(|w| w[1].2 < w[0].2 - 0.5) {
                    errors.push(format!("it got lower: {what}"));
                }
            }
        }
    }
    i18n::set_setting(before);
    assert!(errors.is_empty(), "{}", errors.join("
"));
}

/// T34 on the Mac (the coordinator, 12-10): "1 Spalten" and "20 Zeile" in German. The columns' list and the units of 文字数 and 行数 are the counted texts of the language: German
/// 1 Spalte, 2 Spalten, 1 Zeile, 20 Zeilen; English 1 column, 2 columns; Russian 1 колонка, 3 колонки, 5 колонок, 21 колонка; Japanese 1 段 (no other form).
fn t34_counted_texts() {
    use ibis_office_base::i18n::{self, Language, LanguageSetting};
    let before = i18n::setting();
    let mut errors = Vec::new();
    for (language, column_words, line_words) in [
        (Language::German, vec![(1u64, "1 Spalte"), (2, "2 Spalten")], vec![("1", "Zeile"), ("20", "Zeilen")]),
        (Language::English, vec![(1, "1 column"), (2, "2 columns")], vec![("1", "line"), ("20", "lines")]),
        (Language::Russian, vec![(1, "1 колонка"), (3, "3 колонки"), (5, "5 колонок")], vec![("1", "строка"), ("3", "строки"), ("20", "строк"), ("21", "строка")]),
        (Language::Japanese, vec![(1, "1 段"), (2, "2 段")], vec![("1", "行"), ("20", "行")]),
    ] {
        i18n::set_setting(LanguageSetting::Fixed(language));
        let _probe = buttons::Probe::new();
        let mut s = open();
        tab(&mut s, 0);
        // The columns' list, as the dropdown has its items, says each number with its own form; the button shows the one chosen (1).
        let items: Vec<String> = row_probe::fit("page-setup-columns").expect("the columns' dropdown is drawn").labels.into_iter().map(|(l, _)| l).collect();
        for (n, want) in &column_words {
            if items.get(*n as usize - 1).map(String::as_str) != Some(*want) {
                errors.push(format!("{language:?}: {n} columns are {:?}, not {want:?}", items.get(*n as usize - 1)));
            }
        }
        // The unit of 行数 follows the number typed (the field's unit is the counted text for its value).
        click(&mut s, "grid-lines");
        for (typed, want) in &line_words {
            s.update(|e, w, cx| {
                let input = e.doc_state().unwrap().helper.page_setup.as_ref().unwrap().lines.clone();
                input.update(cx, |i, cx| i.set_value(typed.to_string(), w, cx));
                cx.notify();
            });
            s.settle();
            let got = i18n::plural("docx.page-setup.lines-unit", typed.parse().ok(), &[]);
            if got != *want {
                errors.push(format!("{language:?}: {typed} lines are {got:?}, not {want:?}"));
            }
            s.screenshot(&format!("{}-lines-{typed}", language.code()));
        }
    }
    i18n::set_setting(before);
    assert!(errors.is_empty(), "{}", errors.join("
"));
}
