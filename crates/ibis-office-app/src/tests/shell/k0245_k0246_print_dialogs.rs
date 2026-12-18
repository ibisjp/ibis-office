// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0245 / K0246 (`tasks/doc/test-design/K0245-K0246.md`, T5–T9):
//! - K0245: XLSX print dialog removes `(…cm)` descriptions from margin presets and converts paper, margins (3), and scale (3) to shared Segment Controls.
//! - K0246: DOCX print dialog converts page subset (3) and duplex (4) to shared Segment Controls, and pages-per-sheet (6) to a shared Dropdown (`docx-print-nup`).
use gpui_kit::{point, px};
use ibis_doc_model::{EMU_PER_INCH, SheetPrint};

use crate::docx::ext::*;
use crate::shell::i18n::{Language, LanguageSetting};
use crate::shell::scenario::button_probe as buttons;
use crate::shell::scenario::row_probe::{self, RowKind};
use crate::shell::scenario::{Scenario, repo_root};
use crate::xlsx::PrintWhat;
use crate::xlsx::ext::*;

use super::k0129_languages::{end_settings, settings_folder};

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::k0245_t5_xlsx_print_segments_and_margin_labels", t5_xlsx_print_segments_and_margin_labels),
        ("shell::k0245_t6_xlsx_print_untouched_and_edges", t6_xlsx_print_untouched_and_edges),
        ("shell::k0246_t7_docx_print_segments_and_nup_dropdown", t7_docx_print_segments_and_nup_dropdown),
        ("shell::k0246_t8_docx_print_untouched_and_edges", t8_docx_print_untouched_and_edges),
        ("shell::k0245_k0246_t9_print_dialogs_no_clip_ja_en_narrow", t9_print_dialogs_no_clip_ja_en_narrow),
    ]
}

struct SettingsGuard;
impl SettingsGuard {
    fn new(name: &str) -> Self {
        let _ = settings_folder(name);
        Self
    }
}
impl Drop for SettingsGuard {
    fn drop(&mut self) {
        end_settings();
    }
}

fn preset_emu(inches: [f64; 6]) -> [i64; 6] {
    inches.map(|v| (v * EMU_PER_INCH as f64).round() as i64)
}

fn sheet_margins_6(p: &SheetPrint) -> [i64; 6] {
    [p.margins[0], p.margins[1], p.margins[2], p.margins[3], p.header_margin, p.footer_margin]
}

fn collect_rows(s: &mut Scenario) -> Vec<row_probe::RowRecord> {
    row_probe::start();
    for _ in 0..2 {
        s.update(|_, _, cx| cx.notify());
        s.settle();
    }
    let rows = row_probe::rows();
    row_probe::stop();
    rows.into_iter().filter(|r| r.row.is_some() && r.control.is_some()).collect()
}

fn segment_highlights() -> Vec<String> {
    buttons::all().into_iter().filter(|k| k.starts_with("segment-highlight-")).collect()
}

fn candidates(language: Language) -> String {
    let base = repo_root().join("crates/ibis-office-base/i18n");
    let mut out = String::new();
    for code in [language.code(), "en"] {
        if let Ok(dir) = std::fs::read_dir(base.join(code)) {
            for f in dir.flatten() {
                out.push_str(&std::fs::read_to_string(f.path()).unwrap_or_default());
            }
        }
    }
    out
}

/// Scroll the open dialog from top to bottom and collect any `cut` or `overlap` text findings inside `e.dialog.bounds`.
fn scan_dialog_text_findings(s: &mut Scenario, words: &str) -> Vec<String> {
    let mut bad = Vec::new();
    let max_y = s.with(|e, _| f32::from(e.dialog.scroll.max_offset().y)).max(0.);
    let mut offsets = vec![0.0_f32];
    if max_y > 1.0 {
        let step = 200.0_f32;
        let mut y = step;
        while y < max_y - 1.0 {
            offsets.push(y);
            y += step;
        }
        offsets.push(max_y);
    }
    for y in offsets {
        s.update(move |e, _, cx| {
            e.dialog.scroll.set_offset(point(px(0.), px(-y)));
            cx.notify();
        });
        s.settle();
        let dialog = s.with(|e, _| e.dialog.bounds);
        for f in s.ui_text_findings_in(words, false) {
            if !matches!(f.kind, "cut" | "overlap") {
                continue;
            }
            if let Some(d) = dialog {
                let (x, fy) = f.at;
                if x < f32::from(d.origin.x) - 2.
                    || x > f32::from(d.right()) + 2.
                    || fy < f32::from(d.origin.y) - 2.
                    || fy > f32::from(d.bottom()) + 2.
                {
                    continue;
                }
            }
            bad.push(format!("scroll={y:.0} kind={} at=({:.0},{:.0}) px={:.1} text={:?}", f.kind, f.at.0, f.at.1, f.px, f.text));
        }
    }
    s.update(|e, _, cx| {
        e.dialog.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    });
    s.settle();
    bad
}

/// T5 (K0245 R1, R2): XLSX print dialog converts paper (7), margins (3), and scale (3) to shared Segment Controls,
/// drops `(…cm)` from margin preset labels, applies every choice to `SheetPrint`, keeps state on reopen, and exports PDF.
fn t5_xlsx_print_segments_and_margin_labels() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    s.update(|e, window, cx| e.print(window, cx));
    s.settle();

    let paper_ids: &[(&str, (i64, i64))] = &[
        ("xlsx-print-paper-A4", SheetPrint::A4),
        ("xlsx-print-paper-A3", (297 * 36_000, 420 * 36_000)),
        ("xlsx-print-paper-A5", (148 * 36_000, 210 * 36_000)),
        ("xlsx-print-paper-B4", (257 * 36_000, 364 * 36_000)),
        ("xlsx-print-paper-B5", (182 * 36_000, 257 * 36_000)),
        ("xlsx-print-paper-fix.print.postcard", SheetPrint::HAGAKI),
        ("xlsx-print-paper-docx.page.letter", (7_772_400, 10_058_400)),
    ];
    let margin_ids: &[(&str, [f64; 6])] = &[
        ("xlsx-print-margins-0", [0.7, 0.7, 0.75, 0.75, 0.3, 0.3]),
        ("xlsx-print-margins-2", [1.0, 1.0, 1.0, 1.0, 0.5, 0.5]),
        ("xlsx-print-margins-1", [0.25, 0.25, 0.75, 0.75, 0.3, 0.3]),
    ];
    let scale_ids = ["xlsx-print-scale-100", "xlsx-print-fit-one", "xlsx-print-fit-width"];

    // 1. All 3 groups must be Segment Controls (not radios).
    let highlights = segment_highlights();
    assert!(
        highlights.len() >= 3,
        "T5: expected at least 3 segment-highlight controls in XLSX print dialog (paper, margins, scale), got {highlights:?}"
    );
    let seg_rows: Vec<_> = collect_rows(&mut s)
        .into_iter()
        .filter(|r| r.kind == RowKind::Segment && r.site.contains("ibis-office-xlsx/src/print.rs"))
        .collect();
    assert!(
        seg_rows.len() >= 3,
        "T5: expected at least 3 RowKind::Segment rows from ibis-office-xlsx/src/print.rs, got {}",
        seg_rows.len()
    );

    for &(id, _) in paper_ids {
        assert!(buttons::bounds(id).is_some(), "T5: paper segment `{id}` not rendered");
        assert!(buttons::toggle_of(id).is_none(), "T5: paper `{id}` must be a SegmentItem, not a radio button");
    }
    for &(id, _) in margin_ids {
        let b = buttons::bounds(id).unwrap_or_else(|| panic!("T5: margin segment `{id}` not rendered"));
        assert!(buttons::toggle_of(id).is_none(), "T5: margin `{id}` must be a SegmentItem, not a radio button");
        // Compact label without `(上: 1.91 cm ...)` bloat (a full cm description exceeds 300 px).
        assert!(
            f32::from(b.size.width) < 140.0,
            "T5: margin segment `{id}` width {:.1} px is too wide (parenthesized cm description likely still present)",
            f32::from(b.size.width)
        );
    }
    for id in scale_ids {
        assert!(buttons::bounds(id).is_some(), "T5: scale segment `{id}` not rendered");
        assert!(buttons::toggle_of(id).is_none(), "T5: scale `{id}` must be a SegmentItem, not a radio button");
    }

    // 2. Clicking every paper size updates `SheetPrint.paper`.
    for &(id, expected) in paper_ids.iter().skip(1).chain(std::iter::once(&paper_ids[0])) {
        buttons::click(&mut s, id);
        let actual = s.with(|e, _| e.current_print().unwrap().paper);
        assert_eq!(actual, expected, "T5: clicking `{id}` must set paper size");
    }

    // 3. Clicking every margin preset updates all 6 margins (including header/footer).
    for &(id, inches) in [margin_ids[1], margin_ids[2], margin_ids[0]].iter() {
        buttons::click(&mut s, id);
        let actual = s.with(|e, _| sheet_margins_6(&e.current_print().unwrap()));
        assert_eq!(actual, preset_emu(inches), "T5: clicking `{id}` must set all 6 margins");
    }

    // 4. Clicking every scale option updates `fit_to` and `scale`.
    buttons::click(&mut s, "xlsx-print-fit-one");
    assert_eq!(s.with(|e, _| e.current_print().unwrap().fit_to), Some((1, 1)), "T5: fit-one sets fit_to = Some((1, 1))");

    buttons::click(&mut s, "xlsx-print-fit-width");
    let after_width = s.with(|e, _| e.current_print().unwrap().fit_to);
    assert!(
        after_width.map(|(w, _)| w) == Some(1) && after_width != Some((1, 1)),
        "T5: fit-width sets width=1 without 1x1, got {after_width:?}"
    );

    buttons::click(&mut s, "xlsx-print-scale-100");
    let after_100 = s.with(|e, _| e.current_print().unwrap());
    assert_eq!(after_100.fit_to, None, "T5: scale-100 clears fit_to");
    assert_eq!(after_100.scale, 100, "T5: scale-100 sets scale = 100");

    // 5. Reopen retains chosen settings and PDF export succeeds.
    buttons::click(&mut s, "xlsx-print-paper-A3");
    buttons::click(&mut s, "xlsx-print-margins-2");
    buttons::click(&mut s, "xlsx-print-fit-one");
    s.update(|e, w, cx| e.close_xlsx_print_panel(w, cx));
    s.settle();
    s.update(|e, _, cx| e.open_xlsx_print_panel(cx));
    s.settle();
    let kept = s.with(|e, _| e.current_print().unwrap());
    assert_eq!(kept.paper, (297 * 36_000, 420 * 36_000), "T5: paper retained on reopen");
    assert_eq!(sheet_margins_6(&kept), preset_emu(margin_ids[1].1), "T5: wide margins retained on reopen");
    assert_eq!(kept.fit_to, Some((1, 1)), "T5: fit-to-1-page retained on reopen");

    let out_dir = repo_root().join("target/k0245-test");
    std::fs::create_dir_all(&out_dir).unwrap();
    let pdf = out_dir.join(format!("t5-{}.pdf", std::process::id()));
    let job = s.with(|e, _| e.write_pdf_with(pdf.clone(), true)).expect("T5: print PDF job");
    assert!(job().is_ok(), "T5: PDF export with segment print settings must succeed");
    assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF-"), "T5: exported file must be a PDF");
    let _ = std::fs::remove_file(&pdf);
}

/// T6 (K0245 R6, R7): XLSX untouched controls (print-what, orientation, page-setup child dialog) stay intact,
/// changing one segment does not disturb other fields, and custom margins/scale & idempotent re-clicks behave cleanly.
fn t6_xlsx_print_untouched_and_edges() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
    s.size(1200., 900.);
    s.update(|e, _, cx| e.open_xlsx_print_panel(cx));
    s.settle();

    // Pre-condition: converted controls are Segment Controls, not radios.
    assert!(buttons::toggle_of("xlsx-print-paper-A4").is_none(), "T6: paper must be a Segment Control");
    assert!(buttons::toggle_of("xlsx-print-margins-0").is_none(), "T6: margins must be a Segment Control");
    assert!(buttons::toggle_of("xlsx-print-scale-100").is_none(), "T6: scale must be a Segment Control");

    // 1. Untouched controls remain radio buttons and work.
    for id in [
        "xlsx-print-what-sheet",
        "xlsx-print-what-book",
        "xlsx-print-what-selection",
        "xlsx-print-portrait",
        "xlsx-print-landscape",
    ] {
        assert!(
            buttons::toggle_of(id).is_some_and(|(_, _, radio)| radio),
            "T6: untouched control `{id}` must remain a radio button"
        );
    }
    buttons::click(&mut s, "xlsx-print-what-book");
    buttons::click(&mut s, "xlsx-print-landscape");
    assert_eq!(s.with(|e, _| e.print_what()), PrintWhat::EntireWorkbook);
    assert!(s.with(|e, _| e.current_print().unwrap().landscape));

    // 2. Changing margins does not alter paper, orientation, scale, or print_what.
    let before = s.with(|e, _| (e.current_print().unwrap(), e.print_what()));
    buttons::click(&mut s, "xlsx-print-margins-1");
    let after = s.with(|e, _| (e.current_print().unwrap(), e.print_what()));
    assert_eq!(after.0.paper, before.0.paper, "T6: margins click must not change paper");
    assert_eq!(after.0.landscape, before.0.landscape, "T6: margins click must not change orientation");
    assert_eq!(after.0.scale, before.0.scale, "T6: margins click must not change scale");
    assert_eq!(after.0.fit_to, before.0.fit_to, "T6: margins click must not change fit_to");
    assert_eq!(after.1, before.1, "T6: margins click must not change print_what");

    // 3. Re-clicking already selected segment is idempotent.
    let snap = s.with(|e, _| e.current_print().unwrap());
    buttons::click(&mut s, "xlsx-print-margins-1");
    assert_eq!(s.with(|e, _| e.current_print().unwrap()), snap, "T6: re-clicking selected margin segment must be idempotent");

    // 4. Child dialog `ページ設定` still opens from XLSX print dialog and returns on Escape.
    buttons::click(&mut s, "xlsx-print-page-setup");
    assert!(
        s.with(|e, _| e.dialog.key == Some("page_setup_panel") && e.dialog_is_child()),
        "T6: `ページ設定` button must open child dialog `page_setup_panel`"
    );
    s.key("escape");
    assert!(
        s.with(|e, _| e.dialog.key == Some("xlsx_print_panel") && !e.dialog_is_child()),
        "T6: Escape from child `page_setup_panel` must return to `xlsx_print_panel`"
    );

    // 5. Edge cases (R7): custom non-preset margins and custom non-preset scale (75%) render without panic and recover on click.
    s.update(|e, _, cx| {
        e.set_print(
            |p| {
                p.margins = [540_000; 4];
                p.header_margin = 540_000;
                p.footer_margin = 540_000;
                p.scale = 75;
                p.fit_to = None;
            },
            None,
            cx,
        );
    });
    s.settle();
    assert_eq!(s.with(|e, _| e.current_print().unwrap().scale), 75);
    assert!(buttons::bounds("xlsx-print-margins-0").is_some());
    assert!(buttons::bounds("xlsx-print-scale-100").is_some());
    buttons::click(&mut s, "xlsx-print-margins-2");
    assert_eq!(
        sheet_margins_6(&s.with(|e, _| e.current_print().unwrap())),
        preset_emu([1.0, 1.0, 1.0, 1.0, 0.5, 0.5]),
        "T6: custom margins can switch to Wide preset"
    );
    buttons::click(&mut s, "xlsx-print-scale-100");
    assert_eq!(s.with(|e, _| e.current_print().unwrap().scale), 100, "T6: custom 75% scale can switch to 100%");
}

fn select_nup_item(s: &mut Scenario, index: usize) {
    buttons::click(s, "docx-print-nup");
    let row = buttons::all()
        .into_iter()
        .find(|id| id.contains("searchable-item-docx-print-nup") && id.ends_with(&format!(", {index})")))
        .unwrap_or_else(|| panic!("N-up dropdown item {index} not rendered: {:?}", buttons::all()));
    buttons::click(s, &row);
}

/// T7 (K0246 R3, R4): DOCX print dialog converts page subset (3) and duplex (4) to shared Segment Controls,
/// converts N-up (6) to shared Dropdown `docx-print-nup`, updates `DocxPrintSettings` via click and keyboard, and retains on reopen.
fn t7_docx_print_segments_and_nup_dropdown() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::open("test/editing/docx-report.docx");
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_doc_print_panel(w, cx));
    s.settle();

    // 1. Subset (3) and duplex (4) are Segment Controls, not radios.
    let highlights = segment_highlights();
    assert!(
        highlights.len() >= 2,
        "T7: expected at least 2 segment-highlight controls in DOCX print dialog (subset, duplex), got {highlights:?}"
    );
    let seg_rows: Vec<_> = collect_rows(&mut s)
        .into_iter()
        .filter(|r| r.kind == RowKind::Segment && r.site.contains("ibis-office-docx/src/print_panel.rs"))
        .collect();
    assert!(
        seg_rows.len() >= 2,
        "T7: expected at least 2 RowKind::Segment rows from ibis-office-docx/src/print_panel.rs, got {}",
        seg_rows.len()
    );

    let subset_ids = [
        ("docx-print-subset-odd", "subset: OddOnly"),
        ("docx-print-subset-even", "subset: EvenOnly"),
        ("docx-print-subset-all", "subset: All"),
    ];
    let duplex_ids = [
        ("docx-print-duplex-long", "duplex: BothSidesLongEdge"),
        ("docx-print-duplex-short", "duplex: BothSidesShortEdge"),
        ("docx-print-duplex-manual", "duplex: Manual"),
        ("docx-print-duplex-one", "duplex: OneSided"),
    ];
    for &(id, _) in subset_ids.iter().chain(duplex_ids.iter()) {
        assert!(buttons::bounds(id).is_some(), "T7: segment `{id}` not rendered");
        assert!(buttons::toggle_of(id).is_none(), "T7: `{id}` must be a SegmentItem, not a radio button");
    }

    // Old N-up radios must be gone; shared Dropdown `docx-print-nup` must be rendered.
    for old_id in [
        "docx-print-nup-1",
        "docx-print-nup-2",
        "docx-print-nup-4",
        "docx-print-nup-6",
        "docx-print-nup-8",
        "docx-print-nup-16",
    ] {
        assert!(buttons::toggle_of(old_id).is_none(), "T7: old N-up radio `{old_id}` must be removed");
        assert!(buttons::bounds(old_id).is_none(), "T7: old N-up radio `{old_id}` must not be drawn");
    }
    assert!(buttons::bounds("docx-print-nup").is_some(), "T7: N-up Dropdown `docx-print-nup` not rendered");

    // 2. Clicking all 3 subset segments updates `DocxPrintSettings.subset`.
    for &(id, expected) in &subset_ids {
        buttons::click(&mut s, id);
        let dbg = format!("{:?}", s.with(|e, _| e.docx_print_settings()));
        assert!(dbg.contains(expected), "T7: clicking `{id}` expected `{expected}`, got {dbg}");
    }

    // 3. Clicking all 4 duplex segments updates `DocxPrintSettings.duplex`.
    for &(id, expected) in &duplex_ids {
        buttons::click(&mut s, id);
        let dbg = format!("{:?}", s.with(|e, _| e.docx_print_settings()));
        assert!(dbg.contains(expected), "T7: clicking `{id}` expected `{expected}`, got {dbg}");
    }

    // 4. Opening Dropdown `docx-print-nup` lists 6 choices (1, 2, 4, 6, 8, 16) and each click updates `pages_per_sheet`.
    buttons::click(&mut s, "docx-print-nup");
    let count = s.with(|e, _| e.toolbar_search_popup_items.as_ref().map(|(_, items)| items.len()));
    assert_eq!(count, Some(6), "T7: N-up Dropdown must have 6 items (1, 2, 4, 6, 8, 16)");
    s.key("escape");

    for (index, expected) in [
        (1, "pages_per_sheet: Some(2)"),
        (2, "pages_per_sheet: Some(4)"),
        (3, "pages_per_sheet: Some(6)"),
        (4, "pages_per_sheet: Some(8)"),
        (5, "pages_per_sheet: Some(16)"),
        (0, "pages_per_sheet: None"),
    ] {
        select_nup_item(&mut s, index);
        let dbg = format!("{:?}", s.with(|e, _| e.docx_print_settings()));
        assert!(dbg.contains(expected), "T7: selecting N-up item {index} expected `{expected}`, got {dbg}");
    }

    // 5. Keyboard selection on N-up Dropdown (`down` + `enter` moves from 1 to 2).
    buttons::click(&mut s, "docx-print-nup");
    s.key("down");
    s.key("enter");
    assert!(s.with(|e, _| e.toolbar_search_open.is_none()), "T7: Enter must close N-up Dropdown");
    let dbg = format!("{:?}", s.with(|e, _| e.docx_print_settings()));
    assert!(dbg.contains("pages_per_sheet: Some(2)"), "T7: keyboard down+enter must select 2 pages/sheet, got {dbg}");

    // 6. Save & reopen retains subset, duplex, and N-up (with matching checked item in dropdown).
    buttons::click(&mut s, "docx-print-subset-odd");
    buttons::click(&mut s, "docx-print-duplex-short");
    select_nup_item(&mut s, 3); // 6 pages/sheet
    buttons::click(&mut s, "docx-print-save"); // 設定を保存
    s.update(|e, w, cx| e.open_doc_print_panel(w, cx));
    s.settle();
    let reopened = format!("{:?}", s.with(|e, _| e.docx_print_settings()));
    assert!(reopened.contains("subset: OddOnly"), "T7: subset retained on reopen: {reopened}");
    assert!(reopened.contains("duplex: BothSidesShortEdge"), "T7: duplex retained on reopen: {reopened}");
    assert!(reopened.contains("pages_per_sheet: Some(6)"), "T7: N-up retained on reopen: {reopened}");
    buttons::click(&mut s, "docx-print-nup");
    let checked = s.with(|e, _| {
        e.toolbar_search_popup_items
            .as_ref()
            .and_then(|(_, items)| items.iter().position(|i| i.checked))
    });
    assert_eq!(checked, Some(3), "T7: reopened N-up Dropdown must mark index 3 (6 pages/sheet) checked");
    s.key("escape");
}

/// T8 (K0246 R6, R7): DOCX untouched controls (range radios + custom range field, copies, collate, border, options)
/// stay intact and undisturbed by segment/dropdown changes; edge cases (Esc cancel, 1-page EvenOnly guard, idempotence).
fn t8_docx_print_untouched_and_edges() {
    let _probe = buttons::Probe::new();
    let mut s = Scenario::new_document(ibis_formats::Kind::Document);
    s.size(1200., 900.);
    s.update(|e, w, cx| e.open_doc_print_panel(w, cx));
    s.settle();

    // Pre-condition: new controls are present.
    assert!(buttons::toggle_of("docx-print-subset-all").is_none(), "T8: subset must be a Segment Control");
    assert!(buttons::toggle_of("docx-print-duplex-one").is_none(), "T8: duplex must be a Segment Control");
    assert!(buttons::bounds("docx-print-nup").is_some(), "T8: N-up Dropdown must be rendered");

    // 1. Untouched controls remain toggles (radios/checkboxes).
    for id in [
        "docx-print-range-all",
        "docx-print-range-current",
        "docx-print-range-selection",
        "docx-print-range-custom",
    ] {
        assert!(
            buttons::toggle_of(id).is_some_and(|(_, _, radio)| radio),
            "T8: untouched range `{id}` must remain a radio button"
        );
    }
    for id in [
        "docx-print-collate",
        "docx-print-page-border",
        "docx-print-opt-markup",
        "docx-print-opt-bg",
        "docx-print-opt-hidden",
    ] {
        assert!(
            buttons::toggle_of(id).is_some_and(|(_, _, radio)| !radio),
            "T8: untouched option `{id}` must remain a checkbox"
        );
    }

    // 2. Changing subset, duplex, and N-up does not alter range, copies, collate, page_border, or print options.
    let before_copies = s.with(|e, _| e.docx_print_settings().copies);
    let before_opts = (
        buttons::toggle_of("docx-print-opt-markup"),
        buttons::toggle_of("docx-print-opt-bg"),
        buttons::toggle_of("docx-print-opt-hidden"),
    );
    buttons::click(&mut s, "docx-print-subset-odd");
    buttons::click(&mut s, "docx-print-duplex-long");
    select_nup_item(&mut s, 2); // 4 pages/sheet
    let (after_dbg, after_copies) = s.with(|e, _| (format!("{:?}", e.docx_print_settings()), e.docx_print_settings().copies));
    let after_opts = (
        buttons::toggle_of("docx-print-opt-markup"),
        buttons::toggle_of("docx-print-opt-bg"),
        buttons::toggle_of("docx-print-opt-hidden"),
    );
    assert!(after_dbg.contains("range: All"), "T8: range must stay All, got {after_dbg}");
    assert!(after_dbg.contains("collate: true"), "T8: collate must stay true, got {after_dbg}");
    assert!(after_dbg.contains("page_border: false"), "T8: page_border must stay false, got {after_dbg}");
    assert_eq!(after_copies, before_copies, "T8: copies must stay unchanged");
    assert_eq!(after_opts, before_opts, "T8: print option checkboxes must stay unchanged");

    // 3. Custom range radio still toggles custom input visibility after segment/dropdown edits.
    buttons::click(&mut s, "docx-print-range-custom");
    assert!(format!("{:?}", s.with(|e, _| e.docx_print_settings())).contains("range: Custom"));
    buttons::click(&mut s, "docx-print-range-all");
    assert!(format!("{:?}", s.with(|e, _| e.docx_print_settings())).contains("range: All"));

    // 4. Edge case (R7): Escape cancels open N-up Dropdown without changing `pages_per_sheet`.
    let before_esc = format!("{:?}", s.with(|e, _| e.docx_print_settings()));
    buttons::click(&mut s, "docx-print-nup");
    assert!(s.with(|e, _| e.toolbar_search_popup_items.is_some()), "T8: N-up popup should be open");
    s.key("escape");
    assert!(s.with(|e, _| e.toolbar_search_open.is_none()), "T8: Escape must close N-up popup");
    assert_eq!(format!("{:?}", s.with(|e, _| e.docx_print_settings())), before_esc, "T8: Escape must keep N-up unchanged");

    // 5. Edge case (R7): Idempotent re-click on already-selected segment.
    buttons::click(&mut s, "docx-print-subset-odd");
    buttons::click(&mut s, "docx-print-duplex-long");
    assert_eq!(format!("{:?}", s.with(|e, _| e.docx_print_settings())), before_esc, "T8: re-clicking selected segments is idempotent");

    // 6. Edge case (R7): On a 1-page document, choosing EvenOnly and clicking Print keeps the dialog open (0 pages guard).
    buttons::click(&mut s, "docx-print-subset-even");
    buttons::click(&mut s, "docx-print-apply");
    assert!(
        s.with(|e, _| e.dialog.key == Some("doc_print_panel")),
        "T8: printing EvenOnly on a 1-page doc must stay in doc_print_panel with an error instead of closing"
    );
}

/// T9 (K0245/K0246 R5): Both XLSX and DOCX print dialogs obey the K0215 row-wrap rule and produce 0 text `cut`/`overlap`
/// findings in Japanese and English at standard (1200x900) and narrow (480x800, 390x800) window widths.
fn t9_print_dialogs_no_clip_ja_en_narrow() {
    let _guard = SettingsGuard::new("k0245-k0246-t9");
    let _probe = buttons::Probe::new();
    let sizes = [(1200., 900.), (480., 800.), (390., 800.)];
    let langs = [Language::Japanese, Language::English];

    // XLSX print dialog
    {
        let mut s = Scenario::open("test/editing/xlsx-sales.xlsx");
        for lang in langs {
            let words = candidates(lang);
            s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(lang), cx));
            for &(w, h) in &sizes {
                s.size(w, h);
                s.update(|e, _, cx| e.open_xlsx_print_panel(cx));
                s.settle();
                s.settle();

                let seg_rows: Vec<_> = collect_rows(&mut s)
                    .into_iter()
                    .filter(|r| r.kind == RowKind::Segment && r.site.contains("ibis-office-xlsx/src/print.rs"))
                    .collect();
                assert!(
                    seg_rows.len() >= 3,
                    "T9 XLSX {:?} {w}x{h}: expected >=3 segment rows, got {}",
                    lang,
                    seg_rows.len()
                );
                let row_errs: Vec<String> = seg_rows.iter().flat_map(row_probe::rule_errors).collect();
                assert!(row_errs.is_empty(), "T9 XLSX {:?} {w}x{h}: K0215 row rule errors: {row_errs:?}", lang);

                let text_errs = scan_dialog_text_findings(&mut s, &words);
                assert!(text_errs.is_empty(), "T9 XLSX {:?} {w}x{h}: text cut/overlap findings: {text_errs:?}", lang);

                s.update(|e, win, cx| e.close_xlsx_print_panel(win, cx));
                s.settle();
            }
        }
    }

    // DOCX print dialog
    {
        let mut s = Scenario::open("test/editing/docx-report.docx");
        for lang in langs {
            let words = candidates(lang);
            s.update(move |_, _, cx| crate::shell::settings_dialog::choose_language(LanguageSetting::Fixed(lang), cx));
            for &(w, h) in &sizes {
                s.size(w, h);
                s.update(|e, win, cx| e.open_doc_print_panel(win, cx));
                s.settle();
                s.settle();

                assert!(
                    buttons::bounds("docx-print-nup").is_some(),
                    "T9 DOCX {:?} {w}x{h}: N-up Dropdown `docx-print-nup` must be rendered",
                    lang
                );
                let seg_rows: Vec<_> = collect_rows(&mut s)
                    .into_iter()
                    .filter(|r| r.kind == RowKind::Segment && r.site.contains("ibis-office-docx/src/print_panel.rs"))
                    .collect();
                assert!(
                    seg_rows.len() >= 2,
                    "T9 DOCX {:?} {w}x{h}: expected >=2 segment rows, got {}",
                    lang,
                    seg_rows.len()
                );
                let row_errs: Vec<String> = seg_rows.iter().flat_map(row_probe::rule_errors).collect();
                assert!(row_errs.is_empty(), "T9 DOCX {:?} {w}x{h}: K0215 row rule errors: {row_errs:?}", lang);

                let text_errs = scan_dialog_text_findings(&mut s, &words);
                assert!(text_errs.is_empty(), "T9 DOCX {:?} {w}x{h}: text cut/overlap findings: {text_errs:?}", lang);

                buttons::click(&mut s, "docx-print-cancel");
                s.settle();
            }
        }
    }
}
